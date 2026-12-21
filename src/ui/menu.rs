//! One settings menu. From the conversation list it holds the global settings; inside a
//! conversation it holds that conversation's settings, which override the global ones.
use super::*;

// Every global setting, so settings search can find it: (title, where it lives, action).
const INDEX: &[(&str, &str, &str, &str)] = &[
    ("Keyword replies · mortgage, insurance, neighborhood, spam reports", "AI", "kwHome", ""),
    ("Daily spam digest · company recognition · reporting center", "AI", "hubCenter", ""),
    ("Swipe left or right · change category", "Message", "settingsGroup", "Conversation list"),
    ("Under attack", "Filter › Junk handling", "settingsGroup", "Junk handling"),
    ("Auto-archive new junk", "Filter › Junk handling", "settingsGroup", "Junk handling"),
    ("Keep new junk only in Spam Denied", "Filter › Junk handling", "settingsGroup", "Junk handling"),
    ("Area codes · block or allow whole area codes", "Filter", "areas", ""),
    ("Smart filtering", "Filter", "smart", ""),
    ("Filter settings · keywords and options", "Filter", "filterSettings", ""),
    ("Calls · call screening and spam lists", "Filter", "calls", ""),
    ("Shared phone prefixes", "Filter › Calls", "prefixes", ""),
    ("Number subscriptions · FTC, FCC, Castle", "Filter › Calls", "feeds", ""),
    ("Check a number · API keys", "Filter › Calls", "lookup", ""),
    ("Rules", "Filter", "nav", "Rules"),
    ("Filter stats", "Filter", "nav", "Stats"),
    ("Junk messages", "Filter", "nav", "Junk"),
    ("Delivery queue", "Filter", "queue", ""),
    ("Test a message", "Filter", "test", ""),
    ("Ask about filtering", "Filter", "ask", ""),
    ("Message previews · heads-up banners · pop-up test", "Message › Notifications", "messagePreviews", ""),
    ("Alert categories · which categories notify, junk and promotion notifications", "Message › Notifications", "alerts", ""),
    ("Notification permission & channels", "Message › Notifications", "notification", ""),
    ("Chat apps & duplicate alerts", "Message › Notifications", "chats", ""),
    ("Screenshots and screen recording", "Message › Privacy", "settingsGroup", "Privacy"),
    ("Group messages into conversations", "Message › Conversation list", "settingsGroup", "Conversation list"),
    ("Archived conversations", "Message", "nav", "Archive"),
    ("Default SMS app", "Message › Default app & access", "smsRole", ""),
    ("What works with and without default", "Message › Default app & access", "capabilities", ""),
    ("Guided setup", "Message › Default app & access", "welcome", ""),
    ("Message access · permissions", "Message › Default app & access", "setup", ""),
    ("Texts while the phone is closed · battery", "Message › Default app & access", "battery", ""),
    ("MMS attachments", "Message › Default app & access", "media", ""),
    ("Data & history · import, backup, export", "Message › Data & diagnostics", "data", ""),
    ("Diagnostics", "Message › Data & diagnostics", "diagnostics", ""),
    ("Pause AI in a conversation after I reply manually", "AI › AI responses", "settingsGroup", "AI responses"),
    ("Optional rule: skip codes, bank and payment texts · sensitive", "AI › AI responses", "settingsGroup", "AI responses"),
    ("Instructions for AI replies · how the AI replies, rules", "AI › AI responses", "settingsGroup", "AI responses"),
    ("AI replies (global) · master switch", "AI › AI responses", "settingsGroup", "AI responses"),
    ("Reply to unknown numbers", "AI › AI responses", "settingsGroup", "AI responses"),
    ("AI replies by contact · per person on/off", "AI › AI responses", "aiContacts", ""),
    ("Excluded numbers · AI off for specific numbers", "AI › AI responses", "aiExcluded", ""),
    ("AI setup assistant", "AI", "assistantSetup", ""),
    ("Automations · keyword replies, away message, menus, follow-ups, knowledge answers", "Automations", "automations", ""),
    ("Opt-outs · STOP and START", "Automations", "autoOptOuts", ""),
    ("Owner commands · control by text", "Automations", "autoOwner", ""),
    ("Guardrails · optional checks on automated replies", "Automations", "autoGuard", ""),
    ("Reply library · saved replies", "Automations", "autoLibrary", ""),
    ("Automation simulator · try a message", "Automations", "autoSim", ""),
    ("Optional: hide numbers, links and emails from AI models on other computers · privacy mask", "AI › AI responses", "settingsGroup", "AI responses"),
    ("Default texting app", "Settings", "requestRole", ""),
    ("Appearance · colors, brightness, theme, bubbles", "Message", "appearance", ""),
    ("My tone & voice · auto-learn from sent messages", "AI › AI responses", "settingsGroup", "AI responses"),
    ("AI replies in a row", "AI › AI responses", "aiLimit", ""),
    ("AI reply pace / cooldown", "AI › AI responses", "aiPace", ""),
    ("Category handling · which categories AI answers", "AI", "settingsGroup", "Category handling"),
    ("Models · configured model, on-device, providers", "AI", "models", ""),
    ("Background & models", "AI", "background", ""),
    ("Ask Spam Denied", "AI", "ask", ""),
];
pub(super) const THREAD_KEYS: [&str; 6] = ["alerts", "speak", "aiLimit", "manualOverride", "sensitive", "instructions"];

