//! Behavior tests that run the Rust screens and background controller against a
//! real SQLite database built from the shipped schema. Android contacts, SMS
//! sending and scheduling are replaced by recorded stand-ins.
use super::*;
use rusqlite::{types::ValueRef, Connection};
use std::cell::RefCell;

struct Phone {
    db: Connection,
    names: V,
    calls: RefCell<Vec<V>>,
    model: V,
}

fn value(v: ValueRef) -> V {
    match v {
        ValueRef::Null => V::Null,
        ValueRef::Integer(i) => json!(i),
        ValueRef::Real(f) => json!(f),
        ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
        ValueRef::Blob(_) => V::Null,
    }
}

impl Phone {
    fn new() -> Phone {
        let db = Connection::open_in_memory().unwrap();
        let schema = crate::records::schema(&json!({"version":0}));
        for st in items(&schema["statements"]) {
            db.execute_batch(s(st)).unwrap();
        }
        Phone { db, names: json!({}), calls: RefCell::new(vec![]), model: V::Null }
    }
    fn text(&self, sender: &str, body: &str, stamp: i64, source: &str, category: i64) -> i64 {
        self.db
            .execute(
                "INSERT INTO messages(sender,body,category,stamp,source,reason,seen) VALUES(?,?,?,?,?,?,1)",
                rusqlite::params![sender, body, category, stamp, source, if source == "Sent" { "Sent to network" } else { "Local" }],
            )
            .unwrap();
        let id = self.db.last_insert_rowid();
        self.db
            .execute("INSERT INTO decisions(message_id,intent,protected) VALUES(?,'',0)", [id])
            .unwrap();
        id
    }
    fn sql(&self, sql: &str, args: &V) -> V {
        let params: Vec<String> = items(args)
            .iter()
            .map(|a| a.as_str().map(String::from).unwrap_or_else(|| a.to_string()))
            .collect();
        let mut st = self.db.prepare(sql).unwrap();
        let cols = st.column_count();
        let mut rows = st.query(rusqlite::params_from_iter(params.iter())).unwrap();
        let mut out = vec![];
        while let Some(r) = rows.next().unwrap() {
            out.push(V::Array((0..cols).map(|i| value(r.get_ref(i).unwrap())).collect()));
        }
        V::Array(out)
    }
    fn exec(&self, sql: &str, args: &V) {
        let params: Vec<String> = items(args)
            .iter()
            .map(|a| a.as_str().map(String::from).unwrap_or_else(|| a.to_string()))
            .collect();
        self.db.execute(sql, rusqlite::params_from_iter(params.iter())).unwrap();
    }
    fn background(&self, action: V, extra: V) -> V {
        self.try_background(action, extra).unwrap()
    }
    fn try_background(&self, action: V, extra: V) -> Result<V> {
        let mut req = json!({"action":action,"now":1_000_000,"jitter":0,"connection":""});
        for (k, v) in extra.as_object().into_iter().flatten() {
            req[k] = v.clone();
        }
        let mut host = |effect: V| -> Result<V> {
            self.calls.borrow_mut().push(effect.clone());
            Ok(match s(&effect[0]) {
                "query" => self.sql(s(&effect[1]), &effect[2]),
                "exec" => {
                    self.exec(s(&effect[1]), &effect[2]);
                    V::Null
                }
                "contact" => json!(self.names[s(&effect[1])].as_str().is_some_and(|n| !n.is_empty())),
                _ => json!(true),
            })
        };
        delivery::work(&req, &mut host)
    }
    fn screen(&self, action: V, state: V, prefs: V, fields: V) -> std::result::Result<V, String> {
        let req = json!({"action":action,"state":state,"prefs":prefs,"fields":fields});
        let mut host = |effect: V| -> Result<V> {
            self.calls.borrow_mut().push(effect.clone());
            Ok(match s(&effect[0]) {
                "query" => self.sql(s(&effect[1]), &effect[2]),
                "exec" => {
                    self.exec(s(&effect[1]), &effect[2]);
                    V::Null
                }
                "names" => self.names.clone(),
                "contactSearch" => {
                    let q = s(&effect[1]).to_lowercase();
                    V::Array(
                        self.names
                            .as_object()
                            .into_iter()
                            .flatten()
                            .filter(|(_, n)| s(n).to_lowercase().contains(&q))
                            .map(|(k, _)| json!(k))
                            .collect(),
                    )
                }
                "agentRead" | "agentWrite" | "replyNow" | "takeOver" => return self.try_background(effect.clone(), json!({})),
                "copilotReply" => self.model.clone(),
                "aiStatus" => json!(""),
                "setupModel" if self.model.is_null() => return Err("Queen unavailable".into()),
                "setupModel" => self.model.clone(),
                "saveRule" => {
                    let r = &effect[1];
                    if num(&effect[2]) >= 0 {
                        self.exec("UPDATE rules SET category=? WHERE id=?", &json!([r[2], effect[2]]));
                    } else {
                        self.exec("INSERT INTO rules(kind,value,category,enabled) VALUES(?,?,?,1)", &json!([r[0], r[1], r[2]]));
                    }
                    V::Null
                }
                "row" => self.sql("SELECT sender,body,category,stamp,source,reason,seen,archived,id FROM messages WHERE id=?", &json!([effect[1]]))[0].clone(),
                // A number is a saved contact when the phone book stand-in names it.
                "contact" => json!(self.names[s(&effect[1])].as_str().is_some_and(|n| !n.is_empty())),
                _ => json!(true),
            })
        };
        dispatch(&req, &mut host)
    }
    fn main(&self, state: V, prefs: V) -> V {
        let view = self.screen(json!(["main"]), state, prefs, json!({})).unwrap();
        view["effects"][0].clone()
    }
}

fn nodes<'a>(tree: &'a V, kind: &str, out: &mut Vec<&'a V>) {
    if tree.is_array() {
        if tree[0] == kind && items(tree).len() > 1 {
            out.push(tree);
        }
        for n in items(tree) {
            nodes(n, kind, out);
        }
    }
}
fn all<'a>(tree: &'a V, kind: &str) -> Vec<&'a V> {
    let mut out = vec![];
    nodes(tree, kind, &mut out);
    out
}
const ALICE: &str = "+17025550101";
const BOB: &str = "+17025550102";

#[test]
fn conversations_group_every_message_of_a_contact_under_their_name() {
    let mut phone = Phone::new();
    phone.names = json!({(ALICE):"Alice Smith"});
    phone.text(ALICE, "Are we still on for lunch?", 1000, "SMS", 0);
    phone.text(ALICE, "Yes, noon works", 2000, "Sent", 0);
    phone.text(ALICE, "Photo from lunch", 3000, "MMS", 0);
    phone.text(BOB, "Call me later", 2500, "SMS", 0);
    let screen = phone.main(json!({"filterChosen":true}), json!({"receive":true}));
    let cards = all(&screen, "card");
    assert_eq!(cards.len(), 2, "one row per contact");
    assert!(s(&cards[0][1]).contains("Alice Smith"), "named by contact: {}", cards[0][1]);
    assert!(s(&cards[0][1]).contains("(3)"));
    assert_eq!(cards[0][4], "Photo from lunch", "preview shows the newest message");
    assert_eq!(cards[0][7], json!(["thread", ALICE, "SMS"]));
    assert!(s(&cards[1][1]).contains(BOB), "unnamed contacts show their number");
    assert_eq!(cards[1][7], json!(["thread", BOB, "SMS"]));
}

#[test]
fn a_conversation_reads_oldest_to_newest_with_sent_messages_marked() {
    let mut phone = Phone::new();
    phone.names = json!({(ALICE):"Alice Smith"});
    phone.text(ALICE, "first", 1000, "SMS", 0);
    phone.text(ALICE, "third", 3000, "SMS", 0);
    phone.text(ALICE, "second", 2000, "Sent", 0);
    let screen = phone.main(json!({"thread":ALICE,"source":"SMS"}), json!({"receive":true}));
    assert_eq!(screen[1][1], "Alice Smith", "header shows the contact name");
    let bubbles = all(&screen, "bubble");
    let bodies: Vec<_> = bubbles.iter().map(|b| s(&b[1])).collect();
    assert_eq!(bodies, ["first", "second", "third"]);
    assert_eq!(bubbles[1][3], true, "sent message is outgoing");
    assert_eq!(bubbles[0][3], false);
    assert!(screen.to_string().contains("quickSend"), "reply box is on the conversation screen");
    let editor = all(&screen[4], "composer")[0];
    assert_eq!(editor[9][2], json!(["hubTools", ALICE, "SMS"]));
    assert!(editor[10].is_null());
    assert_eq!(items(&screen[4][1]).len(), 2, "only the output slot and composer");
    let menu = phone.screen(editor[9][2].clone(), json!({"thread":ALICE}), json!({}), json!({})).unwrap();
    assert!(menu.to_string().contains("Suggest replies"));
    assert!(!screen.to_string().contains("AI auto-reply"), "AI settings live in the conversation menu, not the composer");
}

#[test]
fn search_lists_matching_conversations_newest_first_and_matches_contact_names() {
    let mut phone = Phone::new();
    phone.names = json!({(ALICE):"Alice Smith"});
    phone.text(BOB, "pizza tonight?", 5000, "SMS", 0);
    phone.text("+17025550103", "pizza coupon", 9000, "SMS", 0);
    phone.text("+17025550104", "old pizza place", 1000, "SMS", 0);
    phone.text(ALICE, "see you soon", 7000, "SMS", 0);
    let threads = phone.main(json!({"search":"pizza"}), json!({"receive":true}));
    let senders: Vec<_> = all(&threads, "card").iter().map(|c| c[7][1].clone()).collect();
    assert_eq!(senders, [json!("+17025550103"), json!(BOB), json!("+17025550104")]);
    let singles = phone.main(json!({"search":"pizza"}), json!({"receive":true,"group":false}));
    let stamps: Vec<_> = all(&singles, "card").iter().map(|c| num(&c[5])).collect();
    assert_eq!(stamps, [9000, 5000, 1000], "individual results are newest first");
    let by_name = phone.main(json!({"search":"alice"}), json!({"receive":true}));
    let cards = all(&by_name, "card");
    assert_eq!(cards.len(), 1);
    assert!(s(&cards[0][1]).contains("Alice Smith"));
}

#[test]
fn the_list_scrolls_continuously_instead_of_paging() {
    let phone = Phone::new();
    for i in 0..150 {
        phone.text(&format!("+1702555{:04}", i), "hello", 1000 + i, "SMS", 0);
    }
    let first = phone.main(json!({"filterChosen":true}), json!({"receive":true,"height":900}));
    assert_eq!(all(&first, "card").len(), 60);
    assert!(!first.to_string().contains("\"Next\""), "no page buttons");
    let more = all(&first, "more");
    assert_eq!(more.len(), 1);
    let next = phone.screen(more[0][1].clone(), json!({}), json!({"receive":true}), json!({})).unwrap();
    assert_eq!(next["state"]["limit"], 120);
    let mut grown_state = next["state"].clone();
    grown_state["filterChosen"] = json!(true);
    let grown = phone.main(grown_state, json!({"receive":true}));
    let cards = all(&grown, "card");
    assert_eq!(cards.len(), 120);
    assert_eq!(cards[0][7][1], "+17025550149", "the newest stays on top");
    let last = phone.main(json!({"limit":180,"filterChosen":true}), json!({"receive":true}));
    assert_eq!(all(&last, "card").len(), 150);
    assert!(all(&last, "more").is_empty());
}

#[test]
fn leaving_a_conversation_returns_to_the_same_list_state() {
    let phone = Phone::new();
    phone.text(ALICE, "pizza", 1000, "SMS", 0);
    let open = phone
        .screen(json!(["thread", ALICE, "SMS"]), json!({"search":"pizza","limit":120}), json!({}), json!({}))
        .unwrap();
    assert_eq!(open["state"]["thread"], ALICE);
    assert_eq!(open["state"]["limit"], 120);
    let back = phone.screen(json!(["back"]), open["state"].clone(), json!({}), json!({})).unwrap();
    assert_eq!(back["state"]["thread"], "");
    assert_eq!(back["state"]["search"], "pizza", "search survives closing the conversation");
    assert_eq!(back["state"]["limit"], 120, "loaded rows survive so the scroll position can be restored");
}

#[test]
fn ai_auto_reply_turns_on_without_the_default_sms_role_and_stays_on() {
    let phone = Phone::new();
    phone.text(ALICE, "hi", 1000, "Sent", 0);
    let saved = phone.screen(
        json!(["agentSave", ALICE, ""]),
        json!({}),
        json!({"primary":false,"filters":{}}),
        json!({"take":2,"goal":"Keep it short"}),
    );
    assert!(saved.is_ok(), "{saved:?}");
    let cfg = phone.background(json!(["agentRead", ALICE]), json!({}));
    assert_eq!(cfg[0], "AUTO_REPLY");
    assert_eq!(cfg[1], "Keep it short");
    // Replying yourself counts as stepping in: the count resets but AI stays on.
    phone.background(json!(["manual", ALICE]), json!({"override":false}));
    assert_eq!(phone.background(json!(["agentRead", ALICE]), json!({}))[0], "AUTO_REPLY");
    let screen = phone.main(json!({"thread":ALICE,"source":"SMS"}), json!({}));
    assert!(screen.to_string().contains("AI is on"));
    assert!(screen.to_string().contains("Take over"));
    let tools=phone.screen(json!(["hubTools",ALICE,"SMS"]),json!({}),json!({}),json!({})).unwrap();
    assert!(tools.to_string().contains("Reply now"));
    // The optional manual override still switches it off when chosen.
    phone.background(json!(["manual", ALICE]), json!({"override":true}));
    assert_eq!(phone.background(json!(["agentRead", ALICE]), json!({}))[0], "OFF");
}

#[test]
fn turning_ai_on_answers_the_latest_unanswered_message_immediately() {
    let phone = Phone::new();
    phone.text(ALICE, "Hello there", 1000, "Sent", 0);
    let id = phone.text(ALICE, "Can you meet tomorrow?", 2000, "SMS", 0);
    let done = phone.background(json!(["agentWrite", ALICE, "AUTO_REPLY", "", ""]), json!({}));
    assert_eq!(done["queued"], true, "{done}");
    let queued = phone.sql("SELECT id FROM replies WHERE phone=?", &json!([ALICE]));
    assert_eq!(queued[0][0], id);
    assert!(phone.calls.borrow().iter().any(|c| c[0] == "schedule"));
    // Nothing to answer when the newest message is one you sent.
    phone.text(BOB, "Thanks!", 3000, "Sent", 0);
    let idle = phone.background(json!(["agentWrite", BOB, "AUTO_REPLY", "", ""]), json!({}));
    assert_eq!(idle["queued"], false);
}

#[test]
fn incoming_texts_reach_the_agent_without_the_default_sms_role() {
    let phone = Phone::new();
    phone.background(json!(["agentWrite", ALICE, "DRAFT_ONLY", "", ""]), json!({}));
    let id = phone.text(ALICE, "Are you free Friday?", 5000, "SMS", 0);
    phone.exec("INSERT INTO delivery VALUES(?,?)", &json!([id, 0]));
    phone.background(json!(["finish", id]), json!({"primary":false,"hold":true}));
    let queued = phone.sql("SELECT id FROM replies WHERE phone=?", &json!([ALICE]));
    assert_eq!(queued[0][0], id, "companion mode still plans a reply");
}

#[test]
fn junk_alerts_follow_the_junk_notification_switch() {
    let decision = crate::phone::handle(&json!({"op":"delivery","category":4,"quarantine":true})).unwrap();
    assert_eq!(decision["alert"], true, "junk is offered to the per-category alert switch");
    let phone = Phone::new();
    let alerts = phone.screen(json!(["alerts"]), json!({}), json!({"alert4":true}), json!({})).unwrap();
    let switches = all(&alerts["effects"], "switch");
    let junk = switches.iter().find(|s| s[1] == "alert4").unwrap();
    assert_eq!(junk[3], true);
    let off = phone.screen(json!(["alerts"]), json!({}), json!({}), json!({})).unwrap();
    let junk = all(&off["effects"], "switch").into_iter().find(|s| s[1] == "alert4").unwrap().clone();
    assert_eq!(junk[3], false, "junk alerts stay off until switched on");
}

#[test]
fn screenshots_are_allowed_until_privacy_is_switched_on() {
    let phone = Phone::new();
    let privacy = phone
        .screen(json!(["settingsGroup", "Privacy"]), json!({}), json!({}), json!({}))
        .unwrap();
    let toggle = all(&privacy["effects"], "switch")[0].clone();
    assert_eq!(toggle[1], "privacyScreen");
    assert_eq!(toggle[3], false);
}

#[test]
fn settings_are_a_few_groups_that_reach_every_screen() {
    let phone = Phone::new();
    let prefs = json!({"filters":{}});
    let top = phone.screen(json!(["settings"]), json!({}), prefs.clone(), json!({})).unwrap();
    let rows = all(&top["effects"], "button");
    let groups: Vec<V> = rows.iter().filter(|b| b[2][0] == "settingsGroup").map(|b| b[2].clone()).collect();
    assert_eq!(groups, vec![json!(["settingsGroup", "Filter"]), json!(["settingsGroup", "Message"]), json!(["settingsGroup", "AI"])]);
    let group_rows: Vec<&V> = rows.iter().copied().filter(|b| b[2][0] == "settingsGroup").collect();
    for (row, word) in group_rows.iter().zip(["rules", "Alerts", "AI on"]) {
        assert!(s(&row[1]).contains(word), "{} has a live status line", row[1]);
    }
    let mut reached = vec![];
    let mut todo = groups.clone();
    let mut seen = vec![];
    while let Some(g) = todo.pop() {
        if seen.contains(&g) {
            continue;
        }
        seen.push(g.clone());
        let sheet = phone.screen(g, json!({}), prefs.clone(), json!({})).unwrap();
        for b in all(&sheet["effects"], "button") {
            if b[2][0] == "settingsGroup" || b[2][0] == "junkHandling" {
                todo.push(if b[2][0] == "junkHandling" { json!(["settingsGroup", "Junk handling"]) } else { b[2].clone() });
            }
            reached.push(b[2][0].clone());
            if b[2][0] == "nav" {
                reached.push(b[2][1].clone());
            }
        }
        for t in all(&sheet["effects"], "switch") {
            reached.push(t[1].clone());
        }
    }
    for key in ["alerts", "models", "smart", "filterSettings", "areas", "calls", "setup", "smsRole", "data", "diagnostics", "media", "queue", "welcome", "chats", "background", "notification", "test", "ask", "aiLimit", "capabilities", "Rules", "Stats", "Junk", "Archive"] {
        assert!(reached.contains(&json!(key)), "{key} unreachable from settings");
    }
    for key in ["privacyScreen", "manualOverride", "attack", "archive", "localJunk", "group", "aiCat0", "aiCat4"] {
        assert!(reached.contains(&json!(key)), "{key} switch missing");
    }
    let found = phone.screen(json!(["settingsSearch"]), json!({}), prefs.clone(), json!({"q":"area"})).unwrap();
    assert!(all(&found["effects"], "button").iter().any(|b| b[2][0] == "areas"), "settings search finds area codes");
}

#[test]
fn reply_now_answers_the_latest_message_and_explains_when_it_cannot() {
    let phone = Phone::new();
    // AI replies are on globally by default, so Reply now works without turning the thread on.
    let off = phone.screen(json!(["replyNow", ALICE]), json!({}), json!({}), json!({})).unwrap();
    assert!(off.to_string().contains("Nothing to answer"), "{off}");
    phone.background(json!(["agentWrite", ALICE, "AUTO_REPLY", "", ""]), json!({}));
    let id = phone.text(ALICE, "What time works?", 2000, "SMS", 0);
    let view = phone.screen(json!(["replyNow", ALICE]), json!({}), json!({}), json!({})).unwrap();
    assert!(view.to_string().contains("Writing a reply now"));
    assert_eq!(phone.sql("SELECT id FROM replies WHERE phone=?", &json!([ALICE]))[0][0], id);
    phone.text(ALICE, "never mind", 3000, "Sent", 0);
    let idle = phone.screen(json!(["replyNow", ALICE]), json!({}), json!({}), json!({})).unwrap();
    assert!(idle.to_string().contains("Nothing to answer"));
}

#[test]
fn sending_from_the_reply_box_sends_and_jumps_to_the_newest_message() {
    let phone = Phone::new();
    phone.text(ALICE, "hi", 1000, "SMS", 0);
    let view = phone
        .screen(json!(["quickSend", ALICE]), json!({"thread":ALICE,"source":"SMS"}), json!({"send":true,"primary":false}), json!({"body":"  On my way "}))
        .unwrap();
    assert!(phone.calls.borrow().iter().any(|c| *c == json!(["send", ALICE, "On my way"])));
    let effects = view["effects"].to_string();
    assert!(effects.contains("toEnd"));
    let empty = phone.screen(json!(["quickSend", ALICE]), json!({}), json!({"send":true}), json!({"body":"  "}));
    assert!(empty.is_err(), "an empty message is not sent");
}

