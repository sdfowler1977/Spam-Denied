//! A6/A7/A8 runtime: the store drives the pure evaluator. It gathers facts with
//! host queries, applies outcomes, keeps durable timers, per-conversation state,
//! the consent ledger, owner commands, executions and the journal.
use super::event::Event;
use super::flow::{self, Facts, Outcome};
use super::{guard, insight, kb, proposer, segments};
use serde_json::{json, Value as V};

pub type Host<'b> = dyn FnMut(V) -> Result<V, String> + 'b;
type R<T = ()> = Result<T, String>;

fn s(v: &V) -> &str {
    v.as_str().unwrap_or("")
}
fn n(v: &V) -> i64 {
    v.as_i64().or_else(|| v.as_str().and_then(|x| x.trim().parse().ok())).unwrap_or(0)
}
/// Exact clock misfire grace: a timer older than this when the phone wakes is reported, not run.
pub const GRACE_MS: i64 = 6 * 3600 * 1000;
pub const MAX_TRIES: i64 = 3;

/// Schema v7: additive only. Nothing is dropped or rewritten.
pub const SCHEMA: [&str; 16] = [
    "CREATE TABLE IF NOT EXISTS flows(id TEXT PRIMARY KEY,name TEXT,priority INTEGER DEFAULT 100,enabled INTEGER DEFAULT 1,body TEXT,updated INTEGER DEFAULT 0)",
    "CREATE TABLE IF NOT EXISTS executions(id INTEGER PRIMARY KEY,flow TEXT,key TEXT,message INTEGER,status TEXT,reason TEXT,steps TEXT,started INTEGER,dry INTEGER DEFAULT 0,event TEXT DEFAULT '')",
    "CREATE INDEX IF NOT EXISTS executions_by_key ON executions(key,started)",
    "CREATE TABLE IF NOT EXISTS engine_timers(id INTEGER PRIMARY KEY,flow TEXT,key TEXT,node TEXT,due INTEGER,kind TEXT,cancel_on_reply INTEGER DEFAULT 1,event TEXT,claimed INTEGER DEFAULT 0,tries INTEGER DEFAULT 0)",
    "CREATE INDEX IF NOT EXISTS engine_due ON engine_timers(claimed,due)",
    "CREATE TABLE IF NOT EXISTS journal(id INTEGER PRIMARY KEY,stamp INTEGER,key TEXT,flow TEXT,kind TEXT,detail TEXT)",
    "CREATE INDEX IF NOT EXISTS journal_by_key ON journal(key,stamp)",
    "CREATE TABLE IF NOT EXISTS conv_state(key TEXT PRIMARY KEY,state TEXT)",
    "CREATE TABLE IF NOT EXISTS fires(flow TEXT,key TEXT,text TEXT,stamp INTEGER)",
    "CREATE TABLE IF NOT EXISTS consent(key TEXT PRIMARY KEY,state TEXT,word TEXT,stamp INTEGER)",
    "CREATE TABLE IF NOT EXISTS lists(name TEXT,value TEXT,PRIMARY KEY(name,value)) WITHOUT ROWID",
    "CREATE TABLE IF NOT EXISTS kb(id INTEGER PRIMARY KEY,source TEXT,title TEXT,answer TEXT,body TEXT)",
    "CREATE TABLE IF NOT EXISTS outputs(id INTEGER PRIMARY KEY,stamp INTEGER,flow TEXT,key TEXT,text TEXT)",
    "CREATE TABLE IF NOT EXISTS scenarios(id INTEGER PRIMARY KEY,name TEXT,flow TEXT,input TEXT,expect TEXT)",
    "CREATE TABLE IF NOT EXISTS library(id INTEGER PRIMARY KEY,title TEXT,body TEXT,tags TEXT DEFAULT '')",
    "CREATE INDEX IF NOT EXISTS fires_by_flow ON fires(flow,stamp)",
];

pub struct Rt<'a, 'b> {
    pub host: &'a mut Host<'b>,
    pub prefs: V,
    pub now: i64,
    pub zone: i64,
    pub seed: u64,
}

