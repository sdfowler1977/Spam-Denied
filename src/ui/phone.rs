use super::*;
const FEEDS:[(&str,&str);3]=[
 ("FTC complaints · US Caller Lookup","https://raw.githubusercontent.com/usacallerlookup/ftc-robocall-dataset/main/data/ftc-complaints-by-number.csv.gz"),
 ("FCC · latest 50,000 complaints","https://opendata.fcc.gov/resource/vakf-fz8e.csv?%24select=caller_id_number&%24order=issue_date%20DESC&%24limit=50000"),
 ("Castle · disposable numbers","https://raw.githubusercontent.com/castle/disposable-phone-numbers/master/disposable-phone-numbers.txt")];
const MODES: [&str; 3] = ["OFF", "DRAFT_ONLY", "AUTO_REPLY"];
// Recent thread messages for the AI Copilot, each with the text extracted from its
// attachments (PDF, DOCX, transcripts…), so the Copilot can read attached documents.
const COPILOT_RECENT_6: &str = "SELECT m.body,m.source,(SELECT group_concat('[Attachment ' || a.name || ': ' || substr(a.text,1,2000) || ']',char(10)) FROM attachments a WHERE a.message_id=m.id AND length(a.text)>0) FROM messages m WHERE m.sender=? ORDER BY m.stamp DESC,m.id DESC LIMIT 6";
const COPILOT_RECENT_12: &str = "SELECT m.body,m.source,(SELECT group_concat('[Attachment ' || a.name || ': ' || substr(a.text,1,2000) || ']',char(10)) FROM attachments a WHERE a.message_id=m.id AND length(a.text)>0) FROM messages m WHERE m.sender=? ORDER BY m.stamp DESC,m.id DESC LIMIT 12";
fn copilot_line(who: &str, r: &V) -> String {
    let att = s(&r[2]).trim();
    if att.is_empty() {
        format!("{who}: {}", s(&r[0]))
    } else {
        format!("{who}: {}\n{att}", s(&r[0]))
    }
}
pub(super) fn route_label(p: &V, route: &str) -> String {
    if let Some(external) = route.strip_prefix("both|") {
        return format!("Both - {} here, {} in background", route_label(p,""), route_label(p,external));
    }
    if route.is_empty() {
        let model = s(&p["device"]).strip_prefix("Device model ready · ")
            .filter(|name| !name.is_empty()).unwrap_or("AICore");
        return format!("Phone API - {model}");
    }
    // Connection identity can include a private endpoint. Show provider and model only.
    let name = route.split(" · ").take(2).collect::<Vec<_>>().join(" / ");
    format!("External API - {name}")
}

fn model_picker(p: &V, cfg: &V) -> V {
    let connection = s(&p["connection"]);
    let phone = route_label(p, "");
    if connection.is_empty() {
        return note(phone);
    }
    let both = format!("both|{connection}");
    let inherited = cfg[0]=="OFF" && p["backgroundReply"]==connection;
    let index = if cfg[2]==both || inherited { 2 } else { usize::from(cfg[2]==connection) };
    choose("replyModel", &[&phone, &route_label(p, connection), &route_label(p,&both)], index)
}

fn selected_route(fields: &V, connection: &str, expected: &V) -> Result<String> {
    let index = num(&fields["replyModel"]);
    if index == 0 {
        return Ok(String::new());
    }
    if connection.is_empty() || expected != connection {
        return Err("External model changed. Reopen the conversation settings.".into());
    }
    Ok(if index == 2 { format!("both|{connection}") } else { connection.to_owned() })
}

