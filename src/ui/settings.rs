use super::*;
pub(super) const PROVIDERS: [&str; 3] = ["Server", "OpenAI", "Anthropic"];
const MODES: [&str; 3] = ["first", "together", "local"];
const LABELS: [&str; 3] = ["Phone API first", "Both - preview external review", "Phone API only"];
const DETAILS: [&str; 3] = [
    "Try AICore first. If it is unavailable, preview a configured model or use the offline guide.",
    "Ask AICore, then preview a second review with the local answer included.",
    "Use AICore and the offline guide. No provider requests.",
];

impl Ui<'_> {
    pub(super) fn read_access(&mut self, import: bool) -> Result<bool> {
        if flag(&self.p["read"]) {
            return Ok(true);
        }
        self.call(json!([
            "permission",
            "READ_SMS",
            if import { 13 } else { 14 }
        ]))?;
        if !import {
            self.toast("After allowing SMS access, try again.");
        }
        Ok(false)
    }
    fn setup(&mut self) {
        self.show(
            "Message access",
            vec![
                note("Filter messages locally. Try the examples before granting access. No area codes are blocked by default."),
                primary("Try sample messages", json!(["test"])),
                button(
                    if flag(&self.p["receive"]) { "Incoming SMS enabled" } else { "Enable incoming SMS" },
                    json!(["permission", "RECEIVE_SMS", 11]),
                ),
                link("Notification permission & channels", "notification"),
                link("Area codes", "areas"),
                link("Smart filtering", "smart"),
                link("History & backup", "data"),
                link("Chat apps & duplicate alerts", "chats"),
                link("Models", "models"),
                link("Ask for setup help", "ask"),
            ],
        );
    }
    fn smart(&mut self) {
        let monitor = flag(&self.p["mms"]);
        let mut n = vec![
            self.option("smart", "Classify intent on this phone", true),
            self.option("conversation", "Consider my earlier replies", true),
            self.option("deviceIntent", "Review with AICore", true),
            link("Background replies", "replyBackground"),
            link("Background & models", "background"),
            self.option("smartJunk", "Move likely unsolicited messages to Junk", true),
            note("Local filtering runs on arrival. Eligible unread texts get a second check. See Background & models for pending reviews, retries and the optional model server."),
        ];
        if self.p["filters"]["automatic"] == false {
            n.push(accent("Built-in checks are paused in Filter settings."));
        }
        n.extend([
            accent("MMS text"),
            note("Monitoring saves a filtered copy of text downloaded by another default app. As default, Spam Denied offers manual carrier downloads under MMS attachments."),
            button(if monitor { "Stop monitoring MMS text" } else { "Monitor new MMS text" }, json!(["monitor", !monitor])),
            button("Check latest MMS", json!(["latest", true])),
            button("Check latest SMS", json!(["latest", false])),
        ]);
        self.show("Smart filtering", n);
    }
    fn models(&mut self) {
        let i = MODES.iter().position(|m| *m == self.p["mode"]).unwrap_or(0);
        let mut n = vec![
            accent(phone::route_label(&self.p, "")),
            json!([
                "status",
                "device",
                if s(&self.p["device"]).is_empty() {
                    "The system selects the available model."
                } else {
                    s(&self.p["device"])
                }
            ]),
            button("Check device model", task(json!(["check", false]))),
            button("Download if available", task(json!(["check", true]))),
            link("Background replies", "replyBackground"),
            link("Background & models", "background"),
            link("Smart filtering", "smart"),
            self.toggle("auto", "Explain message when opened", false),
            accent("How to answer questions"),
            link(&format!("{}   ▾", LABELS[i]), "modes"),
            note(DETAILS[i]),
            accent("External APIs"),
            note("Keys use Android Keystore. Assistant requests show a preview. Background & models separately controls automatic review."),
        ];
        for id in PROVIDERS {
            let active = flag(&self.p["configured"][id]);
            let model = if active {
                s(&self.p[format!("model{id}")])
            } else {
                "Set up"
            };
            n.push(button(
                format!(
                    "{id}  ·  {model}{}",
                    if active && self.p["preferred"] == id {
                        "  ✓"
                    } else {
                        ""
                    }
                ),
                json!(["provider", id]),
            ));
        }
        self.show("Models", n);
    }
    fn provider(&mut self, id: &str) -> Result {
        if !PROVIDERS.contains(&id) {
            return Err("Unknown provider".into());
        }
        let server = id == "Server";
        let mut n = vec![];
        if server {
            n.push(note("OpenAI-compatible endpoint or Ollama /api/chat. A stable alias follows model changes on the server."));
            n.push(field(
                "url",
                "Chat endpoint",
                s(&self.p["serverUrl"]),
                "url",
            ));
        }
        let model = s(&self.p[format!("model{id}")]);
        n.push(field("model", "Exact model ID", model, "single"));
        n.push(field(
            "key",
            if flag(&self.p["stored"][id]) {
                "Stored key · leave blank to keep"
            } else {
                "API key"
            },
            "",
            "secret",
        ));
        if id == "OpenAI" {
            n.push(check(
                "responses",
                "Use Responses API",
                self.p["responses"].as_bool().unwrap_or(model.is_empty()),
                V::Null,
            ));
            n.push(note("Turn off for Chat Completions models."));
        }
        n.push(primary(
            "Save as preferred model",
            json!(["saveProvider", id]),
        ));
        if flag(&self.p["configured"][id]) {
            n.push(button("Forget provider", json!(["forget", id])));
        }
        self.show(if server { "Model server" } else { id }, n);
        Ok(())
    }
    fn background_settings(&mut self) -> Result {
        let status = self.call(json!(["jobStatus"]))?;
        let mut n = vec![
            json!(["live", ["jobStatus"], status]),
            self.option("backgroundAI", "Review while app is closed", true),
            self.option("reviewAlerts", "Notify if review is delayed", true),
            button("Model server", json!(["provider", "Server"])),
        ];
        let connection = s(&self.p["connection"]);
        if connection.is_empty() {
            n.push(note("No preferred connection or local only selected."));
        } else {
            n.push(note(phone::route_label(&self.p, connection)));
            n.push(note("Fallback asks the server if AICore fails or is unsure. Both runs phone and external reviews in parallel. Either sends eligible new message text with common identifiers masked and a prior-reply indicator. Phone only stops automatic server use."));
            let mode = s(&self.p["route"]);
            n.push(line(
                [
                    ("Phone only", ""),
                    ("Fallback", "fallback"),
                    ("Both", "both"),
                ]
                .iter()
                .map(|(t, k)| json!(["button", t, ["route", k, connection], mode == *k]))
                .collect(),
            ));
        }
        n.push(note(
            "Test with a built-in recruiting ad or a reply to an application. Background tests minimize this app for at least 10 seconds.",
        ));
        n.push(check("reply", "Use application reply", false, V::Null));
        if !connection.is_empty() {
            n.push(button(
                "Test fallback in background",
                json!(["probe", "fallback"]),
            ));
            n.push(button("Test both in background", json!(["probe", "both"])));
            n.push(button("Test both here", json!(["probe", "here"])));
        }
        n.extend([
            button("Test AICore in background", json!(["probe", ""])),
            link("Check pending reviews", "drain"),
            link("All model settings", "models"),
        ]);
        self.show("Background & models", n);
        Ok(())
    }
    fn diagnostics(&mut self) -> Result {
        let count = self.query(
            "SELECT count(*) FROM rules WHERE enabled=1 AND kind NOT IN ('Calls','PresetArchive')",
            json!([]),
        )?;
        let snapshot = self.p.clone();
        let p = &snapshot;
        let f = &p["filters"];
        let smart = f["automatic"] != false && f["smart"] != false;
        let mut info = format!(
            "Rust {}  ·  {}\n{} rules  ·  {} CPU threads",
            env!("CARGO_PKG_VERSION"),
            s(&p["abi"]),
            count[0][0],
            p["cpu"]
        );
        for (t, b) in [
            ("Smart filtering", smart),
            ("AICore intent review", smart && f["deviceIntent"] != false),
            ("MMS text monitoring", flag(&p["mms"])),
            ("SMS permission", flag(&p["receive"])),
            ("History access", flag(&p["read"])),
            ("Notification listener", flag(&p["listening"])),
            ("Alerts", flag(&p["alerts"])),
        ] {
            info.push_str(&format!("\n{t}    {}", if b { "on" } else { "off" }));
        }
        let fields = self.p.as_object().map(|o| o.len()).unwrap_or(0) + self.p["filters"].as_object().map(|o| o.len()).unwrap_or(0);
        info.push_str(&format!("
Live settings fields    {fields}"));
        for (t, b) in [
            ("Default SMS app", flag(&p["primary"])),
            ("Call screening role", flag(&p["screening"])),
            ("Send permission", flag(&p["send"])),
            ("Exact alarms for automations", flag(&p["exactAlarms"])),
        ] {
            info.push_str(&format!("
{t}    {}", if b { "yes" } else { "no" }));
        }
        let e = self.engine_prefs();
        let flows = self.query("SELECT count(*),coalesce(sum(enabled),0) FROM flows", json!([])).unwrap_or_else(|_| json!([[0, 0]]));
        let timers = self.query("SELECT count(*) FROM engine_timers WHERE claimed=0", json!([])).unwrap_or_else(|_| json!([[0]]));
        info.push_str(&format!(
            "
Automations    {} on of {} · {} scheduled{}{}",
            num(&flows[0][1]),
            num(&flows[0][0]),
            num(&timers[0][0]),
            if e["paused"] == true { " · paused" } else { "" },
            if e["dry"] == true { " · dry run" } else { "" }
        ));
        for (t, k) in [("Device", "device"), ("Last issue", "last")] {
            if !s(&p[k]).is_empty() {
                info.push_str(&format!("\n{t}    {}", s(&p[k])));
            }
        }
        self.set("status", json!(info));
        Ok(())
    }
    pub(super) fn settings(&mut self, a: &V) -> Result {
        let key = s(&a[0]);
        let id = s(&a[1]);
        match key {
            "replyBackground" => {
                let connection = s(&self.p["connection"]);
                let mut n = vec![
                    note("Applies to automatic replies that follow global settings. A conversation with its own reply model keeps that choice. Filtering models are separate."),
                    button("Phone API only", json!(["saveBackgroundReply", ""])),
                    note("If Android pauses phone AI, unanswered texts wait until you reopen the app."),
                ];
                if !connection.is_empty() {
                    n.push(note("Both uses the phone while open and the selected external model in the background. Recent messages, attachment text, your instructions and enabled tone examples go to that provider."));
                    n.push(button(format!("Both - {}", phone::route_label(&self.p,connection)), json!(["saveBackgroundReply",connection])));
                } else {
                    n.push(link("Configure an external API in Models", "models"));
                }
                n.push(accent("Background access"));
                for (key, title, permission, request) in [("receive","Receive SMS","RECEIVE_SMS",11),("send","Send SMS","SEND_SMS",22)] {
                    n.push(if flag(&self.p[key]) { note(format!("{title} allowed")) }
                        else { button(format!("Allow {title}"), json!(["permission",permission,request])) });
                }
                if !flag(&self.p["battery"]) { n.push(link("Review battery restrictions","battery")); }
                if !flag(&self.p["exactAlarms"]) { n.push(link("Allow precise wake-ups","exactAccess")); }
                n.push(button("Choose categories including Junk",json!(["settingsGroup","Category handling"])));
                self.show("Background replies",n);
            }
            "saveBackgroundReply" => {
                if !id.is_empty() && self.p["connection"] != id { return Err("External model changed. Choose again.".into()); }
                self.store(json!({"backgroundReply":id}))?;
                self.close(1);
                self.toast(if id.is_empty() { "Background replies use Phone API only" } else { "External API enabled for background replies" });
                self.refresh();
            }
            "exactAccess" => { self.call(a.clone())?; }
            "setup" => self.setup(),
            "smart" => self.smart(),
            "monitor" => {
                if !flag(&a[1]) || self.read_access(false)? {
                    self.call(a.clone())?;
                    self.p["mms"] = a[1].clone();
                    self.close(1);
                    self.smart();
                }
            }
            "bannerChoice" => {
                let i = a[1].as_u64().filter(|v| *v < CATS.len() as u64).ok_or("Unknown category")?;
                let field = format!("banner{i}");
                let enabled = flag(&self.fields[&field]);
                let mut patch = json!({(field):enabled});
                if enabled { patch[format!("alert{i}")] = json!(true); }
                self.store(patch)?;
                self.act(&json!(["refreshPreviews"]))?;
            }
            "messagePreviews" | "refreshPreviews" => {
                let state = self.call(json!(["messageChannels"]))?;
                if key == "refreshPreviews" { self.close(1); }
                let mut n = vec![
                    note("A banner shows the sender and text while your phone is unlocked. Pull down and expand it to read longer messages."),
                    note("Turning a banner on enables alerts for that category. Turning it off keeps enabled alerts in the shade. Muted conversations and silent screening stay quiet."),
                ];
                if state["enabled"] == false {
                    n.push(accent("Android notifications are off. Allow them in app notification settings."));
                }
                if state["paused"] == true {
                    n.push(note("Do Not Disturb or a phone mode may suppress banners."));
                }
                n.push(primary("Test General notification", json!(["testBanner"])));
                for (i, title) in CATS.iter().enumerate() {
                    let enabled = self.p[format!("alert{i}")].as_bool().unwrap_or(i != 1 && i != 4);
                    let field = format!("banner{i}");
                    let banner = self.p[&field].as_bool().unwrap_or(i == 0);
                    n.push(check(&field, &format!("{title} banner"), banner, json!(["bannerChoice", i])));
                    let channel = &state["channels"][i];
                    let label = match channel["importance"].as_i64() {
                        Some(0) => "Blocked in Android",
                        Some(1 | 2) => "Silent in Android",
                        Some(3) => "Standard alert",
                        Some(4..) => "High importance",
                        _ if banner => "Banner requested",
                        _ => "Shade only",
                    };
                    n.push(button(format!("Android settings · {label}"), json!(["openMessageChannel", i])));
                    if banner && matches!(channel["importance"].as_i64(), Some(0..=3)) {
                        n.push(note("Android is limiting this banner. Tap Android settings and allow alerts and pop-ups."));
                    } else if !banner && channel["importance"].as_i64().unwrap_or(0) >= 4 {
                        n.push(note("Android has raised the importance of this channel. Disable pop-ups there for shade only."));
                    }
                    if !enabled { n.push(note("SMS alerts off in Spam Denied")); }
                }
                n.push(link("Choose which categories notify", "alerts"));
                n.push(link("App notification settings", "notification"));
                n.push(note("The test uses sample text and sends no SMS. On Galaxy phones, check Notification pop-up style in the app’s notification settings."));
                n.push(link("Refresh status", "refreshPreviews"));
                self.show("Message banners", n);
            }
            "openMessageChannel" => {
                let category = a[1].as_u64().filter(|v| *v < CATS.len() as u64).ok_or("Unknown category")?;
                self.call(json!(["openMessageChannel", category]))?;
            }
            "testBanner" => {
                let state = self.call(json!(["messageChannels"]))?;
                if state["enabled"] == false {
                    self.call(json!(["notification"]))?;
                } else if state["channels"][0]["importance"] == 0 {
                    self.call(json!(["openMessageChannel", 0]))?;
                } else if self.p["alert0"] == false {
                    self.toast("Turn on General alerts to preview normal texts.");
                    self.act(&json!(["alerts"]))?;
                } else {
                    self.call(json!(["sampleNotification", 0, "Spam Denied test",
                        "Here’s how a new text looks. Pull down the notification shade and expand this message to read the rest without opening the app. This is a local test."]))?;
                }
            }
            "alerts" => {
                let mut n: Nodes = CATS.iter().enumerate().map(|(i, t)| self.toggle(&format!("alert{i}"), t, i != 4 && i != 1)).collect();
                n.push(link("Message banners by category", "messagePreviews"));
                self.show("SMS alerts", n);
            }
            "chats" => self.show(
                "Notification access",
                vec![
                    note("Android grants broad access. Only selected apps’ message notifications enter your Hub. Dismissal occurs after posting and may not prevent a sound."),
                    link(if flag(&self.p["listening"]) { "Manage listener access" } else { "Grant notification access" }, "listener"),
                    self.toggle("dismiss", "Replace the default SMS app's alerts with Spam Denied's", false),
                    self.toggle("mute", "Dismiss suspected junk alerts", false),
                    self.toggle("hub", "Hub · include chat notifications", false),
                    link("Select chat apps", "apps"),
                ],
            ),
            "apps" => {
                let apps = self.call(json!(["apps"]))?;
                self.show("Chat sources", items(&apps).iter().map(|app| self.toggle(&format!("app:{}", s(&app[0])), s(&app[1]), false)).collect());
            }
            "smsRole" => {
                if flag(&self.p["primary"]) {
                    self.call(json!(["defaultApps"]))?;
                } else {
                    self.confirm(
                        "Default SMS app",
                        "Receive, filter and send SMS here. MMS downloads are manual. Sending MMS and using RCS require a compatible app.",
                        json!(["requestRole"]),
                    );
                }
            }
            "aiLimit" => {
                let now = self.p["aiMaxReplies"].as_i64().unwrap_or(3).max(0);
                self.show(
                    "AI replies in a row",
                    vec![
                        json!(["slider", "aiLimitValue", "Replies before the AI pauses (0 is unlimited)", 0, 100, now.min(100), ""]),
                        field("aiLimitCustom", "Or enter any exact max (0 = unlimited)", "", "digits"),
                        primary("Save", json!(["aiLimitSet", null])),
                        button("Set to Unlimited (0)", json!(["aiLimitSet", 0])),
                        note("After this many AI replies without a reply from you, the AI pauses and says so in the conversation. Set to 0 for unlimited."),
                    ],
                );
            }
            "aiLimitSet" => {
                let custom = s(&self.fields["aiLimitCustom"]).trim().parse::<i64>().ok().map(|x| x.max(0));
                let n = if a[1].is_number() {
                    json!(a[1].as_i64().unwrap_or(0).max(0))
                } else if let Some(c) = custom {
                    json!(c)
                } else {
                    json!(self.fields["aiLimitValue"].as_i64().unwrap_or(3).max(0))
                };
                self.store(json!({"aiMaxReplies": n}))?;
                self.close(1);
                self.refresh();
            }
            "aiPace" => {
                let now = self.p["aiCooldownSec"].as_i64().unwrap_or(60).max(0);
                self.show(
                    "AI reply pace & cooldown",
                    vec![
                        json!(["slider", "aiPaceValue", "Minimum seconds between AI replies (0 = instant)", 0, 300, now.min(300), "s"]),
                        field("aiPaceCustom", "Or enter exact seconds (0 = instant, no cooldown)", "", "digits"),
                        primary("Save", json!(["aiPaceSet", null])),
                        button("Instant · 0s cooldown", json!(["aiPaceSet", 0])),
                        note("Controls how fast Auto-reply can send consecutive replies. Set to 0 seconds for instant replies with no cooldown."),
                    ],
                );
            }
            "aiPaceSet" => {
                let custom = s(&self.fields["aiPaceCustom"]).trim().parse::<i64>().ok().map(|x| x.max(0));
                let sec = if a[1].is_number() {
                    a[1].as_i64().unwrap_or(0).max(0)
                } else if let Some(c) = custom {
                    c
                } else {
                    self.fields["aiPaceValue"].as_i64().unwrap_or(60).max(0)
                };
                self.store(json!({"aiCooldownSec": sec}))?;
                self.close(1);
                self.refresh();
            }
            "battery" => {
                self.call(json!(["battery"]))?;
            }
            "permission" | "notification" | "listener" | "requestRole" | "permissions" | "drain" => {
                self.call(a.clone())?;
            }
            "permissionDenied" => self.confirm("Permission unavailable", "Open app permissions to enable this feature. Other tools remain available.", json!(["permissions"])),
            "data" => self.show(
                "Data & history",
                vec![
                    link("Test recent SMS", "recent"),
                    link("Import received and sent SMS", "import"),
                    button("Reclassify history", task(json!(["preview", null, -1]))),
                    button("Archive", json!(["nav", "Archive"])),
                    note("CSV and configuration exports are readable. Encrypted backups include messages, rules and preferences. Keys stay on this device."),
                    button("Export CSV", json!(["document", 1])),
                    button("Encrypted backup", json!(["password", 2])),
                    button("Merge backup", json!(["password", 4])),
                    button("Export configuration", json!(["document", 3])),
                    button("Export automations", json!(["autoExport"])),
                ],
            ),
            "import" => {
                if self.read_access(true)? {
                    self.out.push(task(json!(["history"])));
                }
            }
            "history" => {
                let count = self.call(a.clone())?;
                self.toast(&format!("{count} messages added"));
                self.refresh();
            }
            "password" => self.show(
                "Backup password",
                vec![
                    field("password", "Password", "", "secret"),
                    primary(if a[1] == 4 { "Merge messages, rules & settings" } else { "Choose destination" }, json!(["document", a[1]])),
                ],
            ),
            "document" => {
                let pw = s(&self.fields["password"]).to_owned();
                if a[1] == 2 || a[1] == 4 {
                    if pw.is_empty() {
                        return Err("Enter a password".into());
                    }
                    self.close(1);
                }
                self.call(json!(["document", a[1], pw]))?;
            }
            "diagnostics" => self.show(
                "Live configuration",
                vec![
                    json!(["live", ["status"], "Checking…"]),
                    button("Apply rules to history", task(json!(["preview", null, -1]))),
                    button("Export configuration", json!(["document", 3])),
                ],
            ),
            "status" => self.diagnostics()?,
            "jobStatus" => {
                let value = self.call(a.clone())?;
                self.set("status", value);
            }
            "models" => self.models(),
            "check" => {
                let state = self.call(a.clone())?;
                self.store(json!({"device":state}))?;
                self.set("device", state);
            }
            "modes" => self.show("Review mode", LABELS.iter().enumerate().map(|(i, title)| button(title, json!(["mode", MODES[i]]))).collect()),
            "mode" => {
                self.store(json!({"mode":id}))?;
                if id == "local" {
                    self.call(json!(["clearRoute"]))?;
                    self.store(json!({"backgroundReply":""}))?;
                }
                self.close(2);
                self.models();
            }
            "provider" => {
                self.close(1);
                self.provider(id)?;
            }
            "forget" => self.confirm("Forget provider", &format!("Remove the saved {id} model and key?"), json!(["forgetProvider", id])),
            "saveProvider" | "forgetProvider" => {
                if !PROVIDERS.contains(&id) {
                    return Err("Unknown provider".into());
                }
                if key == "saveProvider" {
                    let model = s(&self.fields["model"]).trim().to_owned();
                    required(&model, "Enter the model ID")?;
                    let secret = s(&self.fields["key"]).trim().to_owned();
                    let stored = flag(&self.p["stored"][id]);
                    let url = if id == "Server" { self.call(json!(["endpoint", self.fields["url"]]))? } else { json!("") };
                    if id == "Server" && stored && secret.is_empty() && url != self.p["serverUrl"] {
                        return Err("Enter the key for the new endpoint or forget the previous connection".into());
                    }
                    if id != "Server" && !stored && secret.is_empty() {
                        return Err("Enter an API key".into());
                    }
                    self.call(json!(["connection", id, model, secret, url, self.fields["responses"]]))?;
                    self.set("key", json!(""));
                } else {
                    self.call(json!(["connection", id]))?;
                }
                self.close(1);
                self.out.push(json!(["dispatch", ["models"]]));
            }
            "background" => self.background_settings()?,
            "route" => {
                if a[2] != self.p["connection"] {
                    return Err("Connection changed. Reopen this screen.".into());
                }
                if id.is_empty() {
                    self.call(json!(["clearRoute"]))?;
                    self.store(json!({"backgroundReply":""}))?;
                } else if self.p["route"] != id {
                    self.call(a.clone())?;
                }
                self.p["route"] = a[1].clone();
                self.close(1);
                self.background_settings()?;
            }
            "probe" => {
                self.call(json!(["probe", id, flag(&self.fields["reply"])]))?;
            }
            _ => return Err(format!("Unknown action {key}")),
        }
        Ok(())
    }
}