impl Rt<'_, '_> {
    fn call(&mut self, v: V) -> R<V> {
        (self.host)(v)
    }
    pub fn query(&mut self, sql: &str, args: V) -> R<V> {
        let r = self.call(json!(["query", sql, args]))?;
        Ok(if r.is_array() { r } else { json!([]) })
    }
    pub fn exec(&mut self, sql: &str, args: V) -> R {
        self.call(json!(["exec", sql, args]))?;
        Ok(())
    }
    fn rows(&mut self, sql: &str, args: V) -> R<Vec<V>> {
        Ok(self.query(sql, args)?.as_array().cloned().unwrap_or_default())
    }
    pub fn journal(&mut self, key: &str, flow: &str, kind: &str, detail: &str) -> R {
        self.exec("INSERT INTO journal(stamp,key,flow,kind,detail) VALUES(?,?,?,?,?)", json!([self.now, key, flow, kind, detail]))
    }
    fn paused(&self) -> bool {
        self.prefs["paused"] == true
    }
    fn dry(&self) -> bool {
        self.prefs["dry"] == true
    }
    pub fn state(&mut self, key: &str) -> R<V> {
        let r = self.rows("SELECT state FROM conv_state WHERE key=?", json!([key]))?;
        Ok(r.first().and_then(|x| serde_json::from_str(s(&x[0])).ok()).unwrap_or_else(|| json!({})))
    }
    pub fn save_state(&mut self, key: &str, st: &V) -> R {
        self.exec("INSERT OR REPLACE INTO conv_state(key,state) VALUES(?,?)", json!([key, st.to_string()]))
    }
    pub fn flows(&mut self) -> R<Vec<V>> {
        let rows = self.rows("SELECT id,name,priority,enabled,body FROM flows ORDER BY priority,id", json!([]))?;
        Ok(rows
            .iter()
            .filter_map(|r| {
                let mut f: V = serde_json::from_str(s(&r[4])).ok()?;
                f["id"] = r[0].clone();
                f["name"] = r[1].clone();
                f["priority"] = json!(n(&r[2]));
                f["enabled"] = json!(n(&r[3]) == 1);
                Some(f)
            })
            .collect())
    }
    pub fn save_flow(&mut self, f: &V) -> R<String> {
        let errs = flow::validate(f);
        if !errs.is_empty() {
            return Err(errs.join("\n"));
        }
        let id = match s(&f["id"]) {
            "" => format!("f{}", self.now),
            x => x.to_string(),
        };
        if id == "builtin.filter" {
            return Err("The built-in filter flow is read-only".into());
        }
        let mut body = f.clone();
        if let Some(o) = body.as_object_mut() {
            for k in ["id", "name", "priority", "enabled"] {
                o.remove(k);
            }
        }
        self.exec(
            "INSERT OR REPLACE INTO flows(id,name,priority,enabled,body,updated) VALUES(?,?,?,?,?,?)",
            json!([id, s(&f["name"]), f["priority"].as_i64().unwrap_or(100), if f["enabled"] == false { 0 } else { 1 }, body.to_string(), self.now]),
        )?;
        Ok(id)
    }
    fn lists(&mut self) -> R<V> {
        let mut out = json!({});
        for r in self.rows("SELECT name,value FROM lists", json!([]))? {
            let k = s(&r[0]).to_string();
            if !out[&k].is_array() {
                out[&k] = json!([]);
            }
            out[&k].as_array_mut().unwrap().push(r[1].clone());
        }
        Ok(out)
    }
    fn kb(&mut self) -> R<Vec<V>> {
        Ok(self
            .rows("SELECT id,title,answer,body,source FROM kb", json!([]))?
            .iter()
            .map(|r| json!({"id":r[0],"title":r[1],"answer":r[2],"text":r[3],"source":r[4]}))
            .collect())
    }
    fn history(&mut self, key: &str, before: i64) -> R<Vec<V>> {
        let (sql, arg) = match key.strip_prefix("group:") {
            Some(t) => ("SELECT source,body FROM (SELECT source,body,stamp,id FROM messages WHERE thread=? AND id<? AND archived=0 ORDER BY stamp DESC,id DESC LIMIT 12) ORDER BY stamp,id", json!(t)),
            None => ("SELECT source,body FROM (SELECT source,body,stamp,id FROM messages WHERE sender=? AND id<? AND archived=0 ORDER BY stamp DESC,id DESC LIMIT 12) ORDER BY stamp,id", json!(key)),
        };
        self.rows(sql, json!([arg, before]))
    }
    /// A5/B1: every fact a guard or template may need, read before the pure run.
    pub fn facts(&mut self, f: &V, ev: &Event, state: &V, dry: bool) -> R<Facts> {
        let id = s(&f["id"]);
        let key = ev.key();
        let hour = self.now - 3600 * 1000;
        let last = self.rows("SELECT text,stamp FROM fires WHERE flow=? AND key=? ORDER BY stamp DESC LIMIT 1", json!([id, key]))?;
        let contact = self.rows("SELECT count(*) FROM fires WHERE flow=? AND key=? AND stamp>?", json!([id, key, hour]))?;
        let global = self.rows("SELECT count(*) FROM fires WHERE flow=? AND stamp>?", json!([id, hour]))?;
        let earlier = self.rows("SELECT count(*) FROM messages WHERE sender=? AND source<>'Sent' AND id<?", json!([ev.sender, ev.id]))?;
        let mode = self.rows("SELECT ai_takeover_mode FROM conversations WHERE phone=?", json!([key]))?;
        let history = self.history(&key, if ev.id > 0 { ev.id } else { i64::MAX })?;
        Ok(Facts {
            now: self.now,
            zone: self.zone,
            seed: self.seed,
            dry,
            last_fire: last.first().map(|r| n(&r[1])),
            last_text: last.first().map(|r| (s(&r[0]).to_string(), n(&r[1]))),
            contact_hour: contact.first().map(|r| n(&r[0])).unwrap_or(0),
            global_hour: global.first().map(|r| n(&r[0])).unwrap_or(0),
            earlier_inbound: earlier.first().map(|r| n(&r[0])).unwrap_or(0),
            turn: state["turn"].as_i64().unwrap_or(0),
            ai_auto: mode.first().map(|r| s(&r[0]) == "AUTO_REPLY").unwrap_or(false),
            settings: self.prefs.clone(),
            state: state.clone(),
            kb: self.kb()?,
            history,
            lists: self.lists()?,
        })
    }
    fn event(&mut self, id: i64) -> R<Option<Event>> {
        let r = self.rows("SELECT m.sender,m.body,m.category,m.stamp,m.source,m.reason,m.seen,m.archived,m.id,m.thread,l.subscription FROM messages m LEFT JOIN local_sms l ON l.message_id=m.id WHERE m.id=?", json!([id]))?;
        let Some(row) = r.first() else { return Ok(None) };
        let mut ev = Event::from_row(row);
        ev.subscription = row[10].as_i64().unwrap_or(-1);
        ev.contact = self.call(json!(["contact", ev.sender])).map(|v| v == true).unwrap_or(false);
        if ev.name.is_empty() && ev.contact {
            ev.name = self.call(json!(["contactName", ev.sender])).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default();
        }
        if ev.thread > 0 {
            ev.members = self.rows("SELECT number FROM members WHERE thread=?", json!([ev.thread]))?.iter().map(|x| s(&x[0]).to_string()).collect();
        }
        Ok(Some(ev))
    }

