//! The runtime against a real SQLite database built from the shipped schema.
use super::store::Rt;
use rusqlite::{types::ValueRef, Connection};
use serde_json::{json, Value as V};
use std::cell::RefCell;

fn value(v: ValueRef) -> V {
    match v {
        ValueRef::Null => V::Null,
        ValueRef::Integer(i) => json!(i),
        ValueRef::Real(f) => json!(f),
        ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
        ValueRef::Blob(_) => V::Null,
    }
}
fn strs(args: &V) -> Vec<String> {
    args.as_array().into_iter().flatten().map(|a| a.as_str().map(String::from).unwrap_or_else(|| a.to_string())).collect()
}
struct Phone {
    db: Connection,
    calls: RefCell<Vec<V>>,
    fail_send: bool,
}
impl Phone {
    fn new() -> Phone {
        let db = Connection::open_in_memory().unwrap();
        let schema = crate::records::schema(&json!({"version":0}));
        for st in schema["statements"].as_array().unwrap() {
            db.execute_batch(st.as_str().unwrap()).unwrap();
        }
        Phone { db, calls: RefCell::new(vec![]), fail_send: false }
    }
    fn text(&self, sender: &str, body: &str, stamp: i64, source: &str) -> i64 {
        self.db.execute("INSERT INTO messages(sender,body,category,stamp,source,reason,seen) VALUES(?,?,0,?,?,'Local',1)", rusqlite::params![sender, body, stamp, source]).unwrap();
        self.db.last_insert_rowid()
    }
    fn count(&self, sql: &str) -> i64 {
        self.db.query_row(sql, [], |r| r.get(0)).unwrap()
    }
    fn host(&self, e: V) -> Result<V, String> {
        match e[0].as_str().unwrap() {
            "query" => {
                let mut st = self.db.prepare(e[1].as_str().unwrap()).map_err(|x| x.to_string())?;
                let cols = st.column_count();
                let p = strs(&e[2]);
                let mut rows = st.query(rusqlite::params_from_iter(p.iter())).unwrap();
                let mut out = vec![];
                while let Some(r) = rows.next().unwrap() {
                    out.push(V::Array((0..cols).map(|i| value(r.get_ref(i).unwrap())).collect()));
                }
                Ok(V::Array(out))
            }
            "exec" => {
                self.db.execute(e[1].as_str().unwrap(), rusqlite::params_from_iter(strs(&e[2]).iter())).map_err(|x| x.to_string())?;
                Ok(V::Null)
            }
            "engineSend" if self.fail_send => Err("chat notification expired".into()),
            "contact" => Ok(json!(false)),
            _ => {
                self.calls.borrow_mut().push(e);
                Ok(json!(true))
            }
        }
    }
    fn rt<T>(&self, now: i64, prefs: V, f: impl FnOnce(&mut Rt) -> T) -> T {
        let mut h = |e: V| self.host(e);
        let mut rt = Rt { host: &mut h, prefs, now, zone: -300, seed: 1 };
        f(&mut rt)
    }
    fn sends(&self) -> Vec<String> {
        self.calls.borrow().iter().filter(|c| c[0] == "engineSend").map(|c| c[1]["text"].as_str().unwrap().to_string()).collect()
    }
    fn notes(&self) -> Vec<String> {
        self.calls.borrow().iter().filter(|c| c[0] == "aiNote").map(|c| c[2].as_str().unwrap().to_string()).collect()
    }
}
const NOW: i64 = 1_797_169_200_000;
fn keyword() -> V {
    json!({"name":"Orders","nodes":[
        {"id":"m","type":"Match","match":{"mode":"regex","pattern":"order (\\d+)"},"next":"c"},
        {"id":"c","type":"Cooldown","seconds":600,"next":"r"},
        {"id":"r","type":"Reply","texts":["Order {1} is on its way"]}]})
}

#[test]
fn a_saved_flow_replies_once_then_cooldown_holds_back_with_a_reason() {
    let p = Phone::new();
    let id = p.rt(NOW, json!({}), |rt| rt.save_flow(&keyword())).unwrap();
    let m = p.text("+17025550101", "where is order 552", NOW, "SMS");
    let r = p.rt(NOW, json!({}), |rt| rt.on_message(m)).unwrap();
    assert_eq!(r["flows"][0]["replied"], true, "{r}");
    assert_eq!(p.sends(), vec!["Order 552 is on its way"]);
    assert_eq!(p.count("SELECT count(*) FROM fires"), 1);
    let m2 = p.text("+17025550101", "order 553?", NOW + 60_000, "SMS");
    p.rt(NOW + 60_000, json!({}), |rt| rt.on_message(m2)).unwrap();
    assert_eq!(p.sends().len(), 1);
    assert!(p.notes().iter().any(|n| n.starts_with("Orders: cooldown")), "{:?}", p.notes());
    assert_eq!(p.count(&format!("SELECT count(*) FROM executions WHERE flow='{id}'")), 2);
    let miss = p.text("+17025550101", "hello", NOW + 70_000, "SMS");
    p.rt(NOW + 70_000, json!({}), |rt| rt.on_message(miss)).unwrap();
    assert_eq!(p.count("SELECT count(*) FROM executions"), 2, "unmatched messages leave no run");
}