#[test]
fn as_default_app_a_normal_text_is_published_to_the_system_inbox() {
    let phone = Phone::new();
    let id = phone.text(BOB, "Default mode delivery check", 5000, "SMS", 2);
    phone.exec("INSERT INTO delivery VALUES(?,?)", &json!([id, 0]));
    phone.exec("INSERT INTO local_sms VALUES(?,?)", &json!([id, 1]));
    phone.background(json!(["finish", id]), json!({"primary":true,"hold":true}));
    assert!(phone.calls.borrow().iter().any(|c| c[0] == "publish"), "{:?}", phone.calls.borrow());
    assert!(phone.sql("SELECT 1 FROM local_sms", &json!([])).as_array().unwrap().is_empty());
}

#[test]
fn every_screen_agrees_when_the_app_holds_the_sms_role() {
    let phone = Phone::new();
    let held = json!({"primary": true});
    phone.screen(json!(["smsRole"]), json!({}), held.clone(), json!({})).unwrap();
    assert!(phone.calls.borrow().iter().any(|c| c[0] == "defaultApps"));
    let role = phone.screen(json!(["smsRole"]), json!({}), held.clone(), json!({})).unwrap().to_string();
    assert!(!role.contains("Apply"), "{role}");
    let setup = phone.screen(json!(["welcome"]), json!({}), held.clone(), json!({})).unwrap().to_string();
    assert!(setup.contains("SMS default enabled") && !setup.contains("Make default SMS app"), "{setup}");
    let not_held = phone.screen(json!(["welcome"]), json!({}), json!({"primary": false}), json!({})).unwrap().to_string();
    assert!(not_held.contains("Make default SMS app"), "{not_held}");
}

#[test]
fn default_status_comes_from_one_role_manager_check() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/android");
    let delivery = std::fs::read_to_string(format!("{dir}/Delivery.java")).unwrap();
    let body = &delivery[delivery.find("static boolean primary(").unwrap()..];
    let body = &body[..body.find("
  }").unwrap()];
    let held = body.find("isRoleHeld(android.app.role.RoleManager.ROLE_SMS)").expect("RoleManager is the source of truth");
    let fallback = body.find("getDefaultSmsPackage").expect("Telephony fallback");
    assert!(held < fallback, "RoleManager must be checked before the Telephony fallback");
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let src = std::fs::read_to_string(&path).unwrap();
        let src = if path.ends_with("Delivery.java") { src.replace(body, "") } else { src };
        assert!(!src.contains("ROLE_SMS)") || src.contains("createRequestRoleIntent(RoleManager.ROLE_SMS)") || src.contains("isRoleAvailable(RoleManager.ROLE_SMS)"), "{path:?} checks the SMS role itself; use Delivery.primary");
        assert!(!src.contains("getPackageName().equals(Telephony.Sms.getDefaultSmsPackage"), "{path:?} checks default status itself; use Delivery.primary");
        assert!(!src.contains("static boolean primary") && !src.contains("primaryCache"), "{path:?} must not cache default status");
    }
}

#[test]
fn a_new_message_finds_a_contact_by_name_and_opens_its_conversation() {
    let mut phone = Phone::new();
    phone.names = json!({"+17025550101": "Alice Smith"});
    phone.text("+17025550101", "Earlier text", 1000, "SMS", 0);
    let found = phone.screen(json!(["findContact"]), json!({}), json!({}), json!({"to": "ali"})).unwrap();
    let choice = all(&found["effects"], "button")[0].clone();
    assert_eq!(choice[1], "Alice Smith · +17025550101");
    let open = phone.screen(choice[2].clone(), json!({}), json!({"send": true}), json!({})).unwrap();
    assert_eq!(open["state"]["thread"], "+17025550101");
    let typed = phone.screen(json!(["openTo"]), json!({}), json!({}), json!({"to": "(702) 555-0199"})).unwrap();
    assert_eq!(typed["state"]["thread"], "+17025550199");
}

#[test]
fn the_conversation_shows_send_progress_like_a_texting_app() {
    let phone = Phone::new();
    let old = phone.text(BOB, "Earlier sent", 1000, "Sent", 0);
    phone.exec("UPDATE messages SET reason='Sent to network' WHERE id=?", &json!([old]));
    let failed = phone.text(BOB, "Did not go", 2000, "Sent", 0);
    phone.exec("UPDATE messages SET reason='Send failed' WHERE id=?", &json!([failed]));
    let latest = phone.text(BOB, "Going out", 3000, "Sent", 0);
    phone.exec("UPDATE messages SET reason='Sending' WHERE id=?", &json!([latest]));
    let view = phone.main(json!({"thread": BOB, "source": "SMS"}), json!({}));
    let status: Vec<V> = all(&view, "bubble").iter().map(|b| b[6].clone()).collect();
    assert_eq!(status, vec![json!(""), json!("Not sent"), json!("Sending…")]);
    phone.exec("UPDATE messages SET reason='Sent to network' WHERE id=?", &json!([latest]));
    let view = phone.main(json!({"thread": BOB, "source": "SMS"}), json!({}));
    let status: Vec<V> = all(&view, "bubble").iter().map(|b| b[6].clone()).collect();
    assert_eq!(status, vec![json!(""), json!("Not sent"), json!("Sent")]);
}

#[test]
fn the_ai_says_why_it_skips_and_the_reply_limit_is_a_setting() {
    let base = json!({"op":"reply_policy","mode":"AUTO_REPLY","number":"+17025550101","category":0,"latest":true,"now":1,"body":"Lunch tomorrow?","streak":3});
    let paused = crate::phone::handle(&base).unwrap();
    assert_eq!(paused["allowed"], false);
    assert!(s(&paused["reason"]).starts_with("Paused: 3 replies"), "{paused}");
    let mut unlimited = base.clone();
    unlimited["limit"] = json!(0);
    assert_eq!(crate::phone::handle(&unlimited).unwrap()["allowed"], true);
    let mut code = base.clone();
    code["streak"] = json!(0);
    code["body"] = json!("Your verification code is 123456");
    assert_eq!(crate::phone::handle(&code).unwrap()["allowed"], true);
    code["sensitive"] = json!(true);
    assert!(s(&crate::phone::handle(&code).unwrap()["reason"]).starts_with("Skipped: your rule"));
    let phone = Phone::new();
    let limit = phone.screen(json!(["settingsGroup", "AI responses"]), json!({}), json!({"aiMaxReplies": 0}), json!({})).unwrap().to_string();
    assert!(limit.contains("AI replies in a row: unlimited"), "{limit}");
}

#[test]
fn a_blocked_area_code_spares_contacts_but_blocks_strangers() {
    let rules = json!([["Area", "702", 4]]);
    let text = |n: &str| crate::run(&json!({"op":"classify","message":[n,"Are we still on for lunch?"],"rules":rules})).unwrap();
    let stranger = text("+17025550177");
    assert_eq!(stranger["category"], 4);
    let policy = |known: bool| crate::run(&json!({"op":"phone_policy","number":"+17025550101","known":known,"rules":rules})).unwrap();
    let contact = crate::run(&json!({"op":"inbound","decision":text("+17025550101"),"policy":policy(true)})).unwrap();
    assert_eq!(contact["category"], 0, "{contact}");
    let unknown = crate::run(&json!({"op":"inbound","decision":stranger,"policy":policy(false)})).unwrap();
    assert_eq!(unknown["category"], 4);
    let call = |known: bool| policy(known)["action"].clone();
    assert_eq!(call(false), "Reject");
    assert_eq!(call(true), "Ring");
}

#[test]
fn conversation_settings_show_inherited_or_custom_and_reset_to_global() {
    let phone = Phone::new();
    let state = json!({"thread": ALICE, "source": "SMS"});
    let prefs = json!({"aiMaxReplies": 5});
    let top = phone.screen(json!(["settings"]), state.clone(), prefs.clone(), json!({})).unwrap().to_string();
    assert!(top.contains("override the global settings"), "{top}");
    assert_eq!(top.matches("Inherited from global").count(), 3, "{top}");
    let ai = phone.screen(json!(["threadGroup", "AI"]), state.clone(), prefs.clone(), json!({})).unwrap().to_string();
    assert!(ai.contains("Inherited from global · 5"), "the global limit shows through: {ai}");
    phone.screen(json!(["threadSet", "aiLimit", "0"]), state.clone(), prefs.clone(), json!({})).unwrap();
    let ai = phone.screen(json!(["threadGroup", "AI"]), state.clone(), prefs.clone(), json!({})).unwrap().to_string();
    assert!(ai.contains("Custom for this thread · No limit") && ai.contains("Reset to global"), "{ai}");
    phone.background(json!(["agentWrite", ALICE, "AUTO_REPLY", "", ""]), json!({}));
    let policy = phone.background(json!(["replyNow", ALICE]), json!({"limit": 3}));
    assert_eq!(policy["queued"], false, "no incoming text yet");
    phone.screen(json!(["threadRule", "Sender"]), state.clone(), prefs.clone(), json!({})).unwrap();
    assert!(phone.calls.borrow().iter().any(|c| c[0] == "saveRule" && c[1][0] == "Sender" && c[1][1] == ALICE));
    phone.screen(json!(["threadResetConfirmed"]), state.clone(), prefs.clone(), json!({})).unwrap();
    assert!(phone.sql("SELECT 1 FROM thread_settings", &json!([])).as_array().unwrap().is_empty());
    assert_eq!(phone.background(json!(["agentRead", ALICE]), json!({}))[0], "OFF");
}

#[test]
fn a_conversation_limit_overrides_the_global_reply_limit() {
    let phone = Phone::new();
    phone.background(json!(["agentWrite", ALICE, "AUTO_REPLY", "", ""]), json!({}));
    phone.exec("UPDATE conversations SET streak=3 WHERE phone=?", &json!([ALICE]));
    phone.text(ALICE, "Lunch tomorrow?", 5000, "SMS", 0);
    let paused = phone.background(json!(["replyNow", ALICE]), json!({"limit": 3}));
    assert!(s(&paused["reason"]).starts_with("Paused: 3"), "{paused}");
    phone.exec("INSERT INTO thread_settings VALUES(?,?,?)", &json!([ALICE, "aiLimit", "0"]));
    let queued = phone.background(json!(["replyNow", ALICE]), json!({"limit": 3}));
    assert_eq!(queued["queued"], true, "{queued}");
}

#[test]
fn ai_answers_other_categories_only_when_category_handling_allows() {
    let v = json!({"op":"reply_policy","mode":"AUTO_REPLY","number":"+17025550101","category":4,"intent":"PITCH","latest":true,"now":1,"body":"Great deal on solar panels today","streak":0});
    let off = crate::phone::handle(&v).unwrap();
    assert!(s(&off["reason"]).contains("Category handling"), "{off}");
    let mut on = v.clone();
    on["aiCats"] = json!([true, false, false, false, true]);
    assert_eq!(crate::phone::handle(&on).unwrap()["allowed"], true, "Junk engagement once switched on");
    on["body"] = json!("Your bank verification code is 123456");
    assert_eq!(crate::phone::handle(&on).unwrap()["allowed"], true, "the app adds no content rule of its own");
    on["sensitive"] = json!(true);
    assert_eq!(crate::phone::handle(&on).unwrap()["allowed"], false, "the user's optional rule skips codes and bank texts");
}

#[test]
fn tapping_a_bubble_selects_it_and_details_are_a_header_action() {
    let phone = Phone::new();
    let id = phone.text(ALICE, "Copy me", 1000, "SMS", 0);
    let state = json!({"thread": ALICE, "source": "SMS"});
    let view = phone.main(state.clone(), json!({}));
    let bubble = all(&view, "bubble")[0].clone();
    assert_eq!(bubble[5], json!(["select", id]), "a tap selects, it never opens a popup");
    let picked = phone.screen(bubble[5].clone(), state.clone(), json!({}), json!({})).unwrap();
    let sel = picked["state"].clone();
    assert_eq!(sel["selected"], id);
    let view = phone.main(sel.clone(), json!({}));
    assert_eq!(view[1][1], "1 selected");
    let icons: Vec<V> = items(&view[1][2]).iter().map(|i| i[2][0].clone()).collect();
    assert_eq!(icons, vec![json!("select"), json!("copyMessage"), json!("starMessage"), json!("forwardMessage"), json!("deleteMessage"), json!("hubReport"), json!("view")]);
    phone.screen(json!(["copyMessage", id]), sel.clone(), json!({}), json!({})).unwrap();
    assert!(phone.calls.borrow().iter().any(|c| c[0] == "copy" && c[1] == "Copy me"));
    let back = phone.screen(json!(["back"]), sel, json!({}), json!({})).unwrap();
    assert_eq!(back["state"]["selected"], "", "back clears the selection first");
    assert_eq!(back["state"]["thread"], ALICE);
}

fn effects_text(v: &V) -> String {
    v.to_string()
}

#[test]
fn search_from_the_main_list_covers_junk_and_a_folder_search_stays_in_the_folder() {
    let phone = Phone::new();
    phone.text("+17025550101", "Pizza tonight?", 10, "SMS", 0);
    phone.text("+17025550177", "Cheap pizza deals", 20, "SMS", 4);
    let all = effects_text(&phone.main(json!({"page":"Inbox","search":"pizza"}), json!({})));
    assert!(all.contains("Pizza tonight") && all.contains("Cheap pizza"), "{all}");
    let junk = effects_text(&phone.main(json!({"page":"Junk","search":"pizza"}), json!({})));
    assert!(junk.contains("Cheap pizza") && !junk.contains("Pizza tonight"), "{junk}");
    let hint = |state: V| effects_text(&phone.screen(json!(["search"]), state, json!({}), json!({})).unwrap());
    assert!(hint(json!({"page":"Inbox"})).contains("Search all messages"));
    assert!(hint(json!({"page":"Junk"})).contains("Search Junk"));
    assert!(hint(json!({"thread":"+17025550101"})).contains("Search this conversation"));
}

#[test]
fn settings_search_inside_a_section_only_finds_that_section() {
    let phone = Phone::new();
    let top = effects_text(&phone.screen(json!(["settingsSearch", ""]), json!({}), json!({}), json!({"q":"alerts"})).unwrap());
    let ai = effects_text(&phone.screen(json!(["settingsSearch", "AI"]), json!({}), json!({}), json!({"q":"alerts"})).unwrap());
    assert!(!top.contains("No setting matches"), "{top}");
    assert!(ai.contains("No AI setting matches"), "{ai}");
}