    /// The engine hook after a message is stored. Returns a summary for tests and diagnostics.
    pub fn on_message(&mut self, id: i64) -> R<V> {
        let Some(ev) = self.event(id)? else { return Ok(json!({"status":"missing"})) };
        if !self.rows("SELECT 1 FROM messages WHERE id=? AND source='Sent'", json!([id]))?.is_empty() {
            return Ok(json!({"status":"outgoing"}));
        }
        if !self.rows("SELECT 1 FROM delivery WHERE id=?", json!([id]))?.is_empty() {
            return Ok(json!({"status":"held"}));
        }
        let key = ev.key();
        // Echo suppression: our own chat reply coming back through the listener.
        let echo = self.rows("SELECT 1 FROM journal WHERE key=? AND kind='sent' AND detail=? AND stamp>?", json!([key, ev.text, self.now - 60_000]))?;
        if !echo.is_empty() {
            return Ok(json!({"status":"echo"}));
        }
        // C10: owner commands work even while paused.
        let owners: Vec<String> = self.prefs["owners"].as_array().into_iter().flatten().map(|x| s(x).to_string()).collect();
        if owners.iter().any(|o| *o == ev.sender) {
            if let Some((verb, arg)) = guard::command(&ev.text, s(&self.prefs["prefix"])) {
                let text = self.command(&verb, &arg)?;
                self.journal(&key, "", "command", &format!("{verb} {arg}"))?;
                self.command_send(&ev, &text)?;
                return Ok(json!({"status":"command","verb":verb,"reply":text}));
            }
        }
        // A reply cancels follow-ups that asked to be cancelled (C3).
        let cancelled = self.rows("SELECT count(*) FROM engine_timers WHERE key=? AND cancel_on_reply=1 AND claimed=0", json!([key]))?;
        if n(&cancelled[0][0]) > 0 {
            self.exec("DELETE FROM engine_timers WHERE key=? AND cancel_on_reply=1 AND claimed=0", json!([key]))?;
            self.journal(&key, "", "cancelled", &format!("{} follow-up(s) cancelled by the reply", n(&cancelled[0][0])))?;
        }
        // B4: STOP and START are recorded and honored before any flow runs.
        if let Some(c) = guard::consent(&ev.text) {
            self.exec("INSERT OR REPLACE INTO consent(key,state,word,stamp) VALUES(?,?,?,?)", json!([key, c, ev.text.trim(), self.now]))?;
            if c == "out" {
                self.exec("DELETE FROM engine_timers WHERE key=?", json!([key]))?;
            }
            self.journal(&key, "", "consent", if c == "out" { "opted out; automations stop for this conversation" } else { "opted back in" })?;
            return Ok(json!({"status":"consent","state":c}));
        }
        // Keyword cases already have a reply owner. Consent and timer cancellation above still run.
        if !self.rows("SELECT 1 FROM kw_events WHERE mid=?", json!([id]))?.is_empty() {
            return Ok(json!({"status":"keyword rule"}));
        }
        // C7/C8: descriptive tags and memory.
        let mut st = self.state(&key)?;
        if !st.is_object() {
            st = json!({});
        }
        st["turn"] = json!(st["turn"].as_i64().unwrap_or(0) + 1);
        let sets = if self.prefs["intents"].is_object() { self.prefs["intents"].clone() } else { insight::default_intents() };
        if let Some((name, score)) = insight::intent(&ev.text, &sets) {
            st["tags"][format!("intent:{name}")] = json!((score * 100.0).round() / 100.0);
        }
        st["sentiment"] = json!((insight::sentiment(&ev.text) * 100.0).round() / 100.0);
        if st["turn"].as_i64().unwrap_or(0) % 5 == 1 {
            let mut h = self.history(&key, i64::MAX)?;
            h.retain(|x| !x[1].is_null());
            st["summary"] = json!(insight::summary(&h));
        }
        self.save_state(&key, &st)?;
        if self.paused() {
            self.journal(&key, "", "skip", "automations are paused")?;
            return Ok(json!({"status":"paused"}));
        }
        if !self.rows("SELECT 1 FROM consent WHERE key=? AND state='out'", json!([key]))?.is_empty() {
            return Ok(json!({"status":"opted out"}));
        }
        if !self.rows("SELECT 1 FROM lists WHERE name='ignored' AND value IN (?,?)", json!([key, ev.sender]))?.is_empty() {
            self.journal(&key, "", "skip", "ignored by an owner command")?;
            return Ok(json!({"status":"ignored"}));
        }
        if st["handoff"] == "Requested" || st["handoff"] == "Taken" {
            self.journal(&key, "", "skip", "you took over this conversation")?;
            return Ok(json!({"status":"handoff"}));
        }
        let mut ran = vec![];
        for f in self.flows()? {
            if f["enabled"] != true || (ev.category == 4 && f["includeJunk"] != true) {
                continue;
            }
            let o = self.execute(&f, &ev, None, false)?;
            let replied = o.replied;
            ran.push(json!({"flow":f["id"],"status":o.status,"reason":o.reason,"replied":replied}));
            if replied && f["continue"] != true {
                break;
            }
        }
        Ok(json!({"status":"ran","flows":ran}))
    }

