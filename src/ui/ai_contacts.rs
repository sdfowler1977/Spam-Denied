//! AI replies by contact. One exclusion store (`ai_exclusions`) decides whether a
//! number may get an automatic AI reply. The global switches live in `ai_state`.
//! Every automatic send path asks `blocked` before it sends; manual sends never ask.
use super::*;
use crate::phone::addr;

/// One key per number: 7024085188, +17024085188 and (702) 408-5188 all become 7024085188.
/// Other international numbers keep every digit; short codes and names keep their text.
pub(super) fn ai_key(raw: &str) -> String {
    let t = raw.trim();
    if let Some(g) = t.strip_prefix("group:") {
        return format!("group:{g}");
    }
    let n = addr(t);
    let d: String = n.chars().filter(char::is_ascii_digit).collect();
    if d.len() == 11 && d.starts_with('1') {
        return d[1..].to_string();
    }
    if d.len() >= 7 && (n.starts_with('+') || d.len() == n.len()) {
        return d;
    }
    if d.len() == 10 {
        return d;
    }
    if !d.is_empty() && n.chars().all(|c| c.is_ascii_digit() || "+ .()-".contains(c)) {
        return d;
    }
    t.to_lowercase()
}

pub(super) fn pretty(key: &str) -> String {
    if key.len() == 10 && key.chars().all(|c| c.is_ascii_digit()) {
        format!("({}) {}-{}", &key[0..3], &key[3..6], &key[6..])
    } else if key.chars().all(|c| c.is_ascii_digit()) && key.len() > 10 {
        format!("+{key}")
    } else {
        key.to_owned()
    }
}

fn rows_of(v: &V) -> Vec<V> {
    items(v).to_vec()
}

