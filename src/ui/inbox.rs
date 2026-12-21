use super::*;
const COLUMNS: &str = "sender,body,category,stamp,source,reason,seen,archived,id";
const SOURCE: &str = "CASE WHEN source IN ('Sent','MMS') THEN 'SMS' ELSE source END";
const PAGE: i64 = 60;
// Android group threads (more than one member) are their own conversation. A one-to-one
// thread is its number, so texts, MMS and chat messages joined to that thread share it.
const GROUPS: &str = "(SELECT thread FROM members GROUP BY thread HAVING count(*)>1)";
/// Rows from saved contacts (or group threads with a saved member); takes two JSON-list args.
const CONTACT_ROWS: &str = "(sender IN (SELECT value FROM json_each(?)) OR (thread > 0 AND thread IN (SELECT value FROM json_each(?))))";
const KEY: &str = "CASE WHEN thread IN (SELECT thread FROM members GROUP BY thread HAVING count(*)>1) THEN 't'||thread ELSE sender||'|'||(CASE WHEN thread>0 OR source IN ('SMS','Sent','MMS') THEN 'SMS' ELSE source END) END";

/// The app a chat notification came from, as people call it.
pub(super) fn app_name(package: &str) -> String {
    match package {
        "com.whatsapp" | "com.whatsapp.w4b" => "WhatsApp".into(),
        "org.telegram.messenger" => "Telegram".into(),
        "com.facebook.orca" => "Messenger".into(),
        "org.thoughtcrime.securesms" => "Signal".into(),
        "com.instagram.android" => "Instagram".into(),
        "com.discord" => "Discord".into(),
        "com.Slack" => "Slack".into(),
        other => {
            let last = other.rsplit('.').next().unwrap_or(other);
            let mut c = last.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
        }
    }
}

/// Inbox filter tabs the user can pick as the default in Settings.
pub(super) const INBOX_DEFAULTS: [&str; 5] = ["Contacts", "All", "General", "Notification", "Promotion"];

/// Until the user taps a filter tab, the Inbox shows the default tab from Settings
/// (Contacts unless changed).
fn apply_default_filter(nav: &mut V, p: &V) {
    if nav["filterChosen"] == true {
        return;
    }
    if !s(&nav["filter"]).is_empty() || !active_cats(nav).is_empty() {
        return;
    }
    if !matches!(s(&nav["page"]), "" | "Inbox") {
        return;
    }
    // Search from the top level still covers every conversation, like mail apps.
    if !s(&nav["search"]).is_empty() {
        return;
    }
    if !s(&nav["searchFilter"]).is_empty() {
        return;
    }
    let d = s(&p["defaultInboxFilter"]);
    let d = if INBOX_DEFAULTS.contains(&d) { d } else { "Contacts" };
    nav["filter"] = json!(if d == "All" { "" } else { d });
    if d == "Contacts" || d == "All" {
        nav["filters"] = json!([]);
    }
}

fn active_cats(nav: &V) -> Vec<String> {
    items(&nav["filters"])
        .iter()
        .filter_map(|v| v.as_str().map(String::from))
        .filter(|c| CATS.iter().take(4).any(|x| x == c))
        .collect()
}

fn json_list(s: &str) -> Vec<V> {
    serde_json::from_str::<V>(s).map(|v| items(&v).to_vec()).unwrap_or_default()
}

fn contact_row(sender: &str, tid: i64, contacts: &(String, String)) -> bool {
    json_list(&contacts.0).iter().any(|x| s(x) == sender)
        || (tid > 0 && json_list(&contacts.1).iter().any(|x| num(x) == tid))
}

/// Category badge text: a saved contact's General (untagged) message reads "Contacts".
fn category_label(category: &V, contact: bool) -> String {
    if contact && num(category) == 0 {
        "Contacts".to_owned()
    } else {
        cat(category).to_owned()
    }
}

fn selection(nav: &V, p: &V, named: &V, has_delivery: bool, contacts: &(String, String)) -> (String, Vec<String>) {
    let page = s(&nav["page"]);
    let search = s(&nav["search"]);
    let cats = active_cats(nav);
    // Search from the top level covers every folder and category, like mail apps.
    let everywhere = !search.is_empty() && matches!(page, "" | "Inbox") && s(&nav["filter"]).is_empty() && cats.is_empty();
    let mut sql = if everywhere {
        " FROM messages WHERE 1".to_owned()
    } else {
        format!(" FROM messages WHERE archived={}", u8::from(page == "Archive"))
    };
    if has_delivery {
        sql.push_str(" AND id NOT IN (SELECT id FROM delivery)");
    }
    let mut args = vec![];
    match page {
        _ if everywhere => (),
        "AI" => sql.push_str(" AND source IN ('SMS','MMS','Sent') AND thread NOT IN (SELECT thread FROM members GROUP BY thread HAVING count(*)>1) AND sender IN (SELECT phone FROM ai_inbox)"),
        "" | "Inbox" if cats.is_empty() && s(&nav["filter"]).is_empty() => sql.push_str(" AND category!=4 AND id NOT IN (SELECT mid FROM kw_events WHERE case_id>0 UNION SELECT mid FROM ai_activity)"),
        "Junk" => sql.push_str(" AND category=4"),
        "Archive" => (),
        _ => sql.push_str(" AND category!=4"),
    }
    if page=="AI" {
        // The AI inbox is independent of the chat hub source filter.
    } else if !flag(&p["hub"]) || p["source"] == "SMS" {
        sql.push_str(" AND source IN ('SMS','MMS','Sent')");
    } else if p["source"] == "Chats" {
        sql.push_str(" AND source NOT IN ('SMS','MMS','Sent')");
    }
    let mut general_selected = false;
    if !cats.is_empty() && !everywhere && page != "Junk" {
        let idxs: Vec<String> = cats
            .iter()
            .filter_map(|c| CATS.iter().position(|t| t == c).map(|i| i.to_string()))
            .collect();
        if !idxs.is_empty() {
            sql.push_str(&format!(" AND category IN ({})", idxs.join(",")));
        }
        general_selected = cats.iter().any(|c| c == "General");
    }
    // General is the catch-all for non-contacts without another tag: saved
    // contacts never appear under General.
    if general_selected {
        sql.push_str(&format!(" AND NOT (category=0 AND {CONTACT_ROWS})"));
        args.push(contacts.0.clone());
        args.push(contacts.1.clone());
    }
    let f = s(&nav["filter"]);
    if f == "Contacts" {
        // Senders saved in the phone book, plus group threads with a saved member.
        sql.push_str(" AND (sender IN (SELECT value FROM json_each(?)) OR (thread > 0 AND thread IN (SELECT value FROM json_each(?))))");
        args.push(contacts.0.clone());
        args.push(contacts.1.clone());
    } else if f == "Unread" {
        sql.push_str(" AND seen=0");
    } else if f == "Starred" {
        sql.push_str(" AND starred=1");
    } else if let Some(i) = CATS.iter().position(|t| t == &f) {
        sql.push_str(&format!(" AND category={i}"));
        if i == 0 {
            sql.push_str(&format!(" AND NOT {CONTACT_ROWS}"));
            args.push(contacts.0.clone());
            args.push(contacts.1.clone());
        }
    }
    match s(&nav["searchFilter"]) {
        "Unread" => sql.push_str(" AND seen=0"),
        "Starred" => sql.push_str(" AND starred=1"),
        "Attachments" => sql.push_str(" AND (source='MMS' OR id IN (SELECT message_id FROM attachments))"),
        "Links" => sql.push_str(" AND (instr(lower(body),'http://')>0 OR instr(lower(body),'https://')>0 OR instr(lower(body),'www.')>0)"),
        "Known" => sql.push_str(" AND (sender IN (SELECT sender FROM messages WHERE source='Sent') OR sender IN (SELECT value FROM rules WHERE kind='Trust' AND enabled=1))"),
        "Unknown" => sql.push_str(" AND sender NOT IN (SELECT sender FROM messages WHERE source='Sent') AND sender NOT IN (SELECT value FROM rules WHERE kind='Trust' AND enabled=1)"),
        _ => (),
    }
    if !search.is_empty() {
        sql.push_str(" AND (instr(lower(sender),lower(?))>0 OR instr(lower(body),lower(?))>0 OR sender IN (SELECT value FROM json_each(?)))");
        args.extend([search.to_string(), search.to_string(), named.to_string()]);
    }
    (sql, args)
}