    /// Run one flow and apply its outcome. A dry run journals what would happen and sends nothing.
    pub fn execute(&mut self, f: &V, ev: &Event, resume: Option<&str>, force_dry: bool) -> R<Outcome> {
        let key = ev.key();
        let id = s(&f["id"]).to_string();
        let st = self.state(&key)?;
        let dry = force_dry || self.dry() || f["dry"] == true;
        let facts = self.facts(f, ev, &st, dry)?;
        let o = flow::run(f, ev, &facts, resume);
        if o.status == "skipped" && o.reason == "no match" {
            return Ok(o);
        }
        self.exec(
            "INSERT INTO executions(flow,key,message,status,reason,steps,started,dry,event) VALUES(?,?,?,?,?,?,?,?,?)",
            json!([id, key, ev.id, o.status, o.reason, json!(o.steps).to_string(), self.now, if dry { 1 } else { 0 }, ev.to_json().to_string()]),
        )?;
        let mut merged = self.state(&key)?;
        for (k, v) in o.state.as_object().into_iter().flatten() {
            if k != "turn" && k != "tags" && k != "sentiment" && k != "summary" {
                merged[k] = v.clone();
            }
        }
        for (k, v) in o.state["tags"].as_object().into_iter().flatten() {
            merged["tags"][k] = v.clone();
        }
        self.save_state(&key, &merged)?;
        for t in &o.timers {
            self.exec(
                "INSERT INTO engine_timers(flow,key,node,due,kind,cancel_on_reply,event) VALUES(?,?,?,?,?,?,?)",
                json!([id, key, s(&t["node"]), n(&t["due"]), s(&t["kind"]), if t["cancelOnReply"] == false { 0 } else { 1 }, ev.to_json().to_string()]),
            )?;
        }
        if !o.timers.is_empty() {
            self.next_timer()?;
        }
        for e in &o.effects {
            self.apply(&id, ev, e, dry)?;
        }
        if o.status == "skipped" && f["note"] != false {
            // B1: a truthful reason on the conversation for a flow that matched but held back.
            self.call(json!(["aiNote", key, format!("{}: {}", s(&f["name"]), o.reason)]))?;
        }
        Ok(o)
    }