#[test]
fn dry_run_and_pause_send_nothing() {
    let p = Phone::new();
    p.rt(NOW, json!({}), |rt| rt.save_flow(&keyword())).unwrap();
    let m = p.text("+17025550101", "order 9", NOW, "SMS");
    p.rt(NOW, json!({"dry":true}), |rt| rt.on_message(m)).unwrap();
    assert!(p.sends().is_empty());
    assert_eq!(p.count("SELECT count(*) FROM journal WHERE kind='dry' AND detail LIKE 'would send (1 segment(s)): Order 9%'"), 1);
    let m = p.text("+17025550101", "order 10", NOW, "SMS");
    let r = p.rt(NOW, json!({"paused":true}), |rt| rt.on_message(m)).unwrap();
    assert_eq!(r["status"], "paused");
    assert!(p.sends().is_empty());
}

#[test]
fn stop_cancels_follow_ups_and_blocks_flows_until_start() {
    let p = Phone::new();
    p.rt(NOW, json!({}), |rt| rt.save_flow(&json!({"name":"Nudge","nodes":[
        {"id":"r1","type":"Reply","texts":["Thanks!"],"next":"d"},
        {"id":"d","type":"Delay","seconds":3600,"cancelOnReply":false,"next":"r2"},
        {"id":"r2","type":"Reply","texts":["Still interested?"]}]}))).unwrap();
    let m = p.text("+17025550101", "hi", NOW, "SMS");
    p.rt(NOW, json!({}), |rt| rt.on_message(m)).unwrap();
    assert_eq!(p.count("SELECT count(*) FROM engine_timers"), 1);
    assert!(p.calls.borrow().iter().any(|c| c[0] == "engineTimer" && c[1] == NOW + 3_600_000));
    let stop = p.text("+17025550101", "STOP", NOW + 1000, "SMS");
    let r = p.rt(NOW + 1000, json!({}), |rt| rt.on_message(stop)).unwrap();
    assert_eq!(r["state"], "out");
    assert_eq!(p.count("SELECT count(*) FROM engine_timers"), 0);
    let again = p.text("+17025550101", "hi again", NOW + 2000, "SMS");
    assert_eq!(p.rt(NOW + 2000, json!({}), |rt| rt.on_message(again)).unwrap()["status"], "opted out");
    let start = p.text("+17025550101", "start", NOW + 3000, "SMS");
    p.rt(NOW + 3000, json!({}), |rt| rt.on_message(start)).unwrap();
    let back = p.text("+17025550101", "hey", NOW + 4000, "SMS");
    p.rt(NOW + 4000, json!({}), |rt| rt.on_message(back)).unwrap();
    assert_eq!(p.sends(), vec!["Thanks!", "Thanks!"]);
}

#[test]
fn follow_ups_fire_once_cancel_on_reply_and_report_misfires() {
    let p = Phone::new();
    p.rt(NOW, json!({}), |rt| rt.save_flow(&json!({"name":"Nudge","cancelOnReply":true,"nodes":[
        {"id":"m","type":"Match","match":{"mode":"contains","pattern":"quote"},"next":"r1"},
        {"id":"r1","type":"Reply","texts":["Sending a quote"],"next":"d"},
        {"id":"d","type":"Delay","seconds":3600,"next":"r2"},
        {"id":"r2","type":"Reply","texts":["Did the quote help?"]}]}))).unwrap();
    let a = p.text("+1111", "quote please", NOW, "SMS");
    p.rt(NOW, json!({}), |rt| rt.on_message(a)).unwrap();
    let b = p.text("+2222", "quote please", NOW, "SMS");
    p.rt(NOW, json!({}), |rt| rt.on_message(b)).unwrap();
    let c = p.text("+3333", "quote please", NOW, "SMS");
    p.rt(NOW, json!({}), |rt| rt.on_message(c)).unwrap();
    // +1111 answers, so its follow-up is cancelled.
    let reply = p.text("+1111", "thanks", NOW + 1000, "SMS");
    p.rt(NOW + 1000, json!({}), |rt| rt.on_message(reply)).unwrap();
    assert_eq!(p.count("SELECT count(*) FROM engine_timers"), 2);
    let early = p.rt(NOW + 10_000, json!({}), |rt| rt.on_timers()).unwrap();
    assert_eq!(early["ran"].as_array().unwrap().len(), 0);
    // +3333's timer is pushed far past the misfire grace.
    p.db.execute("UPDATE engine_timers SET due=? WHERE key='+3333'", [NOW - 7 * 3600 * 1000]).unwrap();
    p.rt(NOW + 3_600_000, json!({}), |rt| rt.on_timers()).unwrap();
    let sends = p.sends();
    assert_eq!(sends.iter().filter(|x| *x == "Did the quote help?").count(), 1, "{sends:?}");
    assert_eq!(p.count("SELECT count(*) FROM journal WHERE kind='missed' AND key='+3333'"), 1);
    assert_eq!(p.count("SELECT count(*) FROM engine_timers"), 0);
    p.rt(NOW + 7_200_000, json!({}), |rt| rt.on_timers()).unwrap();
    assert_eq!(p.sends().len(), sends.len(), "a timer never runs twice");
}