fn thread_source(v: &V) -> &str {
    match s(v) {
        "" | "Sent" | "MMS" => "SMS",
        other => other,
    }
}

/// Classify an attachment for direct one-tap rendering and playback.
pub(super) fn attachment_kind(mime: &str, name: &str, path: &str) -> &'static str {
    let m = mime.trim().to_ascii_lowercase();
    if m.starts_with("image/") {
        return "image";
    }
    if m.starts_with("video/") {
        return "video";
    }
    if m.starts_with("audio/") {
        return "audio";
    }
    let has_ext = |value: &str, exts: &[&str]| {
        let low = value.trim().to_ascii_lowercase();
        exts.iter().any(|ext| low.ends_with(ext))
    };
    const IMAGES: &[&str] = &[".jpg", ".jpeg", ".png", ".webp", ".gif", ".heic", ".heif", ".bmp"];
    const VIDEOS: &[&str] = &[".mp4", ".3gp", ".3gpp", ".webm", ".mkv", ".mov", ".m4v"];
    const AUDIO: &[&str] = &[".m4a", ".mp3", ".ogg", ".wav", ".aac", ".amr", ".opus"];
    if has_ext(name, IMAGES) || has_ext(path, IMAGES) {
        return "image";
    }
    if has_ext(name, VIDEOS) || has_ext(path, VIDEOS) {
        return "video";
    }
    if has_ext(name, AUDIO) || has_ext(path, AUDIO) {
        return "audio";
    }
    "file"
}