    fn apply(&mut self, flow_id: &str, ev: &Event, e: &V, dry: bool) -> R {
        let key = ev.key();
        match s(&e[0]) {
            "reply" => {
                let text = s(&e[3]).to_string();
                let gap = n(&e[7]);
                if gap > 0 && !dry {
                    // Multi-part pacing is a durable timer, not a sleep.
                    self.exec(
                        "INSERT INTO engine_timers(flow,key,node,due,kind,cancel_on_reply,event) VALUES(?,?,?,?,'send',0,?)",
                        json!([flow_id, key, text, self.now + gap * 1000, ev.to_json().to_string()]),
                    )?;
                    self.next_timer()?;
                } else {
                    self.emit_send(ev, flow_id, &text, 0, dry)?;
                }
            }
            "cancelTimers" => {
                let (f, k) = (s(&e[2]), s(&e[3]));
                self.exec("DELETE FROM engine_timers WHERE key=? AND claimed=0 AND (?='' OR flow=?) AND (?='' OR kind=?)", json!([key, f, f, k, k]))?;
            }
            "draft" => {
                self.exec("INSERT OR IGNORE INTO conversations(phone) VALUES(?)", json!([key]))?;
                self.exec("UPDATE conversations SET draft=? WHERE phone=?", json!([s(&e[2]), key]))?;
                self.journal(&key, flow_id, "draft", s(&e[2]))?;
            }
            "propose" => {
                if dry {
                    self.journal(&key, flow_id, "dry", "would ask the configured model for a reply")?;
                } else {
                    self.call(json!(["propose", {"prompt":e[2],"key":key,"flow":flow_id,"next":e[7],"event":ev.to_json()}]))?;
                    self.journal(&key, flow_id, "propose", "asked the configured model")?;
                }
            }
            "handoff" => {
                if !dry {
                    self.call(json!(["handoff", key, s(&e[2])]))?;
                }
                self.journal(&key, flow_id, "handoff", "handed to you")?;
            }
            "http" => {
                guard::private_url(s(&e[2]))?;
                if dry {
                    self.journal(&key, flow_id, "dry", &format!("would {} {}", s(&e[1]), s(&e[2])))?;
                } else {
                    self.call(json!(["http", e[1], e[2], e[3], key, flow_id]))?;
                }
            }
            "output" => {
                self.exec("INSERT INTO outputs(stamp,flow,key,text) VALUES(?,?,?,?)", json!([self.now, flow_id, key, s(&e[3])]))?;
            }
            _ => {}
        }
        Ok(())
    }

    /// A2: every outbound text goes through here. Dry run journals only.
    fn emit_send(&mut self, ev: &Event, flow_id: &str, text: &str, _gap: i64, dry: bool) -> R {
        let key = ev.key();
        // Automatic replies (flows, follow-ups, AI proposals, chat-app replies) obey the
        // AI exclusion store. Owner commands are answered by command_send instead.
        if let Some(why) = crate::ui::ai_contacts::blocked_for(&mut *self.host, &key) {
            return self.journal(&key, flow_id, "skipped", &format!("not sent: {why}"));
        }
        let seg = segments::count(text);
        if dry {
            return self.journal(&key, flow_id, "dry", &format!("would send ({} segment(s)): {text}", seg["segments"]));
        }
        let to = if key.starts_with("group:") { json!(ev.members) } else { json!(ev.sender) };
        let sim = self.prefs["sim"].as_i64().filter(|x| *x >= 0).unwrap_or(ev.subscription);
        let r = self.call(json!(["engineSend", {"channel":ev.channel.kind(),"source":ev.channel.source(),"to":to,"key":key,"text":text,"sub":sim,"thread":ev.thread,"sender":ev.sender}]));
        match r {
            Ok(_) => {
                self.exec("INSERT INTO fires(flow,key,text,stamp) VALUES(?,?,?,?)", json!([flow_id, key, text, self.now]))?;
                self.journal(&key, flow_id, "sent", text)
            }
            Err(e) => {
                self.journal(&key, flow_id, "failed", &e)?;
                self.call(json!(["aiNote", key, format!("Not sent: {e}")]))?;
                Ok(())
            }
        }
    }

