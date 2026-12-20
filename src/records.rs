//! Portable inbox schema, migrations and stream formats. Storage handles,
//! document pickers and authenticated encryption stay on the platform.
use crate::{json, s, Rule, CATS, V};

pub(super) fn schema(v: &V) -> V {
    let version = v["version"].as_u64().unwrap_or_default();
    let mut sql=vec![
 "CREATE TABLE IF NOT EXISTS local_sms(message_id INTEGER PRIMARY KEY,subscription INTEGER)",
 "CREATE TABLE IF NOT EXISTS messages(id INTEGER PRIMARY KEY,sender TEXT,body TEXT,category INTEGER,stamp INTEGER,source TEXT,reason TEXT,seen INTEGER DEFAULT 0,archived INTEGER DEFAULT 0,UNIQUE(sender,body,stamp,source))",
 "CREATE INDEX IF NOT EXISTS dates ON messages(stamp DESC)",
 "CREATE TABLE IF NOT EXISTS decisions(message_id INTEGER PRIMARY KEY,past INTEGER,intent TEXT,pending INTEGER)",
 "CREATE TABLE IF NOT EXISTS rules(id INTEGER PRIMARY KEY,kind TEXT,value TEXT,category INTEGER,UNIQUE(kind,value))"];
    if version < 2 {
        sql.push("ALTER TABLE rules ADD COLUMN enabled INTEGER NOT NULL DEFAULT 1");
        // Original paired presets were inserted before any editable records.
        // Edited rows have different IDs and must stay active.
        if v["presets"] == true {
            sql.push(
                "UPDATE rules SET kind='PresetArchive',enabled=0 WHERE kind='Area' \
 AND EXISTS (SELECT 1 FROM rules AS pair WHERE pair.kind='Calls' AND pair.value=rules.value \
 AND pair.id=rules.id+1 AND ((rules.id=1 AND rules.category=4 AND pair.category=2) OR \
 (rules.id=3 AND rules.category=1 AND pair.category=1)))",
            );
        }
    }
    if version < 3 {
        sql.extend([
            "ALTER TABLE decisions ADD COLUMN due INTEGER DEFAULT 0",
            "ALTER TABLE decisions ADD COLUMN tries INTEGER DEFAULT 0",
            "ALTER TABLE decisions ADD COLUMN detail TEXT DEFAULT ''",
            "ALTER TABLE decisions ADD COLUMN peer TEXT DEFAULT ''",
            "ALTER TABLE decisions ADD COLUMN route TEXT DEFAULT ''",
            "CREATE INDEX IF NOT EXISTS queued ON decisions(pending,due)",
        ]);
    }
    if version < 5 {
        sql.push("ALTER TABLE decisions ADD COLUMN protected INTEGER NOT NULL DEFAULT 0");
    }
    // Android's thread_id is the canonical conversation; 0 means not known yet.
    if version < 6 {
        sql.push("ALTER TABLE messages ADD COLUMN thread INTEGER NOT NULL DEFAULT 0");
    }
    sql.extend([
    "CREATE TABLE IF NOT EXISTS delivery(id INTEGER PRIMARY KEY,deadline INTEGER NOT NULL)",
    "CREATE TABLE IF NOT EXISTS thread_settings(phone TEXT,key TEXT,value TEXT,PRIMARY KEY(phone,key)) WITHOUT ROWID",
    "CREATE TABLE IF NOT EXISTS conversations(phone TEXT PRIMARY KEY,ai_takeover_mode TEXT DEFAULT 'OFF',ai_persona_prompt TEXT DEFAULT '',route TEXT DEFAULT '',streak INTEGER DEFAULT 0,last_auto INTEGER DEFAULT 0,draft TEXT DEFAULT '',generation INTEGER DEFAULT 0)",
    "CREATE TABLE IF NOT EXISTS replies(phone TEXT PRIMARY KEY,id INTEGER,due INTEGER,generation INTEGER,response TEXT DEFAULT '')",
    "CREATE TABLE IF NOT EXISTS feeds(url TEXT PRIMARY KEY,updated INTEGER DEFAULT 0,n INTEGER DEFAULT 0,status TEXT DEFAULT '')",
    "CREATE TABLE IF NOT EXISTS reputation(phone TEXT,url TEXT,PRIMARY KEY(phone,url)) WITHOUT ROWID",
    "CREATE TABLE IF NOT EXISTS prefixes(value TEXT PRIMARY KEY,action INTEGER)",
    "CREATE INDEX IF NOT EXISTS thread_lookup ON messages(sender,source,stamp)",
    "CREATE TABLE IF NOT EXISTS media(stamp INTEGER PRIMARY KEY,pdu BLOB,subscription INTEGER)",
    "CREATE INDEX IF NOT EXISTS by_thread ON messages(thread,stamp)",
    "CREATE TABLE IF NOT EXISTS members(thread INTEGER,number TEXT,PRIMARY KEY(thread,number)) WITHOUT ROWID",
    ]);
    // v7: the automation engine. Additive tables only; nothing is dropped.
    sql.extend(crate::engine::store::SCHEMA);
    // v8: full messaging parity (starred, delivery reports, attachments text, thread meta, scheduled sends).
    if version < 8 {
        sql.push("ALTER TABLE messages ADD COLUMN starred INTEGER NOT NULL DEFAULT 0");
        sql.push("ALTER TABLE messages ADD COLUMN delivered INTEGER NOT NULL DEFAULT 0");
    }
    sql.extend([
        "CREATE TABLE IF NOT EXISTS attachments(id INTEGER PRIMARY KEY AUTOINCREMENT,message_id INTEGER NOT NULL,name TEXT NOT NULL DEFAULT '',mime TEXT NOT NULL DEFAULT '',path TEXT NOT NULL DEFAULT '',text TEXT NOT NULL DEFAULT '',stamp INTEGER NOT NULL DEFAULT 0)",
        "CREATE INDEX IF NOT EXISTS attachments_msg ON attachments(message_id)",
        "CREATE TABLE IF NOT EXISTS thread_meta(thread_key TEXT PRIMARY KEY,pinned INTEGER NOT NULL DEFAULT 0,archived INTEGER NOT NULL DEFAULT 0,muted INTEGER NOT NULL DEFAULT 0,unread_mark INTEGER NOT NULL DEFAULT 0,custom_name TEXT NOT NULL DEFAULT '')",
        "CREATE TABLE IF NOT EXISTS scheduled_sends(id INTEGER PRIMARY KEY AUTOINCREMENT,phone TEXT NOT NULL,thread INTEGER NOT NULL DEFAULT 0,body TEXT NOT NULL,due INTEGER NOT NULL,sub INTEGER NOT NULL DEFAULT -1,status TEXT NOT NULL DEFAULT 'pending',created INTEGER NOT NULL)",
        "CREATE INDEX IF NOT EXISTS sched_due ON scheduled_sends(status,due)",
    ]);
    if version < 9 {
        sql.push("ALTER TABLE scheduled_sends ADD COLUMN error TEXT NOT NULL DEFAULT ''");
    }
    sql.extend([
        "CREATE INDEX IF NOT EXISTS messages_inbox ON messages(archived,category,source,stamp DESC,id DESC)",
        "CREATE INDEX IF NOT EXISTS messages_sender_stamp ON messages(sender,stamp DESC,id DESC)",
        "CREATE INDEX IF NOT EXISTS members_thread ON members(thread)",
    ]);
    // AI replies by contact: one exclusion store and the global AI switches. Additive only.
    sql.extend([
        "CREATE TABLE IF NOT EXISTS ai_exclusions(phone TEXT PRIMARY KEY,shown TEXT NOT NULL DEFAULT '',label TEXT NOT NULL DEFAULT '',stamp INTEGER NOT NULL DEFAULT 0) WITHOUT ROWID",
        "CREATE TABLE IF NOT EXISTS ai_state(key TEXT PRIMARY KEY,value TEXT NOT NULL) WITHOUT ROWID",
    ]);
    // 0.01.016: upgrades keep the old behavior exactly. Before 0.01.015 the AI replied
    // only in conversations whose own mode was Auto-reply or Draft only. So on an upgrade
    // every other conversation and sender is excluded, new numbers are not answered
    // unless turned on, and unknown-number replies start off. Runs once (version < 12)
    // and is safe to repeat: it re-derives from the stored per-thread modes, which
    // 0.01.015 never changed, so a phone that already ran the 0.01.015 migration is repaired.
    sql.push("CREATE TABLE IF NOT EXISTS ai_allowed(phone TEXT PRIMARY KEY) WITHOUT ROWID");
    if version > 0 && version < 12 {
        sql.push("DELETE FROM ai_allowed");
        sql.push("INSERT OR IGNORE INTO ai_allowed(phone) SELECT DISTINCT CASE  WHEN length(replace(replace(replace(replace(replace(replace(phone,'+',''),'-',''),' ',''),'(',''),')',''),'.',''))=11  AND substr(replace(replace(replace(replace(replace(replace(phone,'+',''),'-',''),' ',''),'(',''),')',''),'.',''),1,1)='1'  THEN substr(replace(replace(replace(replace(replace(replace(phone,'+',''),'-',''),' ',''),'(',''),')',''),'.',''),2)  WHEN phone GLOB '+*' THEN substr(replace(replace(replace(replace(replace(replace(phone,'+',''),'-',''),' ',''),'(',''),')',''),'.',''),1)  WHEN replace(replace(replace(replace(replace(replace(replace(phone,'+',''),'-',''),' ',''),'(',''),')',''),'.',''),'1','')<>'' AND replace(replace(replace(replace(replace(replace(phone,'+',''),'-',''),' ',''),'(',''),')',''),'.','') NOT GLOB '*[^0-9]*' THEN replace(replace(replace(replace(replace(replace(phone,'+',''),'-',''),' ',''),'(',''),')',''),'.','') ELSE phone END FROM conversations WHERE ai_takeover_mode IN ('AUTO_REPLY','DRAFT_ONLY')");
        sql.push("INSERT OR IGNORE INTO ai_exclusions(phone,shown,label,stamp) SELECT DISTINCT CASE  WHEN length(replace(replace(replace(replace(replace(replace(phone,'+',''),'-',''),' ',''),'(',''),')',''),'.',''))=11  AND substr(replace(replace(replace(replace(replace(replace(phone,'+',''),'-',''),' ',''),'(',''),')',''),'.',''),1,1)='1'  THEN substr(replace(replace(replace(replace(replace(replace(phone,'+',''),'-',''),' ',''),'(',''),')',''),'.',''),2)  WHEN phone GLOB '+*' THEN substr(replace(replace(replace(replace(replace(replace(phone,'+',''),'-',''),' ',''),'(',''),')',''),'.',''),1)  WHEN replace(replace(replace(replace(replace(replace(replace(phone,'+',''),'-',''),' ',''),'(',''),')',''),'.',''),'1','')<>'' AND replace(replace(replace(replace(replace(replace(phone,'+',''),'-',''),' ',''),'(',''),')',''),'.','') NOT GLOB '*[^0-9]*' THEN replace(replace(replace(replace(replace(replace(phone,'+',''),'-',''),' ',''),'(',''),')',''),'.','') ELSE phone END, phone, '', 0 FROM conversations WHERE ai_takeover_mode NOT IN ('AUTO_REPLY','DRAFT_ONLY')");
        sql.push("INSERT OR IGNORE INTO ai_exclusions(phone,shown,label,stamp) SELECT DISTINCT CASE  WHEN length(replace(replace(replace(replace(replace(replace(sender,'+',''),'-',''),' ',''),'(',''),')',''),'.',''))=11  AND substr(replace(replace(replace(replace(replace(replace(sender,'+',''),'-',''),' ',''),'(',''),')',''),'.',''),1,1)='1'  THEN substr(replace(replace(replace(replace(replace(replace(sender,'+',''),'-',''),' ',''),'(',''),')',''),'.',''),2)  WHEN sender GLOB '+*' THEN substr(replace(replace(replace(replace(replace(replace(sender,'+',''),'-',''),' ',''),'(',''),')',''),'.',''),1)  WHEN replace(replace(replace(replace(replace(replace(replace(sender,'+',''),'-',''),' ',''),'(',''),')',''),'.',''),'1','')<>'' AND replace(replace(replace(replace(replace(replace(sender,'+',''),'-',''),' ',''),'(',''),')',''),'.','') NOT GLOB '*[^0-9]*' THEN replace(replace(replace(replace(replace(replace(sender,'+',''),'-',''),' ',''),'(',''),')',''),'.','') ELSE sender END, sender, '', 0 FROM messages WHERE sender IS NOT NULL AND sender<>''");
        sql.push("DELETE FROM ai_exclusions WHERE phone IN (SELECT phone FROM ai_allowed)");
        sql.push("INSERT OR REPLACE INTO ai_state(key,value) VALUES('aiReplies','on')");
        sql.push("INSERT OR REPLACE INTO ai_state(key,value) VALUES('aiUnknown','off')");
        sql.push("INSERT OR REPLACE INTO ai_state(key,value) VALUES('aiNewNumbers','off')");
        sql.push("INSERT OR REPLACE INTO ai_state(key,value) VALUES('aiMigrated','1')");
    }
    sql.extend([
        "CREATE TABLE IF NOT EXISTS ai_activity(mid INTEGER PRIMARY KEY)",
        "CREATE TRIGGER IF NOT EXISTS ai_cleanup AFTER DELETE ON messages BEGIN DELETE FROM ai_activity WHERE mid=old.id; END",
        "CREATE TABLE IF NOT EXISTS company_labels(case_id INTEGER PRIMARY KEY,label TEXT NOT NULL)",
        "CREATE TABLE IF NOT EXISTS kw_rules(id INTEGER PRIMARY KEY, config TEXT NOT NULL)",
        "CREATE TABLE IF NOT EXISTS kw_cases(id INTEGER PRIMARY KEY AUTOINCREMENT, first_mid INTEGER UNIQUE,phone TEXT,rule INTEGER,title TEXT,term TEXT,started INTEGER,expires INTEGER,state TEXT DEFAULT 'Active')",
        "CREATE TRIGGER IF NOT EXISTS company_cleanup AFTER DELETE ON kw_cases BEGIN DELETE FROM company_labels WHERE case_id=old.id; END",
        "CREATE VIEW IF NOT EXISTS ai_inbox AS SELECT phone FROM kw_cases UNION SELECT phone FROM replies UNION SELECT phone FROM conversations WHERE ai_takeover_mode IN ('DRAFT_ONLY','AUTO_REPLY') UNION SELECT sender FROM messages WHERE id IN (SELECT mid FROM ai_activity)",
        "CREATE INDEX IF NOT EXISTS kw_sender ON kw_cases(phone,expires)",
        "CREATE TABLE IF NOT EXISTS kw_events(mid INTEGER PRIMARY KEY,case_id INTEGER NOT NULL)",
        "CREATE INDEX IF NOT EXISTS kw_history ON kw_events(case_id,mid)",
        "CREATE TRIGGER IF NOT EXISTS kw_cleanup AFTER DELETE ON messages BEGIN UPDATE kw_cases SET first_mid=NULL WHERE first_mid=old.id; DELETE FROM kw_events WHERE mid=old.id; DELETE FROM kw_cases WHERE first_mid IS NULL AND NOT EXISTS(SELECT 1 FROM kw_events WHERE case_id=kw_cases.id); END",
    ]);
    if version < 13 {
        sql.push("ALTER TABLE replies ADD COLUMN attempts INTEGER NOT NULL DEFAULT 0");
    }
    json!({"version":version.max(13),"statements":sql})
}