fn entry(title: &str, act: &str, arg: &str) -> V {
    if arg.is_empty() {
        button(title, json!([act]))
    } else {
        button(title, json!([act, arg]))
    }
}
fn row(title: &str, status: String, act: V) -> V {
    json!(["button", format!("{title}\n{status}"), act, false])
}
fn count(n: i64, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}
fn on_off(v: &str) -> &'static str {
    if v == "on" { "On" } else { "Off" }
}
pub(super) fn pace_text(sec: i64) -> String {
    if sec <= 0 { "instant (0s)".to_owned() } else if sec == 60 { "60s (1 min)".to_owned() } else { format!("{sec}s") }
}
pub(super) fn limit_text(n: i64) -> String {
    if n == 0 { "unlimited".into() } else { n.to_string() }
}

impl Ui<'_> {
    fn thread_value(&mut self, phone: &str, key: &str) -> Result<Option<String>> {
        let rows = self.query("SELECT value FROM thread_settings WHERE phone=? AND key=?", json!([phone, key]))?;
        Ok(rows[0][0].as_str().map(String::from))
    }
    fn sender_rule(&mut self, phone: &str) -> Result<Option<(i64, String)>> {
        let rows = self.query("SELECT id,kind FROM rules WHERE kind IN ('Trust','Sender') AND enabled=1", json!([]))?;
        let all = self.query("SELECT id,kind,value FROM rules WHERE kind IN ('Trust','Sender')", json!([]))?;
        let _ = rows;
        for r in items(&all) {
            if crate::phone::addr(s(&r[2])) == crate::phone::addr(phone) {
                return Ok(Some((num(&r[0]), s(&r[1]).to_owned())));
            }
        }
        Ok(None)
    }
    pub(super) fn thread_name(&mut self, phone: &str) -> Result<String> {
        self.title_of(phone)
    }
    fn global_status(&mut self) -> Result<(String, String, String)> {
        let rules = self.query("SELECT count(*),coalesce(sum(kind='Area'),0) FROM rules WHERE enabled=1", json!([]))?;
        let held = if self.p["localJunk"] != false && flag(&self.p["primary"]) { "junk held privately" } else { "junk sorted into Junk" };
        let filter = format!("{} · {} · {held}", count(num(&rules[0][0]), "rule"), count(num(&rules[0][1]), "area code"));
        let alerts = (0..5).filter(|i| self.p[format!("alert{i}")].as_bool().unwrap_or(*i != 1 && *i != 4)).count();
        let message = format!(
            "Alerts for {alerts} of 5 categories · {}",
            if flag(&self.p["primary"]) { "default SMS app" } else { "not the default SMS app" }
        );
        let ai_on = {
            let mut ai = super::ai_contacts::AiStore { host: &mut *self.host };
            json!([[ai.on_count()]])
        };
        let model = format!("Background default - {}", phone::route_label(&self.p, s(&self.p["backgroundReply"])));
        let ai = format!(
            "AI on in {} · {model} · {} in a row · {} cooldown",
            count(num(&ai_on[0][0]), "conversation"),
            limit_text(self.p["aiMaxReplies"].as_i64().unwrap_or(3)),
            pace_text(self.p["aiCooldownSec"].as_i64().unwrap_or(60))
        );
        Ok((filter, message, ai))
    }
    fn thread_status(&mut self, phone: &str) -> Result<(String, String, String)> {
        let filter = match self.sender_rule(phone)? {
            Some((_, k)) if k == "Trust" => "Custom for this thread · always allow".to_owned(),
            Some(_) => "Custom for this thread · always block".to_owned(),
            None => "Inherited from global".to_owned(),
        };
        let mut custom = vec![];
        for k in ["alerts", "speak"] {
            if let Some(v) = self.thread_value(phone, k)? {
                custom.push(format!("{} {}", if k == "alerts" { "alerts" } else { "read aloud" }, on_off(&v).to_lowercase()));
            }
        }
        let message = if custom.is_empty() { "Inherited from global".to_owned() } else { format!("Custom for this thread · {}", custom.join(", ")) };
        let cfg = self.call(json!(["agentRead", phone]))?;
        let mode = match s(&cfg[0]) { "AUTO_REPLY" => "auto-reply", "DRAFT_ONLY" => "drafts", _ => "off" };
        let limit = self.thread_value(phone, "aiLimit")?;
        let custom_ai = mode != "off" || limit.is_some() || ["manualOverride", "sensitive", "instructions"].iter().any(|k| self.thread_value(phone, k).ok().flatten().is_some());
        let model = phone::route_label(&self.p, s(&cfg[2]));
        let ai = if custom_ai { format!("Custom for this thread · AI {mode} · {model}") } else { format!("Inherited from global · {model}") };
        Ok((filter, message, ai))
    }
    fn setting(&self, title: &str, custom: Option<&str>, inherited: &str, choices: &[(&str, &str)], key: &str) -> Nodes {
        let status = match custom {
            Some(v) => format!("Custom for this thread · {}", choices.iter().find(|c| c.1 == v).map(|c| c.0).unwrap_or(v)),
            None => format!("Inherited from global · {inherited}"),
        };
        let mut n = vec![accent(title), note(status)];
        n.push(line(choices.iter().map(|(t, v)| {
            json!(["button", t, ["threadSet", key, v], custom == Some(*v)])
        }).collect()));
        if custom.is_some() {
            n.push(button("Reset to global", json!(["threadSet", key, ""])));
        }
        n
    }
    pub(super) fn menu(&mut self, a: &V) -> Result {
        let thread = s(&self.nav["thread"]).to_owned();
        match s(&a[0]) {
            "settings" if !thread.is_empty() => {
                let (f, m, ai) = self.thread_status(&thread)?;
                let name = self.thread_name(&thread)?;
                let tm = self.thread_meta_one(&thread);
                let group_node = if thread.starts_with("group:") {
                    let tid: i64 = thread.strip_prefix("group:").and_then(|x| x.parse().ok()).unwrap_or(0);
                    let mems = self.members(tid).unwrap_or_default();
                    json!(["stack", [
                        note(format!("Group members ({}): {}", mems.len(), mems.join(", "))),
                        field("groupName", "Custom group name", &tm.custom_name, "text"),
                        primary("Save group name", json!(["renameGroup", thread]))
                    ]])
                } else {
                    note("")
                };
                let ai_switch = self.ai_thread_switch(&thread)?;
                self.show(
                    &format!("{name} settings"),
                    vec![
                        ai_switch,
                        line(vec![button("Change category",json!(["hubCategory",thread])),button("Summary",json!(["hubSummary",thread,self.nav["source"]]))]),
                        note("These settings apply only to this conversation and override the global settings."),
                        line(vec![
                            button(if tm.pinned { "Unpin" } else { "Pin" }, json!(["pinThread", thread])),
                            button(if tm.archived { "Unarchive" } else { "Archive" }, json!(["archiveThread", thread])),
                            button(if tm.muted { "Unmute" } else { "Mute" }, json!(["muteThread", thread])),
                        ]),
                        line(vec![
                            button("Mark unread / read", json!(["toggleUnread", thread])),
                            button("Schedule send", json!(["schedulePrompt", thread])),
                            button("Delete thread", json!(["deleteThread", thread])),
                        ]),
                        row("Filter", f, json!(["threadGroup", "Filter"])),
                        row("Message", m, json!(["threadGroup", "Message"])),
                        row("Keyword replies", "Global rules and spam reports".into(), json!(["kwHome"])),
                        row("AI", ai, json!(["threadGroup", "AI"])),
                        row("Automations", "Follow-ups, takeover and what automations remember".into(), json!(["autoThread", thread])),
                        row("Media, files & links", "Photos, documents and links in this conversation".into(), json!(["threadMedia", thread])),
                        button("Set contact photo", json!(["pickAvatar", thread])),
                        button("Calendar (C12 availability & events)", json!(["calendarScreen", thread])),
                        group_node,
                        button("Reset all to global", json!(["threadReset"])),
                    ],
                );
            }
            "settings" => {
                let (f, m, ai) = self.global_status()?;
                self.show(
                    "Settings",
                    vec![
                        searchbar("q", "Search all settings", "", json!(["settingsSearch"])),
                        button("Set up with AI assistant", json!(["assistantSetup", ""])),
                        row(
                            "Default texting app",
                            if flag(&self.p["primary"]) { "Default SMS app".into() } else { "Not default · Tap to set as default SMS app".into() },
                            json!(["requestRole"]),
                        ),
                        row("Filter", f, json!(["settingsGroup", "Filter"])),
                        row("Message", m, json!(["settingsGroup", "Message"])),
                        row("Keyword replies", "Silent screening and spam reports".into(), json!(["kwHome"])),
                        row("AI", ai, json!(["settingsGroup", "AI"])),
                        row("Automations", "Keyword replies, menus, follow-ups, away messages and more".into(), json!(["automations"])),
                        note("Open a conversation and use its menu for settings that apply to that conversation only."),
                    ],
                );
            }
            "settingsSearch" => {
                let scope = s(&a[1]).to_owned();
                let q = s(&self.fields["q"]).trim().to_lowercase();
                required(&q, "Type what you are looking for")?;
                let words: Vec<&str> = q.split_whitespace().map(|w| if w.len() > 3 { w.trim_end_matches('s') } else { w }).collect();
                let n: Nodes = INDEX
                    .iter()
                    .filter(|(t, w, _, _)| {
                        let hay = format!("{t} {w}").to_lowercase();
                        (scope.is_empty() || w.starts_with(scope.as_str())) && words.iter().all(|x| hay.contains(x))
                    })
                    .map(|(t, w, act, arg)| {
                        let b = entry(&format!("{t}\n{w}"), act, arg);
                        b
                    })
                    .collect();
                let n = if n.is_empty() { vec![note(if scope.is_empty() { "No setting matches. Try another word.".to_owned() } else { format!("No {scope} setting matches. Search from the top of Settings to look everywhere.") })] } else { n };
                self.show("Search results", n);
            }
            "settingsGroup" => {
                let name = s(&a[1]).to_owned();
                let n = match name.as_str() {
                    "Filter" => vec![
                        link("Junk handling", "junkHandling"),
                        link("Area codes", "areas"),
                        link("Smart filtering", "smart"),
                        link("Filter settings", "filterSettings"),
                        link("Calls and spam lists", "calls"),
                        button("Rules", json!(["nav", "Rules"])),
                        button("Filter stats", json!(["nav", "Stats"])),
                        button("Junk messages", json!(["nav", "Junk"])),
                        link("Delivery queue", "queue"),
                        link("Test a message", "test"),
                        link("Ask about filtering", "ask"),
                    ],
                    "Junk handling" => vec![
                        self.toggle("attack", "Under attack", false),
                        self.toggle("archive", "Auto-archive new junk", false),
                        self.toggle("localJunk", "Keep new junk only in Spam Denied", true),
                        note("Keeping junk out of the system inbox needs the default SMS role. Held texts stay recoverable here."),
                    ],
                    "Message" => vec![
                        link("Appearance & Colors", "appearance"),
                        json!(["button", "Notifications", ["settingsGroup", "Notifications"], false]),
                        json!(["button", "Privacy", ["settingsGroup", "Privacy"], false]),
                        json!(["button", "Conversation list", ["settingsGroup", "Conversation list"], false]),
                        button("Archived conversations", json!(["nav", "Archive"])),
                        button("Calendar (C12 availability & events)", json!(["calendarScreen", ""])),
                        json!(["button", "Default app & access", ["settingsGroup", "Default app & access"], false]),
                        json!(["button", "Data & diagnostics", ["settingsGroup", "Data & diagnostics"], false]),
                    ],
                    "Notifications" => vec![
                        link("Message banners by category","messagePreviews"),
                        link("Daily spam digest","hubDigest"),
                        link("Alert categories", "alerts"),
                        link("Notification permission & channels", "notification"),
                        link("Chat apps & duplicate alerts", "chats"),
                    ],
                    "Privacy" => vec![
                        self.toggle("privacyScreen", "Block screenshots and screen recording", false),
                        note("Off by default. Turn on to hide Spam Denied from screenshots, screen recording and the recent apps preview."),
                    ],
                    "Conversation list" => {
                        let swipe_opts = hub::LABELS;
                        let swipe_vals = hub::SWIPES;
                        let sl = swipe_vals.iter().position(|x| *x == self.p["swipeLeft"].as_str().unwrap_or("category")).unwrap_or(5);
                        let sr = swipe_vals.iter().position(|x| *x == self.p["swipeRight"].as_str().unwrap_or("archive")).unwrap_or(0);
                        let mut v = vec![
                            note("Default inbox filter · the tab the Inbox opens on"),
                            {
                                let cur = s(&self.p["defaultInboxFilter"]);
                                let idx = super::inbox::INBOX_DEFAULTS.iter().position(|x| *x == cur).unwrap_or(0);
                                choose("defaultInboxFilter", &super::inbox::INBOX_DEFAULTS, idx)
                            },
                            button("Save default inbox filter", json!(["defaultInboxFilter"])),
                            note("Contacts is the default. It shows only conversations with people saved in your phone contacts."),
                            self.toggle("group", "Group messages into conversations", true),
                            note("Off shows every message on its own row."),
                            self.toggle("deliveryReports", "Request SMS delivery reports", false),
                            note("Swipe left on a conversation"),
                            choose("swipeLeft", &swipe_opts, sl),
                            button("Save swipe left", json!(["swipeSetting", "swipeLeft"])),
                            note("Swipe right on a conversation"),
                            choose("swipeRight", &swipe_opts, sr),
                            button("Save swipe right", json!(["swipeSetting", "swipeRight"])),
                        ];
                        let sims = items(&self.p["sims"]);
                        if sims.len() > 1 {
                            v.push(note("Default SIM for outgoing SMS"));
                            let cur_sub = num(&self.p["defaultSim"]);
                            for sim in sims {
                                let sid = num(&sim["id"]);
                                let lbl = format!("{}{}", s(&sim["name"]), if sid == cur_sub { " (active)" } else { "" });
                                v.push(button(lbl, json!(["selectSim", sid])));
                            }
                        }
                        v
                    },
                    "Default app & access" => vec![
                        link("What works with and without default", "capabilities"),
                        link("Default SMS app", "smsRole"),
                        link("Guided setup", "welcome"),
                        link("Message access", "setup"),
                        if flag(&self.p["battery"]) {
                            note("Battery optimization is off for Spam Denied, so texts and alerts arrive while the phone is closed.")
                        } else {
                            link("Allow texts while the phone is closed", "battery")
                        },
                        link("MMS attachments", "media"),
                    ],
                    "Data & diagnostics" => vec![link("Data & history", "data"), link("Diagnostics", "diagnostics")],
                    "AI" => vec![
                        link("Reporting center","hubCenter"),
                        link("Keyword replies and spam reports","kwHome"),
                        json!(["button", "AI responses", ["settingsGroup", "AI responses"], false]),
                        json!(["button", "Category handling", ["settingsGroup", "Category handling"], false]),
                        link("Models", "models"),
                        link("Background & models", "background"),
                        link("Ask Spam Denied", "ask"),
                    ],
                    "AI responses" => {
                        let mut ai = super::ai_contacts::AiStore { host: &mut *self.host };
                        let global_on = ai.flag("aiReplies", true);
                        let unknown_on = ai.flag("aiUnknown", true);
                        let excluded = ai.excluded_keys().len();
                        vec![
                        accent("AI replies"),
                        link(&format!("Background replies - {}", phone::route_label(&self.p,s(&self.p["backgroundReply"]))),"replyBackground"),
                        json!(["switch", "aiReplies", "AI replies (global)", global_on, ["aiGlobalSet", "aiReplies"]]),
                        note(if global_on { "On: the AI replies automatically to unknown numbers and others, except contacts and numbers switched off." } else { "Off: the AI does not reply to anyone. Your per-contact choices are kept." }),
                        json!(["switch", "aiUnknown", "Reply to unknown numbers", unknown_on, ["aiGlobalSet", "aiUnknown"]]),
                        note("On by default. Off: numbers not in your contacts never get an AI reply."),
                        {
                            let all_contacts = ai.flag("aiContactsAll", false);
                            json!(["switch", "aiContactsAll", "Allow AI replies to all contacts", all_contacts, ["aiGlobalSet", "aiContactsAll"]])
                        },
                        note("Off by default: saved contacts never get AI replies unless you switch that contact on below or in the conversation's menu. On: saved contacts follow the global AI replies switch, except contacts switched off."),
                        row("AI replies by contact", "Every contact and everyone you have texted, A to Z, each with an on/off switch".into(), json!(["aiContacts"])),
                        row("Excluded numbers", format!("{excluded} with AI replies off · add, pick a contact, remove, search"), json!(["aiExcluded"])),
                        note("You can also switch AI replies for one contact from that conversation's menu, or by long-pressing the conversation in the list. Spam Denied does not have to be the default SMS app for AI replies."),
                        self.toggle("manualOverride", "Pause AI in a conversation after I reply manually", false),
                        accent("How the AI replies"),
                        note("Your own rules for every AI reply, in plain words, for example “never discuss money or account details” or “keep scammers talking and ask who they work for”. A conversation can have its own instructions that replace these."),
                        field("aiInstructions", "Instructions for AI replies", s(&self.p["aiInstructions"]), "lines"),
                        button("Save instructions", json!(["aiInstructionsSave"])),
                        accent("My tone & voice"),
                        self.toggle("aiLearnTone", "Auto-learn my tone from sent messages", true),
                        note("Automatically samples your recent sent texts in each thread (and across your inbox for new contacts) so the AI mirrors how you actually talk."),
                        field("aiTone", "My tone & style notes (e.g. short, casual, direct, playful)", s(&self.p["aiTone"]), "lines"),
                        button("Save tone notes", json!(["aiToneSave"])),
                        self.toggle("aiSensitive", "Optional rule: skip codes, bank and payment texts", false),
                        note("Off by default. When on, the AI leaves texts with one-time codes, account, card, payment or bank words, or 4–8 digit numbers for you, and the conversation shows why."),
                        self.toggle("aiMask", "Optional: hide numbers, links and emails from AI models on other computers", false),
                        link(&format!("AI replies in a row: {}", limit_text(self.p["aiMaxReplies"].as_i64().unwrap_or(3))), "aiLimit"),
                        link(&format!("AI reply pace / cooldown: {}", pace_text(self.p["aiCooldownSec"].as_i64().unwrap_or(60))), "aiPace"),
                    ]
                    }
                    "Category handling" => {
                        let mut n = vec![note("Which categories the AI may answer automatically in conversations where AI is on. Codes, bank and payment texts follow the skip setting under AI responses.")];
                        for (i, c) in CATS.iter().enumerate() {
                            n.push(self.toggle(&format!("aiCat{i}"), &format!("{c}: AI may answer"), i == 0));
                        }
                        n
                    }
                    _ => return Err("Unknown settings group".into()),
                };
                let mut n = n;
                if matches!(name.as_str(), "Filter" | "Message" | "AI") {
                    n.insert(0, searchbar("q", &format!("Search {name} settings"), "", json!(["settingsSearch", name])));
                    n.push(button(format!("Set up {name} with AI assistant"), json!(["assistantSetup", name])));
                }
                self.show(&name, n);
            }
            "junkHandling" => self.menu(&json!(["settingsGroup", "Junk handling"]))?,
            "threadGroup" => {
                required(&thread, "Open a conversation first")?;
                let group = s(&a[1]).to_owned();
                let mut n = vec![];
                match group.as_str() {
                    "Filter" => {
                        let rule = self.sender_rule(&thread)?;
                        let status = match &rule {
                            Some((_, k)) if k == "Trust" => "Custom for this thread · always allow",
                            Some(_) => "Custom for this thread · always block",
                            None => "Inherited from global · area codes, lists and content filters apply",
                        };
                        n.extend([accent("Sender"), note(status)]);
                        n.push(line(vec![
                            json!(["button", "Always allow", ["threadRule", "Trust"], matches!(&rule, Some((_, k)) if k == "Trust")]),
                            json!(["button", "Always block", ["threadRule", "Sender"], matches!(&rule, Some((_, k)) if k == "Sender")]),
                        ]));
                        if rule.is_some() {
                            n.push(button("Reset to global", json!(["threadRule", ""])));
                        }
                    }
                    "Message" => {
                        let alerts = self.thread_value(&thread, "alerts")?;
                        let speak = self.thread_value(&thread, "speak")?;
                        n.extend(self.setting("Notifications", alerts.as_deref(), "category alert settings", &[("On", "on"), ("Off", "off")], "alerts"));
                        n.extend(self.setting("Read new messages aloud", speak.as_deref(), "off", &[("On", "on"), ("Off", "off")], "speak"));
                    }
                    "AI" => {
                        let sw = self.ai_thread_switch(&thread)?;
                        let active=sw[3]==true;
                        n.push(sw);
                        let cfg = self.call(json!(["agentRead", thread]))?;
                        let mode = match s(&cfg[0]) { "AUTO_REPLY" => Some("Auto-reply"), "DRAFT_ONLY" => Some("Draft only"), _ => None };
                        n.extend([
                            accent("AI mode"),
                            note(match mode { Some(m) => format!("Custom for this thread · {m}"), None if active => "Inherited from global · Auto-reply".to_owned(), None => "Inherited from global · Off".to_owned() }),
                            link("Background replies", "replyBackground"),
                            button("Change AI mode and goal", json!(["agent", thread, true])),
                        ]);
                        if mode.is_some() {
                            n.push(button("Reset to global", json!(["threadAiOff"])));
                        }
                        let global = limit_text(self.p["aiMaxReplies"].as_i64().unwrap_or(3));
                        let limit = self.thread_value(&thread, "aiLimit")?;
                        n.extend(self.setting("AI replies in a row", limit.as_deref(), &global, &[("1", "1"), ("3", "3"), ("5", "5"), ("10", "10"), ("No limit", "0")], "aiLimit"));
                        let manual = self.thread_value(&thread, "manualOverride")?;
                        let g = if flag(&self.p["manualOverride"]) { "on" } else { "off" };
                        n.extend(self.setting("Pause AI after I reply manually", manual.as_deref(), g, &[("On", "on"), ("Off", "off")], "manualOverride"));
                        let sens = self.thread_value(&thread, "sensitive")?;
                        let g = if self.p["aiSensitive"] == true { "on" } else { "off" };
                        n.extend(self.setting("Optional rule: skip codes, bank and payment texts", sens.as_deref(), g, &[("On", "on"), ("Off", "off")], "sensitive"));
                        let own = self.thread_value(&thread, "instructions")?;
                        let global = s(&self.p["aiInstructions"]).trim().to_owned();
                        n.push(accent("How the AI replies here"));
                        n.push(note(match &own {
                            Some(_) => "Custom for this thread · replaces the global instructions".to_owned(),
                            None if global.is_empty() => "Inherited from global · no instructions".to_owned(),
                            None => format!("Inherited from global · {global}"),
                        }));
                        n.push(field("threadInstructions", "Instructions for this conversation", own.as_deref().unwrap_or(""), "lines"));
                        n.push(button("Save for this conversation", json!(["threadInstructionsSave"])));
                        if own.is_some() {
                            n.push(button("Reset instructions to global", json!(["threadSet", "instructions", ""])));
                        }
                    }
                    _ => return Err("Unknown settings group".into()),
                }
                self.show(&format!("{group} for this conversation"), n);
            }
            "threadSet" => {
                required(&thread, "Open a conversation first")?;
                let key = s(&a[1]);
                if !THREAD_KEYS.contains(&key) {
                    return Err("Unknown conversation setting".into());
                }
                if s(&a[2]).is_empty() {
                    self.exec("DELETE FROM thread_settings WHERE phone=? AND key=?", json!([thread, key]))?;
                } else {
                    self.exec("INSERT OR REPLACE INTO thread_settings(phone,key,value) VALUES(?,?,?)", json!([thread, key, a[2]]))?;
                }
                let group = if matches!(key, "alerts" | "speak") { "Message" } else { "AI" };
                self.close(1);
                self.menu(&json!(["threadGroup", group]))?;
            }
            "aiInstructionsSave" => {
                let text = s(&self.fields["aiInstructions"]).trim().to_owned();
                if text.chars().count() > 2000 {
                    return Err("Keep instructions under 2,000 characters".into());
                }
                self.store(json!({"aiInstructions":text}))?;
                self.toast(if text.is_empty() { "Instructions cleared" } else { "Instructions saved" });
            }
            "aiToneSave" => {
                self.store(json!({"aiTone": s(&self.fields["aiTone"]).trim()}))?;
                self.toast("Tone & voice notes saved");
            }
            "appearance" => {
                let bright = self.p["themeBrightness"].as_i64().unwrap_or(8).clamp(0, 100);
                let bg = self.p["themeBg"].as_i64().unwrap_or(0);
                let out_c = self.p["themeOut"].as_i64().unwrap_or(0xff7c4dff_u32 as i32 as i64);
                let in_c = self.p["themeIn"].as_i64().unwrap_or(0xff2b2d31_u32 as i32 as i64);
                let acc = self.p["themeAccent"].as_i64().unwrap_or(0xff6ddbf0_u32 as i32 as i64);
                self.show(
                    "Appearance & Colors",
                    vec![
                        note("Lighten the theme with the brightness slider, or drag the color wheel to customize bubbles, background tint, and accent color live."),
                        json!(["colorwheel", "theme", bright, bg, out_c, in_c, acc]),
                        line(vec![
                            primary("Apply colors", json!(["appearanceSave"])),
                            button("Reset to defaults", json!(["appearanceReset"])),
                        ]),
                    ],
                );
            }
            "appearanceSave" => {
                let v = &self.fields["theme"];
                let bright = v["brightness"].as_i64().unwrap_or(8).clamp(0, 100);
                let bg = v["bg"].as_i64().unwrap_or(0);
                let out_c = v["out"].as_i64().unwrap_or(0xff7c4dff_u32 as i32 as i64);
                let in_c = v["in"].as_i64().unwrap_or(0xff2b2d31_u32 as i32 as i64);
                let acc = v["accent"].as_i64().unwrap_or(0xff6ddbf0_u32 as i32 as i64);
                self.store(json!({
                    "themeBrightness": bright,
                    "themeBg": bg,
                    "themeOut": out_c,
                    "themeIn": in_c,
                    "themeAccent": acc,
                }))?;
                self.call(json!(["applyTheme"]))?;
                self.close(1);
                self.refresh();
                self.toast("Appearance updated");
            }
            "appearanceReset" => {
                self.store(json!({
                    "themeBrightness": 8,
                    "themeBg": 0,
                    "themeOut": 0xff7c4dff_u32 as i32 as i64,
                    "themeIn": 0xff2b2d31_u32 as i32 as i64,
                    "themeAccent": 0xff6ddbf0_u32 as i32 as i64,
                }))?;
                self.call(json!(["applyTheme"]))?;
                self.close(1);
                self.refresh();
                self.toast("Appearance reset to defaults");
            }
            "pickAvatar" => {
                let who = s(&a[1]).to_owned();
                if !who.is_empty() {
                    self.call(json!(["pickAvatar", who]))?;
                }
            }
            "clearAvatar" => {
                let who = s(&a[1]).to_owned();
                if !who.is_empty() {
                    self.call(json!(["clearAvatar", who]))?;
                    self.refresh();
                    self.toast("Custom contact photo removed");
                }
            }
            "threadInstructionsSave" => {
                required(&thread, "Open a conversation first")?;
                let text = s(&self.fields["threadInstructions"]).trim().to_owned();
                if text.chars().count() > 2000 {
                    return Err("Keep instructions under 2,000 characters".into());
                }
                self.menu(&json!(["threadSet", "instructions", text]))?;
                self.toast(if text.is_empty() { "Using the global instructions" } else { "Saved for this conversation" });
            }
            "threadRule" => {
                required(&thread, "Open a conversation first")?;
                if let Some((id, _)) = self.sender_rule(&thread)? {
                    self.exec("DELETE FROM rules WHERE id=?", json!([id]))?;
                }
                match s(&a[1]) {
                    "Trust" => self.call(json!(["saveRule", ["Trust", thread, 0], -1]))?,
                    "Sender" => self.call(json!(["saveRule", ["Sender", thread, 4], -1]))?,
                    _ => V::Null,
                };
                self.close(1);
                self.menu(&json!(["threadGroup", "Filter"]))?;
                self.refresh();
            }
            "threadAiOff" => {
                let cfg = self.call(json!(["agentRead", thread]))?;
                self.call(json!(["agentWrite", thread, "OFF", cfg[1], cfg[2]]))?;
                // Reset to global: follow the global switch again, so not excluded.
                self.exec("DELETE FROM ai_exclusions WHERE phone=?", json!([super::ai_contacts::ai_key(&thread)]))?;
                self.exec("INSERT OR IGNORE INTO ai_allowed(phone) VALUES(?)", json!([super::ai_contacts::ai_key(&thread)]))?;
                self.close(1);
                self.menu(&json!(["threadGroup", "AI"]))?;
                self.refresh();
            }
            "threadReset" => self.confirm(
                "Reset to global",
                "This restores global settings and removes the sender rule and contact exclusion. Automatic replies may turn on.",
                json!(["threadResetConfirmed"]),
            ),
            "threadResetConfirmed" => {
                self.exec("DELETE FROM thread_settings WHERE phone=?", json!([thread]))?;
                if let Some((id, _)) = self.sender_rule(&thread)? {
                    self.exec("DELETE FROM rules WHERE id=?", json!([id]))?;
                }
                let cfg = self.call(json!(["agentRead", thread]))?;
                if cfg[0] != "OFF" {
                    self.call(json!(["agentWrite", thread, "OFF", cfg[1], cfg[2]]))?;
                }
                self.exec("DELETE FROM ai_exclusions WHERE phone=?", json!([super::ai_contacts::ai_key(&thread)]))?;
                self.exec("INSERT OR IGNORE INTO ai_allowed(phone) VALUES(?)", json!([super::ai_contacts::ai_key(&thread)]))?;
                self.close(255);
                self.toast("This conversation now uses the global settings");
                self.refresh();
            }
            "capabilities" => {
                let primary = flag(&self.p["primary"]);
                let mut n = vec![note(if primary {
                    "Spam Denied is your default SMS app. Everything below is available."
                } else {
                    "Spam Denied is not your default SMS app. It still works as a full companion. Rows marked Default only need the SMS role."
                })];
                for (feature, both, detail) in [
                    ("Read and sync texts", true, "History syncs from Android with SMS read access."),
                    ("Filter into Inbox, Junk and Promotion", true, "Every incoming SMS is classified here."),
                    ("Alerts and notifications", true, "Spam Denied posts its own alerts."),
                    ("Rules, area codes and exclusions", true, "Applied to texts and calls."),
                    ("Send SMS", true, "Uses Android's SMS service with send permission."),
                    ("AI replies", true, "Per-conversation AI works with send permission."),
                    ("Call blocking", true, "Uses the call screening role, separate from SMS."),
                    ("Replace the default app's notifications", true, "Opt-in through notification access when not default: Spam Denied alerts, the default app's alerts are dismissed."),
                    ("Chat app messages in conversations", true, "Opt-in through notification access; joins the contact's SMS thread."),
                    ("Report spam to your carrier (7726)", true, "One tap on a selected text forwards it to 7726 and blocks the sender."),
                    ("Sync Android's blocked numbers", false, "Two-way with the system block list that the Phone app also uses."),
                    ("Send picture and group MMS", false, "Android's MMS service accepts sends from the default app."),
                    ("Keep junk out of the system inbox", false, "Android gives every text to the default app."),
                    ("Mark texts read in the system inbox", false, "Only the default app may write the system inbox."),
                    ("Download carrier MMS", false, "Carrier MMS goes to the default app."),
                ] {
                    let state = if both { "Works either way" } else if primary { "Default only · active" } else { "Default only" };
                    n.push(label(feature, 16, "ink"));
                    n.push(note(format!("{state} · {detail}")));
                }
                n.push(note("Not default: the default texting app still receives every SMS too, and Android does not let another app stop that."));
                n.push(link(if primary { "Change default SMS app" } else { "Make Spam Denied the default (optional)" }, "smsRole"));
                if primary {
                    n.push(button("Sync blocked numbers with Android", json!(["blockSync"])));
                } else {
                    n.push(link("Replace the default app's notifications", "chats"));
                }
                self.show("With and without default", n);
            }
            _ => return Err("Unknown settings action".into()),
        }
        Ok(())
    }
}

/// Where matching settings live, for the setup assistant's "here's where to find it".
pub(super) fn find_settings(q: &str, scope: &str) -> Vec<String> {
    let words: Vec<String> = q.to_lowercase().split_whitespace().filter(|w| w.len() > 3).map(String::from).collect();
    let mut out: Vec<String> = INDEX
        .iter()
        .filter(|(t, w, _, _)| {
            let hay = format!("{t} {w}").to_lowercase();
            (scope.is_empty() || w.starts_with(scope)) && words.iter().any(|x| hay.contains(x.as_str()))
        })
        .map(|(t, w, _, _)| format!("{w} › {}", t.split(" · ").next().unwrap_or(t)))
        .collect();
    out.truncate(3);
    out
}