#[test]
fn owner_commands_echoes_and_failed_sends() {
    let p = Phone::new();
    p.rt(NOW, json!({}), |rt| rt.save_flow(&keyword())).unwrap();
    let cmd = p.text("+19995550000", "#sd pause", NOW, "SMS");
    let r = p.rt(NOW, json!({"owners":["+19995550000"],"prefix":"#sd"}), |rt| rt.on_message(cmd)).unwrap();
    assert_eq!(r["verb"], "pause");
    assert!(p.calls.borrow().iter().any(|c| c[0] == "enginePref" && c[1]["paused"] == true));
    assert_eq!(p.sends(), vec!["Automations paused"]);
    let status = p.rt(NOW, json!({"paused":true}), |rt| rt.command("status", "")).unwrap();
    assert_eq!(status, "1 of 1 automations on, 0 scheduled, paused");
    // Our own chat reply coming back through the notification listener is ignored.
    let m = p.text("Sam", "order 1", NOW, "org.telegram.messenger");
    p.rt(NOW, json!({}), |rt| rt.on_message(m)).unwrap();
    let last = p.calls.borrow().iter().rev().find(|c| c[0] == "engineSend").cloned().unwrap();
    assert_eq!(last[1]["channel"], "chat");
    assert_eq!(last[1]["source"], "org.telegram.messenger");
    let echo = p.text("Sam", "Order 1 is on its way", NOW + 2000, "org.telegram.messenger");
    assert_eq!(p.rt(NOW + 2000, json!({}), |rt| rt.on_message(echo)).unwrap()["status"], "echo");
    let mut q = Phone::new();
    q.fail_send = true;
    q.rt(NOW, json!({}), |rt| rt.save_flow(&keyword())).unwrap();
    let m = q.text("Sam", "order 2", NOW, "org.telegram.messenger");
    q.rt(NOW, json!({}), |rt| rt.on_message(m)).unwrap();
    assert!(q.notes().contains(&"Not sent: chat notification expired".to_string()), "{:?}", q.notes());
    assert_eq!(q.count("SELECT count(*) FROM fires"), 0);
}

#[test]
fn proposals_are_validated_repaired_once_and_sent() {
    let p = Phone::new();
    p.rt(NOW, json!({"instructions":"Talk like a pirate"}), |rt| rt.save_flow(&json!({"name":"AI","nodes":[
        {"id":"m","type":"Match","match":{"mode":"any"},"next":"p"},
        {"id":"p","type":"Proposal","instructions":"Keep it short"}]}))).unwrap();
    let m = p.text("+17025550101", "are you open?", NOW, "SMS");
    p.rt(NOW, json!({"instructions":"Talk like a pirate"}), |rt| rt.on_message(m)).unwrap();
    let job = p.calls.borrow().iter().find(|c| c[0] == "propose").cloned().unwrap()[1].clone();
    let prompt = job["prompt"].as_str().unwrap();
    assert!(prompt.contains("Talk like a pirate Keep it short") && prompt.contains("Them: are you open?"), "{prompt}");
    let r = p.rt(NOW, json!({}), |rt| rt.on_proposal(&job, &json!("  "), "")).unwrap();
    assert_eq!(r["status"], "repair");
    let again = p.calls.borrow().iter().rev().find(|c| c[0] == "propose").cloned().unwrap()[1].clone();
    assert_eq!(again["repaired"], true);
    let r = p.rt(NOW, json!({}), |rt| rt.on_proposal(&again, &json!(" "), "")).unwrap();
    assert_eq!(r["status"], "rejected");
    let r = p.rt(NOW, json!({}), |rt| rt.on_proposal(&job, &json!("{\"reply\":\"Arr, open till 9\"}"), "")).unwrap();
    assert_eq!(r["status"], "sent");
    assert_eq!(p.sends(), vec!["Arr, open till 9"]);
}