fn settings(p: &V) -> V {
    let mut result = json!({});
    for key in [
        "hub",
        "attack",
        "archive",
        "group",
        "mute",
        "dismiss",
        "alert0",
        "alert1",
        "alert2",
        "alert3",
        "alert4",
        "banner0", "banner1", "banner2", "banner3", "banner4",
        "auto",
        "strictArea",
        "localJunk",
        "deliveryReports",
    ] {
        if p[key].is_boolean() {
            result[key] = p[key].clone();
        }
    }
    if p["filterOptions"].is_object() {
        result["filterOptions"] = p["filterOptions"].clone();
    }
    result
}

pub(super) fn header(v: &V) -> Result<V, String> {
    let prefs = settings(&v["preferences"]);
    let rules = &v["rules"];
    match v["kind"].as_i64() {
        Some(1) => Ok(json!(
            "sender,body,category,time_ms,source,reason,read,archived\r\n"
        )),
        Some(2) => Ok(json!(format!(
            "{}\n",
            json!({"version":2,"rules":rules,"preferences":prefs,"prefixes":v["prefixes"],"automations":automations(&v["automations"])})
        ))),
        Some(3) => Ok(json!(serde_json::to_string_pretty(
            &json!({"format":1,"settings":prefs,"rules":rules,
 "threads":v["threads"],"records":v["records"]})
        )
        .map_err(|e| e.to_string())?)),
        _ => Err("Unknown export format".into()),
    }
}