    /// Owner command answers are not AI replies to a contact, so exclusions do not apply.
    fn command_send(&mut self, ev: &Event, text: &str) -> R {
        let key = ev.key();
        let to = if key.starts_with("group:") { json!(ev.members) } else { json!(ev.sender) };
        let sim = self.prefs["sim"].as_i64().filter(|x| *x >= 0).unwrap_or(ev.subscription);
        match self.call(json!(["engineSend", {"channel":ev.channel.kind(),"source":ev.channel.source(),"to":to,"key":key,"text":text,"sub":sim,"thread":ev.thread,"sender":ev.sender}])) {
            Ok(_) => self.journal(&key, "", "sent", text),
            Err(e) => self.journal(&key, "", "failed", &e),
        }
    }

    pub fn next_timer(&mut self) -> R<i64> {
        let r = self.rows("SELECT min(due) FROM engine_timers WHERE claimed=0", json!([]))?;
        let due = r.first().map(|x| n(&x[0])).unwrap_or(0);
        if due > 0 {
            self.call(json!(["engineTimer", due]))?;
        }
        Ok(due)
    }

    /// A6: claim due timers, run them once, retry failures with backoff, report misfires.
    pub fn on_timers(&mut self) -> R<V> {
        let due = self.rows("SELECT id,flow,key,node,kind,event,due,tries FROM engine_timers WHERE claimed=0 AND due<=? ORDER BY due LIMIT 20", json!([self.now]))?;
        let mut done = vec![];
        for t in due {
            let tid = n(&t[0]);
            self.exec("UPDATE engine_timers SET claimed=? WHERE id=? AND claimed=0", json!([self.now, tid]))?;
            let claimed = self.rows("SELECT claimed FROM engine_timers WHERE id=?", json!([tid]))?;
            if claimed.first().map(|r| n(&r[0])) != Some(self.now) {
                continue;
            }
            let (fid, key, node, kind) = (s(&t[1]).to_string(), s(&t[2]).to_string(), s(&t[3]).to_string(), s(&t[4]).to_string());
            let ev = Event::from_json(&serde_json::from_str(s(&t[5])).unwrap_or_else(|_| json!({})));
            if self.now - n(&t[6]) > GRACE_MS {
                self.exec("DELETE FROM engine_timers WHERE id=?", json!([tid]))?;
                self.journal(&key, &fid, "missed", &format!("{kind} timer was {} late and did not run", guard::human((self.now - n(&t[6])) / 1000)))?;
                continue;
            }
            let outcome: R = (|| {
                if !self.rows("SELECT 1 FROM consent WHERE key=? AND state='out'", json!([key]))?.is_empty() {
                    return Ok(());
                }
                if kind == "send" {
                    return self.emit_send(&ev, &fid, &node, 0, self.dry());
                }
                let Some(f) = self.flows()?.into_iter().find(|f| s(&f["id"]) == fid && f["enabled"] == true) else {
                    return Ok(());
                };
                if kind == "timeout" {
                    let mut st = self.state(&key)?;
                    st["node"] = V::Null;
                    self.save_state(&key, &st)?;
                }
                self.execute(&f, &ev, Some(&node), false).map(|_| ())
            })();
            match outcome {
                Ok(()) => self.exec("DELETE FROM engine_timers WHERE id=?", json!([tid]))?,
                Err(e) if n(&t[7]) + 1 < MAX_TRIES => {
                    let back = 60_000 * (1 << n(&t[7]).min(6));
                    self.exec("UPDATE engine_timers SET claimed=0,tries=tries+1,due=? WHERE id=?", json!([self.now + back, tid]))?;
                    self.journal(&key, &fid, "retry", &e)?;
                }
                Err(e) => {
                    self.exec("DELETE FROM engine_timers WHERE id=?", json!([tid]))?;
                    self.journal(&key, &fid, "failed", &format!("gave up after {MAX_TRIES} tries: {e}"))?;
                }
            }
            done.push(json!(tid));
        }
        let next = self.next_timer()?;
        Ok(json!({"ran":done,"next":next}))
    }

