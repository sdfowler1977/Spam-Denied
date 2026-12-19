//! Automations: the list, gallery, layered step editor, simulator, journal and replay,
//! stats, knowledge, reply library, owner commands, opt-outs, optional guardrails,
//! outputs and hooks, packages, and per-conversation follow-ups and state.
use super::*;
use crate::engine::{flow, segments, store::Rt};

/// (key, label, kind): text, lines, int, num, bool, ints, options, json.
fn fields_for(t: &str) -> Vec<(&'static str, &'static str, &'static str)> {
    let mut f: Vec<(&str, &str, &str)> = match t {
        "Match" => vec![("match.mode", "How to match: any, exact, contains, starts, ends, wildcard, regex, similar", "text"), ("match.pattern", "Words or pattern (separate choices with //)", "text"), ("match.negate", "Match when it does NOT match", "bool"), ("match.threshold", "Similarity 0.3 to 1 (similar only)", "num")],
        "If" => vec![("expr", "Condition, for example hour >= 17 or contains(message, \"price\")", "text"), ("else", "Step when false", "text")],
        "Switch" => vec![("cases", "Cases as JSON, for example [{\"when\":\"hour<12\",\"next\":\"am\"}]", "json"), ("else", "Step when no case matches", "text")],
        "Audience" => vec![("include", "Only these numbers or names, one per line (* wildcards)", "lines"), ("exclude", "Never these, one per line", "lines"), ("who", "anyone, contacts or strangers", "text"), ("groups", "any, only or none", "text"), ("channels", "Channels, one per line: sms, mms, chat or an app package", "lines"), ("sim", "Only this SIM slot number (blank for any)", "int")],
        "Window" => vec![("start", "From (HH:MM)", "text"), ("end", "Until (HH:MM)", "text"), ("days", "Days 1-7, Monday is 1, for example 1,2,3,4,5", "ints"), ("outside", "Step when outside the window (blank ends)", "text")],
        "Cooldown" => vec![("seconds", "Do not reply again to the same conversation within (seconds)", "int")],
        "Repeat" => vec![("seconds", "Skip if the same text was sent within (seconds)", "int")],
        "Probability" => vec![("p", "Chance to continue, 0 to 1", "num")],
        "Budget" => vec![("perContactHour", "Max replies per conversation per hour (0 = no limit)", "int"), ("globalHour", "Max replies per hour for this automation (0 = no limit)", "int")],
        "Category" => vec![("in", "Categories 0-4 (0 General, 1 Promotion, 2 Transaction, 3 Personal, 4 Junk)", "ints")],
        "Debounce" => vec![("seconds", "Wait for the burst of texts to settle (seconds)", "int")],
        "Delay" => vec![("seconds", "Wait (seconds)", "int"), ("min", "Or a random wait from (seconds)", "int"), ("max", "to (seconds)", "int"), ("cancelOnReply", "Cancel if they reply first", "bool")],
        "WaitReply" => vec![("timeout", "Wait up to (seconds)", "int"), ("else", "Step if they do not reply", "text")],
        "Reply" => vec![("texts", "Reply texts, one per line. Use {first_name}, {time:h:mm a}, {pick:a;b}", "lines"), ("mode", "random, ordered or all", "text"), ("gap", "Seconds between parts when sending all", "int")],
        "Menu" => vec![("prompt", "Menu text", "text"), ("options", "Options, one per line: 1=Hours>step", "options"), ("idle", "Back to the start after (seconds idle)", "int"), ("exitText", "Text when they reply exit", "text")],
        "Faq" => vec![("threshold", "How close a knowledge entry must be, 0 to 1", "num"), ("else", "Step when nothing matches", "text")],
        "Proposal" => vec![("instructions", "Instructions for the configured model in this step", "text")],
        "Tag" => vec![("tag", "Tag", "text"), ("score", "Score", "num")],
        "Assignment" => vec![("key", "Remember as", "text"), ("value", "Value, for example {1} or {message}", "text")],
        "Handoff" => vec![("text", "Text to send while you take over (optional)", "text")],
        "HttpRequest" => vec![("method", "GET or POST", "text"), ("url", "Address on your own network (http://192.168.x.x, .local, Tailscale)", "text"), ("body", "Body template", "text")],
        "Output" => vec![("text", "Log line template", "text")],
        "Goto" => vec![("target", "Go to step", "text")],
        _ => vec![],
    };
    if !matches!(t, "Goto" | "End" | "Builtin") {
        f.push(("next", "Then go to step (blank ends)", "text"));
    }
    f
}
fn get_path<'v>(n: &'v V, path: &str) -> &'v V {
    path.split('.').fold(n, |v, k| &v[k])
}
fn set_path(n: &mut V, path: &str, value: V) {
    let mut cur = n;
    let parts: Vec<&str> = path.split('.').collect();
    for k in &parts[..parts.len() - 1] {
        if !cur[*k].is_object() {
            cur[*k] = json!({});
        }
        cur = &mut cur[*k];
    }
    let last = parts[parts.len() - 1];
    if value.is_null() {
        if let Some(o) = cur.as_object_mut() {
            o.remove(last);
        }
    } else {
        cur[last] = value;
    }
}
fn shown(v: &V, kind: &str) -> String {
    match kind {
        "lines" => items(v).iter().map(|x| s(x).to_string()).collect::<Vec<_>>().join("\n"),
        "ints" => items(v).iter().map(|x| x.to_string()).collect::<Vec<_>>().join(","),
        "options" => items(v).iter().map(|o| format!("{}={}>{}", s(&o["key"]), s(&o["label"]), s(&o["next"]))).collect::<Vec<_>>().join("\n"),
        "json" => if v.is_null() { String::new() } else { v.to_string() },
        _ => match v {
            V::Null => String::new(),
            V::String(x) => x.clone(),
            x => x.to_string(),
        },
    }
}
fn parsed(text: &str, kind: &str) -> Result<V> {
    let t = text.trim();
    Ok(match kind {
        _ if t.is_empty() && kind != "bool" => V::Null,
        "lines" => json!(t.lines().map(str::trim).filter(|x| !x.is_empty()).collect::<Vec<_>>()),
        "ints" => json!(t.split([',', ' ']).filter_map(|x| x.trim().parse::<i64>().ok()).collect::<Vec<_>>()),
        "int" => json!(t.parse::<i64>().map_err(|_| format!("{t} is not a whole number"))?),
        "num" => json!(t.parse::<f64>().map_err(|_| format!("{t} is not a number"))?),
        "json" => serde_json::from_str(t).map_err(|e| format!("Not valid JSON: {e}"))?,
        "options" => json!(t
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| {
                let (k, rest) = l.split_once('=').unwrap_or((l, l));
                let (label, next) = rest.split_once('>').unwrap_or((rest, ""));
                json!({"key":k.trim(),"label":label.trim(),"next":next.trim()})
            })
            .collect::<Vec<_>>()),
        _ => json!(t),
    })
}