pub(super) fn restore(v: &V) -> Result<V, String> {
    let header = &v["header"];
    let legacy = header["version"] == 1;
    if !legacy && header["version"] != 2 {
        return Err("Unsupported backup version".into());
    }
    let mut rules = vec![];
    let saved = header["rules"].as_array().ok_or("Backup has no rules")?;
    for rule in saved {
        if rule[0] == "Calls" {
            continue;
        }
        Rule::parse(rule)?;
        let enabled = if legacy {
            rule[0] != "Area"
        } else {
            match rule[3].as_u64() {
                Some(0) => false,
                Some(1) => true,
                _ => return Err("Invalid rule state".into()),
            }
        };
        rules.push(json!([
            rule[0],
            rule[1],
            rule[2],
            i32::from(enabled),
            legacy && rule[0] == "Area"
        ]));
    }
    let mut prefixes = vec![];
    for row in header["prefixes"].as_array().into_iter().flatten() {
        let x = s(&row[0]);
        if !(3..=10).contains(&x.len())
            || !x.bytes().all(|b| b.is_ascii_digit())
            || x.as_bytes()[0] < b'2'
            || row[1].as_u64().unwrap_or(3) > 2
        {
            return Err("Invalid phone prefix".into());
        }
        prefixes.push(row);
    }
    Ok(json!({"preferences":settings(&header["preferences"]),"rules":rules,"prefixes":prefixes,"automations":automations(&header["automations"])}))
}

