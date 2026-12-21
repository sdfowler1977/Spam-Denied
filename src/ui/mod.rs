//! Rust owns the screens, navigation, event handlers and data selection.
//! The Android adapter renders native controls and exposes platform operations.
use crate::{json, run, s, CATS, V};
mod assistant;
#[cfg(any(test,target_os="android"))]
mod delivery;
#[cfg(test)]
mod checks;
#[cfg(test)]
mod threads_tests;
mod flows;
mod history;
mod inbox;
mod hub;
mod keywords;
mod menu;
pub(crate) mod ai_contacts;
mod parity;
mod setup;
#[cfg(target_os = "android")]
mod jni;
mod phone;
mod policy;
mod settings;
mod testscreen;
type Result<T = ()> = std::result::Result<T, String>;
type Nodes = Vec<V>;
type Host<'a> = dyn FnMut(V) -> Result<V> + 'a;

fn items(v: &V) -> &[V] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn num(v: &V) -> i64 {
    v.as_i64().unwrap_or_default()
}
fn flag(v: &V) -> bool {
    v == true
}
fn cat(v: &V) -> &'static str {
    CATS.get(num(v) as usize).copied().unwrap_or("General")
}
fn label(value: impl ToString, size: i32, color: &str) -> V {
    json!(["text", value.to_string(), size, color])
}
fn note(value: impl ToString) -> V {
    label(value, 14, "soft")
}
fn accent(value: impl ToString) -> V {
    label(value, 16, "accent")
}
fn button(title: impl ToString, act: V) -> V {
    json!(["button", title.to_string(), act, false])
}
fn primary(title: impl ToString, act: V) -> V {
    json!(["button", title.to_string(), act, true])
}
fn link(title: &str, action: &str) -> V {
    button(title, json!([action]))
}
fn line(children: Nodes) -> V {
    json!(["row", children])
}
fn chipbar(children: Nodes) -> V {
    json!(["chipbar", children])
}
fn searchbar(id: &str, hint: &str, value: &str, act: V) -> V {
    json!(["searchbar", id, hint, value, act])
}
fn field(id: &str, hint: &str, value: &str, kind: &str) -> V {
    json!(["edit", id, hint, value, kind])
}
fn check(id: &str, title: &str, enabled: bool, action: V) -> V {
    json!(["switch", id, title, enabled, action])
}
fn output() -> V {
    json!(["slot", "output"])
}
fn task(act: V) -> V {
    json!(["task", act])
}
fn choose(id: &str, choices: &[&str], index: usize) -> V {
    json!(["choose", id, choices, index])
}
fn required(value: &str, message: &str) -> Result {
    if value.trim().is_empty() {
        Err(message.into())
    } else {
        Ok(())
    }
}