    /// A9: a proposal comes back from the model; validate, repair once, then send or explain.
    pub fn on_proposal(&mut self, job: &V, answer: &V, error: &str) -> R<V> {
        let ev = Event::from_json(&job["event"]);
        let key = ev.key();
        let fid = s(&job["flow"]).to_string();
        if !error.is_empty() {
            self.journal(&key, &fid, "failed", &format!("model error: {error}"))?;
            self.call(json!(["aiNote", key, format!("Failed: {error}")]))?;
            return Ok(json!({"status":"failed"}));
        }
        match proposer::validate(proposer::ProposalKind::ReplyText, s(answer)) {
            Ok(v) => {
                let text = s(&v["reply"]).to_string();
                self.emit_send(&ev, &fid, &text, 0, self.dry())?;
                let next = s(&job["next"]).to_string();
                if !next.is_empty() && next != "end" {
                    if let Some(f) = self.flows()?.into_iter().find(|f| s(&f["id"]) == fid) {
                        self.execute(&f, &ev, Some(&next), false)?;
                    }
                }
                Ok(json!({"status":"sent","text":text}))
            }
            Err(e) if job["repaired"] != true => {
                let mut again = job.clone();
                again["repaired"] = json!(true);
                again["prompt"] = json!(proposer::repair(s(&job["prompt"]), &e));
                self.call(json!(["propose", again]))?;
                self.journal(&key, &fid, "repair", &e)?;
                Ok(json!({"status":"repair","reason":e}))
            }
            Err(e) => {
                self.journal(&key, &fid, "failed", &format!("unusable model answer: {e}"))?;
                self.call(json!(["aiNote", key, format!("Not sent: {e}")]))?;
                Ok(json!({"status":"rejected","reason":e}))
            }
        }
    }

    /// C10: owner commands, in the app or by text from an owner number.
    pub fn command(&mut self, verb: &str, arg: &str) -> R<String> {
        let set = |rt: &mut Self, k: &str, v: V| -> R {
            rt.prefs[k] = v.clone();
            rt.call(json!(["enginePref", {k: v}])).map(|_| ())
        };
        Ok(match verb {
            "pause" => { set(self, "paused", json!(true))?; "Automations paused".into() }
            "resume" => { set(self, "paused", json!(false))?; "Automations resumed".into() }
            "dryrun" => { set(self, "dry", json!(true))?; "Dry run on: nothing will be sent".into() }
            "live" => { set(self, "dry", json!(false))?; "Dry run off: automations send".into() }
            "ignore" if !arg.is_empty() => { self.exec("INSERT OR IGNORE INTO lists(name,value) VALUES('ignored',?)", json!([arg]))?; format!("Ignoring {arg}") }
            "unignore" if !arg.is_empty() => { self.exec("DELETE FROM lists WHERE name='ignored' AND value=?", json!([arg]))?; format!("No longer ignoring {arg}") }
            "stopflow" | "startflow" if !arg.is_empty() => {
                let on = if verb == "startflow" { 1 } else { 0 };
                self.exec("UPDATE flows SET enabled=? WHERE lower(name)=lower(?) OR id=?", json!([on, arg, arg]))?;
                format!("{} {arg}", if on == 1 { "Started" } else { "Stopped" })
            }
            "status" => {
                let flows = self.flows()?;
                let on = flows.iter().filter(|f| f["enabled"] == true).count();
                let timers = self.rows("SELECT count(*) FROM engine_timers WHERE claimed=0", json!([]))?;
                format!("{} of {} automations on, {} scheduled, {}{}", on, flows.len(), n(&timers[0][0]), if self.paused() { "paused" } else { "running" }, if self.dry() { ", dry run" } else { "" })
            }
            _ => return Err(format!("Unknown command: {verb}")),
        })
    }