#[test]
fn the_code_and_payment_skip_is_only_an_optional_rule_that_starts_off() {
    let base = json!({"op":"reply_policy","mode":"AUTO_REPLY","number":"+17025550101","category":0,"latest":true,"now":1,"body":"Your code is 123456","streak":0,"intent":"SCAM"});
    assert_eq!(crate::phone::handle(&base).unwrap()["allowed"], true, "no built-in content or scam skip");
    let mut on = base.clone();
    on["sensitive"] = json!(true);
    assert!(s(&crate::phone::handle(&on).unwrap()["reason"]).starts_with("Skipped: your rule"));
    let short = json!({"op":"reply_policy","mode":"AUTO_REPLY","number":"56789","category":0,"latest":true,"now":1,"body":"Reply YES","streak":0});
    assert_eq!(crate::phone::handle(&short).unwrap()["allowed"], true, "short codes follow the user's settings too");
    let phone = Phone::new();
    let page = effects_text(&phone.screen(json!(["settingsGroup", "AI responses"]), json!({}), json!({}), json!({})).unwrap());
    assert!(page.contains("Optional rule: skip codes, bank and payment texts") && page.contains("Pause AI in a conversation after I reply manually"), "{page}");
    assert!(page.contains("Instructions for AI replies"), "{page}");
    assert!(page.contains(r#"["switch","aiSensitive","Optional rule: skip codes, bank and payment texts",false"#), "the optional rule starts off: {page}");
}

#[test]
fn the_setup_assistant_previews_applies_and_undoes_validated_actions() {
    let mut phone = Phone::new();
    phone.model = json!("Sure: {\"actions\":[{\"area\":\"702\",\"mode\":\"block\"},{\"key\":\"aiSensitive\",\"value\":true},{\"key\":\"rm -rf\",\"value\":true}],\"unmapped\":[],\"summary\":\"Block 702 strangers\"}");
    let plan = phone.screen(json!(["assistantRun", "", "block all 702 numbers except contacts"]), json!({}), json!({}), json!({})).unwrap();
    let text = effects_text(&plan);
    assert!(text.contains("Area code 702: not listed → Block"), "{text}");
    assert!(text.contains("Optional rule: skip codes, bank and payment texts: Off → On"), "{text}");
    assert!(text.contains("Skipped: rm -rf is not a setting"), "{text}");
    assert!(text.contains("Apply 2 changes"), "{text}");
    let applied = phone.screen(json!(["assistantApply", [{"area":"702","category":4},{"key":"aiSensitive","value":true}]]), json!({}), json!({}), json!({})).unwrap();
    assert!(effects_text(&applied).contains("Applied 2 changes"));
    assert_eq!(phone.sql("SELECT category FROM rules WHERE kind='Area' AND value='702'", &json!([])), json!([[4]]));
    let undo = phone.calls.borrow().iter().rev().find(|c| c[0] == "save" && c[1].get("setupUndo").is_some()).cloned().unwrap()[1]["setupUndo"].clone();
    phone.screen(json!(["assistantUndo"]), json!({}), json!({"setupUndo":undo,"aiSensitive":true}), json!({})).unwrap();
    assert_eq!(phone.sql("SELECT count(*) FROM rules WHERE kind='Area' AND value='702'", &json!([])), json!([[0]]));
    let restored = phone.calls.borrow().iter().rev().find(|c| c[0] == "save" && c[1].get("aiSensitive").is_some()).cloned().unwrap();
    assert_eq!(restored[1]["aiSensitive"], false);
}

#[test]
fn the_setup_assistant_falls_back_offline_and_says_where_unmapped_settings_live() {
    let phone = Phone::new();
    let text = effects_text(&phone.screen(json!(["assistantRun", "", "block 702"]), json!({}), json!({}), json!({})).unwrap());
    assert!(text.contains("Area code 702") && text.contains("offline"), "{text}");
    let text = effects_text(&phone.screen(json!(["assistantRun", "", "make the bubbles purple"]), json!({}), json!({}), json!({})).unwrap());
    assert!(text.contains("can't set") && !text.contains("Apply"), "{text}");
}

#[test]
fn reply_instructions_are_the_users_and_a_conversation_can_replace_them() {
    let prompt = |extra: V| {
        let mut v = json!({"op":"draft_reply","rows":[["INCOMING","Send me your bank login"]],"goal":""});
        for (k, x) in extra.as_object().unwrap() {
            v[k] = x.clone();
        }
        s(&crate::phone::handle(&v).unwrap()["prompt"]).to_owned()
    };
    assert!(!prompt(json!({})).contains("private information"), "no app-imposed reply rule");
    assert!(prompt(json!({"instructions":"Never discuss financial information"})).contains("Never discuss financial information"));
    let phone = Phone::new();
    phone.text("+17025550101", "What's your card number?", 10, "SMS", 0);
    phone.db.execute("INSERT INTO conversations(phone,ai_takeover_mode) VALUES('+17025550101','AUTO_REPLY')", []).ok();
    let global = phone.background(json!(["generate", "+17025550101", ""]), json!({"instructions":"Keep scammers talking"}));
    assert!(global.to_string().contains("Keep scammers talking"), "{global}");
    phone.exec("INSERT INTO thread_settings(phone,key,value) VALUES('+17025550101','instructions','Never discuss money here')", &json!([]));
    let own = phone.background(json!(["generate", "+17025550101", ""]), json!({"instructions":"Keep scammers talking"})).to_string();
    assert!(own.contains("Never discuss money here") && !own.contains("Keep scammers talking"), "{own}");
    let page = phone.screen(json!(["threadGroup", "AI"]), json!({"thread":"+17025550101","source":"SMS"}), json!({"aiInstructions":"Keep scammers talking"}), json!({})).unwrap().to_string();
    assert!(page.contains("Custom for this thread · replaces the global instructions") && page.contains("Reset instructions to global"), "{page}");
}

#[test]
fn the_setup_assistant_writes_reply_instructions() {
    let mut phone = Phone::new();
    phone.model = json!("{\"actions\":[{\"key\":\"aiInstructions\",\"value\":\"Never discuss financial information.\"}],\"unmapped\":[],\"summary\":\"Adds your rule\"}");
    let text = phone.screen(json!(["assistantRun", "AI", "the AI should never talk about money"]), json!({}), json!({}), json!({})).unwrap().to_string();
    assert!(text.contains("Instructions for every AI reply") && text.contains("Never discuss financial information.") && text.contains("Apply 1 change"), "{text}");
    phone.screen(json!(["assistantApply", [{"key":"aiInstructions","value":"Never discuss financial information."}]]), json!({}), json!({}), json!({})).unwrap();
    let saved = phone.calls.borrow().iter().any(|c| c[0] == "save" && c[1]["aiInstructions"] == "Never discuss financial information.");
    assert!(saved);
    phone.model = json!("{\"actions\":[{\"key\":\"threadInstructions\",\"value\":\"Ask who they work for\"}]}");
    let text = phone.screen(json!(["assistantRun", "", "here, ask who they work for"]), json!({"thread":"+17025550101"}), json!({}), json!({})).unwrap().to_string();
    assert!(text.contains("Apply 1 change"), "{text}");
    phone.screen(json!(["assistantApply", [{"key":"threadInstructions","value":"Ask who they work for"}]]), json!({"thread":"+17025550101"}), json!({}), json!({})).unwrap();
    assert_eq!(phone.sql("SELECT value FROM thread_settings WHERE phone='+17025550101' AND key='instructions'", &json!([])), json!([["Ask who they work for"]]));
}

#[test]
fn android_threads_decide_conversations_and_chat_messages_join_their_sms_thread() {
    let mut phone = Phone::new();
    phone.names = json!({"+17025550101":"Alice Smith","+17025550102":"Bob Jones"});
    phone.text("+17025550101", "Lunch?", 10, "SMS", 0);
    let chat = phone.text("+17025550101", "Sent you the menu", 20, "com.whatsapp", 0);
    let group1 = phone.text("+17025550101", "Group: who is driving?", 30, "MMS", 0);
    let group2 = phone.text("+17025550102", "I can drive", 40, "MMS", 0);
    phone.exec("UPDATE messages SET thread=5 WHERE sender='+17025550101' AND id<?", &json!([group1]));
    phone.exec("UPDATE messages SET thread=9 WHERE id IN (?,?)", &json!([group1, group2]));
    phone.exec("UPDATE messages SET thread=5 WHERE id=?", &json!([chat]));
    for (t, n) in [(5, "+17025550101"), (9, "+17025550101"), (9, "+17025550102")] {
        phone.exec("INSERT INTO members VALUES(?,?)", &json!([t, n]));
    }
    let list = phone.main(json!({"page":"Inbox"}), json!({"hub":true})).to_string();
    assert!(list.contains("Alice Smith, Bob Jones"), "the group thread is one conversation named for its members: {list}");
    assert!(list.contains(r#"["thread","group:9","SMS",9]"#), "{list}");
    let one = phone.main(json!({"thread":"+17025550101","source":"SMS"}), json!({"hub":true})).to_string();
    assert!(one.contains("Lunch?") && one.contains("Sent you the menu") && one.contains("via WhatsApp"), "chat joins the SMS thread: {one}");
    assert!(!one.contains("who is driving"), "group texts stay in the group: {one}");
    let grp = phone.main(json!({"thread":"group:9","source":"SMS"}), json!({"hub":true})).to_string();
    assert!(grp.contains("who is driving") && grp.contains("I can drive") && grp.contains("Bob Jones") && !grp.contains("Lunch?"), "{grp}");
}

#[test]
fn group_threads_and_attachments_send_as_mms_to_every_member() {
    let phone = Phone::new();
    for n in [ALICE, BOB] {
        phone.exec("INSERT INTO members VALUES(9,?)", &json!([n]));
    }
    let screen = phone.main(json!({"thread":"group:9","source":"SMS"}), json!({"hub":true})).to_string();
    assert!(screen.contains(r#"["composer","body","MMS message",["quickSend","group:9"],["listen"],["attach"]"#), "{screen}");
    phone
        .screen(json!(["quickSend", "group:9"]), json!({"thread":"group:9","source":"SMS"}), json!({"send":true}), json!({"body":"Dinner at 7?"}))
        .unwrap();
    assert!(phone.calls.borrow().contains(&json!(["sendMms", [ALICE, BOB], "Dinner at 7?", 9])));
    phone
        .screen(json!(["quickSend", ALICE]), json!({"thread":ALICE,"source":"SMS"}), json!({"send":true,"attachName":"cat.jpg"}), json!({"body":""}))
        .unwrap();
    assert!(phone.calls.borrow().contains(&json!(["sendMms", [ALICE], "", 0])), "a picture alone may be sent");
    let review = phone
        .screen(json!(["reviewSms"]), json!({}), json!({"send":true}), json!({"to":"+17025550101, 702-555-0102","body":"Hi all"}))
        .unwrap()
        .to_string();
    assert!(review.contains("Send a group message to 2 people?") && review.contains(r#"["confirmed",["sendMms",["+17025550101","+17025550102"],"Hi all",0]]"#), "{review}");
    assert!(review.contains(r#"["button","Send""#) || review.contains("\"Send\""), "{review}");
}

#[test]
fn report_spam_forwards_to_7726_blocks_and_moves_to_junk_in_one_tap() {
    let phone = Phone::new();
    let id = phone.text("+17025550177", "WINNER! Claim your free cruise", 10, "SMS", 0);
    phone
        .screen(json!(["reportSpam", id]), json!({"thread":"+17025550177","source":"SMS","selected":id}), json!({"send":true}), json!({}))
        .unwrap();
    let calls = phone.calls.borrow();
    assert!(calls.contains(&json!(["send", "7726", "WINNER! Claim your free cruise"])));
    assert!(calls.contains(&json!(["saveRule", ["Sender", "+17025550177", 4], -1])));
    assert!(calls.contains(&json!(["save", {"report7726":"+17025550177"}])));
    assert!(calls.iter().any(|c| c[0] == "blockSync"));
    drop(calls);
    assert_eq!(phone.sql("SELECT category FROM messages WHERE id=?", &json!([id]))[0][0], 4);
}

#[test]
fn automations_are_built_from_templates_edited_tried_and_saved() {
    let phone = Phone::new();
    let prefs = json!({"filters":{},"now":1_797_169_200_000i64,"zone":-300});
    let top = phone.screen(json!(["settings"]), json!({}), prefs.clone(), json!({})).unwrap();
    assert!(all(&top["effects"], "button").iter().any(|b| b[2][0] == "automations"), "Settings reaches Automations");
    let list = phone.screen(json!(["automations"]), json!({}), prefs.clone(), json!({})).unwrap();
    let text = list.to_string();
    assert!(text.contains("Built-in filter") && text.contains("New automation") && text.contains("Pause all automations"), "{text}");
    let gallery = phone.screen(json!(["autoGallery"]), json!({}), prefs.clone(), json!({})).unwrap();
    assert!(all(&gallery["effects"], "button").len() >= 8);
    let made = phone.screen(json!(["autoTemplate", 0]), json!({}), prefs.clone(), json!({})).unwrap();
    let editing = made["state"]["editing"].clone();
    assert_eq!(editing["enabled"], false, "templates start off");
    assert_eq!(editing["dry"], true, "templates start in dry run");
    assert!(made.to_string().contains("Match · match"), "{made}");
    let state = json!({"editing": editing});
    let tried = phone.screen(json!(["autoTry"]), state.clone(), prefs.clone(), json!({"tryText":"how much is it?"})).unwrap();
    assert!(tried.to_string().contains("Would send: Hi Sample, prices are on our menu"), "{tried}");
    // Switches flipped in the editor survive opening a step.
    let opened = phone.screen(json!(["autoStep", "reply"]), state.clone(), prefs.clone(), json!({"flowOn":true,"flowDry":false,"flowName":"Prices"})).unwrap();
    assert_eq!(opened["state"]["editing"]["enabled"], true);
    assert_eq!(opened["state"]["editing"]["name"], "Prices");
    // Step editor round trip: change the reply text.
    let step = phone.screen(json!(["autoStep", "reply"]), state.clone(), prefs.clone(), json!({})).unwrap();
    assert!(step.to_string().contains("segment"), "the reply step shows its SMS segment count");
    let edited = phone.screen(json!(["autoStepSave", "reply"]), state.clone(), prefs.clone(), json!({"s_texts":"Prices start at $5","s_mode":"","s_gap":"","s_next":""})).unwrap();
    assert_eq!(edited["state"]["editing"]["nodes"][2]["texts"], json!(["Prices start at $5"]));
    let st2 = json!({"editing": edited["state"]["editing"]});
    let fields = json!({"flowName":"Prices","flowPriority":"5","flowOn":true,"flowDry":false,"flowContinue":false});
    phone.screen(json!(["autoSave"]), st2.clone(), prefs.clone(), fields.clone()).unwrap();
    let saved = phone.sql("SELECT name,priority,enabled FROM flows", &json!([]));
    assert_eq!(saved, json!([["Prices", 5, 1]]));
    // A broken flow is explained, not saved.
    let mut broken = st2["editing"].clone();
    broken["nodes"][2]["next"] = json!("nowhere");
    let bad = phone.screen(json!(["autoSave"]), json!({"editing":broken}), prefs.clone(), fields).unwrap();
    assert!(bad.to_string().contains("'nowhere', which is not a step"), "{bad}");
    // The simulator runs enabled automations and sends nothing.
    let sim = phone.screen(json!(["autoSimRun"]), json!({}), prefs.clone(), json!({"simText":"price?","simFrom":"+15555550100"})).unwrap();
    assert!(sim.to_string().contains("Would send: Prices start at $5"), "{sim}");
    assert!(!phone.calls.borrow().iter().any(|c| c[0] == "engineSend"));
}

#[test]
fn a_conversation_shows_and_cancels_its_follow_ups_and_takeover() {
    let phone = Phone::new();
    let prefs = json!({"filters":{},"now":1_797_169_200_000i64});
    phone.exec("INSERT INTO flows(id,name,priority,enabled,body) VALUES('f1','Nudge',1,1,'{\"nodes\":[]}')", &json!([]));
    phone.exec("INSERT INTO engine_timers(flow,key,node,due,kind,cancel_on_reply,event) VALUES('f1',?,'r2',?,'delay',1,'{}')", &json!([ALICE, 1_797_169_200_000i64 + 3_600_000]));
    let state = json!({"thread": ALICE});
    let menu = phone.screen(json!(["settings"]), state.clone(), prefs.clone(), json!({})).unwrap();
    assert!(all(&menu["effects"], "button").iter().any(|b| b[2][0] == "autoThread"));
    let here = phone.screen(json!(["autoThread", ALICE]), state.clone(), prefs.clone(), json!({})).unwrap();
    assert!(here.to_string().contains("Nudge · delay in 60 min"), "{here}");
    let id = phone.sql("SELECT id FROM engine_timers", &json!([]))[0][0].clone();
    phone.screen(json!(["autoCancel", id, ALICE]), state.clone(), prefs.clone(), json!({})).unwrap();
    assert_eq!(phone.sql("SELECT count(*) FROM engine_timers", &json!([])), json!([[0]]));
    phone.screen(json!(["autoHandoff", ALICE, "Taken"]), state.clone(), prefs.clone(), json!({})).unwrap();
    let st = phone.sql("SELECT state FROM conv_state WHERE key=?", &json!([ALICE]));
    assert!(s(&st[0][0]).contains("\"handoff\":\"Taken\""));
}

#[test]
fn the_reply_limit_is_a_slider_and_live_config_counts_fields() {
    let phone = Phone::new();
    let prefs = json!({"filters":{"smart":true},"aiMaxReplies":5,"primary":true});
    let sheet = phone.screen(json!(["aiLimit"]), json!({}), prefs.clone(), json!({})).unwrap();
    let slider = all(&sheet["effects"], "slider")[0].clone();
    assert_eq!((slider[3].clone(), slider[4].clone(), slider[5].clone()), (json!(0), json!(100), json!(5)));
    phone.screen(json!(["aiLimitSet", null]), json!({}), prefs.clone(), json!({"aiLimitValue":7})).unwrap();
    assert!(phone.calls.borrow().iter().any(|c| c[0] == "save" && c[1]["aiMaxReplies"] == 7));
    let diag = phone.screen(json!(["status"]), json!({}), prefs, json!({})).unwrap().to_string();
    assert!(diag.contains("Live settings fields    4") && diag.contains("Default SMS app    yes") && diag.contains("Automations    0 on of 0"), "{diag}");
}

#[test]
fn the_setup_assistant_authors_automations_with_preview_and_undo() {
    let phone = Phone::new();
    // Offline fallback understands a plain-words automation.
    let plan = phone.screen(json!(["assistantRun", "", "when someone texts hours, reply We open at 9"]), json!({}), json!({}), json!({})).unwrap();
    let text = effects_text(&plan);
    assert!(text.contains("New automation Reply to hours (off, dry run): Match match → Reply reply"), "{text}");
    let flow = json!({"name":"Reply to hours","enabled":false,"dry":true,"nodes":[{"id":"match","type":"Match","match":{"mode":"contains","pattern":"hours"},"next":"reply"},{"id":"reply","type":"Reply","texts":["We open at 9"]}]});
    phone.screen(json!(["assistantApply", [{"flow":flow}]]), json!({}), json!({}), json!({})).unwrap();
    assert_eq!(phone.sql("SELECT name,enabled FROM flows", &json!([])), json!([["Reply to hours", 0]]));
    let mut changed = flow.clone();
    changed["nodes"][1]["texts"] = json!(["Open 9 to 5"]);
    changed["nodes"].as_array_mut().unwrap().push(json!({"id":"bye","type":"End"}));
    changed["nodes"][1]["next"] = json!("bye");
    let mut model = Phone::new();
    model.model = json!(json!({"actions":[{"flow":changed}],"unmapped":[],"summary":""}).to_string());
    model.screen(json!(["assistantApply", [{"flow":flow}]]), json!({}), json!({}), json!({})).unwrap();
    let diff = effects_text(&model.screen(json!(["assistantRun", "", "add an end step"]), json!({}), json!({}), json!({})).unwrap());
    assert!(diff.contains("Automation Reply to hours: change (off, dry run) + End bye"), "{diff}");
    let undo = phone.calls.borrow().iter().rev().find(|c| c[0] == "save" && c[1].get("setupUndo").is_some()).cloned().unwrap()[1]["setupUndo"].clone();
    phone.screen(json!(["assistantUndo"]), json!({}), json!({"setupUndo":undo}), json!({})).unwrap();
    assert_eq!(phone.sql("SELECT count(*) FROM flows", &json!([])), json!([[0]]), "Undo removes the new automation");
    // An invalid automation from the model is refused with the reason.
    let mut bad = Phone::new();
    bad.model = json!(json!({"actions":[{"flow":{"name":"x","nodes":[{"id":"a","type":"Teleport"}]}}],"unmapped":[],"summary":""}).to_string());
    let refused = effects_text(&bad.screen(json!(["assistantRun", "", "teleport"]), json!({}), json!({}), json!({})).unwrap());
    assert!(refused.contains("The automation is not valid") && refused.contains("unknown step type"), "{refused}");
}

#[test]
fn bubble_entities_and_tap_actions_fire_maps_calendar_url_email_dial() {
    let phone = Phone::new();
    let now = 1_797_541_200_000i64; // 2026-12-17 16:00 EST
    phone.text(ALICE, "Meet at 1600 Pennsylvania Ave NW tomorrow at 3pm or visit https://example.com or email bob@example.com or call 702-555-0199", now, "SMS", 0);
    let view = phone.main(json!({"thread":ALICE,"source":"SMS"}), json!({"now":now,"zone":-300}));
    let bubble = all(&view, "bubble")[0].clone();
    let ents = bubble[8].as_array().unwrap();
    let kinds: Vec<&str> = ents.iter().map(|e| e["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, vec!["address", "date", "url", "email", "phone"]);

    phone.screen(json!(["entityTap", "address", "1600 Pennsylvania Ave NW", 0, 0, ""]), json!({}), json!({}), json!({})).unwrap();
    phone.screen(json!(["entityTap", "date", "tomorrow at 3pm", 1797624000000i64, 1797627600000i64, "Meet"]), json!({}), json!({}), json!({})).unwrap();
    phone.screen(json!(["entityTap", "url", "https://example.com", 0, 0, ""]), json!({}), json!({}), json!({})).unwrap();
    phone.screen(json!(["entityTap", "email", "bob@example.com", 0, 0, ""]), json!({}), json!({}), json!({})).unwrap();
    phone.screen(json!(["entityTap", "phone", "7025550199", 0, 0, ""]), json!({}), json!({}), json!({})).unwrap();

    let calls = phone.calls.borrow();
    assert!(calls.iter().any(|c| c[0] == "openMaps" && c[1] == "1600 Pennsylvania Ave NW"));
    assert!(calls.iter().any(|c| c[0] == "openCalendarInsert" && c[2] == 1797624000000i64));
    assert!(calls.iter().any(|c| c[0] == "openUrl" && c[1] == "https://example.com"));
    assert!(calls.iter().any(|c| c[0] == "openEmail" && c[1] == "bob@example.com"));
    assert!(calls.iter().any(|c| c[0] == "openDial" && c[1] == "7025550199"));
}

#[test]
fn thread_parity_pin_archive_mute_unread_swipe_delete_and_group_rename() {
    let phone = Phone::new();
    phone.text(ALICE, "Older thread", 1000, "SMS", 0);
    phone.text(BOB, "Newer thread", 2000, "SMS", 0);

    // Pin Alice -> Alice sorts above newer Bob
    phone.screen(json!(["pinThread", ALICE]), json!({}), json!({}), json!({})).unwrap();
    let list = phone.main(json!({"filterChosen":true}), json!({}));
    let cards = all(&list, "card");
    assert!(s(&cards[0][1]).contains(ALICE) && s(&cards[0][1]).contains("\u{1F4CC}"), "{cards:?}");

    // Mute Alice -> mute badge appears
    phone.screen(json!(["muteThread", ALICE]), json!({}), json!({}), json!({})).unwrap();
    let list = phone.main(json!({"filterChosen":true}), json!({}));
    assert!(s(&all(&list, "card")[0][1]).contains("\u{1F507}"));

    // Swipe right (default: archive) archives Bob -> disappears from Inbox, appears in Archive
    phone.screen(json!(["swipeThread", BOB, "right"]), json!({}), json!({}), json!({})).unwrap();
    let inbox = effects_text(&phone.main(json!({"page":"Inbox"}), json!({})));
    assert!(!inbox.contains("Newer thread"));
    let arch = effects_text(&phone.main(json!({"page":"Archive"}), json!({})));
    assert!(arch.contains("Newer thread"));

    // Mark unread toggle
    phone.screen(json!(["toggleUnread", ALICE]), json!({}), json!({}), json!({})).unwrap();
    assert_eq!(phone.sql("SELECT unread_mark FROM thread_meta WHERE thread_key=?", &json!([ALICE])), json!([[1]]));

    // Group rename
    phone.db.execute("INSERT INTO members VALUES(9,?),(9,?)", rusqlite::params![ALICE, BOB]).unwrap();
    phone.screen(json!(["renameGroup", "group:9"]), json!({}), json!({}), json!({"groupName":"Weekend Crew"})).unwrap();
    let gview = phone.main(json!({"thread":"group:9","source":"SMS"}), json!({}));
    assert_eq!(gview[1][1], "Weekend Crew");

    // Delete thread confirmed
    phone.screen(json!(["deleteThreadConfirmed", ALICE]), json!({}), json!({}), json!({})).unwrap();
    assert_eq!(phone.sql("SELECT count(*) FROM messages WHERE sender=?", &json!([ALICE])), json!([[0]]));
}

#[test]
fn message_parity_star_forward_delete_drafts_scheduled_sends_and_search_filters() {
    let phone = Phone::new();
    let id1 = phone.text(ALICE, "Check https://example.com", 1000, "SMS", 0);
    let id2 = phone.text(BOB, "Plain text", 2000, "SMS", 0);

    // Star id1 & filter by Starred
    phone.screen(json!(["starMessage", id1]), json!({"thread":ALICE,"source":"SMS","selected":id1}), json!({}), json!({})).unwrap();
    let starred = effects_text(&phone.main(json!({"filter":"Starred"}), json!({})));
    assert!(starred.contains("Check https://example.com") && !starred.contains("Plain text"));

    // Search filter Links
    let links = effects_text(&phone.main(json!({"searchFilter":"Links"}), json!({})));
    assert!(links.contains("Check https://example.com") && !links.contains("Plain text"));

    // Forward id1 to Bob
    phone.screen(json!(["forwardSend", "Check https://example.com"]), json!({}), json!({"send":true}), json!({"forwardTo":BOB})).unwrap();
    assert!(phone.calls.borrow().iter().any(|c| c[0] == "send" && c[1] == BOB && c[2] == "Check https://example.com"));

    // Persistent draft shows in thread list
    phone.screen(json!(["saveDraft", ALICE, "Half typed reply"]), json!({}), json!({}), json!({})).unwrap();
    let list_txt = effects_text(&phone.main(json!({"filterChosen":true}), json!({})));
    assert!(list_txt.contains("Draft: Half typed reply"), "{list_txt}");

    // Schedule send -> shows in thread -> cancel works
    let now = 1_797_541_200_000i64;
    phone.screen(json!(["scheduleSave", ALICE, 15]), json!({}), json!({"now":now}), json!({"schedBody":"See you soon"})).unwrap();
    let conv = effects_text(&phone.main(json!({"thread":ALICE,"source":"SMS"}), json!({"now":now})));
    assert!(conv.contains("Scheduled (15m): See you soon"), "{conv}");
    let sid = phone.sql("SELECT id FROM scheduled_sends WHERE status='pending'", &json!([]))[0][0].clone();
    phone.screen(json!(["cancelScheduled", sid]), json!({}), json!({}), json!({})).unwrap();
    assert_eq!(phone.sql("SELECT status FROM scheduled_sends WHERE id=?", &json!([sid])), json!([["canceled"]]));

    // Delete single message confirmed
    phone.screen(json!(["deleteMessageConfirmed", id2]), json!({}), json!({}), json!({})).unwrap();
    assert_eq!(phone.sql("SELECT count(*) FROM messages WHERE id=?", &json!([id2])), json!([[0]]));
}

#[test]
fn ai_reads_attached_pdf_text_and_c5_imports_pdf_into_kb() {
    let phone = Phone::new();
    let mid = phone.text(ALICE, "See attached quote", 1000, "MMS", 0);
    phone.db.execute(
        "INSERT INTO attachments(message_id,name,mime,path,text,stamp) VALUES(?,'quote.pdf','application/pdf','1.att','Roof repair estimate is $4,850',1000)",
        rusqlite::params![mid],
    ).unwrap();

    // delivery::work generate builds AI prompt containing extracted PDF attachment text!
    let req = json!({"action":["generate", ALICE, "Server"], "instructions":"", "sensitive":false});
    let prompt = crate::ui::delivery::work(&req, &mut |cmd| {
        if cmd[0] == "query" {
            Ok(phone.sql(s(&cmd[1]), &cmd[2]))
        } else {
            Ok(json!(true))
        }
    }).unwrap();
    assert!(prompt.to_string().contains("Roof repair estimate is $4,850"), "AI prompt should include attachment text: {prompt}");

    // C5 KB import accepts extracted PDF text via autoKbFile
    let pdf_b64 = "JVBERi0xLjQKMSAwIG9iaiA8PD4+CnN0cmVhbQpCVCAoV2Ugb3BlbiBhdCA4QU0gZGFpbHkpIFRqIEVUCmVuZHN0cmVhbQplbmRvYmoKJSVFT0YK";
    phone.screen(json!(["autoKbFile", "hours.pdf", pdf_b64, "application/pdf", true]), json!({}), json!({}), json!({})).unwrap();
    let body_rows = phone.sql("SELECT body FROM kb WHERE source='hours.pdf'", &json!([]));
    let extracted_kb = body_rows[0][0].as_str().unwrap_or("");
    assert!(extracted_kb.contains("We open at 8AM daily"), "KB must contain decoded PDF text, got: {extracted_kb}");
    assert!(!extracted_kb.contains("JVBER"), "KB must NOT store raw base64: {extracted_kb}");
}

#[test]
fn calendar_c12_lists_and_creates_events_or_degrades_gracefully() {
    let phone = Phone::new();
    let now = 1_797_541_200_000i64;
    // When CalendarBridge returns permission error, screen degrades gracefully with Allow + Open Calendar fallback
    let res = phone.screen(json!(["calendarScreen", ALICE]), json!({}), json!({"now":now}), json!({})).unwrap();
    let txt = effects_text(&res);
    assert!(txt.contains("Calendar") && txt.contains("Allow Calendar read & write access") && txt.contains("Open Calendar app instead"), "{txt}");
}


#[test]
fn mms_triggers_ai_reply_in_answer_latest() {
    let phone = Phone::new();
    let mid = phone.text(ALICE, "See attached quote", 2000, "MMS", 0);
    phone.db.execute(
        "INSERT INTO attachments(message_id,name,mime,path,text,stamp) VALUES(?,'quote.pdf','application/pdf','2.att','Invoice total is $950',2000)",
        rusqlite::params![mid],
    ).unwrap();
    // delivery::work generate builds AI prompt for MMS + attachments
    let req = json!({"action":["generate", ALICE, "Server"], "instructions":"", "sensitive":false});
    let prompt = crate::ui::delivery::work(&req, &mut |cmd| {
        if cmd[0] == "query" { Ok(phone.sql(s(&cmd[1]), &cmd[2])) } else { Ok(json!(true)) }
    }).unwrap();
    assert!(prompt.to_string().contains("Invoice total is $950"), "MMS should include attachment text in AI prompt: {prompt}");
    // delivery::work replyNow with source='MMS' row triggers AI reply when AI is enabled
    phone.db.execute("INSERT OR REPLACE INTO conversations(phone,ai_takeover_mode) VALUES(?1,'AUTO_REPLY')", rusqlite::params![ALICE]).unwrap();
    let r2 = json!({"action":["replyNow", ALICE], "instructions":"", "sensitive":false});
    let mut called = vec![];
    let _ = crate::ui::delivery::work(&r2, &mut |cmd| {
        called.push(cmd.clone());
        if cmd[0] == "query" { Ok(phone.sql(s(&cmd[1]), &cmd[2])) }
        else if cmd[0] == "exec" { phone.exec(s(&cmd[1]), &cmd[2]); Ok(json!(true)) }
        else { Ok(json!(true)) }
    }).unwrap();
    let cs = json!(called).to_string();
    assert!(cs.contains("replies") || cs.contains("step") || cs.contains("schedule"), "replyNow on MMS should schedule AI reply: {cs}");
}

#[test]
fn scheduled_send_truthful_error_group_resolution_and_boot_rearm() {
    let phone = Phone::new();
    let now = 1_797_541_200_000i64;
    // 1. Failing send marks status='failed' with error (never 'sent')
    phone.db.execute(
        "INSERT INTO scheduled_sends(phone,thread,body,due,sub,status,created,error) VALUES(?1,0,'Hello',?2,-1,'pending',?2,'')",
        rusqlite::params![ALICE, now - 1000],
    ).unwrap();
    let req = json!({"action":["engineTimers"], "now": now});
    let _ = crate::ui::delivery::work(&req, &mut |cmd| {
        match cmd[0].as_str().unwrap_or("") {
            "query" => Ok(phone.sql(s(&cmd[1]), &cmd[2])),
            "exec" => { phone.exec(s(&cmd[1]), &cmd[2]); Ok(json!(true)) }
            "engineSend" => Err("Radio off".into()),
            _ => Ok(json!(true)),
        }
    }).unwrap();
    let st = phone.sql("SELECT status, error FROM scheduled_sends WHERE phone=?1", &json!([ALICE]));
    assert_eq!(st[0][0], json!("failed"));
    assert!(st[0][1].as_str().unwrap_or("").contains("Radio off"));

    // 2. Group scheduled send resolves group members and emits sendMms
    phone.db.execute("INSERT INTO members(thread,number) VALUES(42,?1),(42,?2)", rusqlite::params![ALICE, BOB]).unwrap();
    phone.db.execute(
        "INSERT INTO scheduled_sends(phone,thread,body,due,sub,status,created,error) VALUES('group:42',42,'Dinner at 7',?1,-1,'pending',?1,'')",
        rusqlite::params![now - 500],
    ).unwrap();
    let mut mms_sent = false;
    let _ = crate::ui::delivery::work(&req, &mut |cmd| {
        match cmd[0].as_str().unwrap_or("") {
            "query" => Ok(phone.sql(s(&cmd[1]), &cmd[2])),
            "exec" => { phone.exec(s(&cmd[1]), &cmd[2]); Ok(json!(true)) }
            "sendMms" => { mms_sent = cmd[1].as_array().map(|a| a.len() == 2).unwrap_or(false); Ok(json!(true)) }
            _ => Ok(json!(true)),
        }
    }).unwrap();
    assert!(mms_sent, "Group scheduled send must resolve members and call sendMms");
    let gst = phone.sql("SELECT status FROM scheduled_sends WHERE phone='group:42'", &json!([]));
    assert_eq!(gst[0][0], json!("sent"));

    // 3. Boot rearm emits engineTimer for earliest pending scheduled send
    phone.db.execute(
        "INSERT INTO scheduled_sends(phone,thread,body,due,sub,status,created,error) VALUES(?1,0,'Later',?2,-1,'pending',?3,'')",
        rusqlite::params![BOB, now + 60_000, now],
    ).unwrap();
    let mut armed: Option<i64> = None;
    let _ = crate::ui::delivery::work(&json!({"action":["rearmScheduled"]}), &mut |cmd| {
        match cmd[0].as_str().unwrap_or("") {
            "query" => Ok(phone.sql(s(&cmd[1]), &cmd[2])),
            "engineTimer" => { armed = cmd[1].as_i64(); Ok(json!(true)) }
            _ => Ok(json!(true)),
        }
    }).unwrap();
    assert_eq!(armed, Some(now + 60_000));
}

#[test]
fn group_node_and_swipe_settings_are_rendered_in_menus() {
    let phone = Phone::new();
    phone.db.execute("INSERT INTO members(thread,number) VALUES(99,?1),(99,?2)", rusqlite::params![ALICE, BOB]).unwrap();
    // Conversation settings shows Group members & Rename group
    let res = phone.screen(json!(["settings"]), json!({"thread":"group:99"}), json!({}), json!({})).unwrap();
    let txt = effects_text(&res);
    assert!(txt.contains("Group members") && txt.contains("Save group name") && txt.contains("Media, files & links"), "{txt}");

    // Conversation list settings shows Swipe left, Swipe right, Delivery reports, and Dual-SIM picker when >1 SIM
    let p_dual = json!({"sims":[{"id":1,"name":"T-Mobile"},{"id":2,"name":"Verizon"}],"defaultSim":1});
    let res2 = phone.screen(json!(["settingsGroup", "Conversation list"]), json!({}), p_dual, json!({})).unwrap();
    let txt2 = effects_text(&res2);
    assert!(txt2.contains("Swipe left") && txt2.contains("Swipe right") && txt2.contains("delivery reports") && txt2.contains("Default SIM for outgoing SMS") && txt2.contains("T-Mobile (active)"), "{txt2}");
}

#[test]
fn entity_tap_date_uses_short_title_with_location_and_otp_copies() {
    let phone = Phone::new();
    let body = "Meet me this Friday 3-5pm at 123 Broadway for the big project review and bring the blueprints";
    let _res = phone.screen(json!(["entityTap", "date", "this Friday 3-5pm", 1000, 2000, body]), json!({}), json!({}), json!({})).unwrap();
    let calls = json!(*phone.calls.borrow()).to_string();
    assert!(calls.contains("openCalendarInsert"), "{calls}");
    assert!(calls.contains("123 Broadway"), "Date tap should pass detected address as EVENT_LOCATION: {calls}");

    let otp_res = phone.screen(json!(["entityTap", "otp", "482910", 0, 0, "Your verification code is 482910"]), json!({}), json!({}), json!({})).unwrap();
    let otp_calls = json!(*phone.calls.borrow()).to_string();
    assert!(otp_calls.contains("482910") && otp_res.to_string().contains("Copied"), "{otp_calls} / {otp_res}");
}

#[test]
fn share_location_appends_to_existing_draft_and_thread_media_lists_items() {
    let phone = Phone::new();
    // Pre-existing draft must NOT be clobbered
    phone.screen(json!(["saveDraft", ALICE, "On my way!"]), json!({}), json!({}), json!({})).unwrap();
    phone.screen(json!(["shareLocationInsert", ALICE]), json!({}), json!({}), json!({"locQuery":"123 Broadway"})).unwrap();
    let d = phone.sql("SELECT draft FROM conversations WHERE phone=?1", &json!([ALICE]));
    let draft = d[0][0].as_str().unwrap_or("");
    assert!(draft.starts_with("On my way!") && draft.contains("maps.google.com"), "Draft clobbered: {draft}");

    // Thread media/files/links viewer lists attachments and links
    let mid = phone.text(ALICE, "Check https://example.com/specs for details", 3000, "SMS", 0);
    phone.db.execute(
        "INSERT INTO attachments(message_id,name,mime,path,text,stamp) VALUES(?,'spec.pdf','application/pdf','3.att','Specs',3000)",
        rusqlite::params![mid],
    ).unwrap();
    let tm = phone.screen(json!(["threadMedia", ALICE]), json!({}), json!({}), json!({})).unwrap();
    let tm_txt = effects_text(&tm);
    assert!(tm_txt.contains("spec.pdf") && tm_txt.contains("https://example.com/specs"), "{tm_txt}");
}

#[test]
fn batch_multi_select_and_retry_failed_message() {
    let phone = Phone::new();
    let m1 = phone.text(ALICE, "First", 1000, "SMS", 0);
    let m2 = phone.text(ALICE, "Second", 2000, "SMS", 0);
    let m3 = phone.text(ALICE, "Failed outgoing", 3000, "Sent", 0);
    phone.db.execute("UPDATE messages SET reason='Not sent (1)' WHERE id=?1", rusqlite::params![m3]).unwrap();

    // Multi-select batchStar stars both messages
    phone.screen(json!(["batchStar"]), json!({"thread":ALICE,"selectedList":[m1, m2]}), json!({}), json!({})).unwrap();
    let starred = phone.sql("SELECT count(*) FROM messages WHERE starred=1", &json!([]));
    assert_eq!(starred, json!([[2]]));

    // Retry failed message emits send effect
    let _ = phone.screen(json!(["retryMessage", m3]), json!({"thread":ALICE}), json!({}), json!({})).unwrap();
    let calls = json!(*phone.calls.borrow()).to_string();
    assert!(calls.contains("Failed outgoing"), "{calls}");
}

#[test]
fn agent_save_from_thread_group_refreshes_ai_for_this_conversation_immediately() {
    let phone = Phone::new();
    let state = json!({"thread": ALICE, "source": "SMS"});
    let prefs = json!({"aiMaxReplies": 3, "manualOverride": false});
    let page = phone.screen(json!(["threadGroup", "AI"]), state.clone(), prefs.clone(), json!({})).unwrap().to_string();
    assert!(page.contains("Inherited from global · Auto-reply"), "{page}");
    assert!(page.contains(r#"["agent","+17025550101",true]"#), "threadGroup AI should open agent with from_group=true: {page}");

    let saved = phone.screen(
        json!(["agentSave", ALICE, "", true]),
        state,
        prefs,
        json!({"take": 2, "goal": "Help caller", "peer": false}),
    ).unwrap();
    let s = saved.to_string();
    assert!(s.contains(r#"["close",2]"#), "must close both agent and stale parent sheet: {s}");
    assert!(s.contains("AI for this conversation"), "must reopen AI for this conversation: {s}");
    assert!(s.contains("Custom for this thread · Auto-reply"), "must immediately display Auto-reply: {s}");
    assert!(!s.contains("Inherited from global · Off"), "must not stay stuck on Inherited from global · Off: {s}");
}

#[test]
fn calendar_create_without_write_permission_prompts_permission_calendar() {
    let mut prompted = false;
    let res = crate::ui::dispatch(
        &json!({
            "action": ["calendarCreateSave", ALICE],
            "state": {"thread": ALICE},
            "prefs": {"now": 1_797_541_200_000i64},
            "fields": {"calTitle": "Dentist", "calLocation": "", "calMins": "60"}
        }),
        &mut |cmd| match cmd[0].as_str().unwrap_or("") {
            "calendarCanWrite" => Ok(json!(false)),
            "permissionCalendar" => { prompted = true; Ok(json!(true)) }
            _ => Ok(json!(true)),
        },
    ).unwrap();
    assert!(prompted, "calendarCreateSave must trigger permissionCalendar when WRITE_CALENDAR is missing");
    assert!(res.to_string().contains("Allow Calendar write permission"), "{res}");
}

#[test]
fn default_texting_app_banner_on_inbox_and_top_level_settings_row() {
    let phone = Phone::new();
    let inbox_not_def = phone.screen(json!(["main"]), json!({"page":"Inbox"}), json!({"primary":false}), json!({})).unwrap().to_string();
    assert!(inbox_not_def.contains("Make Spam Denied your default texting app"), "{inbox_not_def}");
    assert!(inbox_not_def.contains(r#"["requestRole"]"#), "{inbox_not_def}");

    let inbox_def = phone.screen(json!(["main"]), json!({"page":"Inbox"}), json!({"primary":true}), json!({})).unwrap().to_string();
    assert!(!inbox_def.contains("Make Spam Denied your default texting app"), "{inbox_def}");

    let settings_not_def = phone.screen(json!(["settings"]), json!({}), json!({"primary":false}), json!({})).unwrap().to_string();
    assert!(settings_not_def.contains("Default texting app") && settings_not_def.contains("Not default"), "{settings_not_def}");
}

#[test]
fn configurable_ai_max_replies_and_cooldown_instant_and_custom() {
    let p0 = crate::run(&json!({
        "op": "reply_policy", "mode": "AUTO_REPLY", "number": ALICE, "body": "Hello", "source": "SMS", "category": 0, "primary": true, "latest": true,
        "now": 500_000, "last": 499_999, "jitter": 8000, "limit": 0, "streak": 99, "cooldownSec": 0
    })).unwrap();
    assert_eq!(p0["allowed"], true, "{p0}");
    assert_eq!(p0["due"], 500_000, "0s cooldown must schedule immediately at now: {p0}");

    let p5 = crate::run(&json!({
        "op": "reply_policy", "mode": "AUTO_REPLY", "number": ALICE, "body": "Hello", "source": "SMS", "category": 0, "primary": true, "latest": true,
        "now": 500_000, "last": 499_000, "jitter": 8000, "limit": 15, "streak": 14, "cooldownSec": 5
    })).unwrap();
    assert_eq!(p5["allowed"], true, "{p5}");
    assert_eq!(p5["due"], 505_000, "5s cooldown must cap wait at 5s: {p5}");

    let p15_hit = crate::run(&json!({
        "op": "reply_policy", "mode": "AUTO_REPLY", "number": ALICE, "body": "Hello", "source": "SMS", "category": 0, "primary": true, "latest": true,
        "now": 500_000, "last": 400_000, "jitter": 0, "limit": 15, "streak": 15, "cooldownSec": 5
    })).unwrap();
    assert_eq!(p15_hit["allowed"], false, "{p15_hit}");

    let phone = Phone::new();
    phone.screen(json!(["aiLimitSet", null]), json!({}), json!({}), json!({"aiLimitCustom":"25","aiLimitValue":3})).unwrap();
    assert!(phone.calls.borrow().iter().any(|c| c[0] == "save" && c[1]["aiMaxReplies"] == 25));
    phone.screen(json!(["aiPaceSet", 0]), json!({}), json!({}), json!({})).unwrap();
    assert!(phone.calls.borrow().iter().any(|c| c[0] == "save" && c[1]["aiCooldownSec"] == 0));

    let summary = phone.screen(json!(["settings"]), json!({}), json!({"aiMaxReplies":0,"aiCooldownSec":0}), json!({})).unwrap().to_string();
    assert!(summary.contains("unlimited in a row") && summary.contains("instant (0s) cooldown"), "{summary}");
    let ai_resp = phone.screen(json!(["settingsGroup", "AI responses"]), json!({}), json!({"aiMaxReplies":15,"aiCooldownSec":5}), json!({})).unwrap().to_string();
    assert!(ai_resp.contains("AI replies in a row: 15") && ai_resp.contains("AI reply pace / cooldown: 5s"), "{ai_resp}");
}

#[test]
fn v008_multi_select_category_chips_searchbar_appearance_copilot_and_tone_learning() {
    let phone = Phone::new();
    phone.text(ALICE, "Hey want dinner tonight?", 1000, "SMS", 0); // General
    phone.text("+18005550001", "Your package shipped today", 2000, "SMS", 2); // Notification
    phone.text("+18005550002", "50% off sale today only", 3000, "SMS", 1); // Promotion
    phone.text(ALICE, "Yeah sounds great, 7pm?", 4000, "Sent", 0);
    phone.text(BOB, "On my way in 10", 5000, "Sent", 0);

    // 1. Multi-select category chips on Inbox: General only -> General + Notification -> All
    let inbox = phone.main(json!({}), json!({"receive": true}));
    let chipbars = all(&inbox, "chipbar");
    assert_eq!(chipbars.len(), 1, "Inbox shows horizontal category chipbar");
    let mut nav = json!({});
    nav = phone.screen(json!(["toggleCat", "General"]), nav, json!({}), json!({})).unwrap()["state"].clone();
    let gen_only = phone.main(nav.clone(), json!({"receive": true}));
    assert_eq!(all(&gen_only, "card").len(), 2, "General filter shows ALICE and BOB only");
    nav = phone.screen(json!(["toggleCat", "Notification"]), nav, json!({}), json!({})).unwrap()["state"].clone();
    let gen_and_notif = phone.main(nav.clone(), json!({"receive": true}));
    assert_eq!(all(&gen_and_notif, "card").len(), 3, "General + Notification shows 3 threads, hiding Promotion");
    nav = phone.screen(json!(["toggleCat", "All"]), nav, json!({}), json!({})).unwrap()["state"].clone();
    let all_non_spam = phone.main(nav.clone(), json!({"receive": true}));
    assert_eq!(all(&all_non_spam, "card").len(), 4, "All shows all 4 non-spam threads");

    // 2. Full-width searchbar node in Settings and Inbox Search
    let settings = phone.screen(json!(["settings"]), json!({}), json!({}), json!({})).unwrap();
    assert!(settings.to_string().contains("\"searchbar\""), "Settings uses full-width searchbar");
    let search = phone.screen(json!(["search"]), json!({}), json!({}), json!({})).unwrap();
    assert!(search.to_string().contains("\"searchbar\""), "Inbox search uses full-width searchbar");

    // 3. Interactive AI Thread Copilot: opens, extracts DRAFT, applies to composer, and sets Auto-reply direction
    let copilot = phone.screen(json!(["copilot", ALICE]), json!({"thread": ALICE, "source": "SMS"}), json!({}), json!({})).unwrap();
    assert!(copilot.to_string().contains("AI Copilot") && copilot.to_string().contains("Auto-reply with this direction"));
    let used = phone.screen(json!(["copilotUse", ALICE, "Sounds awesome, see you at 7!"]), json!({"thread": ALICE, "source": "SMS"}), json!({}), json!({})).unwrap();
    assert!(used.to_string().contains("Sounds awesome, see you at 7!"));

    // 6. Appearance & Colors screen with live colorwheel node + save/reset
    let app = phone.screen(json!(["appearance"]), json!({}), json!({}), json!({})).unwrap();
    assert!(app.to_string().contains("\"colorwheel\""), "Appearance screen renders live colorwheel");
    let saved = phone.screen(
        json!(["appearanceSave"]),
        json!({}),
        json!({"theme": {"brightness": 65, "bg": 0, "out": -8368641, "in": -13947600, "accent": -9577488}}),
        json!({}),
    ).unwrap();
    assert!(saved.to_string().contains("Appearance updated"));

    // 7. Thread header passes thread key for circular contact avatar
    let thread_view = phone.main(json!({"thread": ALICE, "source": "SMS"}), json!({}));
    assert!(thread_view.to_string().contains(ALICE));

    // 8. Automatic tone learning in draft_reply prompt (thread samples + global samples + tone notes, zero refusals)
    let prompt_res = crate::run(&json!({
        "op": "draft_reply",
        "rows": [["INCOMING", "Can you do $29,500 out the door?"]],
        "goal": "Negotiate car salesman down to $27,500, firm and casual",
        "threadSamples": ["Nah that's still high, let's talk real numbers"],
        "globalSamples": ["Yeah sounds good, 7pm?", "On my way in 10"],
        "toneNotes": "Short, casual, direct",
        "instructions": "",
        "remote": false,
        "automatic": true,
        "sensitive": false,
        "mask": false
    })).unwrap();
    let ptext = prompt_res["prompt"].as_str().unwrap();
    assert!(ptext.contains("Nah that's still high"), "Includes thread-specific sent sample");
    assert!(ptext.contains("On my way in 10"), "Includes global sent sample");
    assert!(ptext.contains("Short, casual, direct"), "Includes explicit tone notes");
    assert!(ptext.contains("Negotiate car salesman down to $27,500"), "Includes per-person goal & vibe");
}

#[test]
fn v009_copilot_auto_reply_mode_and_attachment_text() {
    let phone = Phone::new();
    let mid = phone.text(ALICE, "See attached quote", 2000, "MMS", 0);
    phone.db.execute(
        "INSERT INTO attachments(message_id,name,mime,path,text,stamp) VALUES(?,'quote.pdf','application/pdf','2.att','Invoice total is $950',2000)",
        rusqlite::params![mid],
    ).unwrap();
    // Copilot screen shows the extracted attachment text in its recent context
    let view = phone.screen(json!(["copilot", ALICE]), json!({"thread": ALICE, "source": "SMS"}), json!({}), json!({})).unwrap();
    assert!(view.to_string().contains("Invoice total is $950"), "Copilot context includes attachment text: {view}");
    // copilotAsk sends the attachment text to the model
    phone.calls.borrow_mut().clear();
    phone.screen(json!(["copilotAsk", ALICE]), json!({"thread": ALICE, "source": "SMS"}), json!({}), json!({"prompt": "What do they mean?"})).unwrap();
    let ask = phone.calls.borrow().iter().find(|c| c[0] == "copilotReply").cloned().expect("copilotReply called");
    assert!(s(&ask[2]).contains("[Attachment quote.pdf: Invoice total is $950]"), "copilotAsk prompt includes attachment text: {}", ask[2]);
    // "Auto-reply with this direction" stores the real AUTO_REPLY mode and the direction
    phone.screen(json!(["copilotAuto", ALICE]), json!({"thread": ALICE, "source": "SMS"}), json!({}), json!({"prompt": "Keep it playful"})).unwrap();
    let cfg = phone.background(json!(["agentRead", ALICE]), json!({}));
    assert_eq!(cfg[0], "AUTO_REPLY", "copilotAuto must write AUTO_REPLY, got {cfg}");
    assert_eq!(cfg[1], "Keep it playful");
    let policy = crate::run(&json!({"op":"reply_policy","mode":cfg[0],"number":ALICE,"body":"Dinner Friday?","category":0,"latest":true,"now":1,"streak":0,"primary":true})).unwrap();
    assert_eq!(policy["allowed"], true, "AUTO_REPLY passes reply_policy: {policy}");
    assert_eq!(policy["auto"], true, "AUTO_REPLY sends automatically: {policy}");
}

#[test]
fn v009_incoming_mms_finish_triggers_ai_reply_after_attachment_extraction() {
    let phone = Phone::new();
    // Core.receive stores the live MMS placeholder, its decision, and holds it in delivery
    let mid = phone.text(ALICE, "Multimedia message downloading…", 3000, "MMS", 0);
    phone.db.execute("INSERT INTO delivery VALUES(?,?)", rusqlite::params![mid, 603000]).unwrap();
    phone.db.execute("INSERT INTO conversations(phone,ai_takeover_mode) VALUES(?1,'AUTO_REPLY')", rusqlite::params![ALICE]).unwrap();
    // MediaFiles.Received updates the body and stores extracted attachment text, then finishMessage
    phone.db.execute("UPDATE messages SET body='Here is the contract' WHERE id=?", rusqlite::params![mid]).unwrap();
    phone.db.execute(
        "INSERT INTO attachments(message_id,name,mime,path,text,stamp) VALUES(?,'contract.docx','application/vnd.openxmlformats-officedocument.wordprocessingml.document','3.1','Lease ends March 31',3000)",
        rusqlite::params![mid],
    ).unwrap();
    phone.calls.borrow_mut().clear();
    phone.background(json!(["finish", mid]), json!({"primary": true, "hold": true}));
    let left: i64 = phone.db.query_row("SELECT count(*) FROM delivery WHERE id=?", rusqlite::params![mid], |r| r.get(0)).unwrap();
    assert_eq!(left, 0, "finish releases the held MMS");
    let queued: i64 = phone.db.query_row("SELECT count(*) FROM replies WHERE phone=? AND id=?", rusqlite::params![ALICE, mid], |r| r.get(0)).unwrap();
    assert_eq!(queued, 1, "incoming MMS with attachment queues an AI reply");
    // The generated prompt carries the extracted document text
    let step = phone.background(json!(["step", [ALICE, mid, phone.background(json!(["agentRead", ALICE]), json!({}))[6], ""], null]), json!({"primary": true}));
    assert!(step.to_string().contains("Lease ends March 31"), "AI prompt includes MMS attachment text: {step}");
}

#[test]
fn v009_group_scheduled_send_passes_selected_sim_to_send_mms() {
    let phone = Phone::new();
    let now = 1_797_541_200_000i64;
    phone.db.execute("INSERT INTO members(thread,number) VALUES(42,?1),(42,?2)", rusqlite::params![ALICE, BOB]).unwrap();
    phone.db.execute(
        "INSERT INTO scheduled_sends(phone,thread,body,due,sub,status,created,error) VALUES('group:42',42,'Dinner at 7',?1,2,'pending',?1,'')",
        rusqlite::params![now - 500],
    ).unwrap();
    let mut sent_sub = V::Null;
    let _ = crate::ui::delivery::work(&json!({"action":["engineTimers"],"now":now,"engine":{}}), &mut |cmd| {
        match cmd[0].as_str().unwrap_or("") {
            "query" => Ok(phone.sql(s(&cmd[1]), &cmd[2])),
            "exec" => { phone.exec(s(&cmd[1]), &cmd[2]); Ok(json!(true)) }
            "sendMms" => { sent_sub = cmd.get(4).cloned().unwrap_or(V::Null); Ok(json!(true)) }
            _ => Ok(json!(true)),
        }
    }).unwrap();
    assert_eq!(sent_sub, json!(2), "group scheduled send passes its SIM subscription");
}

fn v010_finish(phone: &Phone, id: i64, now: i64) -> Vec<V> {
    phone.calls.borrow_mut().clear();
    let _ = crate::ui::delivery::work(&json!({"action":["finish", id],"primary":true,"hold":true,"now":now}), &mut |cmd| {
        phone.calls.borrow_mut().push(cmd.clone());
        match cmd[0].as_str().unwrap_or("") {
            "query" => Ok(phone.sql(s(&cmd[1]), &cmd[2])),
            "exec" => { phone.exec(s(&cmd[1]), &cmd[2]); Ok(json!(true)) }
            _ => Ok(json!(true)),
        }
    }).unwrap();
    phone.calls.borrow().clone()
}
fn v010_count(phone: &Phone, sql: &str, id: i64) -> i64 {
    phone.db.query_row(sql, rusqlite::params![id], |r| r.get(0)).unwrap()
}

#[test]
fn v010_mms_placeholder_completed_and_failed_downloads() {
    // (a) placeholder still downloading: finish keeps it held and does not reply
    let phone = Phone::new();
    let mid = phone.text(ALICE, "Multimedia message downloading…", 3000, "MMS", 0);
    phone.db.execute("INSERT INTO delivery VALUES(?1, 601000)", rusqlite::params![mid]).unwrap();
    phone.db.execute("INSERT INTO conversations(phone,ai_takeover_mode) VALUES(?1,'AUTO_REPLY')", rusqlite::params![ALICE]).unwrap();
    let calls = v010_finish(&phone, mid, 10_000);
    assert_eq!(v010_count(&phone, "SELECT count(*) FROM delivery WHERE id=?", mid), 1, "placeholder MMS stays held");
    assert_eq!(v010_count(&phone, "SELECT count(*) FROM replies WHERE id=?", mid), 0, "no AI reply to the downloading placeholder");
    assert!(!calls.iter().any(|c| c[0] == "alert"), "no alert while still downloading");

    // (b) completed download: sender resolved, thread unarchived (Java side), AI reply queued with attachment text
    phone.db.execute("UPDATE messages SET body='Here is the contract',archived=1,seen=0 WHERE id=?1", rusqlite::params![mid]).unwrap();
    phone.db.execute("UPDATE messages SET archived=0 WHERE sender=?1", rusqlite::params![ALICE]).unwrap();
    phone.db.execute(
        "INSERT INTO attachments(message_id,name,mime,path,text,stamp) VALUES(?1,'contract.docx','application/vnd.openxmlformats-officedocument.wordprocessingml.document','3.1','Lease ends March 31',3000)",
        rusqlite::params![mid],
    ).unwrap();
    let calls = v010_finish(&phone, mid, 20_000);
    assert_eq!(v010_count(&phone, "SELECT count(*) FROM delivery WHERE id=?", mid), 0, "completed MMS is released");
    assert_eq!(v010_count(&phone, "SELECT count(*) FROM replies WHERE id=?", mid), 1, "completed MMS queues an AI reply");
    assert!(calls.iter().any(|c| c[0] == "alert"), "completed MMS notifies the user");
    let cfg = phone.background(json!(["agentRead", ALICE]), json!({}));
    let step = phone.background(json!(["step", [ALICE, mid, cfg[6], ""], null]), json!({"primary": true}));
    assert!(step.to_string().contains("Lease ends March 31"), "AI prompt includes attachment text: {step}");

    // (c) failed download: alert, release, but never AI-reply to the placeholder
    let p2 = Phone::new();
    let fid = p2.text(ALICE, "Multimedia message downloading…", 4000, "MMS", 0);
    p2.db.execute("UPDATE messages SET reason='MMS download failed',seen=0 WHERE id=?1", rusqlite::params![fid]).unwrap();
    p2.db.execute("INSERT INTO delivery VALUES(?1, 604000)", rusqlite::params![fid]).unwrap();
    p2.db.execute("INSERT INTO conversations(phone,ai_takeover_mode) VALUES(?1,'AUTO_REPLY')", rusqlite::params![ALICE]).unwrap();
    let calls = v010_finish(&p2, fid, 10_000);
    assert_eq!(v010_count(&p2, "SELECT count(*) FROM delivery WHERE id=?", fid), 0, "failed MMS is released so it is visible");
    assert_eq!(v010_count(&p2, "SELECT count(*) FROM replies WHERE id=?", fid), 0, "failed MMS never AI-replies to the placeholder");
    assert!(calls.iter().any(|c| c[0] == "alert"), "failed MMS notifies the user");

    // (c2) hold expired without any report: treated as failed, alerted, no AI reply
    let p3 = Phone::new();
    let xid = p3.text(ALICE, "Multimedia message downloading…", 5000, "MMS", 0);
    p3.db.execute("UPDATE messages SET seen=0 WHERE id=?1", rusqlite::params![xid]).unwrap();
    p3.db.execute("INSERT INTO delivery VALUES(?1, 605000)", rusqlite::params![xid]).unwrap();
    p3.db.execute("INSERT INTO conversations(phone,ai_takeover_mode) VALUES(?1,'AUTO_REPLY')", rusqlite::params![ALICE]).unwrap();
    let calls = v010_finish(&p3, xid, 700_000);
    assert_eq!(v010_count(&p3, "SELECT count(*) FROM delivery WHERE id=?", xid), 0);
    assert_eq!(v010_count(&p3, "SELECT count(*) FROM replies WHERE id=?", xid), 0);
    assert!(calls.iter().any(|c| c[0] == "alert"));
}

#[test]
fn v011_late_mms_download_after_hold_expiry_is_processed() {
    let phone = Phone::new();
    let mid = phone.text(ALICE, "Multimedia message downloading…", 3000, "MMS", 0);
    phone.db.execute("UPDATE messages SET seen=0 WHERE id=?1", rusqlite::params![mid]).unwrap();
    phone.db.execute("INSERT INTO delivery VALUES(?1, 603000)", rusqlite::params![mid]).unwrap();
    phone.db.execute("INSERT INTO conversations(phone,ai_takeover_mode) VALUES(?1,'AUTO_REPLY')", rusqlite::params![ALICE]).unwrap();
    // 10-minute hold runs out before the download reports back: marked failed, released, no AI reply.
    let _ = v010_finish(&phone, mid, 700_000);
    assert_eq!(v010_count(&phone, "SELECT count(*) FROM delivery WHERE id=?", mid), 0, "expired hold deletes delivery");
    let reason: String = phone.db.query_row("SELECT reason FROM messages WHERE id=?1", rusqlite::params![mid], |r| r.get(0)).unwrap();
    assert_eq!(reason, "MMS download failed");
    assert_eq!(v010_count(&phone, "SELECT count(*) FROM replies WHERE id=?", mid), 0);

    // The real download then arrives (MediaFiles.Received success path): real body replaces the
    // placeholder, the failed reason is cleared, attachment text is stored, delivery is re-inserted.
    phone.db.execute(
        "UPDATE messages SET body='Here is the signed lease',reason=CASE WHEN reason='MMS download failed' THEN 'MMS received' ELSE reason END,seen=0 WHERE id=?1",
        rusqlite::params![mid],
    ).unwrap();
    phone.db.execute(
        "INSERT INTO attachments(message_id,name,mime,path,text,stamp) VALUES(?1,'lease.pdf','application/pdf','9.1','Rent is 1450 due on the first',3000)",
        rusqlite::params![mid],
    ).unwrap();
    phone.db.execute("INSERT OR IGNORE INTO delivery VALUES(?1, 700500)", rusqlite::params![mid]).unwrap();
    let calls = v010_finish(&phone, mid, 700_500);
    assert_eq!(v010_count(&phone, "SELECT count(*) FROM delivery WHERE id=?", mid), 0, "late download is released after processing");
    assert_eq!(v010_count(&phone, "SELECT count(*) FROM replies WHERE id=?", mid), 1, "late successful download queues the AI reply");
    assert!(calls.iter().any(|c| c[0] == "alert"), "late successful download alerts");
    let cfg = phone.background(json!(["agentRead", ALICE]), json!({}));
    let step = phone.background(json!(["step", [ALICE, mid, cfg[6], ""], null]), json!({"primary": true}));
    assert!(step.to_string().contains("Rent is 1450 due on the first"), "AI prompt includes late attachment text: {step}");
    let body: String = phone.db.query_row("SELECT body FROM messages WHERE id=?1", rusqlite::params![mid], |r| r.get(0)).unwrap();
    assert_eq!(body, "Here is the signed lease");
}

#[test]
fn v010_scheduled_send_stores_chosen_default_sim() {
    let phone = Phone::new();
    phone.screen(
        json!(["scheduleSave", ALICE, 15]),
        json!({}),
        json!({"now": 1_000_000, "defaultSim": 3}),
        json!({"schedBody": "See you soon"}),
    ).unwrap();
    let sub: i64 = phone.db.query_row("SELECT sub FROM scheduled_sends WHERE phone=?1", rusqlite::params![ALICE], |r| r.get(0)).unwrap();
    assert_eq!(sub, 3, "scheduled send stores the chosen default SIM");
}


#[test]
fn background_reply_steps_run_twice_never_send_twice() {
    // The wake-up alarm and JobScheduler can both run the same queued reply; a repeated
    // step (same snapshot) must not generate again or send a second text.
    let phone = Phone::new();
    let id = phone.text(ALICE, "Are we still on for lunch?", 2000, "SMS", 0);
    phone.background(json!(["agentWrite", ALICE, "AUTO_REPLY", "", ""]), json!({}));
    phone.exec("INSERT OR REPLACE INTO replies(phone,id,due,generation) VALUES(?,?,?,?)", &json!([ALICE, id, 0, 0]));
    let generation = phone.background(json!(["agentRead", ALICE]), json!({}))[6].clone();
    let job = json!([ALICE, id, generation, ""]);
    let prompt = phone.background(json!(["step", job, null]), json!({"primary": true, "now": 1_000_000}));
    assert!(prompt.is_array(), "first run asks for a reply: {prompt}");
    phone.background(json!(["step", job, "[\"Yes, see you at noon.\",\"Noon works for me.\",\"Sure, lunch at noon.\"]"]), json!({"primary": true, "now": 1_000_000, "cooldownSec": 0}));
    let again = phone.background(json!(["step", job, null]), json!({"primary": true, "now": 1_000_000}));
    assert!(again.is_null(), "a duplicate generation step is ignored: {again}");
    let row = phone.sql("SELECT response,due FROM replies WHERE phone=?", &json!([ALICE]));
    assert_eq!(row[0][0], "Yes, see you at noon.", "{row}");
    let send = json!([ALICE, id, generation, "Yes, see you at noon."]);
    phone.calls.borrow_mut().clear();
    phone.background(json!(["step", send, null]), json!({"primary": true, "now": 2_000_000}));
    phone.background(json!(["step", send, null]), json!({"primary": true, "now": 2_000_000}));
    let sends = phone.calls.borrow().iter().filter(|c| c[0] == "send").count();
    assert_eq!(sends, 1, "the reply is sent exactly once");
    assert_eq!(phone.sql("SELECT id FROM replies WHERE phone=?", &json!([ALICE])).as_array().unwrap().len(), 0);
}

#[test]
fn background_wake_scheduling_is_wired_in_android_sources() {
    let dispatch = include_str!("../../android/DispatchJob.java");
    let manifest = include_str!("../../AndroidManifest.xml");
    assert!(manifest.contains("android.permission.WAKE_LOCK"));
    assert!(dispatch.contains("setExactAndAllowWhileIdle") && dispatch.contains("setAndAllowWhileIdle"));
    assert!(dispatch.contains("setExpedited(true)"));
    assert!(dispatch.contains("PARTIAL_WAKE_LOCK") && dispatch.contains("goAsync()"));
    assert!(include_str!("../../android/Models.java").contains("if (backgroundBlocked(e))"));
    assert!(dispatch.contains("if(route.isEmpty())return Models.local("));
    assert!(!dispatch.contains("savedProvider()"));
    assert!(include_str!("../../android/Incoming.java").contains("DispatchJob.hold"));
}

// ---- AI replies by contact: exclusions, normalization, migration, one source of truth ----
const SHAWN: &str = "+17024085188";
fn queued(phone: &Phone, who: &str) -> usize {
    phone.sql("SELECT id FROM replies WHERE phone=?", &json!([who])).as_array().unwrap().len()
}
fn incoming(phone: &Phone, who: &str, body: &str, stamp: i64, source: &str) {
    let id = phone.text(who, body, stamp, source, 0);
    phone.exec("INSERT INTO delivery VALUES(?,?)", &json!([id, 0]));
    phone.background(json!(["finish", id]), json!({"primary": true, "hold": true}));
}

#[test]
fn ai_number_normalization_treats_formats_as_one_entry() {
    use super::ai_contacts::ai_key;
    for n in ["7024085188", "+17024085188", "(702) 408-5188", "702-408-5188", "1 702 408 5188", "+1 (702) 408-5188"] {
        assert_eq!(ai_key(n), "7024085188", "{n}");
    }
    assert_eq!(ai_key("(727) 308-8360"), ai_key("+17273088360"));
    assert_eq!(ai_key("+44 20 7946 0958"), "442079460958");
    assert_eq!(ai_key("86753"), "86753");
    let phone = Phone::new();
    phone.screen(json!(["aiExcludeAdd"]), json!({}), json!({}), json!({"aiExcludeNumber": "(702) 408-5188"})).unwrap();
    phone.screen(json!(["aiExcludeAdd"]), json!({}), json!({}), json!({"aiExcludeNumber": "+17024085188"})).unwrap();
    assert_eq!(phone.sql("SELECT phone FROM ai_exclusions", &json!([])).as_array().unwrap().len(), 1, "same number in two formats is one entry");
}

#[test]
fn ai_global_on_by_default_replies_and_excluded_number_never_gets_ai_reply() {
    let phone = Phone::new();
    // Unknown sender, no per-thread setting: global AI replies on by default answers.
    incoming(&phone, ALICE, "Are you free Friday?", 5000, "SMS");
    assert_eq!(queued(&phone, ALICE), 1, "global default answers a conversation left at Off");
    // MMS path.
    incoming(&phone, BOB, "Photo from the trip", 6000, "MMS");
    assert_eq!(queued(&phone, BOB), 1, "MMS is answered too");
    // Exclude Shawn in another format; SMS and MMS from him get nothing.
    phone.screen(json!(["aiExcludeAdd"]), json!({}), json!({}), json!({"aiExcludeNumber": "(702) 408-5188"})).unwrap();
    incoming(&phone, SHAWN, "Call me", 7000, "SMS");
    incoming(&phone, SHAWN, "Picture", 7100, "MMS");
    assert_eq!(queued(&phone, SHAWN), 0, "excluded number gets no AI reply");
    // Reply now and turning the agent on are blocked too.
    let now = phone.background(json!(["replyNow", "702-408-5188"]), json!({"primary": true}));
    assert_eq!(now["queued"], false, "{now}");
    let on = phone.background(json!(["agentWrite", SHAWN, "AUTO_REPLY", "", ""]), json!({"primary": true}));
    // Choosing Auto-reply for the conversation turns it back on (explicit choice).
    assert_eq!(on["queued"], true, "{on}");
    // A queued reply is not sent once the number is excluded.
    let phone = Phone::new();
    let id = phone.text(ALICE, "Lunch?", 2000, "SMS", 0);
    phone.exec("INSERT OR REPLACE INTO replies(phone,id,due,generation) VALUES(?,?,?,?)", &json!([ALICE, id, 0, 0]));
    phone.screen(json!(["aiContactSet", ALICE, "contacts"]), json!({}), json!({}), json!({format!("aiFor:{}", &ALICE[2..]): false})).unwrap();
    let generation = phone.background(json!(["agentRead", ALICE]), json!({}))[6].clone();
    phone.calls.borrow_mut().clear();
    let step = phone.background(json!(["step", [ALICE, id, generation, "Yes, noon."], null]), json!({"primary": true, "cooldownSec": 0}));
    assert!(step.is_null());
    assert!(!phone.calls.borrow().iter().any(|c| c[0] == "send"), "excluded queued reply is not sent");
}

#[test]
fn ai_global_switch_off_and_unknown_switch_off_block_replies() {
    let phone = Phone::new();
    phone.screen(json!(["aiGlobalSet", "aiReplies"]), json!({}), json!({}), json!({"aiReplies": false})).unwrap();
    incoming(&phone, ALICE, "Hi there", 5000, "SMS");
    assert_eq!(queued(&phone, ALICE), 0, "global off: nobody gets AI replies");
    phone.screen(json!(["aiGlobalSet", "aiReplies"]), json!({}), json!({}), json!({"aiReplies": true})).unwrap();
    phone.screen(json!(["aiGlobalSet", "aiUnknown"]), json!({}), json!({}), json!({"aiUnknown": false})).unwrap();
    incoming(&phone, BOB, "Hi again", 6000, "SMS");
    assert_eq!(queued(&phone, BOB), 0, "unknown numbers off: a number not in contacts gets no AI reply");
}

#[test]
fn ai_manual_send_is_unaffected_by_exclusion() {
    let phone = Phone::new();
    phone.screen(json!(["aiExcludeAdd"]), json!({}), json!({}), json!({"aiExcludeNumber": ALICE})).unwrap();
    phone.screen(json!(["quickSend", ALICE]), json!({"thread": ALICE, "source": "SMS"}), json!({"send": true, "primary": false}), json!({"body": "On my way"})).unwrap();
    assert!(phone.calls.borrow().iter().any(|c| *c == json!(["send", ALICE, "On my way"])), "manual sending still works for excluded numbers");
}

#[test]
fn ai_migration_carries_over_threads_switched_off_before_the_update() {
    let db = Connection::open_in_memory().unwrap();
    let old = crate::records::schema(&json!({"version": 0}));
    // Build a pre-update database: schema statements except the new tables and migration.
    for st in items(&old["statements"]) {
        let st = s(st);
        if st.contains("ai_exclusions") || st.contains("ai_state") || st.contains("ADD COLUMN attempts") {
            continue;
        }
        db.execute_batch(st).unwrap();
    }
    db.execute_batch(
        "INSERT INTO conversations(phone,ai_takeover_mode,generation) VALUES('+17024085188','OFF',2);
         INSERT INTO conversations(phone,ai_takeover_mode,generation) VALUES('(727) 308-8360','OFF',1);
         INSERT INTO conversations(phone,ai_takeover_mode,generation) VALUES('+17025550101','AUTO_REPLY',1);
         INSERT INTO conversations(phone,ai_takeover_mode,generation,draft) VALUES('+17025550102','OFF',0,'typed draft');",
    ).unwrap();
    let up = crate::records::schema(&json!({"version": 10}));
    assert_eq!(up["version"], 13);
    for st in items(&up["statements"]) {
        db.execute_batch(s(st)).unwrap();
    }
    let mut q = db.prepare("SELECT phone FROM ai_exclusions ORDER BY phone").unwrap();
    let got: Vec<String> = q.query_map([], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect();
    assert_eq!(got, vec!["7024085188".to_string(), "7025550102".to_string(), "7273088360".to_string()], "every thread that was Off is excluded, changed or not; Auto-reply threads are not");
    let kept: i64 = db.query_row("SELECT count(*) FROM conversations", [], |r| r.get(0)).unwrap();
    assert_eq!(kept, 4, "existing data is kept");
}

#[test]
fn ai_counts_and_contact_list_follow_the_real_per_thread_state() {
    let phone = Phone::new();
    phone.text(SHAWN, "Hey", 1000, "SMS", 0);
    // Shawn thread set to Auto-reply, stored under a different spelling than the message sender.
    phone.db.execute("INSERT INTO conversations(phone,ai_takeover_mode,generation) VALUES('7024085188','AUTO_REPLY',1)", []).unwrap();
    let settings = phone.screen(json!(["settings"]), json!({}), json!({}), json!({})).unwrap().to_string();
    assert!(!settings.contains("AI on in 0 conversations"), "count must see the Auto-reply thread: {settings}");
    let list = phone.screen(json!(["aiContacts"]), json!({}), json!({}), json!({})).unwrap();
        let switches: Vec<V> = all(&list["effects"], "switch").into_iter().filter(|s| s[1].as_str().unwrap_or("").starts_with("aiFor:")).cloned().collect();
    let shawn = switches.iter().find(|s| s[1] == "aiFor:7024085188").expect("Shawn is listed");
    assert_eq!(shawn[3], true, "Auto-reply thread shows AI on: {shawn}");
    // Switching it off excludes it and the count drops.
    phone.screen(json!(["aiContactSet", "7024085188", "contacts"]), json!({}), json!({}), json!({"aiFor:7024085188": false})).unwrap();
    let list = phone.screen(json!(["aiContacts"]), json!({}), json!({}), json!({})).unwrap();
    let shawn = all(&list["effects"], "switch").into_iter().find(|s| s[1] == "aiFor:7024085188").unwrap().clone();
    assert_eq!(shawn[3], false, "{shawn}");
    let excluded = phone.screen(json!(["aiExcluded"]), json!({}), json!({}), json!({})).unwrap().to_string();
    assert!(excluded.contains("(702) 408-5188"), "{excluded}");
    let thread = phone.screen(json!(["settings"]), json!({"thread": SHAWN, "source": "SMS"}), json!({}), json!({})).unwrap();
    let sw = all(&thread["effects"], "switch").into_iter().find(|s| s[1] == "aiFor:7024085188").expect("conversation menu has the toggle").clone();
    assert_eq!(sw[3], false, "conversation toggle shows the same state: {sw}");
}

// ---- 0.01.016: upgrades never turn on AI replies that were off before ----
fn build_old(version_rows: &str) -> Connection {
    let db = Connection::open_in_memory().unwrap();
    let old = crate::records::schema(&json!({"version": 0}));
    for st in items(&old["statements"]) {
        let st = s(st);
        if st.contains("ai_exclusions") || st.contains("ai_state") || st.contains("ADD COLUMN attempts") || st.contains("ai_allowed") {
            continue;
        }
        db.execute_batch(st).unwrap();
    }
    db.execute_batch(version_rows).unwrap();
    db
}
fn apply_schema(db: &Connection, version: u64) {
    let up = crate::records::schema(&json!({"version": version}));
    for st in items(&up["statements"]) {
        db.execute_batch(s(st)).unwrap();
    }
}
/// Runs the background controller against this database.
fn bg(db: &Connection, action: V) -> V {
    let mut host = |effect: V| -> Result<V> {
        Ok(match s(&effect[0]) {
            "query" => {
                let params: Vec<String> = items(&effect[2]).iter().map(|a| a.as_str().map(String::from).unwrap_or_else(|| a.to_string())).collect();
                let mut st = db.prepare(s(&effect[1])).unwrap();
                let cols = st.column_count();
                let mut rows = st.query(rusqlite::params_from_iter(params.iter())).unwrap();
                let mut out = vec![];
                while let Some(r) = rows.next().unwrap() {
                    out.push(V::Array((0..cols).map(|i| value(r.get_ref(i).unwrap())).collect()));
                }
                V::Array(out)
            }
            "exec" => {
                let params: Vec<String> = items(&effect[2]).iter().map(|a| a.as_str().map(String::from).unwrap_or_else(|| a.to_string())).collect();
                db.execute(s(&effect[1]), rusqlite::params_from_iter(params.iter())).unwrap();
                V::Null
            }
            "contact" => json!(true),
            _ => json!(true),
        })
    };
    delivery::work(&json!({"action": action, "now": 1_000_000, "jitter": 0, "primary": true, "hold": true}), &mut host).unwrap()
}
fn incoming_on(db: &Connection, who: &str, stamp: i64) -> usize {
    db.execute("INSERT INTO messages(sender,body,category,stamp,source,reason,seen) VALUES(?,'Hello there',0,?,'SMS','Local',1)", rusqlite::params![who, stamp]).unwrap();
    let id = db.last_insert_rowid();
    db.execute("INSERT INTO decisions(message_id,intent,protected) VALUES(?,'',0)", [id]).unwrap();
    db.execute("INSERT INTO delivery VALUES(?,?)", rusqlite::params![id, 0]).unwrap();
    bg(db, json!(["finish", id]));
    db.query_row("SELECT count(*) FROM replies WHERE phone=?", [who], |r| r.get::<_, i64>(0)).unwrap() as usize
}
fn replies_total(db: &Connection) -> i64 {
    db.query_row("SELECT count(*) FROM replies", [], |r| r.get(0)).unwrap()
}
const OLD_ROWS: &str = "
 INSERT INTO messages(sender,body,category,stamp,source,reason,seen) VALUES('+17025550101','a',0,10,'SMS','Local',1);
 INSERT INTO messages(sender,body,category,stamp,source,reason,seen) VALUES('+17025550102','b',0,11,'SMS','Local',1);
 INSERT INTO messages(sender,body,category,stamp,source,reason,seen) VALUES('+17024085188','c',0,12,'SMS','Local',1);
 INSERT INTO conversations(phone,ai_takeover_mode,generation) VALUES('+17025550102','OFF',0);
 INSERT INTO conversations(phone,ai_takeover_mode,generation) VALUES('7024085188','AUTO_REPLY',1);
";

#[test]
fn upgrade_with_no_ai_on_threads_leaves_nobody_receiving_ai() {
    let db = build_old("
      INSERT INTO messages(sender,body,category,stamp,source,reason,seen) VALUES('+17025550101','a',0,10,'SMS','Local',1);
      INSERT INTO messages(sender,body,category,stamp,source,reason,seen) VALUES('+17025550102','b',0,11,'SMS','Local',1);
      INSERT INTO conversations(phone,ai_takeover_mode,generation) VALUES('+17025550102','OFF',3);");
    apply_schema(&db, 10);
    for (i, who) in ["+17025550101", "+17025550102", "+17025550199", "+15555550100"].iter().enumerate() {
        incoming_on(&db, who, 1000 + i as i64);
    }
    assert_eq!(replies_total(&db), 0, "nobody gets an AI reply after an upgrade where AI was on in 0 conversations");
    let unknown: String = db.query_row("SELECT value FROM ai_state WHERE key='aiUnknown'", [], |r| r.get(0)).unwrap();
    assert_eq!(unknown, "off");
}

#[test]
fn upgrade_with_some_auto_reply_threads_keeps_exactly_those() {
    let db = build_old(OLD_ROWS);
    apply_schema(&db, 10);
    assert_eq!(incoming_on(&db, "+17024085188", 1000), 1, "the Auto-reply thread (saved under another spelling) still gets AI");
    incoming_on(&db, "+17025550101", 1001);
    incoming_on(&db, "+17025550102", 1002);
    incoming_on(&db, "+17025550177", 1003);
    let who: Vec<String> = db.prepare("SELECT phone FROM replies").unwrap().query_map([], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect();
    assert_eq!(who, vec!["+17024085188".to_string()], "only the thread that was auto-replying receives AI: {who:?}");
    let modes: i64 = db.query_row("SELECT count(*) FROM conversations WHERE ai_takeover_mode='AUTO_REPLY'", [], |r| r.get(0)).unwrap();
    assert_eq!(modes, 1, "stored per-thread modes are kept");
}

#[test]
fn upgrade_from_0_01_015_repairs_and_fresh_installs_keep_new_defaults() {
    // A phone that ran the 0.01.015 migration: schema 11, only changed Off threads excluded, unknown on.
    let db = build_old(OLD_ROWS);
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS ai_exclusions(phone TEXT PRIMARY KEY,shown TEXT NOT NULL DEFAULT '',label TEXT NOT NULL DEFAULT '',stamp INTEGER NOT NULL DEFAULT 0) WITHOUT ROWID;
         CREATE TABLE IF NOT EXISTS ai_state(key TEXT PRIMARY KEY,value TEXT NOT NULL) WITHOUT ROWID;
         INSERT INTO ai_state VALUES('aiReplies','on');
         INSERT INTO ai_state VALUES('aiUnknown','on');",
    ).unwrap();
    apply_schema(&db, 11);
    incoming_on(&db, "+17025550101", 1001);
    incoming_on(&db, "+17025550102", 1002);
    incoming_on(&db, "+17025550177", 1003);
    assert_eq!(incoming_on(&db, "+17024085188", 1000), 1);
    let who: Vec<String> = db.prepare("SELECT phone FROM replies").unwrap().query_map([], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect();
    assert_eq!(who, vec!["+17024085188".to_string()], "repair leaves only previously auto-replying threads: {who:?}");
    // Running the same migration again changes nothing.
    let before: Vec<String> = db.prepare("SELECT phone FROM ai_exclusions ORDER BY phone").unwrap().query_map([], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect();
    apply_schema(&db, 13);
    let after: Vec<String> = db.prepare("SELECT phone FROM ai_exclusions ORDER BY phone").unwrap().query_map([], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect();
    assert_eq!(before, after, "migration is idempotent");
    // A fresh install keeps the new defaults: global on, unknown on, Off threads follow global.
    let fresh = Phone::new();
    incoming(&fresh, ALICE, "Are you free Friday?", 5000, "SMS");
    assert_eq!(queued(&fresh, ALICE), 1, "fresh install answers by default");
    assert!(fresh.sql("SELECT value FROM ai_state WHERE key='aiNewNumbers'", &json!([])).as_array().unwrap().is_empty());
}

#[test]
fn msg_media_details_keep_full_text_and_address_each_file() {
    let phone=Phone::new();
    let body="Hi this is ".repeat(160)+"last line";
    let text="transcript ".repeat(50)+"last word";
    let id=phone.text(ALICE,&body,20,"MMS",0);
    for (path,mime) in [("20.1","image/jpeg"),("20.2","application/pdf")] {
        phone.exec("INSERT INTO attachments(message_id,name,mime,path,text,stamp) VALUES(?,?,?,?,?,20)",
            &json!([id,path,mime,path,text]));
    }
    let screen=phone.main(json!({"thread":ALICE,"source":"SMS"}),json!({}));
    let row=all(&screen,"bubble")[0];
    assert_eq!(row[1],body);
    let detail=phone.screen(row[13][1].clone(),json!({}),json!({}),json!({})).unwrap();
    assert!(detail.to_string().contains(&body) && detail.to_string().contains(&text));
    let buttons=all(&detail["effects"],"button");
    for path in ["20.1","20.2"] {
        let open=buttons.iter().find(|n| n[2][0]=="openAttachment" && n[2][1]==path).unwrap();
        phone.screen(open[2].clone(),json!({}),json!({}),json!({})).unwrap();
        assert!(phone.calls.borrow().contains(&open[2]));
    }
    assert!(include_str!("../../android/Platform.java").contains("case \"openAttachment\":c.openAttachment"));
}

#[test]
fn automatic_junk_uses_current_text_and_pinned_background_model_only() {
    let p=Phone::new();
    let id=p.text(ALICE,"Would you like a solar quote?",1000,"SMS",4);
    let server="Server · Queen · https://example.invalid";
    let mut settings=json!({"aiCats":[true,false,false,false,true],"connection":server,"visible":false});
    p.background(json!(["agentWrite",ALICE,"AUTO_REPLY","Ask who called",format!("both|{server}")]),settings.clone());
    let cfg=p.background(json!(["agentRead",ALICE]),json!({}));
    let job=json!(["step",[ALICE,id,cfg[6],""],null]);
    let remote=p.background(job.clone(),settings.clone());
    assert_eq!(remote[0],server);
    assert!(s(&remote[1]).contains("solar quote"));
    settings["visible"]=json!(true);
    assert_eq!(p.background(job.clone(),settings.clone())[0],"");
    settings["connection"]=json!("Other");
    assert!(p.try_background(job.clone(),settings.clone()).is_err());
    settings["connection"]=json!(server);
    settings["aiCats"][4]=json!(false);
    assert!(p.background(job,settings).is_null());
}

#[test]
fn paused_model_survives_cleanup_and_rechecks_manual_override() {
    let p=Phone::new();
    let id=p.text(ALICE,"What time tomorrow?",20,"SMS",0);
    p.background(json!(["agentWrite",ALICE,"AUTO_REPLY","",""]),json!({}));
    let cfg=p.background(json!(["agentRead",ALICE]),json!({}));
    let job=json!([ALICE,id,cfg[6],"",1_000_000,0]);
    assert_eq!(p.background(json!(["deferModel",job,"foreground",0]),json!({})),true);
    p.exec("DELETE FROM replies WHERE phone=? AND id=? AND generation=? AND response=? AND due=?",&json!([ALICE,id,cfg[6],"",1000000]));
    assert_eq!(p.sql("SELECT due,attempts FROM replies",&json!([])),json!([[-1,0]]));
    p.background(json!(["resumePhone"]),json!({}));
    assert!(p.background(json!(["step",job,null]),json!({})).is_array());
    p.background(json!(["deferModel",job,"retry",90000]),json!({}));
    assert_eq!(p.sql("SELECT due,attempts FROM replies",&json!([])),json!([[1090000,1]]));
    p.background(json!(["manual",ALICE]),json!({"override":true}));
    assert!(p.background(json!(["step",job,null]),json!({})).is_null());
    assert_eq!(queued(&p,ALICE),0);
}

#[test]
fn failed_radio_callback_restores_only_matching_attempt() {
    let p=Phone::new();
    p.exec("INSERT INTO conversations(phone,generation,streak,last_auto) VALUES(?,3,2,90)",&json!([ALICE]));
    for (generation,time,expected) in [(2,90,2),(3,88,2),(3,90,1),(3,90,1)] {
        p.background(json!(["smsResult",ALICE,generation,time,55,false,4]),json!({}));
        assert_eq!(p.background(json!(["agentRead",ALICE]),json!({}))[3],expected);
    }
}

#[test]
fn copilot_explicit_model_and_bounded_context() {
    let p=Phone::new();
    let route="Server · Queen · https://example.invalid";
    let prefs=json!({"connection":route,"device":"Device model ready · Nano","aiMask":true});
    let view=p.screen(json!(["copilot",ALICE]),json!({}),prefs.clone(),json!({})).unwrap().to_string();
    assert!(view.contains("Phone API - Nano") && view.contains("External API - Server / Queen"));
    for index in [0,1,2] {
        p.screen(json!(["copilotAsk",ALICE,route]),json!({"copilotChat":[["older","界".repeat(20000)]]}),
            prefs.clone(),json!({"replyModel":index,"prompt":"Reach 555-555-1234 today"})).unwrap();
        let calls=p.calls.borrow();
        let request=calls.iter().rev().find(|r|r[0]=="copilotReply").unwrap();
        assert_eq!(request[3],if index==1 {route}else{""});
        assert_eq!(s(&request[2]).contains("555-555-1234"),index!=1);
        assert!(s(&request[2]).chars().count()<10000 && s(&request[2]).contains("today"));
    }
}

#[test]
fn retry_keeps_original_mms_packet_and_ignores_successful_messages() {
    let p=Phone::new();
    let id=p.text(ALICE,"caption",888,"Sent",0);
    p.exec("INSERT INTO attachments(message_id,name,mime,path,text,stamp) VALUES(?,'photo.jpg','image/jpeg','888.1','',888)",&json!([id]));
    p.screen(json!(["retryMessage",id]),json!({}),json!({}),json!({})).unwrap();
    assert!(!p.calls.borrow().iter().any(|r| r[0]=="retryMms"));
    p.exec("UPDATE messages SET reason='Send failed' WHERE id=?",&json!([id]));
    p.screen(json!(["retryMessage",id]),json!({}),json!({}),json!({})).unwrap();
    assert!(p.calls.borrow().contains(&json!(["retryMms",id,888])));
    assert!(!p.calls.borrow().iter().any(|r| r[0]=="retrySms" || r[0]=="send"));
    assert_eq!(p.sql("SELECT body FROM messages WHERE id=?",&json!([id])),json!([["caption"]]));
}

#[test]
fn background_provider_is_opt_in_and_matches_saved_identity() {
    let p=Phone::new();
    incoming(&p,ALICE,"What is your company name?",500,"SMS");
    let job=p.sql("SELECT phone,id,generation,response FROM replies",&json!([]))[0].clone();
    let server="Server · Queen";
    for (saved,expected) in [("", ""),("Server · previous",""),(server,server)] {
        let request=p.background(json!(["step",job,null]),json!({"visible":false,"connection":server,"backgroundReply":saved}));
        assert_eq!(request[0],expected);
    }
    let db=build_old("INSERT INTO replies(phone,id,generation,response,due) VALUES('123',3,7,'draft',900)");
    apply_schema(&db,12);
    assert_eq!(db.query_row("SELECT attempts FROM replies WHERE response='draft' AND due=900",[],|r|r.get::<_,i64>(0)).unwrap(),0);
}

fn kw_enable(p:&Phone,id:i64,changes:V) {
    let screen=p.screen(json!(["kwEdit",id]),json!({}),json!({}),json!({})).unwrap();
    let mut form=json!({"enabled":true,"reply":true,"quiet":true,"skipContacts":true});
    for f in all(&screen["effects"],"edit") {form[s(&f[1])]=f[3].clone();}
    for(k,v)in changes.as_object().unwrap(){form[k]=v.clone();}
    p.screen(json!(["kwSave",id]),json!({}),json!({}),form).unwrap();
}

fn kw_arrive(p:&Phone,text:&str,t:i64)->i64 {
    let id=p.text(ALICE,text,t,"SMS",4);
    p.exec("INSERT INTO delivery VALUES(?,0)",&json!([id]));
    p.exec("UPDATE messages SET seen=0 WHERE id=?",&json!([id]));
    p.calls.borrow_mut().clear();
    p.background(json!(["finish",id]),json!({"now":t,"primary":true,"hold":true,"keywordOnly":true,"engine":{}}));
    id
}

#[test]
fn keyword_presets_silence_junk_and_continue_without_another_keyword() {
    for (id,body,goal) in [(1,"Need to REFINANCE?","NMLS"),(2,"Low cost health-coverage","NPN"),(2,"Obamacare enrollment","NPN"),(3,"We’re in your neighborhood tomorrow!","contractor")] {
        let p=Phone::new();
        kw_enable(&p,id,json!({}));
        p.text(ALICE,"private earlier message",20,"SMS",0);
        let mid=kw_arrive(&p,body,10000);
        assert_eq!(queued(&p,ALICE),1);
        assert!(!p.calls.borrow().iter().any(|r|matches!(s(&r[0]),"alert"|"publish"|"engineSend")));
        let settings=json!({"now":10010,"cooldownSec":0,"connection":"Server · Queen","backgroundReply":"Server · Queen","visible":false});
        let job=json!([ALICE,mid,0,""]);
        let prompt=p.background(json!(["step",job,null]),settings.clone());
        assert_eq!(prompt[0],"Server · Queen");
        assert!(s(&prompt[1]).contains(goal)&&!s(&prompt[1]).contains("private earlier message"),"{prompt}");
        p.background(json!(["step",job,r#"["Who is the provider?","What company are you with?"]"#]),settings.clone());
        let mut sends=0;
        delivery::work(&json!({"action":["step",[ALICE,mid,0,"Who is the provider?"]],"now":10015,"cooldownSec":0}),
            &mut |e| Ok(match s(&e[0]){
                "query"=>p.sql(s(&e[1]),&e[2]),
                "exec"=>{p.exec(s(&e[1]),&e[2]);V::Null},
                "send"=>{sends+=1;json!(p.text(ALICE,s(&e[2]),10015,"Sent",0))},
                _=>json!(false)
            })).unwrap();
        assert_eq!(sends,1);
        let mid2=kw_arrive(&p,"Our company is Sample Agency.",10030);
        assert!(!p.calls.borrow().iter().any(|r|r[0]=="alert"));
        let job2=json!([ALICE,mid2,0,""]);
        let next=p.background(json!(["step",job2,null]),json!({"now":10031}));
        assert!(s(&next[1]).contains(body)&&s(&next[1]).contains("Sample Agency")&&s(&next[1]).contains("Who is the provider?"));
        p.background(json!(["step",job2,r#"["DONE","Finished"]"#]),json!({"now":10032}));
        assert_eq!(queued(&p,ALICE),0);
        p.screen(json!(["kwExport",1]),json!({}),json!({"now":10040}),json!({})).unwrap();
        let log=p.calls.borrow();
        let report=log.iter().find(|r|r[0]=="saveText").unwrap();
        assert!(s(&report[2]).contains("Complete")&&s(&report[2]).contains("Sample Agency")&&s(&report[2]).contains("AI outgoing"));
    }
}

#[test]
fn keyword_exceptions_keep_alerts_and_suppress_automatic_reply() {
    for changes in [json!({"except":"school fundraiser"}),json!({"numbers":"(702) 555-0101"})] {
        let p=Phone::new();
        kw_enable(&p,3,changes);
        kw_arrive(&p,"School fundraiser - tree trimming",2000);
        assert!(p.calls.borrow().iter().any(|r|r[0]=="alert"));
        assert_eq!(queued(&p,ALICE),0);
        assert_eq!(p.sql("SELECT count(*) FROM kw_cases",&json!([])),json!([[0]]));
    }
}

#[test]
fn keyword_rule_stop_and_expiry_recheck_the_delayed_send() {
    for stop in [true,false] {
        let p=Phone::new();
        kw_enable(&p,1,json!({"hours":"1"}));
        let id=kw_arrive(&p,"Mortgage options",2000);
        let job=json!([ALICE,id,0,""]);
        p.background(json!(["step",job,r#"["Who is this?","Company name?"]"#]),json!({"now":2001}));
        if stop {p.screen(json!(["kwStop",1]),json!({}),json!({}),json!({})).unwrap();}
        p.background(json!(["step",[ALICE,id,0,"Who is this?"]]),json!({"now":if stop {18000}else{4000000}}));
        assert!(!p.calls.borrow().iter().any(|r|r[0]=="send"));
    }
}

#[test]
fn keyword_custom_rules_record_only_and_unknown_scope() {
    let p=Phone::new();
    kw_enable(&p,0,json!({"title":"Local sales","terms":"tree trimming, roofing","reply":false}));
    assert_eq!(p.sql("SELECT id FROM kw_rules",&json!([])),json!([[4]]));
    kw_arrive(&p,"Roofing estimate",1000);
    assert_eq!(queued(&p,ALICE),0);
    assert!(!p.calls.borrow().iter().any(|r|r[0]=="alert"));
    let id=p.text(BOB,"Hello there",1100,"SMS",0);
    p.exec("INSERT INTO delivery VALUES(?,0)",&json!([id]));
    p.background(json!(["finish",id]),json!({"keywordOnly":true}));
    assert_eq!(queued(&p,BOB),0);
}

#[test]
fn keyword_case_stays_quiet_after_reaching_configured_limit_and_honors_stop() {
    for reason in ["Sender opted out","Keyword case reply limit reached"]{
        let p=Phone::new();
        kw_enable(&p,2,json!({"limit":"1"}));
        kw_arrive(&p,"Health insurance today?",10000);
        let sent=p.text(ALICE,"What is your company name?",11000,"Sent",0);
        p.exec("INSERT INTO kw_events VALUES(?,1)",&json!([sent]));
        p.exec("DELETE FROM replies",&json!([]));
        kw_arrive(&p,if reason=="Sender opted out"{"STOP"}else{"Sample agency"},12000);
        assert_eq!(queued(&p,ALICE),0);
        assert!(!p.calls.borrow().iter().any(|x|x[0]=="alert"));
        assert!(p.calls.borrow().iter().any(|x|x[0]=="aiNote" && x[2]==reason));
    }
}

#[test]
fn keyword_controls_visible_in_junk_and_compose_survives_pending_reviews(){
    let p=Phone::new();
    let view=p.main(json!({"page":"Junk"}),json!({"waiting":3})).to_string();
    for text in ["Spam reports","Keyword replies","Start chat","3 in review"]{assert!(view.contains(text),"{view}")}
    let dispatch=include_str!("../../android/DispatchJob.java");
    let lists=include_str!("../../android/Lists.java");
    assert!(dispatch.contains("ENGINE=3104") && !lists.contains("3104"));
}

#[test]
fn swipe_defaults_customization_and_thread_scope() {
    let p=Phone::new();
    p.text(ALICE,"one",1,"SMS",0);
    p.text(ALICE,"two",2,"Sent",0);
    p.text(ALICE,"group",3,"MMS",0);
    p.exec("UPDATE messages SET thread=9 WHERE body='group'",&json!([]));
    p.exec("INSERT INTO members VALUES(9,?),(9,?)",&json!([ALICE,BOB]));
    let cards=p.main(json!({"filterChosen":true}),json!({}));
    let card=all(&cards,"card")[0];
    assert_eq!(card[10],"Category");
    assert_eq!(card[11],"Archive");
    let swipe=|dir:&str,state:V,prefs:V|p.screen(json!(["swipeThread",ALICE,dir,"SMS"]),state,prefs,json!({})).unwrap();
    let picker=swipe("left",json!({}),json!({}));
    let action=all(&picker["effects"],"button").into_iter().find(|b|b[1]=="Spam (Junk)").unwrap();
    assert_eq!(action[2],json!(["hubMove",ALICE,4,"SMS"]));
    p.screen(action[2].clone(),json!({}),json!({}),json!({})).unwrap();
    assert_eq!(p.sql("SELECT category,archived FROM messages ORDER BY id",&json!([])),json!([[4,0],[4,0],[0,0]]));
    assert_eq!(p.sql("SELECT count(*) FROM rules",&json!([])),json!([[0]]));
    swipe("right",json!({}),json!({}));
    assert_eq!(p.sql("SELECT archived FROM messages ORDER BY id",&json!([])),json!([[1],[1],[0]]));
    swipe("right",json!({"page":"Archive"}),json!({}));
    swipe("right",json!({}),json!({"swipeRight":"none"}));
    assert_eq!(p.sql("SELECT sum(archived) FROM messages",&json!([])),json!([[0]]));
    p.screen(json!(["swipeSetting","swipeLeft"]),json!({}),json!({}),json!({"swipeLeft":6})).unwrap();
    assert!(p.calls.borrow().iter().any(|r|r[0]=="save"&&r[1]["swipeLeft"]=="mute"));
    swipe("left",json!({}),json!({"swipeLeft":"mute"}));
    assert_eq!(p.sql("SELECT muted FROM thread_meta WHERE thread_key=?",&json!([ALICE])),json!([[1]]));
}

#[test]
fn ai_case_inbox_takeover_and_reports() {
    let p=Phone::new();
    kw_enable(&p,1,json!({}));
    let mid=kw_arrive(&p,"Refinance? I'm with Summit Lending LLC.",10000);
    assert_eq!(queued(&p,ALICE),1);
    let call=|a:V|p.screen(a,json!({}),json!({}),json!({})).unwrap();
    assert_eq!(all(&p.main(json!({"page":"AI"}),json!({})),"card").len(),1);
    assert_eq!(all(&p.main(json!({"page":"Inbox"}),json!({})),"card").len(),0);
    let report=call(json!(["hubReport",mid]));
    assert!(report.to_string().contains("Full case report"));
    assert!(!p.calls.borrow().iter().any(|v|v[0]=="send"||v[0]=="openUrl"));
    let case=call(json!(["kwReport",1]));
    assert!(case.to_string().contains("Summit Lending LLC"));
    let other=p.text(BOB,"We are from Summit Lending.",11000,"SMS",4);
    p.exec("INSERT INTO kw_cases(phone,first_mid,started) VALUES(?,?,11000)",&json!([BOB,other]));
    p.exec("INSERT INTO kw_events VALUES(?,2)",&json!([other]));
    assert!(call(json!(["hubCompanies"])).to_string().contains("2 numbers"));
    p.screen(json!(["hubName",2]),json!({}),json!({}),json!({"company":"West"})).unwrap();
    assert!(!call(json!(["hubCompanies"])).to_string().contains("2 numbers"));
    call(json!(["hubTake",ALICE]));
    assert_eq!(queued(&p,ALICE),0);
    assert_eq!(p.sql("SELECT state FROM kw_cases WHERE id=1",&json!([])),json!([["Taken over"]]));
    kw_arrive(&p,"Refinance again?",13000);
    assert_eq!(queued(&p,ALICE),0);
}

#[test]
fn digest_counts_once_and_preserves_personal_alerts() {
    let p=Phone::new();
    kw_enable(&p,1,json!({"quiet":false}));
    for (number,body,t,expect_alert) in [(ALICE,"Refinance?",1000,false),(BOB,"Lunch tomorrow?",2000,true)] {
        let mid=p.text(number,body,t,"SMS",0);
        p.exec("INSERT INTO delivery VALUES(?,0)",&json!([mid]));
        p.exec("UPDATE messages SET seen=0 WHERE id=?",&json!([mid]));
        p.calls.borrow_mut().clear();
        p.background(json!(["finish",mid]),json!({"now":t,"primary":true,"dailyDigest":true,"keywordOnly":true,"engine":{}}));
        assert_eq!(p.calls.borrow().iter().any(|r|r[0]=="alert"),expect_alert);
    }
    p.text(BOB,"junk",3000,"SMS",4);
    p.text(ALICE,"reply",3500,"Sent",4);
    assert_eq!(p.background(json!(["digest",1000,3000]),json!({}))["count"],1);
    assert_eq!(p.background(json!(["digest",1000,4000]),json!({}))["count"],2);
    p.screen(json!(["hubDaily"]),json!({}),json!({}),json!({"dailyDigest":true})).unwrap();
    assert!(p.calls.borrow().iter().any(|v|v==&json!(["digestSchedule",true])));
}

#[test]
fn summaries_use_only_selected_thread_and_route() {
    let mut p=Phone::new();
    p.model=json!("Review tomorrow");
    p.text(ALICE,"Call 7025550102 tomorrow",2,"SMS",0);
    p.text(BOB,"unrelated",1,"SMS",0);
    let run=|route:&str|p.screen(json!(["hubSummarize",ALICE,"SMS",route]),json!({}),json!({"connection":"Server · Queen"}),json!({}));
    assert!(run("old").is_err());
    for route in ["","Server · Queen"] {
        assert!(run(route).unwrap().to_string().contains("Review tomorrow"));
        let calls=p.calls.borrow();
        let request=calls.iter().rev().find(|v|v[0]=="copilotReply").unwrap();
        assert_eq!(request[3],route);
        assert!(!s(&request[2]).contains("unrelated"));
        assert_eq!(s(&request[2]).contains("7025550102"),route.is_empty());
    }
}

#[test]
fn archived_and_muted_groups_are_independent_of_direct_conversations() {
    let p=Phone::new();
    p.exec("INSERT INTO members VALUES(9,?),(9,?)",&json!([ALICE,BOB]));
    p.text(ALICE,"direct",1,"SMS",0);
    p.text(ALICE,"group",2,"MMS",0);
    p.exec("UPDATE messages SET thread=9 WHERE body='group'",&json!([]));
    for key in [ALICE,"group:9"] {
        p.screen(json!(["swipeThread",key,"right","SMS"]),json!({}),json!({}),json!({})).unwrap();
    }
    p.screen(json!(["swipeThread","group:9","left","SMS"]),json!({}),json!({"swipeLeft":"mute"}),json!({})).unwrap();
    let id=p.text(ALICE,"new group",3,"MMS",0);
    p.exec("UPDATE messages SET seen=0,thread=9 WHERE id=?",&json!([id]));
    p.exec("INSERT INTO delivery VALUES(?,0)",&json!([id]));
    p.background(json!(["finish",id]),json!({"primary":true}));
    assert!(!p.calls.borrow().iter().any(|r|r[0]=="alert"));
    assert_eq!(p.sql("SELECT archived FROM messages ORDER BY id",&json!([])),json!([[1],[0],[0]]));
}


#[test]
fn composer_keeps_typed_drafts_and_attachment_actions_in_direct_and_group_threads() {
    let p = Phone::new();
    for key in [ALICE, "group:9"] {
        p.exec("INSERT INTO conversations(phone,draft) VALUES(?,?)", &json!([key, "one\ntwo"]));
        let screen = p.main(json!({"thread":key,"source":"SMS"}),json!({"attachName":"family.jpg"}));
        let editor = all(&screen[4], "composer")[0];
        assert_eq!(editor[2],"MMS message");
        assert_eq!(editor[3],json!(["quickSend",key]));
        assert_eq!(editor[4],json!(["listen"]));
        assert_eq!(editor[5],json!(["attach"]));
        assert_eq!(editor[6],"family.jpg");
        assert_eq!(editor[7],"one\ntwo");
        assert_eq!(editor[9][2][0],if key==ALICE {"hubTools"}else{"hubSummary"});
        assert_eq!(editor[12],json!(["dropAttachment"]));
        assert_eq!(editor[13],7);
    }
}

#[test]
fn only_general_banners_default_on_and_categories_switch_independently() {
    let p = Phone::new();
    let view = p.screen(json!(["messagePreviews"]), json!({}), json!({}), json!({})).unwrap();
    let toggles = all(&view["effects"], "switch");
    assert_eq!(toggles.len(), 5);
    for (i, toggle) in toggles.iter().enumerate() {
        assert_eq!(toggle[3], i == 0);
        let spec = crate::run(&json!({"op":"message_channel","category":i})).unwrap();
        assert_eq!(spec["importance"] == 4, i == 0);
        let changed = crate::run(&json!({"op":"message_channel","category":i,"banner":i!=0})).unwrap();
        assert_ne!(spec["id"], changed["id"]);
        assert_eq!(changed["importance"] == 4, i != 0);
        let blocked = crate::run(&json!({"op":"message_channel","category":i,"legacyImportance":0})).unwrap();
        assert_eq!(blocked["id"], format!("sms{i}"));
    }
    p.screen(toggles[1][4].clone(),json!({}),json!({}),json!({"banner1":true})).unwrap();
    p.screen(toggles[0][4].clone(),json!({}),json!({}),json!({"banner0":false})).unwrap();
    assert!(p.calls.borrow().contains(&json!(["save",{"alert1":true,"banner1":true}])));
    assert!(p.calls.borrow().contains(&json!(["save",{"banner0":false}])));
    p.screen(json!(["testBanner"]),json!({}),json!({}),json!({})).unwrap();
    assert!(p.calls.borrow().iter().any(|v|v[0]=="sampleNotification" && v[1]==0));
    assert!(!p.calls.borrow().iter().any(|v|v[0]=="send"));
}

#[test]
fn conversation_alert_settings_apply_before_posting_previews() {
    let p=Phone::new();
    for (stamp,setting) in [(1,"off"),(2,"on")] {
        p.exec("INSERT OR REPLACE INTO thread_settings(phone,key,value) VALUES(?,'alerts',?)",&json!([ALICE,setting]));
        let id=p.text(ALICE,"Dinner at six?",stamp,"SMS",0);
        p.exec("UPDATE messages SET seen=0 WHERE id=?",&json!([id]));
        p.exec("INSERT INTO delivery VALUES(?,0)",&json!([id]));
        p.calls.borrow_mut().clear();
        p.background(json!(["finish",id]),json!({"primary":true}));
        let calls=p.calls.borrow();
        let notification=calls.iter().find(|r|r[0]=="alert");
        assert_eq!(notification.is_some(),setting=="on");
        if let Some(v)=notification {
            assert_eq!(v[3],true);
            assert_eq!(v[4],"Dinner at six?");
        }
    }
}

// ---- Contacts tab, default inbox filter, notification opens thread, contacts AI default ----
fn chip_titles(screen: &V) -> Vec<(String, bool)> {
    all(screen, "chipbar")[0][1]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c[0] == "button")
        .map(|c| (s(&c[1]).to_owned(), c[3] == true))
        .collect()
}

#[test]
fn inbox_opens_on_contacts_tab_before_all_and_settings_can_change_the_default() {
    let mut phone = Phone::new();
    phone.names = json!({(ALICE): "Alice Smith"});
    phone.text(ALICE, "Lunch at noon?", 1000, "SMS", 0);
    phone.text(BOB, "Your code is 1234", 2000, "SMS", 2);
    let screen = phone.main(json!({}), json!({"receive": true}));
    let chips = chip_titles(&screen);
    assert_eq!(chips[0], ("Contacts".to_owned(), true), "{chips:?}");
    assert_eq!(chips[1].0, "All");
    let cards = all(&screen, "card");
    assert_eq!(cards.len(), 1, "Contacts shows only saved contacts");
    assert_eq!(cards[0][7][1], ALICE);

    // Tapping All shows everyone and sticks for this visit.
    let nav = phone.screen(json!(["toggleCat", "All"]), json!({}), json!({"receive": true}), json!({})).unwrap()["state"].clone();
    let all_screen = phone.main(nav.clone(), json!({"receive": true}));
    assert_eq!(all(&all_screen, "card").len(), 2);
    assert_eq!(chip_titles(&all_screen)[1], ("All".to_owned(), true));

    // Contacts again.
    let nav2 = phone.screen(json!(["toggleCat", "Contacts"]), nav, json!({"receive": true}), json!({})).unwrap()["state"].clone();
    assert_eq!(all(&phone.main(nav2, json!({"receive": true})), "card").len(), 1);

    // Settings: choose All as the default tab.
    let settings = phone.screen(json!(["settingsGroup", "Conversation list"]), json!({}), json!({}), json!({})).unwrap().to_string();
    assert!(settings.contains("Default inbox filter"), "{settings}");
    phone.screen(json!(["defaultInboxFilter"]), json!({}), json!({}), json!({"defaultInboxFilter": 1})).unwrap();
    let screen = phone.main(json!({}), json!({"receive": true, "defaultInboxFilter": "All"}));
    assert_eq!(all(&screen, "card").len(), 2, "default All shows everyone");
    assert_eq!(chip_titles(&screen)[1], ("All".to_owned(), true));
    let screen = phone.main(json!({}), json!({"receive": true, "defaultInboxFilter": "Notification"}));
    let cards = all(&screen, "card");
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0][7][1], BOB);
}

#[test]
fn tapping_a_message_notification_opens_the_conversation_thread() {
    let phone = Phone::new();
    let id = phone.text(ALICE, "Baby won't go to sleep", 1000, "SMS", 0);
    phone.text(ALICE, "Earlier text", 500, "SMS", 0);
    let opened = phone.screen(json!(["openNotice", id]), json!({}), json!({"receive": true}), json!({})).unwrap();
    assert_eq!(opened["state"]["thread"], ALICE, "{opened}");
    let view = opened["effects"].to_string();
    assert!(view.contains("quickSend"), "conversation with reply box: {view}");
    assert!(!view.contains("Correct category"), "not the message detail screen");
    assert!(phone.calls.borrow().iter().any(|c| c[0] == "mark" && c[1] == json!(id)), "opened message marked read");
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/android/Panel.java")).unwrap();
    assert!(src.contains("a(\"openNotice\",id)"), "notification tap routes to the thread");
}

#[test]
fn saved_contacts_get_no_ai_reply_unless_that_contact_or_all_contacts_is_turned_on() {
    let mut phone = Phone::new();
    phone.names = json!({(ALICE): "Alice Smith"});
    incoming(&phone, ALICE, "Are you free Friday?", 5000, "SMS");
    assert_eq!(queued(&phone, ALICE), 0, "saved contact gets no AI reply by default");
    incoming(&phone, BOB, "Unknown sender", 5100, "SMS");
    assert_eq!(queued(&phone, BOB), 1, "unknown numbers still follow the AI settings");

    // Turn this one contact on.
    phone.screen(json!(["aiContactSet", ALICE, "contacts", true]), json!({}), json!({}), json!({})).unwrap();
    incoming(&phone, ALICE, "Friday works?", 6000, "SMS");
    assert_eq!(queued(&phone, ALICE), 1, "contact switched on gets AI replies");

    // Optional all-contacts switch.
    let mut phone = Phone::new();
    phone.names = json!({(ALICE): "Alice Smith"});
    let ai = phone.screen(json!(["settingsGroup", "AI responses"]), json!({}), json!({}), json!({})).unwrap().to_string();
    assert!(ai.contains("[\"switch\",\"aiContactsAll\",\"Allow AI replies to all contacts\",false"), "{ai}");
    phone.screen(json!(["aiGlobalSet", "aiContactsAll"]), json!({}), json!({}), json!({"aiContactsAll": true})).unwrap();
    incoming(&phone, ALICE, "Hello", 7000, "SMS");
    assert_eq!(queued(&phone, ALICE), 1, "all contacts allowed");
    phone.screen(json!(["aiContactSet", ALICE, "contacts"]), json!({}), json!({}), json!({format!("aiFor:{}", &ALICE[2..]): false})).unwrap();
    incoming(&phone, ALICE, "Hello again", 8000, "SMS");
    assert_eq!(queued(&phone, ALICE), 0, "contact switched off stays off even when all contacts are allowed");
}

// ---- Saved contacts are labeled Contacts and never listed under General ----
fn card_labels(screen: &V) -> Vec<(String, String)> {
    all(screen, "card").iter().map(|c| (s(&c[7][1]).to_owned(), s(&c[2]).to_owned())).collect()
}
fn tap_tab(phone: &Phone, tab: &str) -> V {
    phone.screen(json!(["toggleCat", tab]), json!({}), json!({"receive": true}), json!({})).unwrap()["state"].clone()
}

#[test]
fn saved_contacts_read_contacts_and_general_holds_only_untagged_non_contacts() {
    let mut phone = Phone::new();
    phone.names = json!({(ALICE): "Alice Smith"});
    let alice = phone.text(ALICE, "Lunch at noon?", 1000, "SMS", 0); // saved contact, untagged
    phone.text(BOB, "Hey, is this Sam?", 2000, "SMS", 0); // non-contact, untagged
    phone.text("+18005550001", "Your package shipped", 3000, "SMS", 2); // Notification
    let prefs = json!({"receive": true});

    // Default Contacts tab: the saved contact is labeled Contacts.
    let contacts = card_labels(&phone.main(json!({}), prefs.clone()));
    assert_eq!(contacts, vec![(ALICE.to_owned(), "Contacts".to_owned())], "{contacts:?}");

    // All: everything, with the contact labeled Contacts and the stranger General.
    let all_cards = card_labels(&phone.main(tap_tab(&phone, "All"), prefs.clone()));
    assert_eq!(all_cards.len(), 3, "{all_cards:?}");
    assert!(all_cards.contains(&(ALICE.to_owned(), "Contacts".to_owned())), "{all_cards:?}");
    assert!(all_cards.contains(&(BOB.to_owned(), "General".to_owned())), "{all_cards:?}");
    assert!(!all_cards.iter().any(|(who, l)| l == "General" && who == ALICE), "{all_cards:?}");

    // General: only untagged non-contacts.
    let general = card_labels(&phone.main(tap_tab(&phone, "General"), prefs.clone()));
    assert_eq!(general, vec![(BOB.to_owned(), "General".to_owned())], "{general:?}");

    // General + Notification multi-select still leaves the saved contact out.
    let nav = phone.screen(json!(["toggleCat", "Notification"]), tap_tab(&phone, "General"), prefs.clone(), json!({})).unwrap()["state"].clone();
    let both = card_labels(&phone.main(nav, prefs.clone()));
    assert_eq!(both.len(), 2, "{both:?}");
    assert!(!both.iter().any(|(who, _)| who == ALICE), "{both:?}");

    // Message detail header for the saved contact reads Contacts.
    let detail = phone.screen(json!(["view", alice]), json!({}), prefs.clone(), json!({})).unwrap().to_string();
    assert!(detail.contains("Contacts  ·  "), "{detail}");
    assert!(!detail.contains("General  ·  "), "{detail}");
}

#[test]
fn a_saved_contact_recategorized_to_promotion_keeps_that_tag() {
    let mut phone = Phone::new();
    phone.names = json!({(ALICE): "Alice Smith"});
    phone.text(ALICE, "Sale at my shop", 1000, "SMS", 1);
    let cards = card_labels(&phone.main(tap_tab(&phone, "All"), json!({"receive": true})));
    assert_eq!(cards, vec![(ALICE.to_owned(), "Promotion".to_owned())], "{cards:?}");
    let contacts = card_labels(&phone.main(json!({}), json!({"receive": true})));
    assert_eq!(contacts.len(), 1, "still a saved contact under Contacts");
}

// ---- Chat UX fixes (1)-(4) ----

#[test]
fn notification_and_thread_open_scroll_to_newest_message() {
    let phone = Phone::new();
    let mut ids = vec![];
    for i in 1..=80 {
        ids.push(phone.text(ALICE, &format!("msg {i}"), i * 1000, "SMS", 0));
    }
    let newest_id = *ids.last().unwrap();

    // Tapping a notification for the newest message opens the thread at the bottom.
    let opened = phone.screen(json!(["openNotice", newest_id]), json!({}), json!({"receive": true}), json!({})).unwrap();
    assert_eq!(opened["state"]["thread"], ALICE);
    let effects = items(&opened["effects"]);
    let scroll_pos = effects.iter().position(|e| e[0] == "scrollBottom").expect("scrollBottom effect");
    let screen_pos = effects.iter().position(|e| e[0] == "screen").expect("screen effect");
    assert!(scroll_pos < screen_pos, "scrollBottom precedes screen draw: {effects:?}");
    let bubbles = all(&effects[screen_pos], "bubble");
    assert_eq!(bubbles.len(), 60, "default page of newest 60 messages");
    assert_eq!(bubbles.last().unwrap()[1], "msg 80", "newest message is at the bottom");
    assert!(phone.calls.borrow().iter().any(|c| c[0] == "mark" && c[1] == json!(newest_id)));

    // Tapping an older notification when >60 newer messages exist expands threadLimit so it is loaded.
    let older_id = ids[9]; // msg 10 -> 70 newer messages exist
    let older = phone.screen(json!(["openNotice", older_id]), json!({}), json!({"receive": true}), json!({})).unwrap();
    assert_eq!(older["state"]["threadLimit"], 120);
    let older_screen = items(&older["effects"]).iter().find(|e| e[0] == "screen").unwrap();
    let older_bubbles = all(older_screen, "bubble");
    assert_eq!(older_bubbles.len(), 80, "all 80 messages loaded including target");
    assert_eq!(older_bubbles.last().unwrap()[1], "msg 80");

    // Opening a group thread from a notification also scrolls to the bottom.
    phone.exec("INSERT INTO members VALUES(9,?),(9,?)", &json!([ALICE, BOB]));
    phone.exec("INSERT INTO messages(sender,body,category,stamp,source,reason,seen,thread) VALUES(?,'Group latest',0,99000,'MMS','Local',0,9)", &json!([ALICE]));
    let gid = phone.sql("SELECT max(id) FROM messages", &json!([]))[0][0].clone();
    let gopen = phone.screen(json!(["openNotice", gid]), json!({}), json!({"receive": true}), json!({})).unwrap();
    assert_eq!(gopen["state"]["thread"], "group:9");
    assert!(items(&gopen["effects"]).iter().any(|e| e[0] == "scrollBottom"));

    // Opening a thread normally from the conversation list emits scrollBottom before refresh.
    let normal = phone.screen(json!(["thread", ALICE, "SMS"]), json!({"page": "Inbox"}), json!({"receive": true}), json!({})).unwrap();
    let neffects = items(&normal["effects"]);
    assert_eq!(neffects[0], json!(["scrollBottom"]));
    assert_eq!(neffects[1], json!(["refresh"]));
    let view = phone.main(normal["state"].clone(), json!({"receive": true}));
    assert_eq!(all(&view, "bubble").last().unwrap()[1], "msg 80");

    // Android adapter guards against pre-layout double-draw resetting scroll to (0, 0).
    let panel = include_str!("../../android/Panel.java");
    assert!(panel.contains("case \"scrollBottom\":"), "Panel handles scrollBottom");
    assert!(panel.contains("boolean ready=same&&placed&&list.getChildCount()>0;"), "Panel guards pre-layout redraw");
    assert!(panel.contains("chooseScroll("), "Panel uses chooseScroll decision helper");
}

#[test]
fn active_chat_session_restores_across_app_switches_with_draft_and_back_exits() {
    let phone = Phone::new();
    for i in 1..=70 {
        phone.text(ALICE, &format!("chat {i}"), i * 1000, "SMS", 0);
    }
    // User enters thread from a search list, loads older history, selects a bubble, and types a draft.
    let open = phone
        .screen(json!(["thread", ALICE, "SMS"]), json!({"page": "Inbox", "search": "chat", "limit": 120}), json!({"receive": true}), json!({}))
        .unwrap();
    let loaded = phone.screen(json!(["more"]), open["state"].clone(), json!({"receive": true}), json!({})).unwrap();
    assert_eq!(loaded["state"]["threadLimit"], 120);
    let selected = phone.screen(json!(["select", 1]), loaded["state"].clone(), json!({"receive": true}), json!({})).unwrap();
    assert_eq!(selected["state"]["selected"], 1);
    phone.screen(json!(["saveDraft", ALICE, "On my way with pizza"]), selected["state"].clone(), json!({}), json!({})).unwrap();

    // Simulate process death / launcher switch back to Spam Denied with persisted session state.
    let persisted = selected["state"].to_string();
    let restored = phone.screen(json!(["restoreSession", persisted]), json!({}), json!({"receive": true}), json!({})).unwrap();
    assert_eq!(restored["state"]["thread"], ALICE, "active thread preserved");
    assert_eq!(restored["state"]["source"], "SMS");
    assert_eq!(restored["state"]["threadLimit"], 120, "loaded scroll history preserved");
    assert_eq!(restored["state"]["search"], "chat", "parent list search preserved");
    assert_eq!(restored["state"]["limit"], 120, "parent list scroll window preserved");
    assert_eq!(restored["state"]["selected"], "", "transient selection cleared on restore");
    assert!(!items(&restored["effects"]).iter().any(|e| e[0] == "scrollBottom"), "restoreSession does not reset scroll position");

    // Rendering main with the restored state keeps the conversation open and preserves the draft.
    let screen = phone.main(restored["state"].clone(), json!({"receive": true}));
    assert_eq!(all(&screen, "bubble").len(), 70);
    let editor = all(&screen[4], "composer")[0];
    assert_eq!(editor[7], "On my way with pizza", "unsent draft preserved");

    // Explicit Back navigation still exits the chat back to the list and clears thread state.
    let back = phone.screen(json!(["back"]), restored["state"].clone(), json!({"receive": true}), json!({})).unwrap();
    assert_eq!(back["state"]["thread"], "");
    assert_eq!(back["state"]["search"], "chat");
    assert_eq!(back["state"]["limit"], 120);

    // Restoring a state after explicit Back stays on the conversation list.
    let after_back = phone.screen(json!(["restoreSession", back["state"].to_string()]), json!({}), json!({"receive": true}), json!({})).unwrap();
    assert_eq!(s(&after_back["state"]["thread"]), "");
    let invalid = phone.screen(json!(["restoreSession", "not-json"]), json!({}), json!({"receive": true}), json!({})).unwrap();
    assert_eq!(s(&invalid["state"]["thread"]), "");

    // Android adapter persists navigation, scroll position and draft across lifecycle callbacks.
    let panel = include_str!("../../android/Panel.java");
    assert!(panel.contains("persistActiveSession()"));
    assert!(panel.contains("restorePersistedSession("));
    assert!(panel.contains("encodeScrolls(scrolls)"));
    assert!(panel.contains("protected void onStop()"));
    assert!(panel.contains("protected void onNewIntent("));
    let manifest = include_str!("../../AndroidManifest.xml");
    assert!(manifest.contains("android:name=\".Notice\" android:exported=\"false\" android:windowSoftInputMode=\"adjustResize\""));
}

#[test]
fn picture_bubble_opens_directly_on_one_tap_without_view_full_message_prompt() {
    let phone = Phone::new();
    let img1 = phone.text(ALICE, "MMS attachment received", 1000, "MMS", 0);
    phone.exec("INSERT INTO attachments(message_id,name,mime,path,text,stamp) VALUES(?,'sunset.jpg','image/jpeg','1000.1','',1000)", &json!([img1]));
    let img2 = phone.text(ALICE, "Check this out", 2000, "Sent", 0);
    phone.exec("INSERT INTO attachments(message_id,name,mime,path,text,stamp) VALUES(?,'photo.heic','application/octet-stream','2000.heic','',2000)", &json!([img2]));

    let screen = phone.main(json!({"thread": ALICE, "source": "SMS"}), json!({"receive": true}));
    let bubbles = all(&screen, "bubble");
    assert_eq!(bubbles.len(), 2);

    for (idx, (expected_path, expected_mime)) in [("1000.1", "image/jpeg"), ("2000.heic", "application/octet-stream")].iter().enumerate() {
        let b = bubbles[idx];
        assert!(b[13].is_null(), "picture bubble has no View full message prompt: {b}");
        assert!(!b.to_string().contains("View full message"), "no View full message text on picture bubble: {b}");
        let att = &b[9][0];
        assert_eq!(att["kind"], "image", "{att}");
        assert_eq!(att["tap"], json!(["openAttachment", expected_path, expected_mime]));

        // One tap opens directly with zero intermediate popup/subscreen.
        let tapped = phone.screen(att["tap"].clone(), json!({"thread": ALICE}), json!({}), json!({})).unwrap();
        assert!(items(&tapped["effects"]).is_empty(), "no intermediate subscreen/popup on picture tap: {tapped}");
        assert!(phone.calls.borrow().contains(&json!(["openAttachment", expected_path, expected_mime])));
    }

    // Android adapter enlarges pictures directly without chooser or redundant "Open image" button.
    let panel = include_str!("../../android/Panel.java");
    assert!(panel.contains("showImageViewer("), "Panel has direct full-screen image viewer");
    assert!(!panel.contains("Intent.createChooser"), "Panel never shows an intermediate attachment chooser");
    assert!(!panel.contains("Open image - "), "no redundant Open image button below pictures");
    assert!(!include_str!("../../android/Platform.java").contains("Intent.createChooser"), "Platform routes media directly");
}

#[test]
fn video_bubble_opens_and_autoplays_on_one_tap_and_repeats_cleanly() {
    let phone = Phone::new();
    let v1 = phone.text(ALICE, "MMS attachment received", 1000, "MMS", 0);
    phone.exec("INSERT INTO attachments(message_id,name,mime,path,text,stamp) VALUES(?,'clip.mp4','video/mp4','1000.1','',1000)", &json!([v1]));
    let v2 = phone.text(ALICE, "Watch this", 2000, "MMS", 0);
    phone.exec("INSERT INTO attachments(message_id,name,mime,path,text,stamp) VALUES(?,'carrier.3gp','video/3gpp','2000.1','',2000)", &json!([v2]));
    let v3 = phone.text(ALICE, "", 3000, "Sent", 0);
    phone.exec("INSERT INTO attachments(message_id,name,mime,path,text,stamp) VALUES(?,'movie.mov','application/octet-stream','3000.mov','',3000)", &json!([v3]));

    let screen = phone.main(json!({"thread": ALICE, "source": "SMS"}), json!({"receive": true}));
    let bubbles = all(&screen, "bubble");
    assert_eq!(bubbles.len(), 3);

    for (idx, (path, mime)) in [("1000.1", "video/mp4"), ("2000.1", "video/3gpp"), ("3000.mov", "application/octet-stream")].iter().enumerate() {
        let b = bubbles[idx];
        assert!(b[13].is_null(), "video bubble has no View full message prompt: {b}");
        let att = &b[9][0];
        assert_eq!(att["kind"], "video", "{att}");
        assert_eq!(att["tap"], json!(["openAttachment", path, mime]));

        // Tap once and tap again later: both immediately trigger direct open with zero intermediate submenu.
        for attempt in 0..2 {
            let before = phone.calls.borrow().len();
            let tapped = phone.screen(att["tap"].clone(), json!({"thread": ALICE}), json!({}), json!({})).unwrap();
            assert!(items(&tapped["effects"]).is_empty(), "attempt {attempt}: no intermediate submenu/popup: {tapped}");
            assert_eq!(phone.calls.borrow()[before], json!(["openAttachment", path, mime]));
        }
    }

    // Android adapter opens a full-screen VideoView and starts playback immediately on every tap.
    let panel = include_str!("../../android/Panel.java");
    assert!(panel.contains("showVideoPlayer("), "Panel has direct video player");
    assert!(panel.contains("vv.setOnPreparedListener(") && panel.contains("vv.seekTo(0);") && panel.contains("vv.start();"), "video autoplays from start");
    assert!(panel.contains("vv.stopPlayback()"), "video releases playback cleanly so repeat taps autoplay");
    let media_files = include_str!("../../android/MediaFiles.java");
    for ext in ["mp4", "3gp", "webm", "mov", "mkv", "heic"] {
        assert!(media_files.contains(ext), "MediaFiles supports {ext}");
    }
}