/// Store access shared by the screens and the background controller.
pub(super) struct AiStore<'a, 'b> {
    pub host: &'a mut Host<'b>,
}
impl AiStore<'_, '_> {
    fn query(&mut self, sql: &str, args: V) -> Result<V> {
        (self.host)(json!(["query", sql, args]))
    }
    fn exec(&mut self, sql: &str, args: V) -> Result {
        (self.host)(json!(["exec", sql, args]))?;
        Ok(())
    }
    fn ensure(&mut self) -> Result {
        self.exec("CREATE TABLE IF NOT EXISTS ai_exclusions(phone TEXT PRIMARY KEY,shown TEXT NOT NULL DEFAULT '',label TEXT NOT NULL DEFAULT '',stamp INTEGER NOT NULL DEFAULT 0) WITHOUT ROWID", json!([]))?;
        self.exec("CREATE TABLE IF NOT EXISTS ai_state(key TEXT PRIMARY KEY,value TEXT NOT NULL) WITHOUT ROWID", json!([]))?;
        self.exec("CREATE TABLE IF NOT EXISTS ai_allowed(phone TEXT PRIMARY KEY) WITHOUT ROWID", json!([]))
    }
    fn is_allowed(&mut self, key: &str) -> bool {
        let k = ai_key(key);
        self.query("SELECT phone FROM ai_allowed", json!([]))
            .map(|r| rows_of(&r).iter().any(|x| s(&x[0]) == k))
            .unwrap_or(false)
    }
    fn mode_on(&mut self, key: &str) -> bool {
        let want = ai_key(key);
        self.query("SELECT phone FROM conversations WHERE ai_takeover_mode IN ('AUTO_REPLY','DRAFT_ONLY')", json!([]))
            .map(|r| rows_of(&r).iter().any(|x| ai_key(s(&x[0])) == want))
            .unwrap_or(false)
    }
    pub fn flag(&mut self, key: &str, def: bool) -> bool {
        let _ = self.ensure();
        match self.query("SELECT value FROM ai_state WHERE key=?", json!([key])) {
            Ok(r) if r[0].is_array() => s(&r[0][0]) == "on",
            _ => def,
        }
    }
    pub fn set_flag(&mut self, key: &str, on: bool) -> Result {
        self.ensure()?;
        self.exec("INSERT OR REPLACE INTO ai_state(key,value) VALUES(?,?)", json!([key, if on { "on" } else { "off" }]))
    }
    pub fn excluded_keys(&mut self) -> Vec<String> {
        let _ = self.ensure();
        self.query("SELECT phone FROM ai_exclusions", json!([]))
            .map(|r| rows_of(&r).iter().map(|x| s(&x[0]).to_owned()).collect())
            .unwrap_or_default()
    }
    pub fn excluded_rows(&mut self) -> Vec<(String, String, String)> {
        let _ = self.ensure();
        self.query("SELECT phone,shown,label FROM ai_exclusions ORDER BY label COLLATE NOCASE, phone", json!([]))
            .map(|r| rows_of(&r).iter().map(|x| (s(&x[0]).to_owned(), s(&x[1]).to_owned(), s(&x[2]).to_owned())).collect())
            .unwrap_or_default()
    }
    pub fn is_excluded(&mut self, number: &str) -> bool {
        let key = ai_key(number);
        if key.is_empty() {
            return false;
        }
        self.excluded_keys().iter().any(|k| *k == key)
    }
    pub fn exclude(&mut self, number: &str, label: &str) -> Result {
        self.ensure()?;
        let key = ai_key(number);
        if key.is_empty() {
            return Err("Enter a phone number".into());
        }
        self.exec(
            "INSERT OR REPLACE INTO ai_exclusions(phone,shown,label,stamp) VALUES(?,?,?,?)",
            json!([key, number.trim(), label, 0]),
        )?;
        self.exec("DELETE FROM ai_allowed WHERE phone=?", json!([key]))
    }
    pub fn include(&mut self, number: &str) -> Result {
        self.ensure()?;
        self.exec("DELETE FROM ai_exclusions WHERE phone=?", json!([ai_key(number)]))?;
        self.exec("INSERT OR IGNORE INTO ai_allowed(phone) VALUES(?)", json!([ai_key(number)]))
    }
    fn members(&mut self, key: &str) -> Vec<String> {
        let Some(t) = key.strip_prefix("group:").and_then(|x| x.parse::<i64>().ok()) else { return vec![] };
        self.query("SELECT number FROM members WHERE thread=?", json!([t]))
            .map(|r| rows_of(&r).iter().map(|x| s(&x[0]).to_owned()).collect())
            .unwrap_or_default()
    }
    fn is_contact(&mut self, number: &str) -> Option<bool> {
        (self.host)(json!(["contact", number])).ok().map(|v| v == true)
    }
    /// Why an automatic AI reply to `key` is blocked, or None when it may go ahead.
    pub fn blocked(&mut self, key: &str) -> Option<String> {
        if !self.flag("aiReplies", true) {
            return Some("AI replies are turned off in AI settings".into());
        }
        let targets: Vec<String> = if key.starts_with("group:") {
            let mut m = self.members(key);
            m.push(key.to_owned());
            m
        } else {
            vec![key.to_owned()]
        };
        let excluded = self.excluded_keys();
        for t in &targets {
            let k = ai_key(t);
            if excluded.iter().any(|e| *e == k) {
                return Some("AI replies are off for this contact".into());
            }
        }
        // Saved contacts get no automatic AI reply unless this contact was turned on,
        // or "Allow AI replies to all contacts" is on (off by default).
        let contact_sender = if key.starts_with("group:") {
            targets.iter().any(|m| !m.starts_with("group:") && self.is_contact(m) == Some(true))
        } else {
            self.is_contact(key) == Some(true)
        };
        if contact_sender {
            let opted_in = targets.iter().any(|t| self.is_allowed(t) || self.mode_on(t));
            if opted_in {
                return None;
            }
            if !self.flag("aiContactsAll", false) {
                return Some("AI replies to contacts are off unless you turn this contact on".into());
            }
        }
        let unknown = !contact_sender && !key.starts_with("group:") && self.is_contact(key) == Some(false);
        if unknown && !self.flag("aiUnknown", true) {
            return Some("AI replies to unknown numbers are off".into());
        }
        // After an upgrade, numbers that were not answering before stay off until turned on,
        // including contacts who text for the first time later.
        if !self.flag("aiNewNumbers", true) {
            for t in &targets {
                if self.is_allowed(t) || self.mode_on(t) {
                    return None;
                }
            }
            if unknown && self.flag("aiUnknown", true) {
                return None;
            }
            return Some("AI replies are off for this contact".into());
        }
        None
    }
    /// One source of truth for "is AI answering this conversation": the stored
    /// per-thread mode (Auto-reply / Draft only), conversations that follow the
    /// global switch, and the exclusion store. Returns (on, mode, why).
    pub fn status(&mut self, key: &str) -> (bool, String, String) {
        let mode = self
            .query("SELECT ai_takeover_mode FROM conversations WHERE phone=?", json!([crate::phone::addr(key)]))
            .ok()
            .and_then(|r| r[0][0].as_str().map(String::from))
            .filter(|m| m != "OFF")
            .or_else(|| {
                // Rows saved under another spelling of the same number still count.
                let want = ai_key(key);
                let rows = self.query("SELECT phone,ai_takeover_mode FROM conversations WHERE ai_takeover_mode<>'OFF'", json!([])).ok()?;
                rows_of(&rows).iter().find(|r| ai_key(s(&r[0])) == want).map(|r| s(&r[1]).to_owned())
            })
            .unwrap_or_else(|| "OFF".into());
        if let Some(why) = self.blocked(key) {
            return (false, mode, why);
        }
        if mode == "DRAFT_ONLY" {
            return (true, mode, "Draft only".into());
        }
        (true, "AUTO_REPLY".into(), if mode == "AUTO_REPLY" { "Auto-reply".into() } else { "Auto-reply (global)".into() })
    }
    /// Every conversation the AI answers right now, counted from `status`.
    pub fn on_count(&mut self) -> i64 {
        let mut keys: Vec<String> = vec![];
        for sql in [
            "SELECT phone FROM conversations",
            "SELECT sender FROM messages WHERE source IN ('SMS','MMS') AND sender<>'' GROUP BY sender",
        ] {
            if let Ok(r) = self.query(sql, json!([])) {
                for row in rows_of(&r) {
                    let k = ai_key(s(&row[0]));
                    if !k.is_empty() && !keys.contains(&k) {
                        keys.push(k);
                    }
                }
            }
        }
        keys.iter().filter(|k| self.status(k).0).count() as i64
    }
}