    /// B5: run a flow against a sample message with the real facts, sending nothing.
    pub fn simulate(&mut self, f: &V, input: &V) -> R<V> {
        let mut ev = Event::from_json(input);
        if ev.sender.is_empty() {
            ev.sender = "+15555550100".into();
        }
        if ev.stamp == 0 {
            ev.stamp = self.now;
        }
        let key = ev.key();
        let st = if input["state"].is_object() { input["state"].clone() } else { self.state(&key)? };
        let facts = self.facts(f, &ev, &st, true)?;
        let o = flow::run(f, &ev, &facts, input["resume"].as_str());
        Ok(json!({"status":o.status,"reason":o.reason,"steps":o.steps,"effects":o.effects,"timers":o.timers,"state":o.state,"replied":o.replied}))
    }
    /// A8: replay a stored execution in dry run against the flow as it is now.
    pub fn replay(&mut self, exec_id: i64) -> R<V> {
        let r = self.rows("SELECT flow,event,steps,status FROM executions WHERE id=?", json!([exec_id]))?;
        let Some(row) = r.first().cloned() else { return Err("No such run".into()) };
        let f = self.flows()?.into_iter().find(|f| f["id"] == row[0]).ok_or("That automation was deleted")?;
        let input: V = serde_json::from_str(s(&row[1])).unwrap_or_else(|_| json!({}));
        let now = self.simulate(&f, &input)?;
        let before: V = serde_json::from_str(s(&row[2])).unwrap_or_else(|_| json!([]));
        Ok(json!({"before":{"status":row[3],"steps":before},"now":now,"same":now["steps"] == before}))
    }
    /// B6: local stats only; nothing leaves the phone.
    pub fn stats(&mut self, since: i64) -> R<V> {
        let runs = self.rows("SELECT flow,status,count(*) FROM executions WHERE started>=? GROUP BY flow,status", json!([since]))?;
        let sent = self.rows("SELECT flow,count(*) FROM journal WHERE stamp>=? AND kind='sent' GROUP BY flow", json!([since]))?;
        let mut by: V = json!({});
        for r in runs {
            by[s(&r[0])][s(&r[1])] = r[2].clone();
        }
        for r in sent {
            by[s(&r[0])]["sent"] = r[1].clone();
        }
        let opt = self.rows("SELECT count(*) FROM consent WHERE state='out'", json!([]))?;
        Ok(json!({"flows":by,"optedOut":n(&opt[0][0])}))
    }
    /// B9: a flow package carries flows, lists, the reply library and knowledge, never credentials.
    pub fn export(&mut self) -> R<V> {
        let mut flows = self.flows()?;
        for f in &mut flows {
            scrub(f);
        }
        let library = self.rows("SELECT title,body,tags FROM library", json!([]))?;
        let kb = self.rows("SELECT source,title,answer,body FROM kb", json!([]))?;
        let lists = self.rows("SELECT name,value FROM lists WHERE name<>'ignored'", json!([]))?;
        Ok(json!({"format":"spam-denied-flows","version":1,"flows":flows,"library":library,"kb":kb,"lists":lists}))
    }
    pub fn import(&mut self, pkg: &V) -> R<V> {
        if pkg["format"] != "spam-denied-flows" {
            return Err("Not a Spam Denied flow package".into());
        }
        let mut ids = vec![];
        let mut errors = vec![];
        for f in pkg["flows"].as_array().into_iter().flatten() {
            let mut f = f.clone();
            scrub(&mut f);
            match self.save_flow(&f) {
                Ok(id) => ids.push(id),
                Err(e) => errors.push(format!("{}: {e}", s(&f["name"]))),
            }
        }
        for r in pkg["library"].as_array().into_iter().flatten() {
            self.exec("INSERT INTO library(title,body,tags) VALUES(?,?,?)", json!([r[0], r[1], r[2]]))?;
        }
        for r in pkg["kb"].as_array().into_iter().flatten() {
            self.exec("INSERT INTO kb(source,title,answer,body) VALUES(?,?,?,?)", json!([r[0], r[1], r[2], r[3]]))?;
        }
        for r in pkg["lists"].as_array().into_iter().flatten() {
            self.exec("INSERT OR IGNORE INTO lists(name,value) VALUES(?,?)", json!([r[0], r[1]]))?;
        }
        Ok(json!({"imported":ids,"errors":errors}))
    }
    /// C5: import a txt, md or csv file into the knowledge base.
    pub fn import_kb(&mut self, name: &str, text: &str) -> R<usize> {
        let lower = name.to_lowercase();
        if ![".txt", ".md", ".csv", ".markdown", ".pdf", ".docx", ".xlsx", ".pptx", ".odt", ".rtf", ".eml"].iter().any(|x| lower.ends_with(x)) {
            return Err("Knowledge files can be .pdf, .docx, .xlsx, .pptx, .odt, .rtf, .eml, .txt, .md or .csv".into());
        }
        if text.trim().is_empty() {
            return Err("No readable text found in knowledge file".into());
        }
        self.exec("DELETE FROM kb WHERE source=?", json!([name]))?;
        let chunks = kb::chunk(name, text);
        for c in &chunks {
            self.exec("INSERT INTO kb(source,title,answer,body) VALUES(?,?,?,?)", json!([name, s(&c["title"]), s(&c["answer"]), s(&c["text"])]))?;
        }
        Ok(chunks.len())
    }
}

/// Anything that looks like a credential is removed from a package.
pub fn scrub(v: &mut V) {
    match v {
        V::Object(o) => {
            o.retain(|k, _| {
                let k = k.to_lowercase();
                !["token", "password", "secret", "authorization", "apikey", "api_key", "key_"].iter().any(|x| k.contains(x))
            });
            for x in o.values_mut() {
                scrub(x);
            }
        }
        V::Array(a) => a.iter_mut().for_each(scrub),
        _ => {}
    }
}