/// B9: automations travel in the encrypted backup without credentials; invalid flows are dropped.
fn automations(a: &V) -> V {
    use crate::engine::{flow, store::scrub};
    if !a.is_object() {
        return json!({});
    }
    let mut out = json!({});
    let mut flows = vec![];
    for r in a["flows"].as_array().into_iter().flatten() {
        let Ok(mut body) = serde_json::from_str::<V>(s(&r[4])) else { continue };
        scrub(&mut body);
        let mut whole = body.clone();
        whole["name"] = r[1].clone();
        if s(&r[0]).is_empty() || !flow::validate(&whole).is_empty() {
            continue;
        }
        flows.push(json!([r[0], r[1], r[2], r[3], body.to_string()]));
    }
    out["flows"] = json!(flows);
    for k in ["library", "kb", "lists", "consent"] {
        let mut rows = a[k].clone();
        scrub(&mut rows);
        out[k] = if rows.is_array() { rows } else { json!([]) };
    }
    let mut e = serde_json::from_str::<V>(s(&a["engine"])).unwrap_or_else(|_| json!({}));
    scrub(&mut e);
    out["engine"] = json!(e.to_string());
    out
}

fn quote(text: &str) -> String {
    let prefix = if text.trim_start().starts_with(['=', '+', '-', '@']) {
        "'"
    } else {
        ""
    };
    format!("\"{prefix}{}\"", text.replace('"', "\"\""))
}