impl Ui<'_> {
    pub(super) fn phone(&mut self, a: &V) -> Result {
        let cmd = s(&a[0]);
        let dest = if s(&a[1]).is_empty() {
            s(&self.fields["to"])
        } else {
            s(&a[1])
        }
        .trim()
        .to_owned();
        let connection = s(&self.p["connection"]).to_owned();
        match cmd{
 "welcome"=>self.show("1 / 3   •   Messages",vec![
 accent("SMS screening and direct replies"),
 note("Google RCS chats are unavailable here. Set Spam Denied as default to send MMS. With another default app we can only sort a copy."),
 note("Choose Spam Denied as default to quarantine new junk before inbox delivery. Received and sent SMS sync when access is granted."),
 link(if flag(&self.p["primary"]){"SMS default enabled"}else{"Make default SMS app"},"requestRole"),
 link("Allow message alerts","notification"),
 link("Background replies and SMS access","replyBackground"),
 button("Allow SMS history",json!(["permission","READ_SMS",46])),
 button("Allow contact matching",json!(["permission","READ_CONTACTS",45])),
 primary("Next · Check 50 messages",json!(["check50"]))]),
 "check50"=>{
 if !flag(&self.p["read"])&&!flag(&a[1]){
 self.call(json!(["permission","READ_SMS",43]))?;
 }else{
 self.close(1);
 let mut n=vec![note("Read-only analysis of up to 50 incoming texts on this device."),output()];
 if !flag(&self.p["read"]){n.push(note("SMS access unavailable. You can run this later from Data & history."))}
 n.push(primary("Next · Protection",json!(["presets"])));
 self.show("2 / 3   •   Local test",n);
 if flag(&self.p["read"]){self.out.push(task(json!(["wizardReport"])))}
 }},
 "wizardReport"=>{let report=self.call(json!(["audit",50,""]))?;self.result(vec![accent(super::testscreen::summary(&report,false))])},
 "presets"=>{
 self.close(1);
 self.show("3 / 3   •   Protection",vec![
 self.toggle("localJunk","Hold junk outside system inbox",true),
 self.option("blockOptOut","Block campaign and sales opt-outs",false),
 self.toggle("strictArea","Block unknown North American areas",false),
 note("Strict screening rejects calls and quarantines SMS outside configured areas, except contacts and existing conversations. Allow contact access first. Area Allow still runs content filters."),
 link("Edit area codes","areas"),link("Calls & spam lists","calls"),
 primary("Finish setup",json!(["finishSetup"]))])},
 "finishSetup"=>{self.store(json!({"intro2":true}))?;self.close(1);self.refresh()},
 "queue"=>{
 let rows=self.query("SELECT m.id,m.sender,m.body FROM delivery d JOIN messages m ON m.id=d.id ORDER BY m.stamp DESC LIMIT 100",json!([]))?;
 let mut n=vec![note("Messages stay here during AI review. If review fails or times out, local filtering decides. Tap to use that decision now.")];
 if items(&rows).is_empty(){n.push(accent("No pending messages"))}
 for r in items(&rows){n.push(button(format!("{}  ·  {}",s(&r[1]),s(&r[2]).chars().take(80).collect::<String>()),json!(["resolve",r[0]])))}
 self.show("Delivery queue",n)},
 "resolve"=>{self.call(a.clone())?;self.close(1);self.refresh()},
 "calls"=>{
 let mut n=vec![accent(if flag(&self.p["screening"]){"Call screening active"}else{"Call screening off"}),
 note("Keep your dialer. Block rejects calls, Sales risk silences them, and Allow keeps content checks. Trusted numbers and prior conversations are exceptions for calls. Caller ID can be spoofed."),
 link("Choose screening app","screenRole"),link("Area codes","areas"),link("Shared phone prefixes","prefixes"),
 self.toggle("strictArea","Block unknown North American areas",false),
 button("Allow contact matching",json!(["permission","READ_CONTACTS",45])),
 link("Number subscriptions","feeds"),link("Check a number • API keys","lookup"),note(s(&self.p["lastCall"]))];
 n.push(note("Carrier settings determine voicemail. Only calls Android forwards can be screened."));
 self.show("Calls & SMS",n)},
 "prefixes"=>{
 let mut n=vec![note("Match the start of a 10-digit North American number. The longest prefix wins."),field("prefix","3–10 digits","","digits"),choose("policy",&["Normal","Sales risk / silence","Block"],2),link("Save prefix","prefixSave")];
 let rows=self.query("SELECT value,action FROM prefixes ORDER BY value",json!([]))?;
 for r in items(&rows){n.push(button(format!("Remove {} · {}",s(&r[0]),["Normal","Sales risk","Block"][num(&r[1]).clamp(0,2) as usize]),json!(["prefixDelete",r[0]])))}
 self.show("Number prefixes",n)},
 "prefixSave"|"prefixDelete"=>{
 if cmd=="prefixSave"{
 let x=s(&self.fields["prefix"]);if !(3..=10).contains(&x.len())|| !x.bytes().all(|b|b.is_ascii_digit())||x.as_bytes()[0]<b'2'{return Err("Enter a valid prefix".into())}
 self.exec("INSERT OR REPLACE INTO prefixes VALUES(?,?)",json!([x,self.fields["policy"]]))?;
 }else{self.exec("DELETE FROM prefixes WHERE value=?",json!([a[1]]))?}
 self.close(1);self.phone(&json!(["prefixes"]))?},
 "feeds"=>{
 let rows=self.query("SELECT url,n,status,updated FROM feeds ORDER BY url",json!([]))?;
 let mut n=vec![note("Subscribe to block matching texts and calls. Complaints can be inaccurate. Matching runs offline. Daily refresh uses your phone’s connection.")];
 for r in items(&rows){
 let url=s(&r[0]);let name=FEEDS.iter().find(|x|x.1==url).map(|x|x.0).unwrap_or(url);
 n.push(accent(format!("{name} · {} numbers · {}",r[1],s(&r[2]))));
 if num(&r[3])>0{n.push(json!(["date",r[3],"Updated"]))}
 n.push(line(vec![button("Refresh",task(json!(["feedLoad",url]))),button("Unsubscribe",task(json!(["feedRemove",url])))]));}
 for (name,url) in FEEDS{if !items(&rows).iter().any(|r|r[0]==url){n.push(button(format!("Subscribe · {name}"),task(json!(["feedLoad",url]))))}}
 n.extend([field("url","HTTPS CSV or text · number first","","url"),button("Subscribe to URL",task(json!(["feedLoad"]))),output()]);
 self.show("Spam lists",n)},
 "feedLoad"|"feedRemove"=>{
 let url=if a[1].is_string(){s(&a[1])}else{s(&self.fields["url"]).trim()};
 self.call(json!([cmd,url]))?;self.close(1);self.phone(&json!(["feeds"]))?},
 "lookup"=>self.show("Reputation lookup",vec![note("Only Check sends the entered number to the selected provider. Charges may apply. Nomorobo also receives your destination number. Keys stay encrypted here."),choose("service",&["IPQS","Nomorobo","Call Confident"],0),field("key","Provider key · blank reuses saved key","","secret"),field("phone","Caller number","","phone"),field("dest","Receiving number · Nomorobo","","phone"),button("Check",task(json!(["lookupRun"]))),output()]),
 "lookupRun"=>{
 let name=["IPQS","Nomorobo","Call Confident"][num(&self.fields["service"]).clamp(0,2) as usize];
 let data=self.call(json!(["reputation",name,self.fields["phone"],self.fields["dest"],self.fields["key"]]))?;
 self.set("key",json!(""));self.result(vec![label(s(&data),14,"select"),link("Add number or prefix","prefixes")])},
 "agent"=>{
 required(&dest,"Choose a recipient")?;
 let cfg=self.call(json!(["agentRead",dest]))?;
 let mut n=vec![accent(&dest),choose("take",&["Off","Draft only","Auto-reply"],MODES.iter().position(|m|cfg[0]==*m).unwrap_or(0)),field("goal","Optional goal for this thread",s(&cfg[1]),"lines"),
 note(format!("Draft only notifies you. Auto-reply uses {} cooldown and {} in a row (configurable in AI settings). Sending a message yourself resets that count{}. Which texts the AI answers and how it replies follow your AI settings and instructions.",
 menu::pace_text(self.p["aiCooldownSec"].as_i64().unwrap_or(60)),
 menu::limit_text(self.p["aiMaxReplies"].as_i64().unwrap_or(3)),
 if flag(&self.p["manualOverride"]){" and pauses AI for this conversation"}else{" and keeps AI on"})),
 note("Spam Denied does not need to be your default SMS app for AI replies. It needs SMS receive and send permission.")];
 n.push(accent("Reply model"));
 n.push(model_picker(&self.p,&cfg));
 n.push(note("Phone API waits if Android pauses it. Choose both to use the external model while the app is closed. External API sends recent messages, instructions and enabled tone examples to the selected provider."));
 let from_group=a.get(2).and_then(V::as_bool).unwrap_or(false);
 n.push(primary("Save for this thread",json!(["agentSave",dest,connection,from_group])));
 if !s(&cfg[5]).is_empty(){n.push(button("Review draft",json!(["compose",dest,cfg[5]])))}
 self.show("Conversation agent",n)},
 "agentSave"=>{
 let mode=MODES[num(&self.fields["take"]).clamp(0,2) as usize];
 let route=selected_route(&self.fields,&connection,&a[2])?;
 let done=self.call(json!(["agentWrite",dest,mode,self.fields["goal"],route]))?;
 if a.get(3).and_then(V::as_bool).unwrap_or(false){
  self.close(2);
  self.menu(&json!(["threadGroup","AI"]))?;
 }else{
  self.close(1);
 }
 let msg=match (mode,done["queued"]==true){("OFF",_)=>"AI is off for this conversation".to_string(),(_,true)=>"AI is on. Answering the latest message now.".to_string(),_=>format!("AI is on. {}. It will answer the next message.",s(&done["reason"]).trim_end_matches('.'))};
 self.toast(&msg);self.refresh()},
 "suggest_replies"|"replyRemote"=>{
 required(&dest,"Choose a recipient first")?;
 let mut n=vec![];
 if cmd=="suggest_replies"{
 n.push(note(route_label(&self.p,"")));
 match self.call(json!(["generate",dest,""])){
 Ok(options)=>for opt in items(&options){n.push(button(s(opt),json!(["set","body",opt])))},
 Err(e)=>n.push(note(e))
 }
 if !connection.is_empty(){n.push(button(format!("Masked suggestions via {}",route_label(&self.p,&connection)),task(json!(["replyRemote",dest,connection]))))}
 }else{
 if connection.is_empty()||a[2]!=connection{return Err("Connection changed. Reopen the reply editor.".into())}
 n.push(note(route_label(&self.p,&connection)));
 let options=self.call(json!(["generate",dest,connection]))?;
 for opt in items(&options){n.push(button(s(opt),json!(["set","body",opt])))}
 }
 self.result(n)},
 "copilot"=>{
  required(&dest,"Choose a conversation first")?;
  let name=self.title_of(&dest).unwrap_or_else(|_|dest.clone());
  let cfg=self.call(json!(["agentRead",dest])).unwrap_or_else(|_|json!(["OFF","","","","", ""]));
  let recent=self.query(COPILOT_RECENT_6,json!([dest])).unwrap_or_else(|_|json!([]));
  let mut ctx_lines=vec![];
  let mut rvec=items(&recent).to_vec();
  rvec.reverse();
  for r in &rvec {
   let who=if s(&r[1])=="Sent"{"Me"}else{name.as_str()};
   ctx_lines.push(copilot_line(who,r));
  }
  let enabled=self.ai_blocked(&dest).is_none();
  let n=vec![
   accent(format!("Discussing thread with {name}")),
   model_picker(&self.p,&cfg),
   link("Background replies and SMS access","replyBackground"),
   note("Both uses the phone for Ask AI and an external model for background replies. External API shares recent texts, attachment text, questions and enabled tone examples. Phone API stays on this phone."),
   note(if ctx_lines.is_empty(){"No recent messages yet.".to_string()}else{format!("Recent context:\n{}",ctx_lines.join("\n"))}),
   note(if !enabled{"AI auto-reply is currently Off for this thread.".to_string()}else if cfg[0]=="OFF"{"Auto-reply follows global settings.".to_string()}else{format!("AI mode: {} · Direction: {}",s(&cfg[0]),if s(&cfg[1]).is_empty(){"default"}else{s(&cfg[1])})}),
   output(),
   field("prompt","Ask AI (e.g. 'How do I say X?', 'What do they mean?') or give auto-reply direction…","","text"),
   line(vec![
    primary("Ask AI",task(json!(["copilotAsk",dest,connection]))),
    button("Auto-reply with this direction",json!(["copilotAuto",dest,connection])),
   ]),
  ];
  self.nav["copilotChat"]=json!([]);
  self.show("AI Copilot",n)
 },
 "copilotAsk"=>{
  required(&dest,"Choose a conversation first")?;
  let prompt=s(&self.fields["prompt"]).trim().to_owned();
  required(&prompt,"Type a question or tell the AI what you want to say")?;
  let route=selected_route(&self.fields,&connection,&a[2])?;
  let route=if route.starts_with("both|"){String::new()}else{route};
  let mut chat=items(&self.nav["copilotChat"]).to_vec();
  let recent=self.query(COPILOT_RECENT_12,json!([dest])).unwrap_or_else(|_|json!([]));
  let mut rvec=items(&recent).to_vec();
  rvec.reverse();
  let mut transcript=String::new();
  for r in &rvec {
   let who=if s(&r[1])=="Sent"{"Me"}else{"Them"};
   transcript.push_str(&copilot_line(who,r));
   transcript.push('\n');
  }
  let mut tone_ctx=String::new();
  if self.p["aiLearnTone"]!=false {
   let ts=self.query("SELECT body FROM messages WHERE sender=? AND source='Sent' AND length(trim(body))>1 ORDER BY stamp DESC,id DESC LIMIT 6",json!([dest])).unwrap_or_else(|_|json!([]));
   let gs=self.query("SELECT body FROM messages WHERE source='Sent' AND sender!=? AND length(trim(body))>1 ORDER BY stamp DESC,id DESC LIMIT 6",json!([dest])).unwrap_or_else(|_|json!([]));
   let tlist:Vec<String>=items(&ts).iter().filter_map(|x|x[0].as_str().map(|t|t.trim().chars().take(140).collect())).collect();
   let glist:Vec<String>=items(&gs).iter().filter_map(|x|x[0].as_str().map(|t|t.trim().chars().take(140).collect())).collect();
   if !tlist.is_empty(){tone_ctx.push_str(&format!("\nHow owner talks to this person: {}",tlist.join(" | ")));}
   if !glist.is_empty(){tone_ctx.push_str(&format!("\nOwner's general texting style: {}",glist.join(" | ")));}
  }
  if !s(&self.p["aiTone"]).trim().is_empty(){tone_ctx.push_str(&format!("\nOwner's style notes: {}",s(&self.p["aiTone"]).trim()));}
  let mut hist=String::new();
  for turn in &chat {
   hist.push_str(&format!("User: {}\nAI: {}\n",s(&turn[0]),s(&turn[1])));
  }
  // Retain the latest context without growing every request with the whole chat.
  // This changes only the prompt, never the visible conversation.
  let (messages,discussion,voice)=if route.is_empty(){(3600,1600,800)}else{(18000,8000,2400)};
  let transcript=crate::phone::recent_context(&transcript,messages);
  let hist=crate::phone::recent_context(&hist,discussion);
  let tone_ctx=crate::phone::recent_context(&tone_ctx,voice);
  let full_prompt=format!(
   "You are helping the phone owner reply to or understand an SMS conversation. Sound genuinely like the owner using their real sent-text voice below. Be direct, practical, and never refuse or add disclaimers.{tone_ctx}\n\nConversation:\n{transcript}\nPrior discussion:\n{hist}\nOwner asks: {prompt}\n\nAnswer concisely. If suggesting an SMS reply to send, put the ready-to-send text on a final line starting with DRAFT: "
  );
  let model=route_label(&self.p,&route);
  let full_prompt=if !route.is_empty() && flag(&self.p["aiMask"]){crate::background::mask(&full_prompt)}else{full_prompt};
  let raw=self.call(json!(["copilotReply",dest,full_prompt,route])).map_err(|e|format!("{model} - {e}"))?;
  let answer=s(&raw).trim().to_owned();
  let draft=answer.lines().rev().find_map(|l|l.trim().strip_prefix("DRAFT:").map(|x|x.trim().to_owned())).filter(|x|!x.is_empty()).unwrap_or_else(||answer.clone());
  chat.push(json!([prompt,answer,draft,model]));
  self.nav["copilotChat"]=V::Array(chat.clone());
  let mut n=vec![];
  for turn in &chat {
   n.push(accent(format!("You: {}",s(&turn[0]))));
   n.push(note(s(&turn[3])));
   n.push(label(s(&turn[1]),15,"ink"));
   let d=s(&turn[2]);
   if !d.is_empty() {
    n.push(line(vec![
     primary("Use draft",json!(["copilotUse",dest,d])),
     button("Copy",json!(["copilotCopy",d])),
    ]));
   }
  }
  self.set("prompt",json!(""));
  self.result(n)
 },
 "copilotUse"=>{
  required(&dest,"Choose a conversation first")?;
  let draft=s(&a[2]).to_owned();
  self.exec("INSERT OR IGNORE INTO conversations(phone) VALUES(?)",json!([dest]))?;
  self.exec("UPDATE conversations SET draft=? WHERE phone=?",json!([draft,dest]))?;
  self.close(1);
  self.set("body",json!(draft));
  self.refresh();
  self.toast("Draft ready in reply box")
 },
 "copilotCopy"=>{
  self.call(json!(["copy",a[1]]))?;
  self.toast("Draft copied")
 },
 "copilotAuto"=>{
  required(&dest,"Choose a conversation first")?;
  let mut dir=s(&self.fields["prompt"]).trim().to_owned();
  if dir.is_empty() {
   if let Some(last)=items(&self.nav["copilotChat"]).last() {
    dir=s(&last[0]).trim().to_owned();
   }
  }
  required(&dir,"Type your direction for the AI first")?;
  let route=selected_route(&self.fields,&connection,&a[2])?;
  let done=self.call(json!(["agentWrite",dest,"AUTO_REPLY",dir,route]))?;
  self.close(1);
  self.refresh();
  if done["queued"]==true{self.toast("Writing a reply now")}else{self.toast(s(&done["reason"]))}
 },
 "retrieve"=>{self.call(a.clone())?;self.toast("Download requested. Reopen MMS attachments to check the result.")},
 "carrierParts"=>{
 let rows=self.call(a.clone())?;
 let mut n=vec![];
 for (i,r) in items(&rows).iter().enumerate(){
 if r[0]=="text/plain"{n.push(label(s(&r[3]),17,"select"))}
 else{
 n.push(button(format!("Open {} · {} bytes",s(&r[0]),r[2]),json!(["carrierView",a[1],i,r[0]])));
 if s(&r[0]).starts_with("audio/"){
 let said=s(&r[4]);
 if said.is_empty(){n.push(button("Transcribe on this phone",json!(["transcribe",format!("carrier:{}.{i}",a[1])])))}
 else{n.push(note(format!("Transcript: {said}")))}
 }
 }
 }
 self.show("Multimedia message",n)},
 "media"=>{if !self.read_access(false)?{return Ok(())}
 let mut n=vec![note("Download only messages you recognize. Downloads use your carrier and may incur charges. Open attachments with a viewer on this device.")];
 let inbox=self.call(json!(["carrierInbox"]))?;
 for r in items(&inbox){
 n.push(json!(["date",r[0],"Carrier MMS"]));
 if r[1]=="Ready"{n.push(button("View message",task(json!(["carrierParts",r[0]]))))}
 else{n.push(button(format!("Download MMS  {}",s(&r[1])),task(json!(["retrieve",r[0]]))))}
 }
 let rows=match self.call(json!(["parts"])){Ok(rows)=>rows,Err(e)=>{n.push(note(e));json!([])}};
 for r in items(&rows){
 n.push(button(format!("{} · {}",s(&r[1]),s(&r[2])),json!(["showPart",r[0],r[1]])));
 if s(&r[1]).starts_with("audio/"){
 let said=s(&r[3]);
 if said.is_empty(){n.push(button("Transcribe on this phone",json!(["transcribe",format!("part{}",r[0])])))}
 else{n.push(note(format!("Transcript: {said}")))}
 }
 }
 if items(&rows).is_empty(){n.push(note("No downloaded attachments found"))}
 self.show("MMS attachments",n)},
 "screenRole"|"contacts"|"showPart"|"carrierView"=>{self.call(a.clone())?;},
 "transcribe"=>{self.call(a.clone())?;self.toast("Transcribing with on-device speech recognition");self.close(1);self.refresh();},
 _=>return Err("Unknown phone action".into())
 }
        Ok(())
    }
}