/// Background helper: same decision from the delivery/engine host.
pub(crate) fn blocked_for(host: &mut Host<'_>, key: &str) -> Option<String> {
    AiStore { host }.blocked(key)

}



fn switch(id: &str, title: &str, on: bool, action: V) -> V {
    json!(["switch", id, title, on, action])
}

impl Ui<'_> {
    fn ai(&mut self) -> AiStore<'_, '_> {
        AiStore { host: &mut *self.host }
    }
    pub(super) fn ai_blocked(&mut self, key: &str) -> Option<String> {
        self.ai().blocked(key)
    }
    fn contact_label(&mut self, key: &str) -> String {
        self.call(json!(["names", [key]]))
            .ok()
            .and_then(|n| n[key].as_str().map(String::from))
            .filter(|x| !x.is_empty())
            .unwrap_or_default()
    }
    /// The per-conversation switch shown at the top of a conversation's settings.
    pub(super) fn ai_thread_switch(&mut self, thread: &str) -> Result<V> {
        let on = self.ai().status(thread).0;
        let title = if thread.starts_with("group:") { "AI replies for this group" } else { "AI replies for this contact" };
        Ok(switch(&format!("aiFor:{}", ai_key(thread)), title, on, json!(["aiContactSet", thread, "thread"])))
    }
    fn set_contact(&mut self, number: &str, on: bool) -> Result {
        if on {
            self.ai().include(number)?;
        } else {
            let label = self.contact_label(&addr(number));
            self.ai().exclude(number, &label)?;
            self.exec("DELETE FROM replies WHERE phone=?", json!([addr(number)]))?;
        }
        Ok(())
    }
    fn ai_contacts_screen(&mut self) -> Result {
        let q = s(&self.fields["aiContactSearch"]).trim().to_lowercase();
        let excluded = self.ai().excluded_keys();
        let global = self.ai().flag("aiReplies", true);
        // Everyone in the phone book plus everyone who has a conversation.
        let mut people: Vec<(String, String, String)> = vec![]; // (sort name, key, shown number)
        let mut add = |people: &mut Vec<(String, String, String)>, name: &str, number: &str| {
            let key = ai_key(number);
            if key.is_empty() || key.starts_with("group:") {
                return;
            }
            if let Some(p) = people.iter_mut().find(|p| p.1 == key) {
                if p.0.is_empty() {
                    p.0 = name.to_owned();
                }
                return;
            }
            people.push((name.to_owned(), key, number.to_owned()));
        };
        let book = self.call(json!(["contactAll"])).unwrap_or_else(|_| json!([]));
        for c in items(&book) {
            add(&mut people, s(&c[0]).trim(), s(&c[1]));
        }
        let seen = self.query(
            "SELECT sender FROM messages WHERE source IN ('SMS','MMS','Sent') AND sender<>'' GROUP BY sender",
            json!([]),
        )?;
        let senders: Vec<V> = items(&seen).iter().map(|r| r[0].clone()).collect();
        let names = if senders.is_empty() { json!({}) } else { self.call(json!(["names", senders])).unwrap_or_else(|_| json!({})) };
        for x in &senders {
            add(&mut people, s(&names[s(x)]).trim(), s(x));
        }
        people.sort_by(|a, b| {
            let ka = if a.0.is_empty() { format!("\u{10FFFF}{}", a.1) } else { a.0.to_lowercase() };
            let kb = if b.0.is_empty() { format!("\u{10FFFF}{}", b.1) } else { b.0.to_lowercase() };
            ka.cmp(&kb)
        });
        let mut n = vec![
            note("Everyone in your contacts and everyone you have texted, A to Z. Saved contacts start with AI replies off; switch a contact on to let the AI reply to that person only. Other numbers follow the global AI replies switch unless switched off."),
            searchbar("aiContactSearch", "Search name or number", s(&self.fields["aiContactSearch"]), json!(["aiContacts"])),
            button("Search", json!(["aiContacts"])),
        ];
        if !global {
            n.push(note("AI replies are off globally, so nobody gets AI replies right now. These switches are kept."));
        }
        if items(&book).is_empty() {
            n.push(note("Phone contacts are not listed if Contacts permission is off. People you have texted are always listed."));
        }
        let qd: String = q.chars().filter(char::is_ascii_digit).collect();
        let mut shown = 0;
        for (name, key, number) in &people {
            if !q.is_empty() {
                let hit = name.to_lowercase().contains(&q) || (!qd.is_empty() && key.contains(&qd)) || number.to_lowercase().contains(&q);
                if !hit {
                    continue;
                }
            }
            let off = !self.ai().status(key).0;
            let _ = &excluded;
            let title = if name.is_empty() { pretty(key) } else { format!("{name}\n{}", pretty(key)) };
            n.push(switch(&format!("aiFor:{key}"), &title, !off, json!(["aiContactSet", key, "contacts"])));
            shown += 1;
        }
        if shown == 0 {
            n.push(note(if q.is_empty() { "No contacts yet." } else { "No contact matches." }));
        }
        self.show("AI replies by contact", n);
        Ok(())
    }
    fn ai_excluded_screen(&mut self) -> Result {
        let q = s(&self.fields["aiExcludedSearch"]).trim().to_lowercase();
        let rows = self.ai().excluded_rows();
        let mut n = vec![
            note("Numbers with AI replies off. They never get an AI reply while AI replies are on globally. Your own messages to them are not affected."),
            field("aiExcludeNumber", "Phone number to turn AI off for", "", "phone"),
            note("Pick contact puts the contact number in the box; then tap Add number."),
            line(vec![
                primary("Add number", json!(["aiExcludeAdd"])),
                button("Pick contact", json!(["aiExcludePick"])),
            ]),
            searchbar("aiExcludedSearch", "Search excluded numbers", s(&self.fields["aiExcludedSearch"]), json!(["aiExcluded"])),
            button("Search", json!(["aiExcluded"])),
        ];
        let qd: String = q.chars().filter(char::is_ascii_digit).collect();
        let mut shown = 0;
        for (key, _shown, who) in &rows {
            if !q.is_empty() {
                let hit = who.to_lowercase().contains(&q) || (!qd.is_empty() && key.contains(&qd)) || key.contains(&q);
                if !hit {
                    continue;
                }
            }
            let title = if who.is_empty() { pretty(key) } else { format!("{who} · {}", pretty(key)) };
            n.push(line(vec![
                label(title, 16, "ink"),
                button("Remove", json!(["aiContactSet", key, "excluded", true])),
            ]));
            shown += 1;
        }
        if shown == 0 {
            n.push(note(if rows.is_empty() { "No excluded numbers. AI replies go to everyone allowed by the switches above." } else { "No excluded number matches." }));
        }
        self.show("Excluded numbers", n);
        Ok(())
    }
    pub(super) fn ai_contacts_action(&mut self, a: &V) -> Result<bool> {
        match s(&a[0]) {
            "aiContacts" => self.ai_contacts_screen()?,
            "aiExcluded" => self.ai_excluded_screen()?,
            "aiExcludeAdd" => {
                let raw = s(&self.fields["aiExcludeNumber"]).trim().to_owned();
                required(&raw, "Enter a phone number")?;
                let key = ai_key(&raw);
                if key.chars().filter(char::is_ascii_digit).count() < 3 {
                    return Err("Enter a valid phone number".into());
                }
                self.set_contact(&raw, false)?;
                self.set("aiExcludeNumber", json!(""));
                self.toast(&format!("AI replies off for {}", pretty(&key)));
                self.ai_excluded_screen()?;
            }
            "aiExcludePick" => {
                self.call(json!(["contacts"]))?;
            }
            "aiContactSet" => {
                let number = s(&a[1]).to_owned();
                let from = s(&a[2]).to_owned();
                let on = if a.get(3).is_some() { a[3] == true } else { self.fields[format!("aiFor:{}", ai_key(&number))] == true };
                self.set_contact(&number, on)?;
                self.toast(if on { "AI replies on for this contact" } else { "AI replies off for this contact" });
                match from.as_str() {
                    "contacts" => self.ai_contacts_screen()?,
                    "excluded" => self.ai_excluded_screen()?,
                    "longpress" => {
                        self.close(1);
                        self.refresh();
                    }
                    _ => self.refresh(),
                }
            }
            "aiGlobalSet" => {
                let key = s(&a[1]).to_owned();
                let on = self.fields[&key] == true;
                self.ai().set_flag(&key, on)?;
                if key == "aiReplies" && !on {
                    self.exec("DELETE FROM replies", json!([]))?;
                }
                self.refresh();
            }
            "aiThreadLong" => {
                let thread = s(&a[1]).to_owned();
                let name = self.thread_name(&thread).unwrap_or_else(|_| thread.clone());
                let excluded = !self.ai().status(&thread).0;
                self.show(
                    &name,
                    vec![
                        switch(&format!("aiFor:{}", ai_key(&thread)), "AI replies for this contact", !excluded, json!(["aiContactSet", thread, "longpress"])),
                        note("Off: the AI never replies to this contact. On: the AI may reply to this contact, following the global AI replies switch. Saved contacts start off."),
                        button("Open conversation", json!(["thread", thread, "SMS"])),
                    ],
                );
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}