pub(super) fn rows(v: &V) -> Result<V, String> {
    let mut out = String::new();
    for row in v["rows"].as_array().ok_or("Missing export rows")? {
        let fields = row.as_array().ok_or("Invalid export row")?;
        let cat = row[2]
            .as_u64()
            .and_then(|n| CATS.get(n as usize))
            .ok_or("Invalid category")?;
        if fields.len() != 9 {
            return Err("Invalid export row".into());
        }
        if v["kind"] == 2 {
            out.push_str(&row.to_string());
            out.push('\n');
            continue;
        }
        if v["kind"] != 1 {
            return Err("Unknown export format".into());
        }
        for (i, x) in fields[..8].iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            if i == 2 {
                out.push_str(&quote(cat));
            } else if x.is_string() {
                out.push_str(&quote(s(x)));
            } else {
                out.push_str(&quote(&x.to_string()));
            }
        }
        out.push_str("\r\n");
    }
    Ok(json!(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn backups_carry_automations_without_credentials() {
        let good = json!({"nodes":[{"id":"m","type":"Match","match":{"mode":"any"},"next":"r"},{"id":"r","type":"Reply","texts":["Hi"],"apiToken":"hunter2"}]}).to_string();
        let bad = json!({"nodes":[{"id":"a","type":"Teleport"}]}).to_string();
        let q = json!({"kind":2,"rules":[],"preferences":{},"automations":{"flows":[["f1","Hi",1,1,good],["f2","Bad",1,1,bad]],"library":[["Hours","9 to 5",""]],"kb":[],"lists":[["vip","+1"]],"consent":[["+2","out","STOP",5]],"engine":"{\"owners\":[\"+1\"],\"secretKey\":\"x\"}"}});
        let text = header(&q).unwrap();
        assert!(!s(&text).contains("hunter2") && !s(&text).contains("secretKey"));
        let h: V = serde_json::from_str(s(&text)).unwrap();
        let saved = restore(&json!({"header":h})).unwrap();
        let a = &saved["automations"];
        assert_eq!(a["flows"].as_array().unwrap().len(), 1);
        assert_eq!(a["flows"][0][1], "Hi");
        assert_eq!(a["consent"][0][1], "out");
        assert_eq!(a["engine"], "{\"owners\":[\"+1\"]}");
        let old = restore(&json!({"header":{"version":2,"rules":[],"preferences":{}}})).unwrap();
        assert_eq!(old["automations"], json!({}), "older backups restore without automations");
    }
    #[test]
    fn backups_exclude_connection_details_and_keep_switches() {
        let q = json!({"kind":2,"rules":[["Keyword","trees",4,0]],"preferences":{"group":true,"keyServer":"private","serverUrl":"private","routeId":"private","filterOptions":{"areas":false}}});
        let text = header(&q).unwrap();
        assert!(!s(&text).contains("private"));
        let h: V = serde_json::from_str(s(&text)).unwrap();
        let saved = restore(&json!({"header":h})).unwrap();
        assert_eq!(
            saved["preferences"],
            json!({"group":true,"filterOptions":{"areas":false}})
        );
        assert_eq!(saved["rules"][0][3], 0);
    }
    #[test]
    fn old_area_rules_are_restored_paused_and_do_not_replace_personal_rules() {
        let old =
            restore(&json!({"header":{"version":1,"rules":[["Area","416",4],["Calls","416",1]]}}))
                .unwrap();
        assert_eq!(old["rules"], json!([["Area", "416", 4, 0, true]]));
    }
    #[test]
    fn csv_protects_formulas_and_uses_category_names() {
        let row = json!([
            " +45",
            "=HYPERLINK(\"demo\")",
            2,
            123,
            "SMS",
            "line\nnext",
            1,
            0,
            1
        ]);
        let result = rows(&json!({"kind":1,"rows":[row]})).unwrap();
        assert_eq!(s(&result),"\"' +45\",\"'=HYPERLINK(\"\"demo\"\")\",\"Notification\",\"123\",\"SMS\",\"line\nnext\",\"1\",\"0\"\r\n");
        let backup = rows(&json!({"kind":2,"rows":[row]})).unwrap();
        assert_eq!(serde_json::from_str::<V>(s(&backup)).unwrap(), row);
    }
}
