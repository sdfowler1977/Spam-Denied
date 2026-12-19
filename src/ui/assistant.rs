use super::settings::PROVIDERS;
use super::*;

impl Ui<'_> {
    fn provider_buttons(&self, m: &V) -> Nodes {
        if self.p["mode"] == "local" {
            return vec![note("Local only · AICore or offline guide")];
        }
        let mut n = vec![note(if self.p["mode"] == "together" {
            "AICore first · preview a second opinion"
        } else {
            "AICore first · provider fallback with preview"
        })];
        for id in PROVIDERS {
            if flag(&self.p["configured"][id]) {
                n.push(button(
                    format!("Preview with External API - {id} / {}", s(&self.p[format!("model{id}")])),
                    json!(["manual", id, m]),
                ));
            }
        }
        n
    }
    fn answer(&mut self, m: &V, source: &str, text: &str, previous: &str) -> Result {
        let mut n = vec![accent(source), label(text, 16, "select")];
        if m.is_array() {
            let local = self.filter(json!({"op":"classify","message":m}))?;
            n.push(note(format!(
                "Local filter · {}\n{}",
                s(&local["name"]),
                s(&local["reason"])
            )));
            let verdict = local["contentCategory"]
                .as_str()
                .unwrap_or(s(&local["name"]));
            let proposal =
                run(&json!({"op":"proposal","message":m,"answer":text,"verdict":verdict}));
            if let Ok(r) = proposal {
                n.push(button(
                    format!("Review {} rule", cat(&r[2])),
                    json!(["edit", r]),
                ));
            } else {
                n.push(button("Suggest a local rule", json!(["suggest", m])));
                n.push(button(
                    "Create a rule manually",
                    json!(["edit", ["Phrase", "", 4]]),
                ));
            }
        }
        if !previous.is_empty() {
            n.push(label(format!("Previous answer\n{previous}"), 14, "soft"));
        }
        self.result(n);
        self.set("_answer", json!(text));
        Ok(())
    }
    fn manual(&mut self, id: &str, m: &V, q: &str, prior: &str) -> Result {
        required(q, "Enter a question")?;
        if self.p["mode"] == "local" {
            return Err("Local only is selected in Models".into());
        }
        if !PROVIDERS.contains(&id) || !flag(&self.p["configured"][id]) {
            return Err("Check the provider settings".into());
        }
        let model = s(&self.p[format!("model{id}")]);
        let target = if id == "Server" {
            s(&self.p["serverUrl"])
        } else {
            ""
        };
        let input = run(&json!({"op":"prompt","question":q,"body":m[1],"prior":prior}))?;
        let submit = json!([
            "submit",
            id,
            model,
            target,
            input,
            prior,
            m,
            flag(&self.p["responses"])
        ]);
        self.show(
            "Review before sending",
            vec![
                accent(format!("{id}  ·  {model}\n{target}")),
                label(s(&input), 14, "ink"),
                primary(format!("Send to {id}"), json!(["approve", submit])),
                link("Keep on this phone", "close"),
            ],
        );
        Ok(())
    }
    pub(super) fn assistant(&mut self, a: &V) -> Result {
        let m = &a[1];
        let question = s(&self.fields["question"]).trim().to_string();
        let prior = s(&self.fields["_answer"]).to_owned();
        match s(&a[0]) {
            "ask" => {
                let mut n = vec![];
                if m.is_array() {
                    n.push(note(s(&m[1])));
                }
                n.extend([
                    field(
                        "question",
                        "What would you like to change?",
                        if m.is_array() {
                            "Is this spam? Explain and suggest a narrow rule."
                        } else {
                            ""
                        },
                        "text",
                    ),
                    line(vec![
                        button("Guide", json!(["guide", m])),
                        primary("Ask", json!(["askStart", m])),
                    ]),
                    output(),
                    json!([
                        "focus",
                        "providers",
                        ["providers", m],
                        self.provider_buttons(m)
                    ]),
                    link("Models & privacy", "models"),
                ]);
                if !m.is_array() {
                    let summary=format!("Setup now\n{}\n{}\nManage keywords and area codes in Rules\n{} missed junk reports",
 if flag(&self.p["receive"]){"Incoming SMS enabled"}else{"Enable incoming SMS under Message access"},
 if flag(&self.p["alerts"]){"Alerts enabled"}else{"Allow notifications to see new alerts"},num(&self.p["misses"]));
                    n.extend([
                        note(summary),
                        link("Message access", "setup"),
                        link("Area codes", "areas"),
                    ]);
                }
                n.extend([
                    link("Save feature idea", "saveIdea"),
                    link("Saved ideas", "ideas"),
                ]);
                self.show(
                    if m.is_array() {
                        "Message review"
                    } else {
                        "Setup & advice"
                    },
                    n,
                );
            }
            "providers" => self.set("providers", json!(self.provider_buttons(m))),
            "saveIdea" => {
                let idea = format!("{question}\n{prior}");
                required(&idea, "Enter an idea")?;
                let previous = self.call(json!(["ideas"]))?;
                self.store(json!({"ideas":format!("{idea}\n\n{}",s(&previous))}))?;
                self.toast("Saved locally");
            }
            "ideas" => {
                let ideas = self.call(json!(["ideas"]))?;
                self.show(
                    "Ideas",
                    vec![label(
                        if s(&ideas).is_empty() {
                            "No saved ideas"
                        } else {
                            s(&ideas)
                        },
                        16,
                        "select",
                    )],
                );
            }
            "guide" => {
                let guide = run(&json!({"op":"help","question":question}))?;
                self.answer(m, "Offline guide", s(&guide), "")?;
            }
            "askStart" => {
                required(&question, "Enter a question")?;
                self.out.push(task(json!(["runLocal", m, question, false])));
            }
            "runLocal" => {
                let q = s(&a[2]);
                let automatic = flag(&a[3]);
                let input = run(&json!({"op":"prompt","question":q,"body":m[1],"prior":""}))?;
                let answer = self.call(json!(["local", input])).unwrap_or(V::Null);
                let success = !s(&answer).is_empty();
                let next = run(
                    &json!({"op":"review","mode":self.p["mode"],"event":if success{"success"}else{"unavailable"},"automatic":automatic,
 "question":q,"answer":answer,"preferred":self.p["preferred"],"configured":self.p["configured"]}),
                )?;
                if success {
                    self.answer(m, "AICore", s(&answer), "")?;
                } else {
                    let guide = run(&json!({"op":"help","question":q}))?;
                    self.answer(m, "AICore unavailable · offline guide", s(&guide), "")?;
                    self.set("_answer", json!(""));
                }
                if next["step"] == "preview" {
                    self.manual(s(&next["provider"]), m, q, s(&next["prior"]))?;
                }
            }
            "manual" => self.manual(s(&a[1]), &a[2], &question, &prior)?,
            "approve" => {
                self.close(1);
                self.out.push(task(a[1].clone()));
            }
            "submit" => {
                let id = s(&a[1]);
                let model = s(&a[2]);
                if self.p["mode"] == "local"
                    || !flag(&self.p["configured"][id])
                    || self.p[format!("model{id}")] != model
                    || (id == "Server" && self.p["serverUrl"] != a[3])
                    || (id == "OpenAI" && flag(&self.p["responses"]) != flag(&a[7]))
                {
                    return Err("Review changed. Preview it again.".into());
                }
                let text = self.call(json!(["remote", id, model, a[7], a[4], a[3]]))?;
                self.answer(&a[6], &format!("{id} · {model}"), s(&text), s(&a[5]))?;
            }
            _ => return Err("Unknown assistant action".into()),
        }
        Ok(())
    }
}
