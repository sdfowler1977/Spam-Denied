mod areas;
mod audit;
mod background;
mod intent;
mod learning;
pub mod docs;
mod engine;
pub mod entities;
#[cfg(any(target_os = "android", test))]
mod mms;
mod outcome;
mod phone;
mod sms;
mod protocol;
mod records;
mod review;
mod samples;
mod signals;
mod ui;
use regex::{Regex, RegexBuilder};
use serde_json::{json, Value as V};
use signals::Filters;
use std::io::BufRead;
pub const CATS: [&str; 5] = [
    "General",
    "Promotion",
    "Notification",
    "Transaction",
    "Junk",
];
fn s(v: &V) -> &str {
    v.as_str().unwrap_or("")
}
fn fold(x: &str) -> String {
    x.to_lowercase()
        .replace(['\u{200b}', '\u{200c}', '\u{200d}', '\u{feff}'], "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
fn digits(x: &str) -> Option<String> {
    let t = x.trim();
    let mut v = String::new();
    for (i, c) in t.chars().enumerate() {
        match c {
            '0'..='9' => v.push(c),
            ' ' | '-' | '(' | ')' | '.' | '\u{a0}' => (),
            '+' if i == 0 => (),
            _ => return None,
        }
    }
    if t.starts_with('+') && (!v.starts_with('1') || v.len() != 11) {
        return None;
    }
    if v.len() == 11 && v.starts_with('1') {
        v.remove(0);
    }
    if v.len() == 10 && v.as_bytes()[0] >= b'2' && v.as_bytes()[3] >= b'2' {
        Some(v)
    } else {
        None
    }
}
fn number(x: &str) -> String {
    digits(x).unwrap_or_else(|| fold(x))
}
fn area_code(x: &str) -> Option<String> {
    digits(x).map(|d| d[..3].into())
}
struct Rule {
    kind: String,
    text: String,
    cat: usize,
    re: Option<Regex>,
}
impl Rule {
    fn parse(v: &V) -> Result<Self, String> {
        let k = s(&v[0]);
        let x = s(&v[1]).trim();
        let c = v[2].as_u64().unwrap_or(5);
        if !matches!(
            k,
            "Trust"
                | "Sender"
                | "Keyword"
                | "Lead"
                | "Phrase"
                | "Pattern"
                | "Learned"
                | "Area"
                | "Calls"
        ) || x.is_empty()
            || x.len() > 1024
            || c > 4
        {
            return Err("Check rule type, value and category".into());
        }
        if matches!(k, "Area" | "Calls")
            && (x.len() != 3
                || !x.bytes().all(|c| c.is_ascii_digit())
                || x.as_bytes()[0] < b'2'
                || x.ends_with("11")
                || (k == "Calls" && c > 2)
                || (k == "Area" && !matches!(c, 0 | 1 | 4)))
        {
            return Err("Enter a three-digit North American area code and a valid action".into());
        }
        let re = if k == "Pattern" {
            Some(
                RegexBuilder::new(x)
                    .case_insensitive(true)
                    .size_limit(1 << 20)
                    .build()
                    .map_err(|e| e.to_string())?,
            )
        } else {
            None
        };
        let text = if matches!(k, "Keyword" | "Lead") {
            signals::words(&fold(x))
        } else if matches!(k, "Trust" | "Sender") {
            number(x)
        } else {
            fold(x)
        };
        if text.is_empty() {
            return Err("Missing sender or text".into());
        }
        Ok(Self {
            kind: k.into(),
            text,
            cat: c as usize,
            re,
        })
    }
    fn matches(&self, n: &str, b: &str, raw: &str) -> bool {
        match self.kind.as_str() {
            "Trust" | "Sender" => n == self.text,
            "Pattern" => self.re.as_ref().unwrap().is_match(raw),
            "Learned" => signature(b) == self.text,
            _ => b.contains(&self.text),
        }
    }
}
fn signature(x: &str) -> String {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| Regex::new(r"https?://\S+|\d+").unwrap())
        .replace_all(&fold(x), "#")
        .chars()
        .take(240)
        .collect()
}
fn decision(c: usize, reason: &str, locked: bool) -> V {
    json!({"category":c,"name":CATS[c],"reason":reason,"locked":locked})
}
fn classify(rules: &[Rule], filters: &Filters, m: &V) -> V {
    let raw = s(&m[1]);
    let b = fold(raw);
    let sender = s(&m[0]);
    let n = number(sender);
    let mut result = content(rules, filters, &n, &b, raw);
    let initial = result["name"].clone();
    let why = result["reason"].clone();
    if m[2] == "chat" || m[4].as_str().is_some_and(|x| !matches!(x, "SMS" | "MMS")) {
        return result;
    }
    let Some(code) = area_code(sender) else {
        return result;
    };
    let Some(area) = rules
        .iter()
        .rev()
        .find(|r| r.kind == "Area" && r.text == code)
    else {
        return result;
    };
    let trusted = rules.iter().any(|r| r.kind == "Trust" && r.text == n);
    let label = match area.cat {
        4 if !trusted => {
            result = decision(4, "Blocked area", true);
            "Block"
        }
        4 => "Trusted exception",
        1 => {
            if result["category"] == 0 && result["locked"] == false {
                result = decision(1, "Sales area", false)
            }
            "Sales risk"
        }
        _ => "Allow",
    };
    result["contentCategory"] = initial.clone();
    result["reason"] = json!(format!(
        "{} · {} / Content: {} · {}",
        code,
        label,
        s(&initial),
        s(&why)
    ));
    result
}
fn content(rules: &[Rule], filters: &Filters, n: &str, b: &str, raw: &str) -> V {
    for kind in ["Trust", "Sender", "Content"] {
        for r in rules.iter().rev().filter(|r| match r.kind.as_str() {
            "Area" | "Calls" | "Keyword" | "Lead" => false,
            "Trust" | "Sender" => kind == r.kind,
            _ => kind == "Content",
        }) {
            if r.matches(n, b, raw) {
                return decision(
                    if kind == "Trust" { 0 } else { r.cat },
                    &format!("{} · {}", r.kind, r.text),
                    true,
                );
            }
        }
    }
    if let Some(result) = learning::similar(rules, b) {
        return result;
    }
    filters.decide(rules, b)
}
fn advice(q: &str) -> &'static str {
    let x = fold(q);
    if x.contains("mms") || x.contains("attachment") {
        return "Open Settings → MMS attachments to download a pending carrier message or view supported parts. Sending MMS and RCS needs a compatible messaging app.";
    }
    if x.contains("call") || x.contains("prefix") {
        return "Open Settings → Calls and spam lists → Choose screening app. The Phone app stays in place. Add area and prefix rules or subscribe to a list. A complaint can be wrong. Trust an individual number to allow it.";
    }
    if x.contains("auto-reply") || x.contains("reply") && x.contains("ai") || x.contains("agent") {
        return "Open New SMS, choose a contact and tap AI agent. Draft only prepares an editable reply. Auto-reply can send three messages in that conversation. Sending manually turns it off.";
    }
    if x.contains("import")
        || x.contains("history")
        || x.contains("default")
        || x.contains("send sms")
    {
        return "Choose Spam Denied as the default SMS app in Guided setup. Allow SMS access to sync sent and received texts. For a full rescan use Settings → Data & history → Import received and sent SMS.";
    }
    if ["recruit", "hiring", "job ad", "job offer"]
        .iter()
        .any(|word| x.contains(word))
    {
        return "Settings → Smart filtering reviews intent, checks for prior replies and protects interview updates. Edit recruiting and interview cues in Filter settings. Test → Check latest MMS uses local AI on a downloaded message without saving it. Keep your regular messaging app as the default to download MMS.";
    }
    if x.contains("area") {
        return "Rules → Area codes starts empty. Enter a three-digit area code. Allow keeps normal filtering, Sales risk flags unmatched texts, and Block routes texts to Junk. Trust a specific sender for an exception. You can pause a rule without removing it.";
    }
    if ["lead", "keyword", "reply stop", "opt out", "opt-out"]
        .iter()
        .any(|t| x.contains(t))
    {
        return "Open Rules → Add keyword. Enter a phrase and choose Junk or Promotion. Switch on Require sales or opt-out wording for broad topics. Rules → Filter settings lets you edit those cues and protect banking and service messages. Reply STOP alone is not enough to mark a text as spam.";
    }
    let has = |terms: &[&str]| terms.iter().any(|t| x.contains(t));
    if has(&["miss", "spam", "junk", "through", "block"]) {
        "Open the missed message. Choose Suggest rule to compare a phrase against your history. Use Sender for a single source. For rotating links, try Under attack, then review Junk for false positives."
    } else if has(&["allow", "trust", "false", "wrong"]) {
        "Use Trust on a message to keep that sender in General. Correct a category to remember the same wording with different numbers. Trust takes precedence over corrections."
    } else if has(&[
        "aicore",
        "openai",
        "anthropic",
        "model",
        "cloud",
        "key",
        "second opinion",
    ]) || x.split_whitespace().any(|word| word == "ai")
    {
        "Open Settings → Models and check AICore. Device first offers your preferred provider if AICore is unavailable. Choose Second opinion to compare both, or Local only to keep everything here. Add an exact model ID and API key for OpenAI or Anthropic. Each remote request has a preview."
    } else if has(&["regex", "pattern", "rule"]) {
        r"Choose Rules, then Pattern. For example, \bclaim\s+your\s+prize\b tolerates extra spaces. Use Test before saving. Newer rules win except for trusted senders."
    } else if has(&["chat", "mute", "notification"]) {
        "Grant notification access in Settings and select a chat app. Turn on Hub to include chats. For duplicate alerts, choose dismissal for your default texting app. Android may still play its original sound."
    } else if has(&["backup", "export", "restore"]) {
        "Data offers CSV for analysis and a backup for restoring messages and rules. Keep exports private. Credentials are excluded."
    } else {
        "Start in Settings. Grant incoming SMS and alerts, then import history in Data if desired. Try a sample in Test. Review Junk and correct errors. Ask about rules, missed spam, trusted senders, chats, models or backups."
    }
}
pub fn run(v: &V) -> Result<V, String> {
    let rows = v["rows"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    let m = &v["message"];
    if matches!(s(&v["op"]), "classify" | "learn" | "proposal" | "suggest")
        && (!m[0].is_string() || s(&m[1]).trim().is_empty())
    {
        return Err("Enter sender and message text".into());
    }
    if matches!(s(&v["op"]), "batch" | "preview" | "audit" | "screen_batch")
        && (!v["rows"].is_array() || rows.iter().any(|r| !r[0].is_string() || !r[1].is_string()))
    {
        return Err("Expected rows containing sender and text".into());
    }
    if let Some(r) = engine::ops(v) {
        return r;
    }
    match s(&v["op"]) {
        "message_channel" => return phone::message_channel(v),
        "sms_parts" => return Ok(json!(sms::parts(s(&v["body"])))),
        "compose_check" | "draft_reply" | "reply_policy" | "reply_options" | "normalize" | "carrier_followup"
        | "inbound" | "reputation_request" | "phone_policy" | "feed" | "delivery" => {
            return phone::handle(v)
        }
        "call" => {
            let phone = v["number"].as_str().ok_or("Missing number")?;
            if !v["rules"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|r| r[0] == "Calls")
            {
                let mut req = v.clone();
                req["op"] = json!("phone_policy");
                return phone::handle(&req);
            }
            let code = area_code(phone);
            let mut action = 0;
            let mut reason = "No area match";
            for r in v["rules"].as_array().into_iter().flatten() {
                if r[0] == "Trust" && number(s(&r[1])) == number(phone) {
                    action = 0;
                    reason = "Trusted number";
                    break;
                }
                if r[0] == "Calls" && code.as_deref() == r[1].as_str() && code.is_some() {
                    action = Rule::parse(r)?.cat;
                    reason = "Area code"
                }
            }
            if v["verificationFailed"] == true && reason != "Trusted number" && action == 0 {
                action = 1;
                reason = "Carrier verification failed"
            }
            return Ok(
                json!({"action":(["Ring","Silence","Reject"][action]),"area":code,"reason":reason}),
            );
        }
        "help" => return Ok(json!(advice(s(&v["question"])))),
        "learn" => return Ok(json!(["Learned", signature(s(&m[1])), m[2]])),
        "suggest" => return learning::suggestion(m, rows),
        "validate" => {
            Rule::parse(&v["rule"])?;
            return Ok(json!(true));
        }
        "prompt" => return Ok(review::prompt(v)),
        "proposal" => return review::proposal(v),
        "review" => return review::route(v),
        "samples" => return samples::samples(v),
        "schema" => return Ok(records::schema(v)),
        "export_header" => return records::header(v),
        "export_rows" => return records::rows(v),
        "restore_header" => return records::restore(v),
        "ui_preview" => return ui::preview(v),
        "filter_lists" => return Ok(signals::lists()),
        "provider_request" => return review::request(v),
        "provider_answer" => return review::answer(v),
        "automatic_plan" => return Ok(background::plan(v)),
        "automatic_outcome" => return Ok(outcome::outcome(v)),
        "automatic_permission" => return Ok(json!(outcome::permission(v))),
        "automatic_retry" => return Ok(background::retry(v)),
        "peer_label" => return Ok(json!(background::parse_peer(s(&v["answer"])))),
        "peer_prompt" => return background::peer_prompt(v),
        "intent_prompt" => return intent::prompt(v),
        "intent_label" => return Ok(json!(intent::label(s(&v["answer"])))),
        "screen" | "screen_batch" | "classify" | "batch" | "preview" | "areas" | "audit" => (),
        _ => return Err("Unknown operation".into()),
    }
    let mut rules = v["rules"]
        .as_array()
        .into_iter()
        .flatten()
        .map(Rule::parse)
        .collect::<Result<Vec<_>, _>>()?;
    let filters = Filters::new(v);
    rules.retain(|rule| filters.active(&rule.kind));
    if v["op"] == "screen" {
        if !m[0].is_string() || s(&m[1]).trim().is_empty() {
            return Err("Missing message".into());
        }
        return Ok(intent::screen(m, &rules, &filters, v));
    }
    if v["op"] == "screen_batch" {
        return Ok(V::Array(
            rows.iter()
                .map(|m| {
                    if matches!(s(&m[4]), "SMS" | "MMS") && !m[9].is_null() {
                        intent::screen(
                            m,
                            &rules,
                            &filters,
                            &json!({"replied":m[9]==1,"intent":m[10],"peer":m[11]}),
                        )
                    } else {
                        classify(&rules, &filters, m)
                    }
                })
                .collect(),
        ));
    }
    if v["op"] == "audit" {
        return audit::summary(rows, rules, &filters, s(&v["keywords"]));
    }
    if v["op"] == "areas" {
        return Ok(areas::summarize(rows, &rules, &filters));
    }
    if v["op"] == "classify" {
        return Ok(classify(&rules, &filters, m));
    }
    if v["op"] == "preview" {
        let rule = Rule::parse(&v["rule"])?;
        if filters.active(&rule.kind) {
            rules.push(rule);
        }
    }
    if rows.is_empty() {
        return Ok(json!([]));
    }
    let count = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(8);
    let size = rows.len().div_ceil(count).max(32);
    let work = |chunk: &[V]| {
        chunk
            .iter()
            .map(|r| classify(&rules, &filters, r))
            .collect::<Vec<_>>()
    };
    if rows.len() <= size {
        return Ok(V::Array(work(rows)));
    }
    std::thread::scope(|scope| {
        let handles = rows
            .chunks(size)
            .map(|c| scope.spawn(move || work(c)))
            .collect::<Vec<_>>();
        let mut out = vec![];
        for h in handles {
            out.extend(h.join().map_err(|_| "Worker failure")?)
        }
        Ok(V::Array(out))
    })
}
pub fn process(input: &str) -> String {
    serde_json::from_str::<V>(input)
        .map_err(|e| e.to_string())
        .and_then(|v| run(&v))
        .map(|v| json!({"result":v}))
        .unwrap_or_else(|e| json!({"error":e}))
        .to_string()
}
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_local_filter_Core_call(
    mut env: jni::JNIEnv,
    _: jni::objects::JClass,
    input: jni::objects::JString,
) -> jni::sys::jstring {
    let Ok(x) = env.get_string(&input) else {
        return std::ptr::null_mut();
    };
    let out = process(&String::from(x));
    env.new_string(out)
        .map(|j| j.into_raw())
        .unwrap_or(std::ptr::null_mut())
}
pub fn stream() {
    let mut peer = protocol::Peer::default();
    for l in std::io::stdin().lock().lines().map_while(Result::ok) {
        if let Ok(v) = serde_json::from_str::<V>(&l) {
            if v["jsonrpc"] == "2.0" {
                if let Some(reply) = peer.handle(&v) {
                    println!("{}", reply)
                }
                continue;
            }
        }
        println!("{}", process(&l))
    }
}

#[cfg(test)]
mod filter_tests;
#[cfg(test)]
mod regression;
#[cfg(test)]
mod review_tests;