pub(super) fn gallery() -> Vec<(&'static str, &'static str, V)> {
    vec![
        ("Keyword reply", "Answer when a text contains words you choose", json!({"name":"Keyword reply","nodes":[
            {"id":"match","type":"Match","match":{"mode":"contains","pattern":"price//cost//how much"},"next":"wait"},
            {"id":"wait","type":"Cooldown","seconds":3600,"next":"reply"},
            {"id":"reply","type":"Reply","texts":["Hi {first_name|default:there}, prices are on our menu. Reply MENU for options."]}]})),
        ("Away message", "Reply after hours, once every 4 hours per conversation", json!({"name":"Away message","nodes":[
            {"id":"hours","type":"Window","start":"18:00","end":"09:00","next":"limit"},
            {"id":"limit","type":"Cooldown","seconds":14400,"next":"reply"},
            {"id":"reply","type":"Reply","texts":["Thanks for your message. I'm away right now and will reply after 9 AM."]}]})),
        ("Menu", "A numbered menu with back, exit and an idle reset", json!({"name":"Menu","nodes":[
            {"id":"start","type":"Match","match":{"mode":"exact","pattern":"menu//help//options"},"next":"menu"},
            {"id":"menu","type":"Menu","prompt":"Reply with a number:","idle":900,"exitText":"Okay, bye!","options":[{"key":"1","label":"Hours","next":"hours"},{"key":"2","label":"Talk to a person","next":"person"}]},
            {"id":"hours","type":"Reply","texts":["We're open 9 to 5, Monday to Friday."]},
            {"id":"person","type":"Handoff","text":"Got it. A person will reply soon."}]})),
        ("Answer from knowledge", "Answer questions from your own txt, md or csv files", json!({"name":"Knowledge answers","nodes":[
            {"id":"ask","type":"Match","match":{"mode":"regex","pattern":"\\?|^(what|when|where|how|do|does|can|is|are)\\b"},"next":"faq"},
            {"id":"faq","type":"Faq","threshold":0.35}]})),
        ("AI reply", "Let the configured model write the reply, with your instructions", json!({"name":"AI reply","nodes":[
            {"id":"any","type":"Match","match":{"mode":"any"},"next":"pace"},
            {"id":"pace","type":"Debounce","seconds":20,"next":"ai"},
            {"id":"ai","type":"Proposal","instructions":""}]})),
        ("Follow up if no reply", "Send a nudge if they go quiet, cancelled when they answer", json!({"name":"Follow-up","nodes":[
            {"id":"match","type":"Match","match":{"mode":"contains","pattern":"quote//estimate"},"next":"ack"},
            {"id":"ack","type":"Reply","texts":["Thanks! I'll send that over shortly."],"next":"quiet"},
            {"id":"quiet","type":"WaitReply","timeout":86400,"else":"nudge"},
            {"id":"nudge","type":"Reply","texts":["Just checking in, did you still want the quote?"]}]})),
        ("Hand off on request", "When someone asks for a person, stop automations and alert you", json!({"name":"Hand off","nodes":[
            {"id":"match","type":"Match","match":{"mode":"similar","pattern":"talk to a person//real person//human please//speak to someone","threshold":0.7},"next":"hand"},
            {"id":"hand","type":"Handoff","text":"Sure, a person will reply soon."}]})),
    ]
}