impl Ui<'_> {
    /// Members of an Android group thread, or none for a one-to-one thread.
    pub(super) fn members(&mut self, thread: i64) -> Result<Vec<String>> {
        if thread <= 0 {
            return Ok(vec![]);
        }
        let rows = self.query("SELECT number FROM members WHERE thread=? ORDER BY number", json!([thread]))?;
        Ok(items(&rows).iter().map(|r| s(&r[0]).to_owned()).collect())
    }
    /// What a conversation is called: the contact's name, or every member of a group.
    pub(super) fn title_of(&mut self, key: &str) -> Result<String> {
        let meta = self.thread_meta_one(key);
        if !meta.custom_name.is_empty() {
            return Ok(meta.custom_name);
        }
        if let Some(t) = key.strip_prefix("group:") {
            let members = self.members(t.parse().unwrap_or(0))?;
            let names = self.names(members.iter().map(|m| json!(m)).collect())?;
            let list: Vec<String> = members.iter().map(|m| names[m].as_str().filter(|x| !x.is_empty()).unwrap_or(m).to_owned()).collect();
            return Ok(if list.is_empty() { "Group".into() } else { list.join(", ") });
        }
        let names = self.names(vec![json!(key)])?;
        Ok(names[key].as_str().filter(|x| !x.is_empty()).unwrap_or(key).to_owned())
    }
    fn names(&mut self, senders: Vec<V>) -> Result<V> {
        if senders.is_empty() {
            return Ok(json!({}));
        }
        self.call(json!(["names", senders]))
    }
    /// JSON lists for the Contacts tab: stored senders that match a saved phone
    /// contact, and group threads that include at least one saved contact.
    /// Whether a stored message belongs to a saved contact, from `contact_filter` lists.
    fn is_contact_message(&mut self, sender: &str, tid: i64) -> Result<bool> {
        let contacts = self.contact_filter()?;
        Ok(contact_row(sender, tid, &contacts))
    }
    fn contact_filter(&mut self) -> Result<(String, String)> {
        use super::ai_contacts::ai_key;
        let mut keys: std::collections::HashSet<String> = std::collections::HashSet::new();
        let book = self.call(json!(["contactAll"])).unwrap_or_else(|_| json!([]));
        for c in items(&book) {
            let k = ai_key(s(&c[1]));
            if !k.is_empty() {
                keys.insert(k);
            }
        }
        let senders: Vec<String> = items(&self.query("SELECT sender FROM messages WHERE sender IS NOT NULL AND sender<>'' GROUP BY sender", json!([]))?)
            .iter()
            .map(|r| s(&r[0]).to_owned())
            .collect();
        let members: Vec<(i64, String)> = items(&self.query("SELECT thread,number FROM members", json!([]))?)
            .iter()
            .map(|r| (num(&r[0]), s(&r[1]).to_owned()))
            .collect();
        let mut lookup: Vec<V> = senders.iter().map(|x| json!(x)).collect();
        lookup.extend(members.iter().map(|m| json!(m.1)));
        let names = if lookup.is_empty() { json!({}) } else { self.call(json!(["names", lookup])).unwrap_or_else(|_| json!({})) };
        let saved = |who: &str, keys: &std::collections::HashSet<String>| {
            keys.contains(&ai_key(who)) || names[who].as_str().is_some_and(|n| !n.is_empty())
        };
        let contact_senders: Vec<&String> = senders.iter().filter(|x| saved(x, &keys)).collect();
        let mut threads: Vec<i64> = members.iter().filter(|m| saved(&m.1, &keys)).map(|m| m.0).collect();
        threads.sort();
        threads.dedup();
        Ok((json!(contact_senders).to_string(), json!(threads).to_string()))
    }
    fn messages(&mut self) -> Result<Nodes> {
        if !s(&self.nav["thread"]).is_empty() {
            return self.conversation();
        }
        let f = s(&self.nav["filter"]).to_string();
        let cats = active_cats(&self.nav);
        let search = s(&self.nav["search"]).to_string();
        let page = s(&self.nav["page"]).to_string();
        let group = self.p["group"] != false;
        let mut n = vec![];
        if page=="AI" {
            n.push(line(vec![link("Digest","hubDigest"),link("Companies","hubCompanies"),link("Reports","hubCenter")]));
            n.push(link("Keyword replies","kwHome"));
            if !search.is_empty(){n.push(link("Clear search","search"));}
        } else if matches!(page.as_str(), "" | "Inbox") {
            let contacts_active = f == "Contacts";
            let all_active = f.is_empty() && cats.is_empty();
            let mut pills = vec![
                json!(["button", "Contacts", ["toggleCat", "Contacts"], contacts_active]),
                json!(["button", "All", ["toggleCat", "All"], all_active]),
            ];
            for c in ["General", "Notification", "Promotion", "Transaction"] {
                let on = cats.iter().any(|x| x == c) || f == c;
                pills.push(json!(["button", c, ["toggleCat", c], on]));
            }
            pills.push(json!(["button", "Unread", ["toggleCat", "Unread"], f == "Unread"]));
            pills.push(json!(["button", "Starred", ["toggleCat", "Starred"], f == "Starred"]));
            pills.push(link("Filters", "filters"));
            if !search.is_empty() {
                pills.push(primary(format!("Clear \u{201c}{search}\u{201d}"), json!(["search"])));
            }
            n.push(chipbar(pills));
        } else {
            let mut chips = vec![if f.is_empty() {
                link("Filters", "filters")
            } else {
                primary(&f, json!(["filters"]))
            }];
            if !search.is_empty() {
                chips.push(primary(format!("Clear \u{201c}{search}\u{201d}"), json!(["search"])));
            }
            if page=="Junk" {
                chips.push(link("Keyword replies","kwHome"));
                chips.push(link("Spam reports","hubCenter"));
            }
            n.push(line(chips));
        }
        if !flag(&self.p["primary"]) && search.is_empty() && matches!(page.as_str(), "" | "Inbox") {
            n.push(primary("Make Spam Denied your default texting app", json!(["requestRole"])));
        }
        let named = if search.is_empty() {
            json!([])
        } else {
            self.call(json!(["contactSearch", search]))?
        };
        let has_delivery = !items(&self.query("SELECT 1 FROM delivery LIMIT 1", json!([]))?).is_empty();
        let group_threads: std::collections::HashSet<i64> = if group {
            items(&self.query("SELECT thread FROM members GROUP BY thread HAVING count(*)>1", json!([]))?)
                .iter()
                .map(|r| num(&r[0]))
                .collect()
        } else {
            std::collections::HashSet::new()
        };
        // Saved contacts are needed for the Contacts tab, to keep them out of
        // General, and to label their General messages "Contacts".
        let contacts = self.contact_filter()?;
        let (sql, params) = selection(&self.nav, &self.p, &named, has_delivery, &contacts);
        let fast_key = if group_threads.is_empty() {
            "sender||'|'||(CASE WHEN thread>0 OR source IN ('SMS','Sent','MMS') THEN 'SMS' ELSE source END)"
        } else {
            KEY
        };
        let by = if group {
            format!(" GROUP BY {fast_key}")
        } else {
            String::new()
        };
        let limit = num(&self.nav["limit"]).max(PAGE);
        let fetch_limit = limit + 1;
        let (extra, order) = if group {
            (
                "count(*),max(stamp),thread",
                "max(stamp) DESC,max(id) DESC",
            )
        } else {
            ("1,stamp,thread", "stamp DESC,id DESC")
        };
        let mut all_rows = items(&self.query(
            &format!("SELECT {COLUMNS},{extra}{sql}{by} ORDER BY {order} LIMIT {fetch_limit}"),
            json!(params),
        )?)
        .to_vec();
        let has_more = (all_rows.len() as i64) > limit;
        if has_more {
            all_rows.truncate(limit as usize);
        }
        let rows = V::Array(all_rows);
        if items(&rows).is_empty() {
            let access = flag(&self.p["receive"]);
            let title = if !access {
                "Incoming SMS is off"
            } else if !search.is_empty() {
                "No matches"
            } else if page=="AI" {
                "No AI conversations yet"
            } else if self.nav["page"] == "Junk" {
                "No junk here"
            } else {
                "No matching messages"
            };
            let hint = if page=="AI" && search.is_empty() {
                "Choose Keyword replies above or turn on a conversation’s AI agent to see it here."
            } else if access {
                "Try another filter or import previous texts."
            } else {
                "Allow SMS access to see your conversations."
            };
            n.push(json!([
                "empty",
                title,
                hint,
                if access {
                    primary("Data & history", json!(["data"]))
                } else {
                    primary("Set up access", json!(["setup"]))
                }
            ]));
        }
        let senders = items(&rows).iter().map(|m| m[0].clone()).collect();
        let names = self.names(senders)?;
        let meta_map = self.load_thread_meta();
        let drafts = self.load_drafts();
        let mut pinned_cards = vec![];
        let mut normal_cards = vec![];
        for m in items(&rows) {
            let copies = num(&m[9]);
            let source = s(&m[4]);
            let from = s(&m[0]);
            let tid = num(&m[11]);
            let group_key = format!("group:{tid}");
            let is_group = group && tid > 0 && group_threads.contains(&tid);
            let tkey = if is_group { group_key.clone() } else { from.to_owned() };
            let meta = meta_map.get(&tkey).cloned().unwrap_or_default();
            let title = if is_group { self.title_of(&group_key)? } else { String::new() };
            let who = if is_group { title.as_str() } else { names[from].as_str().filter(|x| !x.is_empty()).unwrap_or(from) };
            let unread = m[6] == 0 || meta.unread_mark;
            let heading = format!(
                "{}{}{}{}{}",
                if unread { "\u{2022}  " } else { "" },
                if meta.pinned { "\u{1F4CC} " } else { "" },
                if meta.muted { "\u{1F507} " } else { "" },
                who,
                if copies > 1 {
                    format!("  ({copies})")
                } else {
                    String::new()
                }
            );
            let act = if is_group {
                json!(["thread", group_key, "SMS", tid])
            } else if group {
                json!(["thread", from, if tid > 0 { "SMS" } else { thread_source(&m[4]) }])
            } else {
                json!(["view", m[8]])
            };
            let preview = if let Some(d) = drafts.get(&tkey) {
                json!(format!("Draft: {d}"))
            } else {
                m[1].clone()
            };
            let card = json!([
                "card",
                heading,
                category_label(&m[2], contact_row(from, tid, &contacts)),
                m[2],
                preview,
                m[3],
                if matches!(source, "SMS" | "Sent" | "MMS") { source.to_owned() } else { app_name(source) },
                act,
                tkey,
                json!(["aiThreadLong", tkey]),
                hub::swipe_label(&self.p,"swipeLeft",5,&page),
                hub::swipe_label(&self.p,"swipeRight",0,&page),
                if tid>0 {"SMS".to_owned()} else {thread_source(&m[4]).to_owned()}
            ]);
            if meta.pinned {
                pinned_cards.push(card);
            } else {
                normal_cards.push(card);
            }
        }
        n.extend(pinned_cards);
        n.extend(normal_cards);
        if has_more {
            n.push(json!(["more", ["more"], "bottom"]));
        }
        Ok(n)
    }
    fn conversation(&mut self) -> Result<Nodes> {
        let who = s(&self.nav["thread"]).to_string();
        let src = thread_source(&self.nav["source"]).to_string();
        let found = s(&self.nav["threadSearch"]).to_owned();
        let is_group = who.starts_with("group:");
        let tid: i64 = who.strip_prefix("group:").and_then(|t| t.parse().ok()).unwrap_or(0);
        // A group is its Android thread; a one-to-one conversation is the number's texts plus
        // chat messages joined to its thread, never that number's group threads.
        let has_delivery = !items(&self.query("SELECT 1 FROM delivery LIMIT 1", json!([]))?).is_empty();
        let has_groups = !is_group && !items(&self.query("SELECT 1 FROM members GROUP BY thread HAVING count(*)>1 LIMIT 1", json!([]))?).is_empty();
        let del_clause = if has_delivery { " AND id NOT IN (SELECT id FROM delivery)" } else { "" };
        let grp_clause = if has_groups { format!(" AND thread NOT IN {GROUPS}") } else { String::new() };
        let search_clause = if found.is_empty() { "" } else { " AND instr(lower(body),lower(?4))>0" };
        let base = if is_group {
            format!(" FROM messages WHERE thread=?1 AND ?2=?2 AND ?3=?3{search_clause}{del_clause}")
        } else {
            format!(" FROM messages WHERE sender=?2 AND (({SOURCE})=?3 OR (thread>0 AND ?3='SMS')){grp_clause} AND ?1=?1{search_clause}{del_clause}")
        };
        let args = if found.is_empty() { json!([tid, who, src]) } else { json!([tid, who, src, found]) };
        let limit = num(&self.nav["threadLimit"]).max(PAGE);
        let fetch_limit = limit + 1;
        let total = if found.is_empty() {
            0
        } else {
            num(&self.query(&format!("SELECT count(*){base}"), args.clone())?[0][0])
        };
        let mut rows = items(&self.query(
            &format!("SELECT {COLUMNS}{base} ORDER BY stamp DESC,id DESC LIMIT {fetch_limit}"),
            args,
        )?)
        .to_vec();
        let has_more = (rows.len() as i64) > limit;
        if has_more {
            rows.truncate(limit as usize);
        }
        let names = if is_group {
            let senders: Vec<V> = rows.iter().map(|m| m[0].clone()).collect();
            self.names(senders)?
        } else {
            json!({})
        };
        rows.reverse();
        let mut n = vec![];
        if !found.is_empty() {
            n.push(line(vec![primary(format!("Clear \u{201c}{found}\u{201d} · {total} found"), json!(["search"]))]));
        }
        if has_more {
            n.push(json!(["more", ["more"], "top"]));
        }
        let now = self.p["now"].as_i64().unwrap_or(0);
        let zone = self.p["zone"].as_i64().unwrap_or(0);
        let mut att_map: std::collections::HashMap<i64, Vec<V>> = std::collections::HashMap::new();
        let mut flags_map: std::collections::HashMap<i64, (bool, bool)> = std::collections::HashMap::new();
        if !rows.is_empty() {
            let ids: Vec<String> = rows.iter().map(|m| num(&m[8]).to_string()).collect();
            let in_list = ids.join(",");
            if let Ok(arows) = self.query(&format!("SELECT message_id,name,mime,path,text FROM attachments WHERE message_id IN ({in_list}) ORDER BY id"), json!([])) {
                for ar in items(&arows) {
                    let kind = attachment_kind(s(&ar[2]), s(&ar[1]), s(&ar[3]));
                    let tap = match kind {
                        "audio" => json!(["playAudio", ar[3]]),
                        _ => json!(["openAttachment", ar[3], ar[2]]),
                    };
                    att_map.entry(num(&ar[0])).or_default().push(json!({
                        "name": ar[1],
                        "mime": ar[2],
                        "path": ar[3],
                        "text": ar[4],
                        "kind": kind,
                        "tap": tap,
                    }));
                }
            }
            if let Ok(frows) = self.query(&format!("SELECT id,starred,delivered FROM messages WHERE id IN ({in_list})"), json!([])) {
                for fr in items(&frows) {
                    flags_map.insert(num(&fr[0]), (num(&fr[1]) != 0, num(&fr[2]) != 0));
                }
            }
        }
        let last_out = rows.iter().rposition(|m| m[4] == "Sent");
        for (i, m) in rows.iter().enumerate() {
            let mid = num(&m[8]);
            let (starred, delivered) = flags_map.get(&mid).copied().unwrap_or((false, false));
            let out = m[4] == "Sent";
            let status = if out {
                match s(&m[5]) {
                    "Sending" => "Sending…",
                    why if why=="Send failed" || why.starts_with("Not sent") => "Not sent",
                    _ if delivered => "Delivered",
                    _ if Some(i) == last_out => "Sent",
                    _ => "",
                }
            } else if m[2] == 4 {
                "Junk"
            } else {
                ""
            };
            let from_app = !matches!(s(&m[4]), "SMS" | "Sent" | "MMS");
            let mut status = if from_app {
                format!("via {}", app_name(s(&m[4])))
            } else if is_group && !out {
                let n = s(&m[0]);
                names[n].as_str().filter(|x| !x.is_empty()).unwrap_or(n).to_owned()
            } else {
                status.to_owned()
            };
            if starred {
                status = if status.is_empty() { "★".into() } else { format!("★  {status}") };
            }
            let sel_list = items(&self.nav["selectedList"]);
            let chosen = self.nav["selected"] == m[8] || sel_list.iter().any(|x| x == &m[8]);
            let ents = crate::entities::detect_json(s(&m[1]), now, zone);
            let atts = att_map.remove(&mid).unwrap_or_default();
            let failed = out && (s(&m[5]) == "Send failed" || s(&m[5]).starts_with("Not sent"));
            // Pictures and videos open directly on one tap without a "View full message" prompt.
            let has_non_visual = atts.iter().any(|a| !matches!(s(&a["kind"]), "image" | "video"));
            let full_action = if !atts.is_empty() && has_non_visual {
                json!(["View full message", ["view", m[8]]])
            } else {
                V::Null
            };
            n.push(json!(["bubble", m[1], m[3], out, m[2], ["select", m[8]], status, chosen, ents, atts, starred, failed, m[8], full_action]));
        }
        if let Ok(srows) = self.query("SELECT id,body,due FROM scheduled_sends WHERE phone=? AND status='pending' ORDER BY due", json!([who])) {
            for sr in items(&srows) {
                let mins = ((num(&sr[2]) - now).max(0) + 59_999) / 60_000;
                n.push(line(vec![
                    note(format!("Scheduled ({mins}m): {}", s(&sr[1]))),
                    button("Cancel", json!(["cancelScheduled", sr[0]])),
                ]));
            }
        }
        if rows.is_empty() {
            n.push(note("No messages in this conversation yet"));
        }
        Ok(n)
    }
    fn stats(&mut self) -> Result<Nodes> {
        let stats = self.query(
            "SELECT count(*),coalesce(sum(stamp>=?),0),coalesce(sum(category=4),0) FROM messages",
            json!([self.p["midnight"]]),
        )?;
        let total = num(&stats[0][0]);
        let mut n = vec![line(
            ["Total", "Today", "Junk"]
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    label(
                        format!("{}\n{t}", num(&stats[0][i])),
                        17,
                        if i == 2 { "accent" } else { "ink" },
                    )
                })
                .collect(),
        )];
        let mut counts = [0; 5];
        for row in items(&self.query(
            "SELECT category,count(*) FROM messages GROUP BY category",
            json!([]),
        )?) {
            if let Some(count) = counts.get_mut(num(&row[0]) as usize) {
                *count = num(&row[1]);
            }
        }
        for (i, name) in CATS.iter().enumerate() {
            let value = counts[i];
            let pct = if total == 0 {
                "—".into()
            } else {
                format!("{:.1}%", 100.0 * value as f64 / total as f64)
            };
            n.push(json!([
                "meter",
                format!("{name}     {value}    ·    {pct}"),
                i,
                value,
                total.max(1)
            ]));
        }
        n.push(link(
            &format!("Missed junk reported    {}", num(&self.p["misses"])),
            "ask",
        ));
        Ok(n)
    }
    fn main_view(&mut self) -> Result {
        apply_default_filter(&mut self.nav, &self.p);
        let page = s(&self.nav["page"]).to_string();
        let thread = s(&self.nav["thread"]).to_string();
        let heading = if !thread.is_empty() {
            self.title_of(&thread)?
        } else if page.is_empty() || page == "Inbox" {
            "Messages".to_string()
        } else {
            page.clone()
        };
        let selected = self.nav["selected"].clone();
        let sel_count = items(&self.nav["selectedList"]).len();
        let header = if !thread.is_empty() && sel_count > 1 {
            json!([
                "header",
                format!("{sel_count} selected"),
                [
                    ["back", "Clear selection", ["select", ""]],
                    ["star", "Star all", ["batchStar"]],
                    ["delete", "Delete all", ["batchDelete"]],
                    ["info", "Archive all", ["batchArchive"]]
                ]
            ])
        } else if !thread.is_empty() && !selected.is_null() && selected != "" {
            json!([
                "header",
                "1 selected",
                [
                    ["back", "Clear selection", ["select", ""]],
                    ["copy", "Copy", ["copyMessage", selected]],
                    ["star", "Star", ["starMessage", selected]],
                    ["forward", "Forward", ["forwardMessage", selected]],
                    ["delete", "Delete", ["deleteMessage", selected]],
                    ["report", "Report spam", ["hubReport", selected]],
                    ["info", "Details", ["view", selected]]
                ]
            ])
        } else if !thread.is_empty() || !matches!(page.as_str(), "" | "Inbox" | "Junk") {
            if thread.is_empty() {
                json!(["header", heading, [["back", "Back", ["back"]], ["search", format!("Search {heading}"), ["search"]], ["actions", "Settings", ["settings"]]]])
            } else {
                json!(["header", heading, [["back", "Back", ["back"]], ["search", "Search this conversation", ["search"]], ["actions", "Conversation settings", ["settings"]]], thread])
            }
        } else {
            json!(["header", heading, [["actions", "Settings", ["settings"]], ["search", "Search", ["search"]]]])
        };
        let body = match page.as_str() {
            "Rules" => self.rules()?,
            "Stats" => self.stats()?,
            _ => self.messages()?,
        };
        let tabs = ["Inbox", "AI", "Junk", "Archive"].map(|key| {
            json!([
                "tab",
                key,
                ["nav", key],
                page == key || (page.is_empty() && key == "Inbox")
            ])
        });
        let sms_thread = !thread.is_empty() && thread_source(&self.nav["source"]) == "SMS";
        let saved_draft = if !thread.is_empty() {
            self.query("SELECT draft FROM conversations WHERE phone=?", json!([thread]))
                .ok()
                .and_then(|r| r[0][0].as_str().map(String::from))
                .unwrap_or_default()
        } else {
            String::new()
        };
        let group = thread.starts_with("group:");
        let bottom = if group || sms_thread {
            let mut takeover = V::Null;
            let mut status_line = String::new();
            let tools = if group {
                button("Summarize conversation", json!(["hubSummary", thread, "SMS"]))
            } else {
                let cfg = self.call(json!(["agentRead", thread]))?;
                let status = self.call(json!(["aiStatus", thread]))?;
                let managed = self.query(
                    "SELECT 1 FROM ai_inbox WHERE phone=? LIMIT 1", json!([thread]),
                )?[0].is_array();
                if (managed || cfg[0] != "OFF" || !s(&status).is_empty())
                    && self.ai_blocked(&thread).is_none()
                {
                    let model = if cfg[0] == "OFF" && !s(&self.p["backgroundReply"]).is_empty() {
                        phone::route_label(&self.p, &format!("both|{}", s(&self.p["backgroundReply"])))
                    } else {
                        phone::route_label(&self.p, s(&cfg[2]))
                    };
                    status_line = if !s(&status).is_empty() {
                        format!("{model} · {}", s(&status))
                    } else if cfg[0] == "OFF" {
                        format!("AI history · {model}")
                    } else {
                        format!("AI is on · {model}")
                    };
                    takeover = button("Take over", json!(["hubTake", thread]));
                }
                button("AI tools", json!(["hubTools", thread, self.nav["source"]]))
            };
            let hint = if group || !s(&self.p["attachName"]).is_empty() {
                "MMS message"
            } else {
                "Text message"
            };
            let composer = json!([
                "composer", "body", hint, ["quickSend", thread], ["listen"], ["attach"],
                self.p["attachName"], saved_draft, thread, tools, takeover, status_line,
                ["dropAttachment"], 7
            ]);
            json!(["stack", [output(), composer]])
        } else if num(&self.p["waiting"]) > 0 {
            line(vec![
                primary("Start chat", json!(["compose"])),
                button(format!("{} in review", self.p["waiting"]), json!(["queue"])),
            ])
        } else {
            line(vec![primary("Start chat", json!(["compose"]))])
        };
        let tabs = if thread.is_empty() && matches!(page.as_str(), "" | "Inbox" | "AI" | "Junk" | "Archive") { json!(["row", tabs]) } else { json!(["row", []]) };
        self.out
            .push(json!(["screen", header, body, tabs, bottom]));
        Ok(())
    }
    fn detail(&mut self, id: &V) -> Result {
        let m = self.call(json!(["row", id]))?;
        self.call(json!(["mark", id, true]))?;
        let source = s(&m[4]);
        let mut n = vec![
            {
                let info = self.query("SELECT sender,thread FROM messages WHERE id=?", json!([id]))?;
                let contact = items(&info).first().is_some_and(|r| r.is_array())
                    && self.is_contact_message(s(&info[0][0]), num(&info[0][1]))?;
                json!(["category", format!("{}  ·  {}", category_label(&m[2], contact), s(&m[5])), m[2]])
            },
            json!(["date", m[3], source]),
            label(s(&m[1]), 18, "select"),
            button(
                if source == "MMS" {
                    "Open messaging app"
                } else {
                    if matches!(source, "SMS" | "Sent") {
                        "Reply by SMS"
                    } else {
                        "Open conversation"
                    }
                },
                json!(["open", source, m[0]]),
            ),
            button("Correct category", json!(["correct", id])),
            note("Allow or block this sender from the conversation's menu."),
            button("Suggest rule", json!(["suggest", m])),
            button("Ask about this message", json!(["ask", m])),
        ];
        let attachments = self.query(
            "SELECT name,mime,text,path FROM attachments WHERE message_id=? ORDER BY id",
            json!([id]),
        )?;
        let mut media = vec![];
        for row in items(&attachments) {
            media.push(button(format!("Open {} ({})", s(&row[0]), s(&row[1])),
                json!(["openAttachment", row[3], row[1]])));
            if !s(&row[2]).is_empty() {
                media.push(label(s(&row[2]), 16, "select"));
            }
        }
        if media.is_empty() && (source == "MMS" || m[0] == "Carrier") {
            media.push(link("MMS attachments", "media"));
        }
        n.splice(3..3, media);
        if let Ok(case)=self.query("SELECT case_id FROM kw_events WHERE mid=? AND case_id>0",json!([id])){
            if case[0].is_array(){n.insert(3,button("View spam report",json!(["kwReport",case[0][0]])));}
        }
        let automatic = flag(&self.p["auto"]) && source != "Sent";
        if automatic {
            n.push(output());
        }
        let held = self.query(
            "SELECT subscription FROM local_sms WHERE message_id=?",
            json!([id]),
        )?;
        if !items(&held).is_empty() {
            n.push(button(
                "Copy to system SMS inbox",
                json!(["release", id, held[0][0]]),
            ));
        }
        if let Ok(fr) = self.query("SELECT starred,delivered FROM messages WHERE id=?", json!([id])) {
            let starred = num(&fr[0][0]) != 0;
            let delivered = num(&fr[0][1]) != 0;
            if source == "Sent" {
                n.push(note(format!("Delivery: {}", if delivered { "Delivered" } else { s(&m[5]) })));
            }
            n.push(button(if starred { "Remove star" } else { "Star message" }, json!(["starMessage", id])));
        }
        n.push(button("Forward", json!(["forwardMessage", id])));
        n.push(button("Read aloud", json!(["speak", id])));
        n.push(button("Delete message", json!(["deleteMessage", id])));
        n.push(button(
            if m[7] == 1 { "Restore" } else { "Archive" },
            json!(["archive", id, m[7] != 1]),
        ));
        n.push(button("Mark unread", json!(["mark", id])));
        self.show(s(&m[0]), n);
        if automatic {
            self.out.push(json!([
                "task",
                [
                    "runLocal",
                    m,
                    "Review this message for spam or fraud.",
                    true
                ]
            ]));
        }
        self.refresh();
        Ok(())
    }
    pub(super) fn inbox(&mut self, a: &V) -> Result {
        let key = s(&a[0]);
        match key {
            "main" => return self.main_view(),
            "back" => {
                self.close(255);
                if (!self.nav["selected"].is_null() && self.nav["selected"] != "") || !items(&self.nav["selectedList"]).is_empty() {
                    self.nav["selected"] = json!("");
                    self.nav["selectedList"] = json!([]);
                } else if !s(&self.nav["thread"]).is_empty() {
                    self.nav["thread"] = json!("");
                    self.nav["source"] = json!("");
                } else if !s(&self.nav["search"]).is_empty() {
                    self.nav["search"] = json!("");
                    self.nav["limit"] = json!(0);
                } else if self.nav["filterChosen"] == true && (!s(&self.nav["filter"]).is_empty() || !active_cats(&self.nav).is_empty()) {
                    self.nav["filter"] = json!("");
                    self.nav["filters"] = json!([]);
                    self.nav["filterChosen"] = json!(false);
                    self.nav["limit"] = json!(0);
                } else if !s(&self.nav["filter"]).is_empty() && self.nav["filterChosen"] != true {
                    // Default Contacts tab: back leaves the app like back from All.
                    self.out.push(json!(["exit"]));
                    return Ok(());
                } else if !matches!(s(&self.nav["page"]), "Inbox" | "") {
                    self.nav = json!({"page":"Inbox"});
                } else {
                    self.out.push(json!(["exit"]));
                    return Ok(());
                }
                self.refresh();
            }
            "nav" => {
                self.close(255);
                self.nav = json!({"page":s(&a[1])});
                self.refresh();
            }
            "search" if !s(&self.nav["thread"]).is_empty() && s(&self.nav["threadSearch"]).is_empty() => self.show(
                "Search",
                vec![
                    searchbar("q", "Search this conversation", "", json!(["threadSearch"])),
                ],
            ),
            "search" if !s(&self.nav["thread"]).is_empty() => {
                self.nav["threadSearch"] = json!("");
                self.refresh();
            }
            "threadSearch" => {
                self.nav["threadSearch"] = json!(s(&self.fields["q"]).trim());
                self.nav["threadLimit"] = json!(0);
                self.close(1);
                self.refresh();
            }
            "search" if s(&self.nav["search"]).is_empty() => {
                let page = s(&self.nav["page"]);
                let filter = s(&self.nav["filter"]);
                let hint = if !filter.is_empty() {
                    format!("Search {filter}")
                } else if matches!(page, "AI" | "Junk" | "Archive") {
                    format!("Search {page}")
                } else {
                    "Search all messages".to_owned()
                };
                self.show(
                    "Search",
                    vec![
                        searchbar("q", &hint, "", json!(["searchSubmit"])),
                        note(if hint == "Search all messages" {
                            "Covers every folder and category, including Junk and Archive."
                        } else {
                            "Covers only this folder. Search from the main list to cover everything."
                        }),
                    ],
                );
            }
            "page" | "thread" | "group" | "search" | "searchSubmit" | "filter" | "source" | "more" => {
                match key {
                    "page" => (),
                    "more" => {
                        let k = if s(&self.nav["thread"]).is_empty() { "limit" } else { "threadLimit" };
                        self.nav[k] = json!(num(&self.nav[k]).max(PAGE) + PAGE);
                    }
                    "thread" => {
                        self.nav["threadSearch"] = json!("");
                        self.nav["selected"] = json!("");
                        self.nav["selectedList"] = json!([]);
                        self.nav["thread"] = a[1].clone();
                        self.nav["source"] = a[2].clone();
                        self.nav["threadLimit"] = json!(0);
                        self.out.push(json!(["scrollBottom"]));
                    }
                    "group" => {
                        self.nav["limit"] = json!(0);
                        self.close(1);
                        if s(&self.nav["thread"]).is_empty() {
                            self.store(json!({"group":self.p["group"]==false}))?;
                        }
                        self.nav["thread"] = json!("");
                    }
                    "search" => {
                        self.nav["search"] = json!("");
                        self.nav["limit"] = json!(0);
                    }
                    "searchSubmit" => {
                        self.nav["limit"] = json!(0);
                        self.nav["search"] = json!(s(&self.fields["q"]).trim());
                        self.close(1);
                    }
                    "source" => {
                        self.store(json!({"source":a[1]}))?;
                        self.close(1);
                    }
                    _ => {
                        self.nav["limit"] = json!(0);
                        if a[1] == "Junk" && matches!(s(&self.nav["page"]), "" | "Inbox") {
                            self.nav["page"] = json!("Junk");
                        }
                        self.nav["filters"] = json!([]);
                        self.nav["filterChosen"] = json!(true);
                        self.nav["filter"] = json!(if a[1] == "All" { "" } else { s(&a[1]) });
                        self.close(1);
                    }
                }
                self.refresh();
            }
            "toggleCat" => {
                let target = s(&a[1]);
                apply_default_filter(&mut self.nav, &self.p);
                self.nav["filterChosen"] = json!(true);
                self.nav["limit"] = json!(0);
                if target == "Contacts" {
                    let on = s(&self.nav["filter"]) == "Contacts";
                    self.nav["filters"] = json!([]);
                    if on {
                        // Tapping Contacts again returns to All.
                        self.nav["filter"] = json!("");
                    } else {
                        self.nav["filter"] = json!("Contacts");
                    }
                } else if target == "All" {
                    self.nav["filters"] = json!([]);
                    self.nav["filter"] = json!("");
                } else if matches!(target, "Unread" | "Starred") {
                    if s(&self.nav["filter"]) == "Contacts" {
                        self.nav["filter"] = json!("");
                    }
                    self.nav["filter"] = json!(if s(&self.nav["filter"]) == target { "" } else { target });
                } else if CATS.iter().take(4).any(|c| *c == target) {
                    if s(&self.nav["filter"]) == "Contacts" {
                        self.nav["filter"] = json!("");
                    }
                    let mut cats = active_cats(&self.nav);
                    // Migrate legacy single-category filter if present
                    let cur_f = s(&self.nav["filter"]).to_string();
                    if CATS.iter().take(4).any(|c| *c == cur_f) && !cats.contains(&cur_f) {
                        cats.push(cur_f);
                        self.nav["filter"] = json!("");
                    }
                    if let Some(pos) = cats.iter().position(|c| c == target) {
                        cats.remove(pos);
                    } else {
                        cats.push(target.to_owned());
                    }
                    self.nav["filters"] = json!(cats);
                }
                self.refresh();
            }
            "filters" => {
                let mut names = vec!["Contacts", "All", "Unread"];
                if self.nav["page"] != "Junk" {
                    names.extend(CATS);
                }
                let mut n: Nodes = names
                    .iter()
                    .map(|name| button(name, json!(["filter", name])))
                    .collect();
                if flag(&self.p["hub"]) {
                    for src in ["Both", "SMS", "Chats"] {
                        n.push(json!([
                            "button",
                            src,
                            ["source", src],
                            self.p["source"] == src
                        ]));
                    }
                }
                n.push(button(
                    if self.p["group"] != false { "Show individual messages" } else { "Show conversations" },
                    json!(["group"]),
                ));
                self.show("Filters", n);
            }
            "openNotice" => {
                // A tapped message notification opens that sender's conversation thread
                // scrolled straight to the bottom / newest target message.
                let id = a[1].clone();
                let m = self.query("SELECT sender,source,thread,stamp FROM messages WHERE id=?", json!([id]))?;
                if items(&m).first().is_none_or(|r| !r.is_array()) {
                    self.nav = json!({"page":"Inbox"});
                    return self.main_view();
                }
                let sender = s(&m[0][0]).to_owned();
                let source = s(&m[0][1]).to_owned();
                let tid = num(&m[0][2]);
                let stamp = num(&m[0][3]);
                let group = tid > 0 && !items(&self.query("SELECT thread FROM members WHERE thread=? GROUP BY thread HAVING count(*)>1", json!([tid]))?).is_empty();
                self.call(json!(["mark", id, true]))?;
                self.close(255);
                self.nav = json!({"page":"Inbox"});
                self.nav["threadSearch"] = json!("");
                self.nav["selected"] = json!("");
                self.nav["selectedList"] = json!([]);
                let newer = if group {
                    num(&self.query("SELECT count(*) FROM messages WHERE thread=?1 AND (stamp>?2 OR (stamp=?2 AND id>?3))", json!([tid, stamp, id]))?[0][0])
                } else {
                    num(&self.query("SELECT count(*) FROM messages WHERE sender=?1 AND (stamp>?2 OR (stamp=?2 AND id>?3))", json!([sender, stamp, id]))?[0][0])
                };
                self.nav["threadLimit"] = if newer >= PAGE {
                    json!(((newer / PAGE) + 1) * PAGE)
                } else {
                    json!(0)
                };
                if group {
                    self.nav["thread"] = json!(format!("group:{tid}"));
                    self.nav["source"] = json!("SMS");
                } else {
                    self.nav["thread"] = json!(sender);
                    self.nav["source"] = json!(thread_source(&json!(source)));
                }
                self.out.push(json!(["scrollBottom"]));
                self.main_view()?;
            }
            "restoreSession" => {
                // Restore a persisted active conversation after app switch or activity
                // recreation without forcing a jump to the bottom so scroll is preserved.
                let raw = if a[1].is_object() {
                    a[1].clone()
                } else {
                    serde_json::from_str::<V>(s(&a[1])).unwrap_or(V::Null)
                };
                let thread = s(&raw["thread"]).trim().to_owned();
                if !thread.is_empty() {
                    let page = s(&raw["page"]);
                    let mut restored = json!({"page": if page.is_empty() { "Inbox" } else { page }});
                    restored["thread"] = json!(thread);
                    restored["source"] = json!(thread_source(&raw["source"]));
                    if !s(&raw["filter"]).is_empty() {
                        restored["filter"] = raw["filter"].clone();
                    }
                    if raw["filters"].is_array() {
                        restored["filters"] = raw["filters"].clone();
                    }
                    if raw["filterChosen"] == true {
                        restored["filterChosen"] = json!(true);
                    }
                    if !s(&raw["search"]).is_empty() {
                        restored["search"] = raw["search"].clone();
                    }
                    if !s(&raw["searchFilter"]).is_empty() {
                        restored["searchFilter"] = raw["searchFilter"].clone();
                    }
                    if !s(&raw["threadSearch"]).is_empty() {
                        restored["threadSearch"] = raw["threadSearch"].clone();
                    }
                    if num(&raw["limit"]) > 0 {
                        restored["limit"] = json!(num(&raw["limit"]));
                    }
                    if num(&raw["threadLimit"]) > 0 {
                        restored["threadLimit"] = json!(num(&raw["threadLimit"]));
                    }
                    restored["selected"] = json!("");
                    restored["selectedList"] = json!([]);
                    self.nav = restored;
                }
            }
            "defaultInboxFilter" => {
                let idx = num(&self.fields["defaultInboxFilter"]) as usize;
                let val = INBOX_DEFAULTS.get(idx).copied().unwrap_or("Contacts");
                self.store(json!({"defaultInboxFilter": val}))?;
                self.toast(&format!("Inbox opens on {val}"));
                self.refresh();
            }
            "view" => self.detail(&a[1])?,
            "correct" => self.show(
                "Remember similar wording",
                CATS.iter()
                    .enumerate()
                    .map(|(i, c)| button(c, json!(["learn", a[1], i])))
                    .collect(),
            ),
            "learn" => {
                let m = self.call(json!(["row", a[1]]))?;
                let rule = run(&json!({"op":"learn","message":[m[0],m[1],a[2]]}))?;
                self.call(json!(["correct", a[1], a[2], rule]))?;
                if a[2] == 4 && m[2] != 4 {
                    self.store(json!({"misses":num(&self.p["misses"])+1}))?;
                }
                self.close(2);
                self.refresh();
                self.toast("Correction saved");
            }
            "suggest" => {
                let rows = self.query(
                    "SELECT sender,body,category FROM messages ORDER BY stamp DESC LIMIT 500",
                    json!([]),
                )?;
                let r = run(&json!({"op":"suggest","message":a[1],"rows":rows}))?;
                self.act(&json!(["edit", r]))?;
            }
            "archive" | "mark" | "release" => {
                if key == "archive" {
                    self.exec(
                        "UPDATE messages SET archived=? WHERE id=?",
                        json!([u8::from(flag(&a[2])), a[1]]),
                    )?;
                } else if key == "mark" {
                    self.call(json!(["mark", a[1], false]))?;
                } else {
                    self.call(a.clone())?;
                    self.toast("Saved to system inbox");
                }
                self.close(1);
                self.refresh();
            }
            "open" if matches!(s(&a[1]), "SMS" | "Sent") => {
                self.inbox(&json!(["compose", a[2]]))?
            }
            "open" => {
                self.call(a.clone())?;
            }
            "compose" => self.show(
                "New SMS",
                vec![
                    field("to", "Name or phone number", s(&a[1]), "text"),
                    line(vec![
                        primary("Find contact", json!(["findContact"])),
                        button("Open conversation", json!(["openTo"])),
                    ]),
                    link("Choose from contacts", "contacts"),
                    note("Tap a suggestion to edit it before sending"),
                    line(vec![
                        button("Suggest reply", task(json!(["suggest_replies"]))),
                        link("AI agent", "agent"),
                    ]),
                    if !s(&self.p["connection"]).is_empty() {
                        button(
                            format!("Suggest via {} · masked", s(&self.p["connection"])),
                            task(json!(["replyRemote", "", self.p["connection"]])),
                        )
                    } else {
                        note("Suggestions use the on-device model.")
                    },
                    output(),
                    field("body", "Message", s(&a[2]), "text"),
                    primary(
                        "Review SMS",
                        json!(["reviewSms"]),
                    ),
                ],
            ),
            "reviewSms" => {
                let to = s(&self.fields["to"]).trim().to_owned();
                let b = s(&self.fields["body"]).to_owned();
                required(&to, "Enter a phone number")?;
                required(&b, "Enter a message")?;
                if !flag(&self.p["send"]) {
                    self.call(json!(["permission", "SEND_SMS", 22]))?;
                } else {
                    let list: Vec<String> = to.split([',', ';']).map(str::trim).filter(|x| !x.is_empty()).map(crate::phone::addr).collect();
                    if list.len() > 1 {
                        self.confirm(
                            &format!("Send a group message to {} people?", list.len()),
                            &format!("{}\n\n{b}\n\nSent as MMS. Carrier charges may apply.", list.join(", ")),
                            json!(["sendMms", list, b, 0]),
                        );
                    } else {
                        self.confirm(
                            &format!("Send to {to}?"),
                            &format!("{b}\n\nCarrier charges may apply."),
                            json!(["send", to, b]),
                        );
                    }
                }
            }
            "findContact" => {
                let q = s(&self.fields["to"]).trim().to_owned();
                required(&q, "Type a name or number")?;
                let found = self.call(json!(["contactSearch", q]))?;
                let numbers: Vec<V> = items(&found).to_vec();
                let names = self.names(numbers.clone())?;
                let mut n: Nodes = numbers
                    .iter()
                    .map(|k| {
                        let name = s(&names[s(k)]);
                        button(if name.is_empty() { s(k).to_owned() } else { format!("{name} · {}", s(k)) }, json!(["openTo", k]))
                    })
                    .collect();
                if n.is_empty() {
                    n.push(note("No contact matches. Type a full number and tap Open conversation."));
                }
                self.show("Contacts", n);
            }
            "openTo" => {
                let raw = if items(a).len() > 1 { s(&a[1]).to_owned() } else { s(&self.fields["to"]).trim().to_owned() };
                required(&raw, "Type a name or number")?;
                if !raw.chars().any(|c| c.is_ascii_digit()) {
                    return self.inbox(&json!(["findContact"]));
                }
                self.close(255);
                self.nav["search"] = json!("");
                self.inbox(&json!(["thread", crate::phone::addr(&raw), "SMS"]))?;
            }
            "select" => {
                if a[1].is_null() || a[1] == "" {
                    self.nav["selected"] = json!("");
                    self.nav["selectedList"] = json!([]);
                } else {
                    let mut list: Vec<V> = items(&self.nav["selectedList"]).to_vec();
                    if list.is_empty() && !self.nav["selected"].is_null() && self.nav["selected"] != "" {
                        list.push(self.nav["selected"].clone());
                    }
                    if let Some(pos) = list.iter().position(|x| x == &a[1]) {
                        list.remove(pos);
                    } else {
                        list.push(a[1].clone());
                    }
                    self.nav["selected"] = list.first().cloned().unwrap_or_else(|| json!(""));
                    self.nav["selectedList"] = V::Array(list);
                }
                self.refresh();
            }
            "copyMessage" | "speak" => {
                let m = self.call(json!(["row", a[1]]))?;
                self.call(json!([if key == "speak" { "speak" } else { "copy" }, m[1]]))?;
                if key == "copyMessage" {
                    self.toast("Copied");
                }
                self.nav["selected"] = json!("");
                self.refresh();
            }
            "listen" => {
                self.call(json!(["listen"]))?;
            }
            "reportSpam" => {
                // US carriers take spam forwarded to 7726 ("SPAM"); they may text back asking for the sender.
                let m = self.call(json!(["row", a[1]]))?;
                let (sender, body) = (s(&m[0]).to_owned(), s(&m[1]).to_owned());
                if !matches!(s(&m[4]), "SMS" | "MMS") || !sender.bytes().any(|b| b.is_ascii_digit()) {
                    self.toast("Only texts from a phone number can be reported to your carrier");
                    return Ok(());
                }
                if !flag(&self.p["send"]) {
                    self.call(json!(["permission", "SEND_SMS", 22]))?;
                    return Ok(());
                }
                self.call(json!(["send", "7726", body]))?;
                self.call(json!(["exec", "UPDATE messages SET category=4 WHERE id=?", [a[1]]]))?;
                self.call(json!(["saveRule", ["Sender", sender, 4], -1]))?;
                self.store(json!({"report7726": sender}))?;
                self.call(json!(["blockSync"]))?;
                self.close(1);
                self.toast("Submitted to 7726 and blocked. If the carrier asks for the sender's number, Spam Denied texts it back.");
                self.nav["selected"] = json!("");
                self.refresh();
            }
            "blockSync" => {
                let r = self.call(json!(["blockSync"]))?;
                if r.is_object() {
                    self.toast(&format!(
                        "Block list synced · {} from Android, {} to Android, {} unblocked",
                        num(&r["added"]), num(&r["blocked"]), num(&r["removed"])
                    ));
                } else {
                    self.toast("Android's blocked-number list is only open to the default SMS app");
                }
            }
            "attach" => {
                let t = s(&self.nav["thread"]).to_owned();
                if t.is_empty() {
                    self.call(json!(["attach"]))?;
                } else {
                    self.parity(&json!(["attachMenu", t]))?;
                }
            }
            "dropAttachment" => {
                self.call(json!(["dropAttachment"]))?;
                self.p["attachName"] = json!("");
                self.refresh();
            }
            "replyNow" => {
                let done = self.call(json!(["replyNow", a[1]]))?;
                if done["queued"] == true {
                    self.toast("Writing a reply now");
                } else {
                    self.toast(&format!("Nothing to answer: {}", s(&done["reason"])));
                }
                self.refresh();
            }
            "quickSend" => {
                let to = s(&a[1]).to_owned();
                let b = s(&self.fields["body"]).trim().to_owned();
                let attached = !s(&self.p["attachName"]).is_empty();
                if !attached {
                    required(&b, "Type a message")?;
                }
                if !flag(&self.p["send"]) {
                    self.call(json!(["permission", "SEND_SMS", 22]))?;
                    return Ok(());
                }
                if let Some(tid) = to.strip_prefix("group:") {
                    let tid: i64 = tid.parse().map_err(|_| "Unknown group")?;
                    let list: Vec<V> = items(&self.call(json!(["query", "SELECT number FROM members WHERE thread=? ORDER BY number", [tid]]))?)
                        .iter()
                        .map(|r| r[0].clone())
                        .collect();
                    self.call(json!(["sendMms", list, b, tid]))?;
                } else if attached {
                    self.call(json!(["sendMms", [to], b, 0]))?;
                } else {
                    self.call(json!(["send", to, b]))?;
                }
                let _ = self.exec("UPDATE conversations SET draft='' WHERE phone=?", json!([s(&a[1])]));
                self.out.push(json!(["toEnd"]));
                self.refresh();
            }
            "send" | "sendMms" => {
                self.call(a.clone())?;
                self.close(1);
                self.refresh();
            }
            _ => return Err("Unknown inbox action".into()),
        }
        Ok(())
    }
}