#[test]
fn packages_round_trip_without_credentials_and_v7_keeps_old_data() {
    let p = Phone::new();
    let keep = p.text("+1", "old message", 5, "SMS");
    let mut f = keyword();
    f["nodes"][2]["apiToken"] = json!("hunter2");
    p.rt(NOW, json!({}), |rt| rt.save_flow(&f)).unwrap();
    p.db.execute("INSERT INTO library(title,body) VALUES('Hours','We open at 9')", []).unwrap();
    let pkg = p.rt(NOW, json!({}), |rt| rt.export()).unwrap();
    assert!(!pkg.to_string().contains("hunter2"));
    let q = Phone::new();
    let r = q.rt(NOW, json!({}), |rt| rt.import(&pkg)).unwrap();
    assert_eq!(r["imported"].as_array().unwrap().len(), 1, "{r}");
    assert_eq!(q.count("SELECT count(*) FROM library"), 1);
    assert!(q.rt(NOW, json!({}), |rt| rt.import(&json!({"format":"other"}))).is_err());
    // Re-running the full migration over a populated database is additive.
    p.db.execute("ALTER TABLE replies DROP COLUMN attempts", []).unwrap();
    let schema = crate::records::schema(&json!({"version":9}));
    assert_eq!(schema["version"], 13);
    for st in schema["statements"].as_array().unwrap() {
        p.db.execute_batch(st.as_str().unwrap()).unwrap();
    }
    assert_eq!(p.count(&format!("SELECT count(*) FROM messages WHERE id={keep}")), 1);
    assert_eq!(p.count("SELECT count(*) FROM flows"), 1);
}

#[test]
fn simulator_replay_stats_and_knowledge() {
    let p = Phone::new();
    let n = p.rt(NOW, json!({}), |rt| rt.import_kb("faq.csv", "question,answer\nWhat are your hours?,We open 9 to 5\nDo you deliver?,Yes within 5 miles")).unwrap();
    assert_eq!(n, 2);
    assert!(p.rt(NOW, json!({}), |rt| rt.import_kb("x.pdf", "")).is_err());
    let faq = json!({"name":"FAQ","nodes":[{"id":"m","type":"Match","match":{"mode":"any"},"next":"k"},{"id":"k","type":"Faq"}]});
    let sim = p.rt(NOW, json!({}), |rt| rt.simulate(&faq, &json!({"text":"do you deliver","source":"SMS"}))).unwrap();
    assert_eq!(sim["effects"][0][3], "Yes within 5 miles", "{sim}");
    assert!(p.sends().is_empty(), "the simulator never sends");
    p.rt(NOW, json!({}), |rt| rt.save_flow(&faq)).unwrap();
    let m = p.text("+1", "what are your hours", NOW, "SMS");
    p.rt(NOW, json!({}), |rt| rt.on_message(m)).unwrap();
    let exec: i64 = p.count("SELECT max(id) FROM executions");
    let rep = p.rt(NOW, json!({}), |rt| rt.replay(exec)).unwrap();
    assert_eq!(rep["same"], true, "{rep}");
    let stats = p.rt(NOW, json!({}), |rt| rt.stats(0)).unwrap();
    let fid = p.db.query_row("SELECT id FROM flows", [], |r| r.get::<_, String>(0)).unwrap();
    assert_eq!(stats["flows"][&fid]["sent"], 1, "{stats}");
}

#[test]
fn menus_park_across_messages_in_the_store() {
    let p = Phone::new();
    p.rt(NOW, json!({}), |rt| rt.save_flow(&json!({"name":"Menu","nodes":[
        {"id":"root","type":"Menu","prompt":"Reply 1 for hours","options":[{"key":"1","label":"Hours","next":"h"}]},
        {"id":"h","type":"Reply","texts":["9 to 5"]}]}))).unwrap();
    let a = p.text("+1", "hi", NOW, "SMS");
    p.rt(NOW, json!({}), |rt| rt.on_message(a)).unwrap();
    let b = p.text("+1", "1", NOW + 1000, "SMS");
    p.rt(NOW + 1000, json!({}), |rt| rt.on_message(b)).unwrap();
    assert_eq!(p.sends(), vec!["Reply 1 for hours\n1) Hours", "9 to 5"]);
    let st = p.rt(NOW, json!({}), |rt| rt.state("+1")).unwrap();
    assert!(st["node"].is_null() && st["turn"] == 2, "{st}");
}