struct Ui<'a> {
    host: &'a mut Host<'a>,
    p: V,
    nav: V,
    fields: V,
    out: Nodes,
}
impl Ui<'_> {
    fn call(&mut self, v: V) -> Result<V> {
        (self.host)(v)
    }
    fn query(&mut self, sql: &str, args: V) -> Result<V> {
        self.call(json!(["query", sql, args]))
    }
    fn exec(&mut self, sql: &str, args: V) -> Result {
        self.call(json!(["exec", sql, args]))?;
        Ok(())
    }
    fn store(&mut self, v: V) -> Result {
        self.call(json!(["save", v]))?;
        for (k, val) in v.as_object().into_iter().flatten() {
            self.p[k] = val.clone();
        }
        Ok(())
    }
    fn filter(&mut self, mut v: V) -> Result<V> {
        v["filters"] = self.p["filters"].clone();
        v["attack"] = self.p["attack"].clone();
        v["rules"] = self.call(json!(["rules"]))?;
        run(&v)
    }
    fn show(&mut self, title: &str, n: Nodes) {
        self.out.push(json!(["popup", title, n]));
    }
    fn close(&mut self, n: u8) {
        self.out.push(json!(["close", n]));
    }
    fn toast(&mut self, t: &str) {
        self.out.push(json!(["toast", t]));
    }
    fn refresh(&mut self) {
        self.out.push(json!(["refresh"]));
    }
    fn set(&mut self, id: &str, value: V) {
        self.out.push(json!(["set", id, value]));
    }
    fn result(&mut self, n: Nodes) {
        self.set("output", json!(n));
    }
    fn confirm(&mut self, title: &str, msg: &str, act: V) {
        self.show(
            title,
            vec![
                label(msg, 16, "ink"),
                primary(if matches!(act[0].as_str(), Some("send" | "sendMms")) { "Send" } else { "Apply" }, json!(["confirmed", act])),
            ],
        );
    }
    fn option(&self, key: &str, title: &str, def: bool) -> V {
        check(
            key,
            title,
            self.p["filters"][key].as_bool().unwrap_or(def),
            json!(["option", key]),
        )
    }
    fn toggle(&self, key: &str, title: &str, def: bool) -> V {
        check(
            key,
            title,
            self.p[key].as_bool().unwrap_or(def),
            json!(["toggle", key]),
        )
    }
    fn act(&mut self, a: &V) -> Result {
        let which = s(&a[0]);
        match which {
            x if x.starts_with("hub") => self.hub(a)?,
            x if x.starts_with("kw") => self.keywords(a)?,
            "confirmed" => {
                self.close(1);
                self.act(&a[1])?;
            }
            "close" => self.close(1),
            "task" => self.out.push(json!(["task", a[1]])),
            "toggle" => {
                let key = s(&a[1]);
                self.store(json!({(key):flag(&self.fields[key])}))?;
                self.refresh();
            }
            "option" => {
                let key = s(&a[1]);
                let mut f = self.p["filters"].clone();
                f[key] = self.fields[key].clone();
                self.store(json!({"filters":f}))?;
                self.call(json!(["reschedule"]))?;
            }
            "set" => self.set(s(&a[1]), a[2].clone()),
            "assistantSetup" | "assistantPlan" | "assistantRun" | "assistantApply" | "assistantUndo" => self.setup_assistant(a)?,
            "main" | "back" | "nav" | "page" | "search" | "searchSubmit" | "thread" | "group"
            | "filter" | "filters" | "toggleCat" | "source" | "threadSearch" | "select" | "copyMessage" | "speak" | "listen" | "view" | "correct" | "learn" | "more" | "quickSend" | "reportSpam" | "blockSync" | "sendMms" | "attach" | "dropAttachment" | "replyNow"
            | "archive" | "mark" | "release" | "open" | "compose" | "findContact" | "openTo" | "reviewSms" | "send"
            | "suggest" | "openNotice" | "restoreSession" | "defaultInboxFilter" => self.inbox(a)?,
            "areas" | "area" | "historyAreas" | "areaSave" | "areaPreview" | "enable" | "edit"
            | "propose" | "remove" | "delete" | "preview" | "save" | "bulk" | "filterSettings"
            | "list" | "terms" => self.policy(a)?,
            "test" | "recent" | "audit" | "sample" | "classify" | "try" | "latest"
            | "readCheck" | "testHelp" => self.testscreen(a)?,
            "ask" | "guide" | "runLocal" | "askStart" | "manual" | "approve" | "submit"
            | "saveIdea" | "ideas" | "providers" => self.assistant(a)?,
            "welcome" | "check50" | "wizardReport" | "presets" | "finishSetup" | "queue"
            | "resolve" | "calls" | "prefixes" | "prefixSave" | "prefixDelete" | "feeds"
            | "feedLoad" | "feedRemove" | "lookup" | "lookupRun" | "agent" | "agentSave"
            | "suggest_replies" | "replyRemote" | "copilot" | "copilotAsk" | "copilotUse" | "copilotCopy" | "copilotAuto" | "media" | "transcribe" | "screenRole" | "contacts"
            | "showPart" | "carrierView" | "retrieve" | "carrierParts" => self.phone(a)?,
            x if x.starts_with("auto") && x != "autoReply" => self.automations(a)?,
            "automations" => self.automations(a)?,
            "pickKb" | "pickDoc" => {
                self.call(json!(["pickDoc", if s(&a[1]).is_empty() { "autoKbFile" } else { s(&a[1]) }]))?;
            }
            "pinThread" | "archiveThread" | "muteThread" | "toggleUnread" | "deleteThread" | "deleteThreadConfirmed"
            | "swipeThread" | "renameGroup" | "starMessage" | "deleteMessage" | "deleteMessageConfirmed"
            | "forwardMessage" | "forwardSend" | "saveDraft" | "schedulePrompt" | "scheduleSave" | "cancelScheduled"
            | "attachMenu" | "attachAny" | "recordVoice" | "pickContact" | "shareLocation" | "shareLocationInsert"
            | "entityTap" | "playAudio" | "searchFilter" | "swipeSetting" | "calendarScreen" | "calendarCreateSave"
            | "permissionCalendar" | "retryMessage" | "batchStar" | "batchArchive" | "batchDelete" | "batchDeleteConfirmed"
            | "threadMedia" | "openAttachment" | "openUrl" | "takePhoto" | "shareGpsLocation" | "selectSim" => self.parity(a)?,
            x if x.starts_with("aiContact") || x.starts_with("aiExclude") || x.starts_with("aiGlobal") || x == "aiContacts" || x == "aiExcluded" || x == "aiThreadLong" => {
                if !self.ai_contacts_action(a)? {
                    return Err("Unknown AI contacts action".into());
                }
            }
            "settings" | "settingsSearch" | "settingsGroup" | "junkHandling" | "threadGroup" | "threadSet"
            | "threadRule" | "aiInstructionsSave" | "aiToneSave" | "appearance" | "appearanceSave" | "appearanceReset"
            | "pickAvatar" | "clearAvatar" | "threadInstructionsSave" | "threadAiOff" | "threadReset" | "threadResetConfirmed" | "capabilities" => self.menu(a)?,
            _ => self.settings(a)?,
        }
        Ok(())
    }
}
pub(super) fn dispatch(req: &V, host: &mut Host<'_>) -> Result<V> {
    let mut ui = Ui {
        host,
        p: req["prefs"].clone(),
        nav: req["state"].clone(),
        fields: req["fields"].clone(),
        out: vec![],
    };
    ui.act(&req["action"])?;
    Ok(json!({"state":ui.nav,"effects":ui.out}))
}

// Read-only rendering and controller tests can supply captured platform results.
pub(super) fn preview(req: &V) -> Result<V> {
    let mut replies = items(&req["replies"]).iter();
    let mut calls = vec![];
    let view = dispatch(req, &mut |effect| {
        calls.push(effect);
        replies
            .next()
            .cloned()
            .ok_or_else(|| "Missing platform response".to_string())
    })?;
    Ok(json!({"view":view,"calls":calls}))
}