impl Ui<'_> {
    pub(super) fn engine_prefs(&self) -> V {
        match &self.p["engine"] {
            V::String(t) => serde_json::from_str(t).unwrap_or_else(|_| json!({})),
            V::Object(_) => self.p["engine"].clone(),
            _ => json!({}),
        }
    }
    fn set_engine(&mut self, k: &str, v: V) -> Result {
        let mut e = self.engine_prefs();
        e[k] = v;
        self.store(json!({"engine": e.to_string()}))
    }
    fn rt<T>(&mut self, f: impl FnOnce(&mut Rt) -> Result<T>) -> Result<T> {
        let prefs = self.engine_prefs();
        let now = self.p["now"].as_i64().unwrap_or(0);
        let zone = self.p["zone"].as_i64().unwrap_or(0);
        let mut rt = Rt { host: &mut *self.host, prefs, now, zone, seed: 1 };
        f(&mut rt)
    }
    fn flow_by_id(&mut self, id: &str) -> Result<V> {
        self.rt(|rt| rt.flows())?.into_iter().find(|f| s(&f["id"]) == id).ok_or_else(|| "That automation no longer exists".to_string())
    }
    /// The editor's name, priority and switches live in the open draft, so opening a step
    /// or adding one never loses them.
    fn capture_header(&mut self) {
        if !self.nav["editing"].is_object() {
            return;
        }
        if let Some(name) = self.fields["flowName"].as_str() {
            self.nav["editing"]["name"] = json!(name.trim());
        }
        if let Some(p) = self.fields["flowPriority"].as_str() {
            self.nav["editing"]["priority"] = json!(p.trim().parse::<i64>().unwrap_or(100));
        }
        for (field, key) in [("flowOn", "enabled"), ("flowDry", "dry"), ("flowContinue", "continue")] {
            if self.fields[field].is_boolean() {
                self.nav["editing"][key] = self.fields[field].clone();
            }
        }
    }
    fn editing(&self) -> Result<V> {
        let f = &self.nav["editing"];
        if f.is_object() { Ok(f.clone()) } else { Err("Open an automation first".into()) }
    }

    pub(super) fn automations(&mut self, a: &V) -> Result {
        let id = s(&a[1]).to_string();
        if matches!(s(&a[0]), "autoStep" | "autoStepAdd" | "autoTry" | "autoHeader" | "autoSave" | "autoDelete") {
            self.capture_header();
        }
        match s(&a[0]) {
            "autoHeader" => {}
            "automations" => {
                let e = self.engine_prefs();
                let flows = self.rt(|rt| rt.flows())?;
                let timers = self.query("SELECT count(*) FROM engine_timers WHERE claimed=0", json!([]))?;
                let mut n: Nodes = vec![
                    note(format!("{} automation(s) · {} scheduled{}{}", flows.len(), num(&timers[0][0]), if e["paused"] == true { " · paused" } else { "" }, if e["dry"] == true { " · dry run" } else { "" })),
                    check("autoPaused", "Pause all automations", e["paused"] == true, json!(["autoPref", "paused"])),
                    check("autoDry", "Dry run · journal what would be sent, send nothing", e["dry"] == true, json!(["autoPref", "dry"])),
                    link("Keyword replies and spam reports","kwHome"),
                    primary("New automation", json!(["autoGallery"])),
                ];
                n.push(button("Built-in filter · always on
Classify, quarantine or deliver, then per-conversation AI", json!(["autoBuiltin"])));
                for f in &flows {
                    n.push(json!(["rule", format!("{} · priority {}", s(&f["name"]), num(&f["priority"])), ["autoOpen", f["id"]], f["enabled"] == true, ["autoEnable", f["id"]]]));
                }
                for (t, act) in [("Try it · simulator", "autoSim"), ("Journal and replay", "autoJournal"), ("Stats on this phone", "autoStats"), ("Knowledge files", "autoKb"), ("Reply library", "autoLibrary"), ("Opt-outs (STOP)", "autoOptOuts"), ("Owner commands", "autoOwner"), ("Guardrails (optional, off)", "autoGuard"), ("Output log and hooks", "autoOutputs"), ("Export automations", "autoExport"), ("Import automations", "autoImport")] {
                    n.push(link(t, act));
                }
                self.show("Automations", n);
            }
            "autoPref" => {
                let key = s(&a[1]).to_string();
                let field = if key == "paused" { "autoPaused" } else { "autoDry" };
                let on = flag(&self.fields[field]);
                self.set_engine(&key, json!(on))?;
                self.toast(match (key.as_str(), on) {
                    ("paused", true) => "Automations paused",
                    ("paused", false) => "Automations running",
                    (_, true) => "Dry run on · nothing will be sent",
                    _ => "Dry run off · automations send",
                });
            }
            "autoBuiltin" => self.show("Built-in filter", vec![
                note("Every message goes through the built-in filter first: it classifies, quarantines junk, delivers, alerts and runs per-conversation AI exactly as before."),
                note("Your automations run after a message is stored and delivered. This flow is read-only."),
            ]),
            "autoEnable" => {
                let f = self.flow_by_id(&id)?;
                let on = f["enabled"] != true;
                self.exec("UPDATE flows SET enabled=? WHERE id=?", json!([if on { 1 } else { 0 }, id]))?;
                self.toast(if on { "Automation on" } else { "Automation off" });
            }
            "autoGallery" => {
                let mut n: Nodes = vec![note("Start from a template. You can change every step before turning it on.")];
                for (i, (t, d, _)) in gallery().iter().enumerate() {
                    n.push(button(format!("{t}\n{d}"), json!(["autoTemplate", i])));
                }
                n.push(button("Blank automation", json!(["autoTemplate", -1])));
                self.show("New automation", n);
            }
            "autoTemplate" => {
                let mut f = match a[1].as_i64().and_then(|i| gallery().into_iter().nth(i as usize)) {
                    Some((_, _, f)) => f,
                    None => json!({"name":"New automation","nodes":[{"id":"match","type":"Match","match":{"mode":"contains","pattern":"hello"},"next":"reply"},{"id":"reply","type":"Reply","texts":["Hi!"]}]}),
                };
                // New automations start off and in dry run so nothing goes out by surprise.
                f["enabled"] = json!(false);
                f["dry"] = json!(true);
                let id = self.rt(|rt| rt.save_flow(&f))?;
                self.close(1);
                self.automations(&json!(["autoOpen", id]))?;
            }
            "autoOpen" => {
                let f = if id.is_empty() { self.editing()? } else { self.flow_by_id(&id)? };
                self.nav["editing"] = f.clone();
                self.flow_editor(&f);
            }
            "autoSave" => {
                let mut f = self.editing()?;
                f["name"] = json!(s(&self.fields["flowName"]).trim());
                f["priority"] = json!(s(&self.fields["flowPriority"]).trim().parse::<i64>().unwrap_or(100));
                f["enabled"] = json!(flag(&self.fields["flowOn"]));
                f["dry"] = json!(flag(&self.fields["flowDry"]));
                f["continue"] = json!(flag(&self.fields["flowContinue"]));
                required(s(&f["name"]), "Name the automation")?;
                let errs = flow::validate(&f);
                if !errs.is_empty() {
                    self.result(errs.iter().map(|e| label(e, 14, "danger")).collect());
                    return Ok(());
                }
                self.rt(|rt| rt.save_flow(&f))?;
                self.nav["editing"] = V::Null;
                // Close the editor and the list under it, then show the list as it is now.
                self.close(2);
                self.toast("Automation saved");
                self.automations(&json!(["automations"]))?;
            }
            "autoDelete" => {
                let f = self.editing()?;
                self.confirm("Delete automation?", &format!("Delete {} and its scheduled follow-ups?", s(&f["name"])), json!(["autoDeleteConfirmed", f["id"]]));
            }
            "autoDeleteConfirmed" => {
                self.exec("DELETE FROM flows WHERE id=?", json!([id]))?;
                self.exec("DELETE FROM engine_timers WHERE flow=?", json!([id]))?;
                self.nav["editing"] = V::Null;
                self.close(2);
                self.toast("Automation deleted");
                self.automations(&json!(["automations"]))?;
            }
            "autoStep" => {
                let f = self.editing()?;
                let node = items(&f["nodes"]).iter().find(|n| s(&n["id"]) == id).cloned().ok_or("That step is gone")?;
                let t = s(&node["type"]).to_string();
                let mut n: Nodes = vec![note(format!("{t} step · id {id}"))];
                for (k, title, kind) in fields_for(&t) {
                    let v = get_path(&node, k);
                    if kind == "bool" {
                        n.push(check(&format!("s_{k}"), title, v == true, V::Null));
                    } else {
                        // Labels stay visible above filled fields, like big messaging apps.
                        n.push(note(title));
                        n.push(field(&format!("s_{k}"), title, &shown(v, kind), if matches!(kind, "lines" | "options" | "json") { "lines" } else { "single" }));
                    }
                }
                if t == "Reply" {
                    let first = items(&node["texts"]).first().map(|x| s(x).to_string()).unwrap_or_default();
                    let c = segments::count(&first);
                    n.push(note(format!("First text: {} character(s), {} segment(s), {}", c["chars"], c["segments"], s(&c["encoding"]))));
                    n.push(button("Insert from reply library", json!(["autoLibraryPick", id])));
                }
                n.push(output());
                n.push(primary("Done", json!(["autoStepSave", id])));
                n.push(button("Remove step", json!(["autoStepRemove", id])));
                self.show(&format!("Edit step {id}"), n);
            }
            "autoStepSave" => {
                let mut f = self.editing()?;
                let nodes = f["nodes"].as_array_mut().ok_or("No steps")?;
                let node = nodes.iter_mut().find(|n| s(&n["id"]) == id).ok_or("That step is gone")?;
                let t = s(&node["type"]).to_string();
                for (k, _, kind) in fields_for(&t) {
                    let raw = &self.fields[format!("s_{k}")];
                    let v = if kind == "bool" { json!(flag(raw)) } else { parsed(s(raw), kind)? };
                    set_path(node, k, v);
                }
                self.nav["editing"] = f.clone();
                self.close(2);
                self.flow_editor(&f);
            }
            "autoStepRemove" => {
                let mut f = self.editing()?;
                if let Some(nodes) = f["nodes"].as_array_mut() {
                    nodes.retain(|n| s(&n["id"]) != id);
                }
                self.nav["editing"] = f.clone();
                self.close(2);
                self.flow_editor(&f);
            }
            "autoStepAdd" => {
                let n: Nodes = flow::TYPES.iter().filter(|t| **t != "Builtin").map(|t| button(t, json!(["autoStepNew", t]))).collect();
                self.show("Add a step", n);
            }
            "autoStepNew" => {
                let mut f = self.editing()?;
                let t = id.clone();
                let base = t.to_lowercase();
                let taken: Vec<String> = items(&f["nodes"]).iter().map(|n| s(&n["id"]).to_string()).collect();
                let nid = (1..).map(|i| if i == 1 { base.clone() } else { format!("{base}{i}") }).find(|x| !taken.contains(x)).unwrap();
                let mut node = json!({"id":nid,"type":t});
                match t.as_str() {
                    "Match" => node["match"] = json!({"mode":"contains","pattern":""}),
                    "Reply" => node["texts"] = json!(["Thanks!"]),
                    "Menu" => { node["prompt"] = json!("Reply with a number:"); node["options"] = json!([]); }
                    "Delay" => node["seconds"] = json!(3600),
                    "WaitReply" => node["timeout"] = json!(3600),
                    "Cooldown" | "Repeat" => node["seconds"] = json!(3600),
                    "Debounce" => node["seconds"] = json!(20),
                    "Window" => { node["start"] = json!("09:00"); node["end"] = json!("17:00"); }
                    "Probability" => node["p"] = json!(0.5),
                    "HttpRequest" => { node["method"] = json!("POST"); node["url"] = json!("http://192.168.1.2/hook"); node["body"] = json!("{\"from\":\"{number}\",\"text\":\"{message}\"}"); }
                    _ => {}
                }
                // Link the last step to the new one so the graph stays connected.
                if let Some(last) = f["nodes"].as_array_mut().and_then(|v| v.last_mut()) {
                    if s(&last["next"]).is_empty() && !matches!(s(&last["type"]), "Goto" | "End" | "Menu") {
                        last["next"] = json!(nid);
                    }
                }
                if !f["nodes"].is_array() {
                    f["nodes"] = json!([]);
                }
                f["nodes"].as_array_mut().unwrap().push(node);
                self.nav["editing"] = f.clone();
                self.close(2);
                self.flow_editor(&f);
                self.automations(&json!(["autoStep", nid]))?;
            }
            "autoTry" => {
                let f = self.editing()?;
                let text = s(&self.fields["tryText"]).to_string();
                required(&text, "Type a sample message")?;
                let sim = self.rt(|rt| rt.simulate(&f, &json!({"text":text,"source":"SMS","sender":"+15555550100","name":"Sample Person"})));
                let n = match sim {
                    Ok(r) => sim_nodes(&r),
                    Err(e) => vec![label(e, 14, "danger")],
                };
                self.result(n);
            }
            "autoSim" => {
                let flows = self.rt(|rt| rt.flows())?;
                let mut n: Nodes = vec![
                    note("Send a pretend text through every automation that is on. Nothing is sent and nothing is saved."),
                    field("simFrom", "From number or name", "+15555550100", "single"),
                    field("simText", "Message", "", "lines"),
                    primary("Run", json!(["autoSimRun"])),
                    output(),
                ];
                let scen = self.query("SELECT id,name,input FROM scenarios ORDER BY id DESC LIMIT 10", json!([]))?;
                if !items(&scen).is_empty() {
                    n.push(accent("Saved scenarios"));
                }
                for r in items(&scen) {
                    n.push(button(format!("Run · {}", s(&r[1])), json!(["autoScenario", r[0]])));
                }
                n.push(button("Save as scenario", json!(["autoScenarioSave"])));
                let _ = flows;
                self.show("Simulator", n);
            }
            "autoSimRun" | "autoScenario" => {
                let input = if s(&a[0]) == "autoScenario" {
                    let r = self.query("SELECT input FROM scenarios WHERE id=?", json!([a[1]]))?;
                    serde_json::from_str(s(&r[0][0])).unwrap_or_else(|_| json!({}))
                } else {
                    json!({"text":s(&self.fields["simText"]),"sender":s(&self.fields["simFrom"]),"source":"SMS"})
                };
                required(s(&input["text"]), "Type a sample message")?;
                let flows = self.rt(|rt| rt.flows())?;
                let mut n: Nodes = vec![];
                for f in flows.iter().filter(|f| f["enabled"] == true || s(&a[0]) == "autoScenario") {
                    let r = self.rt(|rt| rt.simulate(f, &input))?;
                    if r["reason"] == "no match" {
                        continue;
                    }
                    n.push(accent(s(&f["name"])));
                    n.extend(sim_nodes(&r));
                    if r["replied"] == true && f["continue"] != true {
                        break;
                    }
                }
                if n.is_empty() {
                    n.push(note("No automation would act on this message."));
                }
                if s(&a[0]) == "autoScenario" {
                    self.show("Scenario result", n);
                } else {
                    self.result(n);
                }
            }
            "autoScenarioSave" => {
                let text = s(&self.fields["simText"]).to_string();
                required(&text, "Type a sample message first")?;
                let name: String = text.chars().take(40).collect();
                self.exec("INSERT INTO scenarios(name,flow,input,expect) VALUES(?,?,?,?)", json!([name, "", json!({"text":text,"sender":s(&self.fields["simFrom"]),"source":"SMS"}).to_string(), ""]))?;
                self.toast("Scenario saved");
            }
            "autoJournal" => {
                let key = s(&a[1]).to_string();
                let rows = self.query("SELECT stamp,key,kind,detail FROM journal WHERE (?='' OR key=?) ORDER BY id DESC LIMIT 60", json!([key, key]))?;
                let runs = self.query("SELECT e.id,f.name,e.key,e.status,e.reason,e.dry FROM executions e LEFT JOIN flows f ON f.id=e.flow WHERE (?='' OR e.key=?) ORDER BY e.id DESC LIMIT 20", json!([key, key]))?;
                let mut n: Nodes = vec![note("What automations did, newest first. This log only describes; it never blocks a send.")];
                if !items(&runs).is_empty() {
                    n.push(accent("Runs"));
                }
                for r in items(&runs) {
                    n.push(button(format!("{} · {} · {}{}{}", s(&r[1]), s(&r[2]), s(&r[3]), if s(&r[4]).is_empty() { String::new() } else { format!(" · {}", s(&r[4])) }, if num(&r[5]) == 1 { " · dry run" } else { "" }), json!(["autoReplay", r[0]])));
                }
                if !items(&rows).is_empty() {
                    n.push(accent("Events"));
                }
                for r in items(&rows) {
                    n.push(note(format!("{} · {} · {}", s(&r[2]), s(&r[1]), s(&r[3]))));
                }
                if items(&rows).is_empty() && items(&runs).is_empty() {
                    n.push(note("Nothing yet."));
                }
                self.show("Journal", n);
            }
            "autoReplay" => {
                let r = self.rt(|rt| rt.replay(a[1].as_i64().unwrap_or(0)))?;
                let mut n: Nodes = vec![note(if r["same"] == true { "Replayed in dry run: the automation would do the same today." } else { "Replayed in dry run: the automation would act differently today." })];
                n.push(accent("Then"));
                for st in items(&r["before"]["steps"]) {
                    n.push(note(step_text(st)));
                }
                n.push(accent("Now"));
                n.extend(sim_nodes(&r["now"]));
                self.show("Replay", n);
            }
            "autoStats" => {
                let since = self.p["now"].as_i64().unwrap_or(0) - 7 * 86_400_000;
                let st = self.rt(|rt| rt.stats(since))?;
                let names = self.query("SELECT id,name FROM flows", json!([]))?;
                let mut n: Nodes = vec![note("Last 7 days. Counted on this phone only; nothing is sent anywhere.")];
                for (fid, c) in st["flows"].as_object().into_iter().flatten() {
                    let name = items(&names).iter().find(|r| s(&r[0]) == fid).map(|r| s(&r[1]).to_string()).unwrap_or_else(|| if fid.is_empty() { "Commands".into() } else { fid.clone() });
                    n.push(label(format!("{name}\n{} sent · {} done · {} waiting · {} held back · {} errors", num(&c["sent"]), num(&c["done"]), num(&c["waiting"]), num(&c["skipped"]), num(&c["error"])), 15, "ink"));
                }
                n.push(note(format!("{} conversation(s) opted out", num(&st["optedOut"]))));
                self.show("Automation stats", n);
            }
            "autoKb" => {
                let rows = self.query("SELECT source,count(*) FROM kb GROUP BY source ORDER BY source", json!([]))?;
                let mut n: Nodes = vec![note("Answers for the Answer from knowledge step. Files stay on this phone. Use .txt, .md, or .csv with question,answer rows.")];
                n.push(primary("Import a file", json!(["pickKb"])));
                for r in items(&rows) {
                    n.push(line(vec![note(format!("{} · {} entries", s(&r[0]), num(&r[1]))), button("Remove", json!(["autoKbRemove", r[0]]))]));
                }
                n.push(field("kbQ", "Question", "", "single"));
                n.push(field("kbA", "Answer", "", "lines"));
                n.push(button("Add entry", json!(["autoKbAdd"])));
                n.push(field("kbTest", "Test a question", "", "single"));
                n.push(button("Search", json!(["autoKbSearch"])));
                n.push(output());
                self.show("Knowledge", n);
            }
            "autoKbFile" => {
                let name = s(&a[1]).to_string();
                let raw = s(&a[2]).to_string();
                let mime = s(&a[3]).to_string();
                let text = if a[4] == true {
                    let bytes = crate::docs::decode_base64(&raw)?;
                    crate::docs::extract_document(&name, &mime, &bytes)?
                } else {
                    raw
                };
                let count = self.rt(|rt| rt.import_kb(&name, &text))?;
                self.toast(&format!("Imported {count} entries from {name}"));
                self.close(1);
                self.automations(&json!(["autoKb"]))?;
            }
            "autoKbAdd" => {
                let (q, ans) = (s(&self.fields["kbQ"]).trim().to_string(), s(&self.fields["kbA"]).trim().to_string());
                required(&q, "Type the question")?;
                required(&ans, "Type the answer")?;
                self.exec("INSERT INTO kb(source,title,answer,body) VALUES('Added in the app',?,?,?)", json!([q, ans, format!("{q} {ans}")]))?;
                self.toast("Entry added");
                self.close(1);
                self.automations(&json!(["autoKb"]))?;
            }
            "autoKbRemove" => {
                self.exec("DELETE FROM kb WHERE source=?", json!([id]))?;
                self.close(1);
                self.automations(&json!(["autoKb"]))?;
            }
            "autoKbSearch" => {
                let q = s(&self.fields["kbTest"]).to_string();
                let rows = self.query("SELECT id,title,answer,body,source FROM kb", json!([]))?;
                let entries: Vec<V> = items(&rows).iter().map(|r| json!({"id":r[0],"title":r[1],"answer":r[2],"text":r[3]})).collect();
                let hits = crate::engine::kb::search(&entries, &q, 3);
                let n: Nodes = if hits.is_empty() { vec![note("Nothing close enough.")] } else { hits.iter().map(|h| note(format!("{:.2} · {}\n{}", h["score"].as_f64().unwrap_or(0.0), s(&h["title"]), s(&h["answer"])))).collect() };
                self.result(n);
            }
            "autoLibrary" | "autoLibraryPick" => {
                let pick = s(&a[0]) == "autoLibraryPick";
                let rows = self.query("SELECT id,title,body FROM library ORDER BY title", json!([]))?;
                let mut n: Nodes = vec![note("Saved replies you can reuse in automations and conversations.")];
                for r in items(&rows) {
                    if pick {
                        n.push(button(format!("{}\n{}", s(&r[1]), s(&r[2])), json!(["autoLibraryUse", id, r[0]])));
                    } else {
                        n.push(line(vec![note(format!("{}\n{}", s(&r[1]), s(&r[2]))), button("Remove", json!(["autoLibraryRemove", r[0]]))]));
                    }
                }
                if !pick {
                    n.push(field("libTitle", "Title", "", "single"));
                    n.push(field("libBody", "Reply text", "", "lines"));
                    n.push(button("Save reply", json!(["autoLibraryAdd"])));
                }
                self.show("Reply library", n);
            }
            "autoLibraryAdd" => {
                let (t, b) = (s(&self.fields["libTitle"]).trim().to_string(), s(&self.fields["libBody"]).trim().to_string());
                required(&t, "Give the reply a title")?;
                required(&b, "Type the reply")?;
                self.exec("INSERT INTO library(title,body) VALUES(?,?)", json!([t, b]))?;
                self.close(1);
                self.automations(&json!(["autoLibrary"]))?;
            }
            "autoLibraryRemove" => {
                self.exec("DELETE FROM library WHERE id=?", json!([a[1]]))?;
                self.close(1);
                self.automations(&json!(["autoLibrary"]))?;
            }
            "autoLibraryUse" => {
                let r = self.query("SELECT body FROM library WHERE id=?", json!([a[2]]))?;
                let mut f = self.editing()?;
                if let Some(node) = f["nodes"].as_array_mut().and_then(|v| v.iter_mut().find(|n| s(&n["id"]) == id)) {
                    if !node["texts"].is_array() {
                        node["texts"] = json!([]);
                    }
                    node["texts"].as_array_mut().unwrap().push(r[0][0].clone());
                }
                self.nav["editing"] = f.clone();
                self.close(3);
                self.flow_editor(&f);
                self.automations(&json!(["autoStep", id]))?;
            }
            "autoOptOuts" => {
                let rows = self.query("SELECT key,state,word,stamp FROM consent ORDER BY stamp DESC", json!([]))?;
                let mut n: Nodes = vec![note("People who texted STOP get no automated texts or follow-ups until they text START. You can also opt them back in here.")];
                for r in items(&rows) {
                    let out = s(&r[1]) == "out";
                    n.push(line(vec![note(format!("{} · {} ({})", s(&r[0]), if out { "opted out" } else { "opted in" }, s(&r[2]))), if out { button("Opt back in", json!(["autoOptIn", r[0]])) } else { note("") }]));
                }
                if items(&rows).is_empty() {
                    n.push(note("No one has opted out."));
                }
                self.show("Opt-outs", n);
            }
            "autoOptIn" => {
                self.exec("UPDATE consent SET state='in',word='Opted in by you' WHERE key=?", json!([id]))?;
                self.close(1);
                self.automations(&json!(["autoOptOuts"]))?;
            }
            "autoOwner" => {
                let e = self.engine_prefs();
                let owners = items(&e["owners"]).iter().map(|x| s(x).to_string()).collect::<Vec<_>>().join(", ");
                self.show("Owner commands", vec![
                    note("Control automations by texting from your own numbers, or run a command here: pause, resume, dryrun, live, status, ignore <number>, unignore <number>, stopflow <name>, startflow <name>."),
                    field("ownerNumbers", "Your numbers, separated by commas", &owners, "single"),
                    field("ownerPrefix", "Command prefix", e["prefix"].as_str().unwrap_or("#sd"), "single"),
                    primary("Save", json!(["autoOwnerSave"])),
                    field("ownerCommand", "Command, for example status", "", "single"),
                    button("Run", json!(["autoCommand"])),
                    output(),
                ]);
            }
            "autoOwnerSave" => {
                let owners: Vec<String> = s(&self.fields["ownerNumbers"]).split(',').map(|x| crate::phone::addr(x.trim())).filter(|x| !x.is_empty()).collect();
                self.set_engine("owners", json!(owners))?;
                self.set_engine("prefix", json!(s(&self.fields["ownerPrefix"]).trim()))?;
                self.toast("Saved");
            }
            "autoCommand" => {
                let text = s(&self.fields["ownerCommand"]).trim().to_string();
                let (verb, arg) = crate::engine::guard::command(&format!("#sd {text}"), "#sd").ok_or("Type a command")?;
                let out = self.rt(|rt| rt.command(&verb, &arg))?;
                // The runtime wrote engine settings through enginePref; keep this screen in step.
                self.result(vec![label(out, 15, "ink")]);
            }
            "autoGuard" => {
                let g = &self.engine_prefs()["guard"];
                self.show("Guardrails", vec![
                    note("Optional checks on automated replies. They are off unless you turn them on, and a hit only holds the reply as a draft unless you choose otherwise."),
                    check("gOn", "Use guardrails", g["enabled"] == true, V::Null),
                    field("gBlocked", "Hold replies containing these words (comma separated)", s(&g["blocked"]), "single"),
                    check("gPii", "Hold replies with card or social security numbers", g["pii"] == true, V::Null),
                    check("gLinks", "Hold replies with links", g["links"] == true, V::Null),
                    field("gAllow", "Allowed link sites (comma separated)", s(&g["allowLinks"]), "single"),
                    field("gMax", "Hold replies longer than (characters, 0 for no limit)", &num(&g["maxChars"]).to_string(), "digits"),
                    field("gAction", "On a hit: draft, redact or block", g["action"].as_str().unwrap_or("draft"), "single"),
                    primary("Save", json!(["autoGuardSave"])),
                ]);
            }
            "autoGuardSave" => {
                let action = s(&self.fields["gAction"]).trim().to_lowercase();
                let g = json!({"enabled":flag(&self.fields["gOn"]),"blocked":s(&self.fields["gBlocked"]),"pii":flag(&self.fields["gPii"]),"links":flag(&self.fields["gLinks"]),"allowLinks":s(&self.fields["gAllow"]),"maxChars":s(&self.fields["gMax"]).trim().parse::<u64>().unwrap_or(0),"action":if matches!(action.as_str(), "redact" | "block") { action } else { "draft".into() }});
                self.set_engine("guard", g)?;
                self.close(1);
                self.toast("Guardrails saved");
            }
            "autoOutputs" => {
                let rows = self.query("SELECT o.stamp,f.name,o.key,o.text FROM outputs o LEFT JOIN flows f ON f.id=o.flow ORDER BY o.id DESC LIMIT 50", json!([]))?;
                let hooks = self.query("SELECT stamp,key,detail FROM journal WHERE kind='hook' ORDER BY id DESC LIMIT 20", json!([]))?;
                let mut n: Nodes = vec![note("Lines written by Output steps, and calls to your own network from Hook steps.")];
                for r in items(&rows) {
                    n.push(note(format!("{} · {} · {}", s(&r[1]), s(&r[2]), s(&r[3]))));
                }
                for r in items(&hooks) {
                    n.push(note(format!("Hook · {} · {}", s(&r[1]), s(&r[2]))));
                }
                if items(&rows).is_empty() && items(&hooks).is_empty() {
                    n.push(note("Nothing logged yet."));
                }
                self.show("Output log", n);
            }
            "autoExport" => {
                let pkg = self.rt(|rt| rt.export())?;
                self.call(json!(["saveText", "Spam-Denied__Automations.json", serde_json::to_string_pretty(&pkg).map_err(|e| e.to_string())?]))?;
            }
            "autoImport" => {
                self.call(json!(["pickText", "autoImportFile"]))?;
            }
            "autoImportFile" => {
                let pkg: V = serde_json::from_str(s(&a[2])).map_err(|_| "That file is not an automation package".to_string())?;
                let r = self.rt(|rt| rt.import(&pkg))?;
                let mut n: Nodes = vec![note(format!("Imported {} automation(s). They keep their on/off setting; check them before use.", items(&r["imported"]).len()))];
                for e in items(&r["errors"]) {
                    n.push(label(s(e), 14, "danger"));
                }
                self.show("Import", n);
            }
            "autoThread" => {
                let key = id.clone();
                let st = self.rt(|rt| rt.state(&key))?;
                let timers = self.query("SELECT t.id,t.due,t.kind,f.name,t.node FROM engine_timers t LEFT JOIN flows f ON f.id=t.flow WHERE t.key=? AND t.claimed=0 ORDER BY t.due", json!([key]))?;
                let mut n: Nodes = vec![];
                let hand = s(&st["handoff"]).to_string();
                n.push(note(if hand.is_empty() { "Automations can reply in this conversation.".to_string() } else { format!("Handoff: {hand}. Automations stay quiet here until you hand it back.") }));
                n.push(if hand.is_empty() { button("Take over · stop automations here", json!(["autoHandoff", key, "Taken"])) } else { button("Hand back to automations", json!(["autoHandoff", key, ""])) });
                n.push(accent("Scheduled"));
                if items(&timers).is_empty() {
                    n.push(note("Nothing scheduled."));
                }
                for t in items(&timers) {
                    let mins = (num(&t[1]) - self.p["now"].as_i64().unwrap_or(0)) / 60000;
                    n.push(line(vec![note(format!("{} · {} in {} min", s(&t[3]), if s(&t[2]) == "send" { "next part" } else { s(&t[2]) }, mins.max(0))), button("Cancel", json!(["autoCancel", t[0], key]))]));
                }
                if let Some(sum) = st["summary"].as_str().filter(|x| !x.is_empty()) {
                    n.push(accent("Summary"));
                    n.push(note(sum));
                }
                let mut facts: Vec<String> = st["values"].as_object().into_iter().flatten().map(|(k, v)| format!("{k}: {}", v.as_str().map(String::from).unwrap_or_else(|| v.to_string()))).collect();
                facts.extend(st["tags"].as_object().into_iter().flatten().map(|(k, _)| format!("#{}", k.trim_start_matches("intent:"))));
                if let Some(x) = st["sentiment"].as_f64() {
                    facts.push(format!("mood {}", if x > 0.2 { "positive" } else if x < -0.2 { "negative" } else { "neutral" }));
                }
                if !facts.is_empty() {
                    n.push(accent("Remembered"));
                    n.push(note(facts.join(" · ")));
                    n.push(button("Forget what automations remembered", json!(["autoForget", key])));
                }
                n.push(button("Journal for this conversation", json!(["autoJournal", key])));
                self.show("Automations here", n);
            }
            "autoCancel" => {
                self.exec("DELETE FROM engine_timers WHERE id=? AND claimed=0", json!([a[1]]))?;
                self.toast("Cancelled");
                self.close(1);
                self.automations(&json!(["autoThread", a[2]]))?;
            }
            "autoHandoff" => {
                let key = id.clone();
                let mut st = self.rt(|rt| rt.state(&key))?;
                st["handoff"] = json!(s(&a[2]));
                if s(&a[2]).is_empty() {
                    st["node"] = V::Null;
                }
                self.rt(|rt| rt.save_state(&key, &st))?;
                if !s(&a[2]).is_empty() {
                    self.exec("DELETE FROM engine_timers WHERE key=?", json!([key]))?;
                }
                self.close(1);
                self.automations(&json!(["autoThread", key]))?;
            }
            "autoForget" => {
                let key = id.clone();
                self.exec("DELETE FROM conv_state WHERE key=?", json!([key]))?;
                self.close(1);
                self.automations(&json!(["autoThread", key]))?;
            }
            _ => return Err("Unknown automation action".into()),
        }
        Ok(())
    }

    fn flow_editor(&mut self, f: &V) {
        let mut n: Nodes = vec![
            field("flowName", "Name", s(&f["name"]), "single"),
            check("flowOn", "On", f["enabled"] == true, json!(["autoHeader"])),
            check("flowDry", "Dry run · journal only, send nothing", f["dry"] == true, json!(["autoHeader"])),
            check("flowContinue", "Let later automations run after this one replies", f["continue"] == true, json!(["autoHeader"])),
            note("Priority · lower runs first"),
            field("flowPriority", "Priority (lower runs first)", &f["priority"].as_i64().unwrap_or(100).to_string(), "digits"),
            accent("Steps"),
        ];
        let first = flow::start(f);
        for node in items(&f["nodes"]) {
            let nid = s(&node["id"]);
            let next = match s(&node["type"]) {
                "Goto" => format!(" → {}", s(&node["target"])),
                "Menu" => format!(" → {} options", items(&node["options"]).len()),
                _ if !s(&node["next"]).is_empty() => format!(" → {}", s(&node["next"])),
                _ => String::new(),
            };
            n.push(button(format!("{}{} · {}{}\n{}", if nid == first { "▶ " } else { "" }, s(&node["type"]), nid, next, summary(node)), json!(["autoStep", nid])));
        }
        let errs = flow::validate(f);
        for e in &errs {
            n.push(label(e, 14, "danger"));
        }
        n.extend([
            button("Add step", json!(["autoStepAdd"])),
            accent("Try it"),
            field("tryText", "Sample message", "", "single"),
            button("Try", json!(["autoTry"])),
            output(),
            primary("Save", json!(["autoSave"])),
            button("Delete", json!(["autoDelete"])),
        ]);
        self.show(&format!("Automation · {}", s(&f["name"])), n);
    }
}

fn summary(n: &V) -> String {
    let t = match s(&n["type"]) {
        "Match" => format!("{} \"{}\"", s(&n["match"]["mode"]), s(&n["match"]["pattern"])),
        "Reply" => items(&n["texts"]).first().map(|x| s(x).to_string()).unwrap_or_default(),
        "Menu" | "Faq" => s(&n["prompt"]).to_string(),
        "Delay" | "Cooldown" | "Repeat" | "Debounce" => crate::engine::guard::human(num(&n["seconds"])),
        "WaitReply" => format!("up to {}", crate::engine::guard::human(n["timeout"].as_i64().unwrap_or(3600))),
        "Window" => format!("{} to {}", s(&n["start"]), s(&n["end"])),
        "If" => s(&n["expr"]).to_string(),
        "HttpRequest" => format!("{} {}", s(&n["method"]), s(&n["url"])),
        "Proposal" => "the configured model writes the reply".into(),
        "Handoff" => "hand the conversation to you".into(),
        _ => String::new(),
    };
    t.chars().take(80).collect()
}
fn step_text(st: &V) -> String {
    format!("{} · {}{}", s(&st["node"]), s(&st["decision"]), if s(&st["reason"]).is_empty() { String::new() } else { format!(" · {}", s(&st["reason"])) })
}
fn sim_nodes(r: &V) -> Nodes {
    let mut n: Nodes = items(&r["steps"]).iter().map(|st| note(step_text(st))).collect();
    for e in items(&r["effects"]) {
        let line = match s(&e[0]) {
            "reply" => format!("Would send: {}", s(&e[3])),
            "propose" => "Would ask the configured model for a reply".into(),
            "handoff" => "Would hand the conversation to you".into(),
            "http" => format!("Would call {} {}", s(&e[1]), s(&e[2])),
            "output" => format!("Would log: {}", s(&e[3])),
            "draft" => format!("Would save a draft: {}", s(&e[2])),
            "cancelTimers" => "Would cancel scheduled follow-ups".into(),
            _ => e.to_string(),
        };
        n.push(label(line, 15, "accent"));
    }
    for t in items(&r["timers"]) {
        n.push(note(format!("Would schedule {} at step {}", s(&t["kind"]), s(&t["node"]))));
    }
    n.push(note(format!("Result: {}{}", s(&r["status"]), if s(&r["reason"]).is_empty() { String::new() } else { format!(" · {}", s(&r["reason"])) })));
    n
}
