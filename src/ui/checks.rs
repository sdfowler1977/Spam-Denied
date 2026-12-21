use super::*;

fn ui(action: V, fields: V, prefs: V, replies: V) -> V {
    preview(&json!({"action":action,"fields":fields,"prefs":prefs,"state":{},"replies":replies}))
        .unwrap()
}
fn event(action: V) -> V {
    ui(action, json!({}), json!({"filters":{}}), json!([]))["view"]["effects"].clone()
}
fn button_action(tree: &V, title: &str) -> Option<V> {
    if tree[0] == "button" && tree[1] == title {
        return Some(tree[2].clone());
    }
    if tree[0] == "tab" && tree[1] == title {
        return Some(tree[2].clone());
    }
    items(tree).iter().find_map(|n| button_action(n, title))
}
#[test]
fn navigation_and_storage_queries_follow_the_screen() {
    let view = ui(
        json!(["main"]),
        json!({}),
        json!({"receive":true}),
        json!([[], [], [], [], [], []]),
    );
    let root = &view["view"]["effects"];
    for key in ["Inbox", "Junk"] {
        let act = button_action(root, key).unwrap();
        let next = ui(act, json!({}), json!({}), json!([]));
        assert_eq!(next["view"]["state"]["page"], key);
    }
    assert_eq!(button_action(root, "Start chat").unwrap(), json!(["compose"]));
    for key in ["Stats", "Rules"] {
        let filter = event(json!(["settingsGroup", "Filter"]));
        let act = button_action(&filter, if key == "Stats" { "Filter stats" } else { key }).unwrap();
        let next = ui(act, json!({}), json!({}), json!([]));
        assert_eq!(next["view"]["state"]["page"], key);
    }
    let q = json!({"action":["main"],"state":{"search":"a' OR 1=1","page":"Junk"},"prefs":{"group":true},"replies":[[],[],[],[],[],[],[],[],[]]});
    let v = preview(&q).unwrap();
    assert_eq!(v["calls"][0], json!(["contactSearch", "a' OR 1=1"]));
    let stmt = items(&v["calls"]).iter().find(|c| c[0] == "query" && s(&c[1]).starts_with("SELECT sender,body,category")).unwrap();
    assert!(s(&stmt[1]).contains("category=4"));
    assert!(!s(&stmt[1]).contains("OR 1=1"));
    assert_eq!(stmt[2], json!(["a' OR 1=1", "a' OR 1=1", "[]"]));
}
#[test]
fn per_screen_routes_are_wired() {
    let mut settings = vec![];
    for name in ["Filter", "Message", "AI", "Notifications", "AI responses", "Junk handling", "Privacy", "Default app & access", "Data & diagnostics"] {
        settings.push(event(json!(["settingsGroup", name])));
    }
    let settings = json!(settings);
    for (title, op) in [
        ("Models", "models"),
        ("Smart filtering", "smart"),
        ("Message access", "setup"),
        ("Data & history", "data"),
        ("Filter settings", "filterSettings"),
        ("Diagnostics", "diagnostics"),
    ] {
        let act = button_action(&settings, title).unwrap();
        assert_eq!(act[0], op);
        assert_eq!(event(act)[0][0], "popup");
    }
    let models = event(json!(["models"]));
    let server = button_action(&models, "Server  ·  Set up").unwrap();
    let sheet = event(server);
    assert!(sheet.to_string().contains("Exact model ID"));
    assert!(sheet.to_string().contains("secret"));
}
#[test]
fn no_default_areas_and_keyword_requires_context_only_when_selected() {
    let area = ui(
        json!(["areas"]),
        json!({}),
        json!({"filters":{}}),
        json!([[]]),
    );
    assert!(area.to_string().contains("No area codes configured"));
    let blocked = ui(
        json!(["areaSave", false]),
        json!({"code":"416","area":2}),
        json!({"filters":{}}),
        json!([[], true, []]),
    );
    assert_eq!(
        blocked["calls"][1],
        json!(["saveRule", ["Area", "416", 4], -1])
    );
    for lead in [true, false] {
        let proposed = ui(
            json!(["propose", true, -1]),
            json!({"value":"healthcare","lead":lead,"category":4}),
            json!({}),
            json!([]),
        );
        let kind = if lead { "Lead" } else { "Keyword" };
        assert_eq!(
            proposed["view"]["effects"][1][1],
            json!(["preview", [kind, "healthcare", 4], -1])
        );
    }
}
#[test]
fn history_transaction_only_commits_an_explicit_apply() {
    let rows = json!([["sender", "Hello", 4, 1000, "SMS", "initial", 0, 0, 3, null, null, null]]);
    let mut dry = json!([true, [], rows, [], true]);
    let report = ui(
        json!(["preview", null, -1]),
        json!({}),
        json!({}),
        dry.clone(),
    );
    assert_eq!(report["calls"][4], json!(["finish", false]));
    assert!(report.to_string().contains("Junk → General"));
    dry.as_array_mut().unwrap().insert(3, json!(true));
    let applied = ui(json!(["bulk", null, -1]), json!({}), json!({}), dry);
    assert_eq!(applied["calls"][3][0], "updateRows");
    assert_eq!(applied["calls"][3][2][0][0], 0);
    assert_eq!(applied["calls"][5], json!(["finish", true]));
    let mut called = vec![];
    let result = dispatch(&json!({"action":["bulk",null,-1]}), &mut |v| {
        let fail = v[0] == "query";
        called.push(v);
        if fail {
            Err("SQLite unavailable".into())
        } else {
            Ok(json!([]))
        }
    });
    assert!(result.is_err());
    assert_eq!(called.last(), Some(&json!(["finish", false])));
}
#[test]
fn test_screen_exercises_the_real_classifier() {
    let samples = ui(
        json!(["test"]),
        json!({}),
        json!({"filters":{}}),
        json!([[]]),
    );
    for (title, expected) in [
        ("Clinic", "Notification"),
        ("Bank", "Transaction"),
        ("Health pitch", "Promotion"),
        ("Scam", "Junk"),
    ] {
        let act = button_action(&samples["view"]["effects"], title).unwrap();
        let example = event(act);
        let verdict = ui(
            json!(["classify"]),
            json!({"sender":example[0][2],"body":example[1][2]}),
            json!({}),
            json!([[]]),
        );
        assert!(verdict["view"].to_string().contains(expected));
    }
}
#[test]
fn previews_cannot_send_after_the_provider_changes() {
    let mut prefs = json!({"mode":"first","configured":{"Server":true},"modelServer":"StableAlias","serverUrl":"https://server.invalid/v1"});
    let report = ui(
        json!(["manual", "Server", null]),
        json!({"question":"How do rules work?"}),
        prefs.clone(),
        json!([]),
    );
    assert_eq!(report["calls"], json!([]));
    let confirm = button_action(&report["view"]["effects"], "Send to Server").unwrap();
    let approved = event(confirm);
    let job = &approved[1][1];
    assert_eq!(job[0], "submit");
    prefs["serverUrl"] = json!("https://changed.invalid");
    let result = preview(&json!({"action":job,"prefs":prefs,"replies":[]}));
    assert!(result.unwrap_err().contains("changed"));
}
#[test]
fn review_modes_apply_only_to_the_selected_connection() {
    let p = json!({"route":"fallback","connection":"Configured model"});
    let page = ui(
        json!(["background"]),
        json!({}),
        p.clone(),
        json!(["running"]),
    );
    let act = button_action(&page["view"]["effects"], "Both").unwrap();
    assert_eq!(act, json!(["route", "both", "Configured model"]));
    let changed = ui(act.clone(), json!({}), p, json!([true, "running"]));
    assert_eq!(changed["calls"][0], act);
    let stale = preview(&json!({"action":act,"prefs":{"connection":"Changed"}}));
    assert!(stale.unwrap_err().contains("changed"));
}
#[test]
fn compose_only_sends_after_confirmation() {
    let p = json!({"send":true,"primary":true});
    let preview = ui(
        json!(["reviewSms"]),
        json!({"to":"test","body":"Hello"}),
        p,
        json!([]),
    );
    assert!(items(&preview["calls"]).is_empty());
    assert_eq!(
        button_action(&preview["view"]["effects"], "Send").unwrap(),
        json!(["confirmed", ["send", "test", "Hello"]])
    );
}

#[test]
fn suggestions_patch_the_editor_without_sending() {
    let result = ui(
        json!(["suggest_replies"]),
        json!({"to":"4155550102"}),
        json!({}),
        json!([["Sure", "Maybe"]]),
    );
    assert_eq!(result["calls"], json!([["generate", "4155550102", ""]]));
    assert_eq!(
        button_action(&result["view"]["effects"], "Sure"),
        Some(json!(["set", "body", "Sure"]))
    );
}
#[test]
fn wizard_starts_a_read_only_test() {
    let check = ui(
        json!(["check50"]),
        json!({}),
        json!({"read":true}),
        json!([]),
    );
    assert!(check["view"]["effects"]
        .to_string()
        .contains("wizardReport"));
    assert_eq!(
        button_action(&event(json!(["welcome"])), "Next · Check 50 messages"),
        Some(json!(["check50"]))
    );
}
