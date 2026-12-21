//! Full Google/Samsung/Apple Messages core parity + C12 Calendar actions.
use super::*;
use std::collections::HashMap;

#[derive(Default, Clone)]
pub(super) struct ThreadMeta {
    pub pinned: bool,
    pub archived: bool,
    pub muted: bool,
    pub unread_mark: bool,
    pub custom_name: String,
}

impl Ui<'_> {
    pub(super) fn load_thread_meta(&mut self) -> HashMap<String, ThreadMeta> {
        let mut map = HashMap::new();
        if let Ok(rows) = self.query(
            "SELECT thread_key,pinned,archived,muted,unread_mark,custom_name FROM thread_meta",
            json!([]),
        ) {
            for r in items(&rows) {
                map.insert(
                    s(&r[0]).to_owned(),
                    ThreadMeta {
                        pinned: num(&r[1]) != 0,
                        archived: num(&r[2]) != 0,
                        muted: num(&r[3]) != 0,
                        unread_mark: num(&r[4]) != 0,
                        custom_name: s(&r[5]).to_owned(),
                    },
                );
            }
        }
        map
    }

    pub(super) fn load_drafts(&mut self) -> HashMap<String, String> {
        let mut map = HashMap::new();
        if let Ok(rows) = self.query(
            "SELECT phone,draft FROM conversations WHERE length(trim(draft))>0",
            json!([]),
        ) {
            for r in items(&rows) {
                map.insert(s(&r[0]).to_owned(), s(&r[1]).to_owned());
            }
        }
        map
    }

    pub(super) fn thread_meta_one(&mut self, key: &str) -> ThreadMeta {
        if let Ok(rows) = self.query(
            "SELECT pinned,archived,muted,unread_mark,custom_name FROM thread_meta WHERE thread_key=?",
            json!([key]),
        ) {
            if let Some(r) = items(&rows).first() {
                return ThreadMeta {
                    pinned: num(&r[0]) != 0,
                    archived: num(&r[1]) != 0,
                    muted: num(&r[2]) != 0,
                    unread_mark: num(&r[3]) != 0,
                    custom_name: s(&r[4]).to_owned(),
                };
            }
        }
        ThreadMeta::default()
    }

    fn ensure_meta(&mut self, key: &str) -> Result {
        self.exec("INSERT OR IGNORE INTO thread_meta(thread_key) VALUES(?)", json!([key]))
    }

    pub(super) fn parity(&mut self, a: &V) -> Result {
        let act = s(&a[0]);
        match act {
            "pinThread" => {
                let key = s(&a[1]).to_owned();
                required(&key, "No conversation selected")?;
                let cur = self.thread_meta_one(&key);
                self.ensure_meta(&key)?;
                let next = u8::from(!cur.pinned);
                self.exec("UPDATE thread_meta SET pinned=? WHERE thread_key=?", json!([next, key]))?;
                self.toast(if next == 1 { "Pinned to top" } else { "Unpinned" });
                self.refresh();
            }
            "archiveThread" => {
                let key = s(&a[1]).to_owned();
                required(&key, "No conversation selected")?;
                let cur = self.thread_meta_one(&key);
                self.ensure_meta(&key)?;
                let next = u8::from(a[2].as_bool().unwrap_or(!cur.archived));
                self.exec("UPDATE thread_meta SET archived=? WHERE thread_key=?", json!([next, key]))?;
                if let Some(t) = key.strip_prefix("group:").and_then(|x| x.parse::<i64>().ok()) {
                    self.exec("UPDATE messages SET archived=? WHERE thread=?", json!([next, t]))?;
                } else {
                    let source=s(&a[3]);
                    let scope=match source {
                        ""=>"",
                        "SMS"=>" AND (source IN ('SMS','MMS','Sent') OR thread>0)",
                        _=>" AND source=? AND thread=0",
                    };
                    let mut args=vec![json!(next),json!(key)];
                    if scope.contains('?'){args.push(json!(source));}
                    self.exec(&format!("UPDATE messages SET archived=? WHERE sender=? AND thread NOT IN (SELECT thread FROM members GROUP BY thread HAVING count(*)>1){scope}"),V::Array(args))?;
                }
                self.toast(if next == 1 { "Archived" } else { "Unarchived" });
                if next == 1 && s(&self.nav["thread"]) == key {
                    self.nav["thread"] = json!("");
                    self.close(255);
                }
                self.refresh();
            }
            "muteThread" => {
                let key = s(&a[1]).to_owned();
                required(&key, "No conversation selected")?;
                let cur = self.thread_meta_one(&key);
                self.ensure_meta(&key)?;
                let next = u8::from(!cur.muted);
                self.exec("UPDATE thread_meta SET muted=? WHERE thread_key=?", json!([next, key]))?;
                self.toast(if next == 1 { "Notifications muted" } else { "Notifications unmuted" });
                self.refresh();
            }
            "toggleUnread" => {
                let key = s(&a[1]).to_owned();
                required(&key, "No conversation selected")?;
                let cur = self.thread_meta_one(&key);
                self.ensure_meta(&key)?;
                let next = u8::from(!cur.unread_mark);
                self.exec("UPDATE thread_meta SET unread_mark=? WHERE thread_key=?", json!([next, key]))?;
                let seen = u8::from(next == 0);
                if let Some(t) = key.strip_prefix("group:").and_then(|x| x.parse::<i64>().ok()) {
                    self.exec("UPDATE messages SET seen=? WHERE thread=?", json!([seen, t]))?;
                } else {
                    self.exec("UPDATE messages SET seen=? WHERE sender=?", json!([seen, key]))?;
                }
                self.toast(if next == 1 { "Marked unread" } else { "Marked read" });
                self.refresh();
            }
            "deleteThread" => {
                let key = s(&a[1]).to_owned();
                let title = self.title_of(&key)?;
                self.confirm(
                    &format!("Delete conversation with {title}?"),
                    "All messages and scheduled sends in this conversation will be permanently removed from Spam Denied.",
                    json!(["deleteThreadConfirmed", key]),
                );
            }
            "deleteThreadConfirmed" => {
                let key = s(&a[1]).to_owned();
                if let Some(t) = key.strip_prefix("group:").and_then(|x| x.parse::<i64>().ok()) {
                    self.exec("DELETE FROM attachments WHERE message_id IN (SELECT id FROM messages WHERE thread=?)", json!([t]))?;
                    self.exec("DELETE FROM messages WHERE thread=?", json!([t]))?;
                    self.exec("DELETE FROM scheduled_sends WHERE thread=?", json!([t]))?;
                } else {
                    self.exec("DELETE FROM attachments WHERE message_id IN (SELECT id FROM messages WHERE sender=? AND thread NOT IN (SELECT thread FROM members GROUP BY thread HAVING count(*)>1))", json!([key]))?;
                    self.exec("DELETE FROM messages WHERE sender=? AND thread NOT IN (SELECT thread FROM members GROUP BY thread HAVING count(*)>1)", json!([key]))?;
                    self.exec("DELETE FROM scheduled_sends WHERE phone=? AND thread NOT IN (SELECT thread FROM members GROUP BY thread HAVING count(*)>1)", json!([key]))?;
                    self.exec("DELETE FROM conversations WHERE phone=?", json!([key]))?;
                }
                self.exec("DELETE FROM thread_meta WHERE thread_key=?", json!([key]))?;
                self.nav["thread"] = json!("");
                self.nav["selected"] = json!("");
                self.close(255);
                self.toast("Conversation deleted");
                self.refresh();
            }
            "swipeThread" => {
                let key = s(&a[1]).to_owned();
                let dir = s(&a[2]); // "left" | "right"
                let pref_key = if dir == "left" { "swipeLeft" } else { "swipeRight" };
                let default_act = if dir == "left" { "category" } else { "archive" };
                let choice = self.p[pref_key].as_str().filter(|x| !x.is_empty()).unwrap_or(default_act);
                match choice {
                    "archive" => self.parity(&json!(["archiveThread", key, self.nav["page"]!="Archive",a[3]]))?,
                    "category"=>self.hub(&json!(["hubCategory",key,a[3]]))?,
                    "mute"=>self.parity(&json!(["muteThread",key]))?,
                    "delete" => self.parity(&json!(["deleteThread", key]))?,
                    "unread" => self.parity(&json!(["toggleUnread", key]))?,
                    "pin" => self.parity(&json!(["pinThread", key]))?,
                    _ => (),
                }
            }
            "renameGroup" => {
                let key = s(&a[1]).to_owned();
                let name = s(&self.fields["groupName"]).trim().to_owned();
                self.ensure_meta(&key)?;
                self.exec("UPDATE thread_meta SET custom_name=? WHERE thread_key=?", json!([name, key]))?;
                self.toast(if name.is_empty() { "Group name reset" } else { "Group renamed" });
                self.close(1);
                self.refresh();
            }
            "starMessage" => {
                let id = &a[1];
                let cur = self.query("SELECT starred FROM messages WHERE id=?", json!([id]))?;
                let next = u8::from(num(&cur[0][0]) == 0);
                self.exec("UPDATE messages SET starred=? WHERE id=?", json!([next, id]))?;
                self.nav["selected"] = json!("");
                self.toast(if next == 1 { "Starred" } else { "Removed star" });
                self.refresh();
            }
            "deleteMessage" => {
                let id = a[1].clone();
                self.confirm(
                    "Delete this message?",
                    "This message will be permanently removed from Spam Denied.",
                    json!(["deleteMessageConfirmed", id]),
                );
            }
            "deleteMessageConfirmed" => {
                let id = &a[1];
                self.exec("DELETE FROM attachments WHERE message_id=?", json!([id]))?;
                self.exec("DELETE FROM messages WHERE id=?", json!([id]))?;
                self.nav["selected"] = json!("");
                self.close(2);
                self.toast("Message deleted");
                self.refresh();
            }
            "forwardMessage" => {
                let id = a[1].clone();
                let m = self.call(json!(["row", id]))?;
                let body = s(&m[1]).to_owned();
                self.nav["selected"] = json!("");
                self.show(
                    "Forward message",
                    vec![
                        note(format!("Message: {body}")),
                        field("forwardTo", "Phone number", "", "phone"),
                        primary("Forward", json!(["forwardSend", body])),
                    ],
                );
            }
            "forwardSend" => {
                let body = s(&a[1]).to_owned();
                let to = crate::phone::addr(s(&self.fields["forwardTo"]).trim());
                required(&to, "Enter a phone number")?;
                if !flag(&self.p["send"]) {
                    self.call(json!(["permission", "SEND_SMS", 22]))?;
                    return Ok(());
                }
                self.call(json!(["send", to, body]))?;
                self.close(255);
                self.toast("Forwarded");
                self.nav["thread"] = json!(to);
                self.nav["source"] = json!("SMS");
                self.out.push(json!(["scrollBottom"]));
                self.refresh();
            }
            "saveDraft" => {
                let key = s(&a[1]).to_owned();
                let text = s(&a[2]).to_owned();
                if !key.is_empty() {
                    self.exec("INSERT OR IGNORE INTO conversations(phone) VALUES(?)", json!([key]))?;
                    self.exec("UPDATE conversations SET draft=? WHERE phone=?", json!([text, key]))?;
                }
            }
            "schedulePrompt" => {
                let thread = s(&a[1]).to_owned();
                let draft = s(&self.fields["body"]).to_owned();
                let draft = if draft.is_empty() {
                    self.query("SELECT draft FROM conversations WHERE phone=?", json!([thread]))
                        .ok()
                        .and_then(|r| r[0][0].as_str().map(String::from))
                        .unwrap_or_default()
                } else {
                    draft
                };
                self.show(
                    "Schedule message",
                    vec![
                        note("Pick when to send. Spam Denied wakes via Android's timer even if the app is closed."),
                        field("schedBody", "Message to send", &draft, "text"),
                        field("schedMins", "Minutes from now (e.g. 15, 60, 1440)", "15", "digits"),
                        line(vec![
                            button("15 min", json!(["scheduleSave", thread, 15])),
                            button("1 hour", json!(["scheduleSave", thread, 60])),
                            button("Tomorrow", json!(["scheduleSave", thread, 1440])),
                        ]),
                        primary("Schedule with minutes above", json!(["scheduleSave", thread, 0])),
                    ],
                );
            }
            "scheduleSave" => {
                let thread = s(&a[1]).to_owned();
                let preset = num(&a[2]);
                let body = s(&self.fields["schedBody"]).trim().to_owned();
                required(&body, "Type a message to schedule")?;
                let mins = if preset > 0 {
                    preset
                } else {
                    s(&self.fields["schedMins"]).trim().parse::<i64>().unwrap_or(15).max(1)
                };
                let now = self.p["now"].as_i64().unwrap_or(0);
                let due = now + mins * 60_000;
                let tid: i64 = thread.strip_prefix("group:").and_then(|x| x.parse().ok()).unwrap_or(0);
                self.exec(
                    "INSERT INTO scheduled_sends(phone,thread,body,due,sub,status,created) VALUES(?,?,?,?,?,'pending',?)",
                    json!([thread, tid, body, due, self.p["defaultSim"].as_i64().unwrap_or(-1), now]),
                )?;
                self.exec("UPDATE conversations SET draft='' WHERE phone=?", json!([thread]))?;
                let _ = self.call(json!(["engineTimer", due]));
                self.close(2);
                self.toast(&format!("Scheduled for {mins} min from now"));
                self.refresh();
            }
            "cancelScheduled" => {
                let sid = num(&a[1]);
                self.exec("UPDATE scheduled_sends SET status='canceled' WHERE id=?", json!([sid]))?;
                self.toast("Scheduled send canceled");
                self.refresh();
            }
            "attachMenu" => {
                let thread = s(&a[1]).to_owned();
                self.show(
                    "Attach or schedule",
                    vec![
                        primary("File or document (PDF, DOCX, XLSX, photo, video…)", json!(["attachAny"])),
                        button("Take photo (Camera)", json!(["takePhoto"])),
                        button("Record voice note", json!(["recordVoice"])),
                        button("Share contact", json!(["pickContact"])),
                        button("Share GPS location", json!(["shareGpsLocation", thread])),
                        button("Share address pin", json!(["shareLocation", thread])),
                        button("Schedule send", json!(["schedulePrompt", thread])),
                        button("Media, files & links", json!(["threadMedia", thread])),
                        button("Calendar (check / create event)", json!(["calendarScreen", thread])),
                    ],
                );
            }
            "attachAny" => {
                self.close(1);
                self.call(json!(["attachAny"]))?;
            }
            "recordVoice" => {
                self.close(1);
                self.call(json!(["recordVoice"]))?;
            }
            "pickContact" => {
                self.close(1);
                self.call(json!(["pickContact"]))?;
            }
            "shareLocation" => {
                let thread = s(&a[1]).to_owned();
                self.close(1);
                self.show(
                    "Share location pin",
                    vec![
                        note("Type an address or place to insert a Google Maps link into the message."),
                        field("locQuery", "Address or place name", "", "text"),
                        primary("Insert Maps link", json!(["shareLocationInsert", thread])),
                    ],
                );
            }
            "shareLocationInsert" => {
                let thread = s(&a[1]).to_owned();
                let q = s(&self.fields["locQuery"]).trim().to_owned();
                required(&q, "Type an address or place")?;
                let enc: String = q.bytes().map(|b| match b {
                    b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
                    b' ' => "+".to_string(),
                    _ => format!("%{b:02X}"),
                }).collect();
                let link_txt = format!("{q}\nhttps://maps.google.com/?q={enc}");
                let existing = self.query("SELECT draft FROM conversations WHERE phone=?", json!([thread])).ok().and_then(|r| r[0][0].as_str().map(String::from)).unwrap_or_default();
                let text = if existing.trim().is_empty() { link_txt } else { format!("{}\n{link_txt}", existing.trim_end()) };
                self.exec("INSERT OR IGNORE INTO conversations(phone) VALUES(?)", json!([thread]))?;
                self.exec("UPDATE conversations SET draft=? WHERE phone=?", json!([text, thread]))?;
                self.close(1);
                self.refresh();
            }
            "entityTap" => {
                let kind = s(&a[1]);
                let value = s(&a[2]);
                match kind {
                    "address" => { self.call(json!(["openMaps", value]))?; }
                    "date" => {
                        let start_ms = a[3].as_i64().unwrap_or(0);
                        let end_ms = a[4].as_i64().unwrap_or(start_ms + 3_600_000);
                        let snippet = s(&a[5]);
                        let now = self.p["now"].as_i64().unwrap_or(0);
                        let zone = self.p["zone"].as_i64().unwrap_or(0);
                        let ents = crate::entities::detect(snippet, now, zone);
                        let loc = ents.iter().find(|e| e.kind == "address").map(|e| e.value.clone()).unwrap_or_default();
                        let clean_title: String = snippet.lines().next().unwrap_or(snippet).split("http").next().unwrap_or(snippet).trim().chars().take(60).collect();
                        let title = if clean_title.is_empty() { "Event".to_string() } else { clean_title };
                        self.call(json!(["openCalendarInsert", title, start_ms, end_ms, loc]))?;
                    }
                    "otp" => {
                        self.call(json!(["copy", value]))?;
                        self.toast(&format!("Copied code {value}"));
                    }
                    "url" => { self.call(json!(["openUrl", value]))?; }
                    "email" => { self.call(json!(["openEmail", value]))?; }
                    "phone" => { self.call(json!(["openDial", value]))?; }
                    _ => (),
                }
            }
            "playAudio" => {
                self.call(json!(["playAudio", a[1]]))?;
            }
            "searchFilter" => {
                let val = s(&a[1]).to_owned();
                self.nav["searchFilter"] = if s(&self.nav["searchFilter"]) == val { json!("") } else { json!(val) };
                self.nav["limit"] = json!(0);
                self.refresh();
            }
            "swipeSetting" => {
                let key = s(&a[1]).to_owned(); // swipeLeft or swipeRight
                let choices = hub::SWIPES;
                let idx = num(&self.fields[&key]) as usize;
                let val = choices.get(idx).copied().unwrap_or("archive");
                self.store(json!({ (key): val }))?;
                self.toast("Swipe action saved");
                self.refresh();
            }
            "calendarScreen" => {
                let thread = s(&a[1]).to_owned();
                let now = self.p["now"].as_i64().unwrap_or(0);
                let day_end = now + 86_400_000;
                let week_end = now + 7 * 86_400_000;
                let fb = self.call(json!(["calendarFreeBusy", now, day_end])).unwrap_or_else(|_| json!({"ok":false,"error":"Calendar permission needed"}));
                let evs = self.call(json!(["calendarList", now, week_end])).unwrap_or_else(|_| json!({"ok":false,"error":"Calendar permission needed"}));
                let mut n = vec![
                    note("C12 Calendar integration: check availability and create events via Android's CalendarContract."),
                ];
                if fb["ok"] == true && evs["ok"] == true {
                    let busy_24h = num(&fb["busyCount"]);
                    n.push(accent(if busy_24h == 0 {
                        "Next 24h availability: Free (0 events)".to_string()
                    } else {
                        format!("Next 24h availability: Busy ({busy_24h} event(s))")
                    }));
                    let list = items(&evs["events"]);
                    if list.is_empty() {
                        n.push(note("No upcoming events in the next 7 days."));
                    } else {
                        n.push(label(format!("{} upcoming event(s) in the next 7 days", list.len()), 15, "ink"));
                        for e in list.iter().take(12) {
                            n.push(note(format!("• {} ({})", s(&e["title"]), s(&e["when"]))));
                        }
                    }
                    if evs["canWrite"] == false {
                        n.push(note("Calendar write permission is not granted yet. Tapping Create calendar event will request write access."));
                    }
                    n.push(field("calTitle", "Event title", "", "text"));
                    n.push(field("calLocation", "Location (optional)", "", "text"));
                    n.push(field("calMins", "Starts in minutes (e.g. 60)", "60", "digits"));
                    n.push(primary("Create calendar event", json!(["calendarCreateSave", thread])));
                } else {
                    n.push(note(s(&evs["error"])));
                    n.push(primary("Allow Calendar read & write access", json!(["permissionCalendar"])));
                    n.push(button("Open Calendar app instead", json!(["openCalendarInsert", "New event", now + 3_600_000, now + 7_200_000, ""])));
                }
                self.show("Calendar", n);
            }
            "permissionCalendar" => {
                self.call(json!(["permissionCalendar"]))?;
            }
            "retryMessage" => {
                let id = &a[1];
                let rows = self.query(
                    "SELECT sender,body,stamp,EXISTS(SELECT 1 FROM attachments WHERE message_id=m.id) OR (thread>0 AND (SELECT count(*) FROM members WHERE thread=m.thread)>1) FROM messages m WHERE id=? AND source='Sent' AND (reason='Send failed' OR reason LIKE 'Not sent%')",
                    json!([id]))?;
                if let Some(r) = items(&rows).first() {
                    if num(&r[3]) != 0 {
                        // Reuse the exact carrier packet, including every recipient and file.
                        self.call(json!(["retryMms",id,r[2]]))?;
                    } else {
                        self.call(json!(["retrySms",id,r[0],r[1]]))?;
                    }
                    self.toast("Retry submitted");
                    self.refresh();
                }
            }
            "batchStar" => {
                let ids: Vec<V> = items(&self.nav["selectedList"]).to_vec();
                for id in &ids {
                    self.exec("UPDATE messages SET starred=CASE WHEN starred=0 THEN 1 ELSE 0 END WHERE id=?", json!([id]))?;
                }
                self.nav["selected"] = json!("");
                self.nav["selectedList"] = json!([]);
                self.toast(&format!("Updated {} message(s)", ids.len()));
                self.refresh();
            }
            "batchArchive" => {
                let ids: Vec<V> = items(&self.nav["selectedList"]).to_vec();
                for id in &ids {
                    self.exec("UPDATE messages SET archived=1 WHERE id=?", json!([id]))?;
                }
                self.nav["selected"] = json!("");
                self.nav["selectedList"] = json!([]);
                self.toast(&format!("Archived {} message(s)", ids.len()));
                self.refresh();
            }
            "batchDelete" => {
                let count = items(&self.nav["selectedList"]).len();
                self.confirm(
                    &format!("Delete {count} selected messages?"),
                    "These messages will be permanently removed from Spam Denied.",
                    json!(["batchDeleteConfirmed"]),
                );
            }
            "batchDeleteConfirmed" => {
                let ids: Vec<V> = items(&self.nav["selectedList"]).to_vec();
                for id in &ids {
                    self.exec("DELETE FROM attachments WHERE message_id=?", json!([id]))?;
                    self.exec("DELETE FROM messages WHERE id=?", json!([id]))?;
                }
                self.nav["selected"] = json!("");
                self.nav["selectedList"] = json!([]);
                self.close(2);
                self.toast(&format!("Deleted {} message(s)", ids.len()));
                self.refresh();
            }
            "threadMedia" => {
                let thread = s(&a[1]).to_owned();
                let mut n = vec![note("Photos, files and links shared in this conversation.")];
                let att_sql = if let Some(tid) = thread.strip_prefix("group:").and_then(|x| x.parse::<i64>().ok()) {
                    ("SELECT a.name,a.mime,a.path,a.text FROM attachments a JOIN messages m ON m.id=a.message_id WHERE m.thread=? ORDER BY a.id DESC LIMIT 50", json!([tid]))
                } else {
                    ("SELECT a.name,a.mime,a.path,a.text FROM attachments a JOIN messages m ON m.id=a.message_id WHERE m.sender=? ORDER BY a.id DESC LIMIT 50", json!([thread]))
                };
                if let Ok(rows) = self.query(att_sql.0, att_sql.1) {
                    if !items(&rows).is_empty() {
                        n.push(label("Files & media", 16, "ink"));
                        for r in items(&rows) {
                            let label_txt = format!("{} ({})", s(&r[0]), s(&r[1]));
                            n.push(button(label_txt, json!(["openAttachment", r[2], r[1]])));
                        }
                    }
                }
                let link_sql = if let Some(tid) = thread.strip_prefix("group:").and_then(|x| x.parse::<i64>().ok()) {
                    ("SELECT body FROM messages WHERE thread=? AND (instr(lower(body),'http://')>0 OR instr(lower(body),'https://')>0 OR instr(lower(body),'www.')>0) ORDER BY stamp DESC LIMIT 30", json!([tid]))
                } else {
                    ("SELECT body FROM messages WHERE sender=? AND (instr(lower(body),'http://')>0 OR instr(lower(body),'https://')>0 OR instr(lower(body),'www.')>0) ORDER BY stamp DESC LIMIT 30", json!([thread]))
                };
                if let Ok(rows) = self.query(link_sql.0, link_sql.1) {
                    let mut links = vec![];
                    for r in items(&rows) {
                        for e in crate::entities::detect(s(&r[0]), 0, 0) {
                            if e.kind == "url" { links.push(e.value); }
                        }
                    }
                    if !links.is_empty() {
                        n.push(label("Links", 16, "ink"));
                        for u in links.iter().take(25) {
                            n.push(button(u, json!(["openUrl", u])));
                        }
                    }
                }
                if n.len() == 1 {
                    n.push(note("No media, files or links in this conversation yet."));
                }
                self.show("Media, files & links", n);
            }
            "openAttachment" => {
                self.call(json!(["openAttachment", a[1], a[2]]))?;
            }
            "openUrl" => {
                self.call(json!(["openUrl", a[1]]))?;
            }
            "takePhoto" => {
                self.close(1);
                self.call(json!(["takePhoto"]))?;
            }
            "shareGpsLocation" => {
                let thread = s(&a[1]).to_owned();
                self.close(1);
                self.call(json!(["shareGpsLocation", thread]))?;
            }
            "selectSim" => {
                let sid = num(&a[1]);
                self.store(json!({"defaultSim": sid}))?;
                self.toast("Default SIM updated");
                self.refresh();
            }
            "calendarCreateSave" => {
                let thread = s(&a[1]).to_owned();
                if self.call(json!(["calendarCanWrite"])).ok() == Some(json!(false)) {
                    self.call(json!(["permissionCalendar"]))?;
                    self.toast("Allow Calendar write permission, then tap Create calendar event again.");
                    return Ok(());
                }
                let title = s(&self.fields["calTitle"]).trim().to_owned();
                required(&title, "Type an event title")?;
                let loc = s(&self.fields["calLocation"]).trim().to_owned();
                let mins = s(&self.fields["calMins"]).trim().parse::<i64>().unwrap_or(60).max(1);
                let now = self.p["now"].as_i64().unwrap_or(0);
                let start_ms = now + mins * 60_000;
                let end_ms = start_ms + 3_600_000;
                let res = self.call(json!(["calendarCreate", title, start_ms, end_ms, loc, format!("Created from Spam Denied ({thread})")]))?;
                if res["ok"] == true {
                    self.toast("Calendar event created");
                    self.close(1);
                    self.parity(&json!(["calendarScreen", thread]))?;
                } else if res["needsPermission"] == true {
                    self.call(json!(["permissionCalendar"]))?;
                    self.toast(s(&res["error"]));
                } else {
                    self.toast(s(&res["error"]));
                }
            }
            _ => (),
        }
        Ok(())
    }
}
