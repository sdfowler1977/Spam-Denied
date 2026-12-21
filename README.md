# Spam Denied

## Download

**[Download Latest APK (Spam-Denied-latest.apk)](https://github.com/sdfowler1977/Spam-Denied/releases/latest/download/Spam-Denied-latest.apk)** (commit `153a165`, signed)

[All Releases](https://github.com/sdfowler1977/Spam-Denied/releases)

[Spam-Denied-0.01.016.apk](distribution/Spam-Denied-0.01.016.apk) · [Verification](TESTING.md) · [Android boundary](review/rust-boundary.md) · [Store copy](STORE.md)

Spam Denied filters unwanted texts, screens calls and can keep suspected scammers talking while you get on with your day. Choose which pitches the AI answers, what it should find out and when it should stop.

## Let the AI take the sales pitch

A mortgage pitch lands in your inbox. The sender wants to know how much you’d borrow. With automatic replies enabled, Spam Denied can turn the question around and keep the conversation going in the background.

> **Sender** — How much are you looking to borrow?
>
> **Spam Denied** — How do you work out what someone qualifies for?
>
> **Sender** — A loan officer can explain that on a call.
>
> **Spam Denied** — Which lender would I be speaking with? And how did you get my number?

That’s an example of how a conversation can unfold. Give the AI a goal like getting the company’s legal name, asking who supplied your number or requesting written confirmation that you’ve been removed from a list.

Open **AI → Keyword replies** and choose **Mortgage and refinancing**, **Health coverage** or **Neighborhood services**, or write your own rule. Set a reply limit, exclude people or phrases, and turn on **Silent** to skip interruptions. Tap **Take over** to stop automatic replies for that number.

When you’re ready, open **AI → Reports** to review the exchange, copy the evidence or draft a complaint. A sender’s claims are unverified. Replying can confirm your number is active, so you can also choose to record a pitch without answering.

## Messaging and call screening

Spam Denied runs on Android 10 and later on ARM64 and x86-64. It can be your default SMS app while you keep your regular dialer. Picture and group MMS require the default SMS role and carrier support. **Google RCS chats are unavailable in Spam Denied.**

- **Settings → Message → Notifications → Message banners by category** controls pop-up previews. General starts on. Promotion, Notification, Transaction and Junk start off. Enabling a banner enables alerts for that category. Disabling a banner leaves enabled alerts available in the shade. Muting and silent screening still apply.
- **Test General notification** posts sample text locally for one minute. Pull down and expand the alert to read it. Check the category’s Android settings if you only see an icon. Android controls whether a banner appears, how long it stays, and lock-screen visibility.

- Tap the message field to write across the full bar. The plus button opens attachments. Tap **AI → Suggest replies** for suggestions in direct conversations. In groups, **AI** opens the conversation summary. Longer drafts grow up to seven visible lines and then scroll.

- Swipe right to archive a conversation. Swipe right in Archive to restore it. Swipe left to choose General, Promotion, Notification, Transaction or Spam (Junk). This updates current messages and leaves future filtering rules alone. Existing gesture choices are respected. Change either direction under **Settings → Message → Conversation list**.
- Open **AI → Keyword replies** for mortgage, health coverage and neighborhood offers. Enable keyword-only first to limit automatic responses to unknown senders without a custom mode. Check global and unknown-number replies, then enable the desired rules, AI replies and Silent. Review contact access, exclusions, limits and the test match before saving. Replying to an unknown sender can confirm that your number is active.
- **AI** shows conversations with keyword cases, configured agents, queued replies or tracked AI sends. Case messages and tracked AI sends are separated from the default Inbox list. Earlier personal messages remain accessible. **Take over** stops queued AI replies and turns off automatic replies for the number until re-enabled. It cannot recall an SMS already submitted.
- **AI tools → Summarize conversation** uses recent text from up to 30 messages. Choose the phone or explicitly select the configured external model. External text is masked for common phone numbers, email addresses and links. Other identifying details can remain.
- **AI → Digest** offers one low-priority alert for the previous local day, around 9 AM when there is activity. Android may delay it. **Companies** groups unverified names in keyword cases. Correct the label in a report. **Reports** contains evidence, complaint drafts and links to the FTC and FCC. Review before submitting. The separate carrier action forwards the selected text to 7726 and blocks the sender.
- See [implementation and verification notes](review/ai-inbox.md).

## Install and set up

**One-time clean install.** 0.01.002 keeps the package ID `local.filter` but is signed with a new release key, so Android cannot install it over 2.0 or earlier builds. Before you uninstall the old build, use **Settings → Data & history → Encrypted backup**, save the file outside the app, keep the backup password, and write down your model endpoint and alias. Switch the SMS default to another app first. Private junk can be lost on uninstall. Credentials, agent settings, subscriptions and downloaded carrier parts are not in backups. After installing, restore under **Data & history**. Later releases install over this one. Only one Spam Denied package should be installed. Test builds use the label **Spam Denied Test** and the package `local.filter.test`.

**If Android blocks the install.** Google Play Protect can flag a sideloaded APK as harmful. Choose **More details → Install anyway**, or pause scanning in Play Store → profile → **Play Protect** → settings → **Scan apps with Play Protect**. On Android 13 and later, sideloaded apps can be refused SMS, notification-listener and other sensitive access ("Restricted setting"). Open **Settings → Apps → Spam Denied**, tap the ⋮ menu, choose **Allow restricted settings**, and grant the access again.

**Default or not.** Spam Denied works without being the default SMS app. It filters, sorts into Inbox, Junk and Promotion, alerts, applies rules and area codes, screens calls, sends SMS and runs AI replies. Android still delivers every text to whichever app is the default, so if Spam Denied is not the default, that app also gets the text and its own notification. Making Spam Denied the default adds quarantine, which keeps junk out of the system inbox.

1. In **Guided setup**, choose Spam Denied as the SMS default and grant SMS, contact and notification access as desired. Without the SMS role the app can only filter copies. With access, received and sent SMS sync from Android. **Data & history → Import received and sent SMS** rescans older records. Private RCS history cannot be imported.
2. Continue for an automatic read-only local test of up to 50 received texts. Its counts describe the system inbox, which excludes messages held privately.
3. Leave **Hold junk outside system inbox** on. Optionally block sales and campaign opt-out texts or screen unfamiliar North American areas. Strict mode with no areas configured affects all unfamiliar North American numbers. Choose areas first if you need exceptions.

New junk stays under **Junk** without an inbox alert. Release an item with **Copy to system SMS inbox**. Messages needing model review wait in **Settings → Delivery queue**. If review fails, local filtering decides. A persisted job requests resolution after 90 seconds. Android can delay jobs. Tap an item to resolve it earlier. Importing history never removes existing system texts.

Tap a conversation to open it as chat bubbles, starting at the newest message. Scroll up to load older messages. Type in the box at the bottom and tap **Send**. The message shows **Sending…**, then **Sent** or **Not sent**. **New message** finds a contact by name or opens a conversation for a typed number. Network acceptance does not establish receipt by another handset.

## Calls and spam lists

Open **Settings → Calls and spam lists → Choose screening app** to grant the independent call screening role. The service checks local data before ringing. An Android timeout or unavailable service allows the call. Carrier settings determine voicemail. This build requests no call-log permission.

- **Area codes** applies to calls and SMS. For example, set 702 to Block and 813 to Sales risk. No area is preset. Allow continues to check message content. An explicit SMS area block wins except for a trusted sender. Contacts and prior replies protect calls from area rules.
- **Shared phone prefixes** matches 3–10 domestic digits, longest first. A matching prefix takes priority over list and strict-mode checks. Normal leaves content filters in place. Silence corresponds to Promotion for otherwise ordinary texts. Block rejects calls and sends messages to Junk.
- **Number subscriptions** accepts an HTTPS text or CSV feed with the number in column one. The built-ins are [FTC complaints via US Caller Lookup](https://github.com/usacallerlookup/ftc-robocall-dataset), [FCC complaints](https://opendata.fcc.gov/Consumer/Consumer-Complaints-Data-Unwanted-Calls/vakf-fz8e) and [Castle](https://github.com/castle/disposable-phone-numbers). Refresh is scheduled daily. A failed download retains the previous list. Reports can be inaccurate or reflect spoofing. Use Trust to exempt an individual number.
- **Check a number** performs an explicit paid-provider lookup using your IPQS, Nomorobo or Call Confident credentials. Only the number you submit goes to the selected service, along with the destination number for Nomorobo. These checks stay outside the live call path.

## Replies

Open **Settings → AI → AI responses → Background replies** to check SMS receive and send permissions, power settings and wake-up access. Choose the categories the AI may answer, including Junk if desired. Global and per-contact switches, exclusions, cooldowns, reply limits and optional sensitive-message rules still apply. Spam Denied can receive a copy and send SMS without the default role. Choose it as default for inbox quarantine and carrier MMS.

- **Phone API** uses AICore. Check device model in Models to see the name when available. If Android denies background use, the pending reply resumes on opening the app.
- **External API** uses the provider and model selected for the conversation. Changing the connection requires reselecting it.
- **Both** uses the phone while open and the specified external model in the background. The global background choice affects conversations following global settings. Choose a model in each custom conversation under **Change AI mode and goal**. The Copilot picker also controls new directions. Background filtering has separate controls.

External replies can share recent messages, attachment text, instructions and enabled tone examples from other conversations. The optional mask reduces exposure of phone numbers, links and email addresses. External suggestions always apply the mask. Names and other personal details may remain. **Suggest replies** fills the composer for manual sending. **Draft only** prepares a draft. **Auto-reply** can answer the latest unanswered incoming text immediately when enabled. Carrier and provider charges may apply.

Tap a picture in a conversation to enlarge it directly, or tap a video to open and play it automatically. Select any message and tap **Details** (or **View full message** on document attachments) for selectable text and file details. Tap a failed message’s retry control to resubmit it. A network submission does not prove recipient delivery. Temporary model errors retry up to four times with increasing delays. SMS submission is never retried automatically.

The command-line MCP tool `draft_reply` and A2A operation of the same name prepare prompts or validate a supplied answer using caller-provided rows. They cannot send from the phone.

    {"op":"draft_reply","rows":[["INCOMING","Lunch tomorrow?"],["OUTGOING","When?"],["INCOMING","Noon?"]],"remote":true}

**Try it without permissions.** Choose **Test → Health pitch**. Compare it with **Clinic**, then try **Tree service** and **Bank**. These are synthetic examples, separate from your inbox. Replace the sample sender and message with your own text and tap **Run rules** or **Check with local AI**. No area codes or personal keywords are preselected.

**Try it on this phone.** Open **Test → Test recent SMS**. Choose the number of incoming SMS to check (1–200, initially 50). Enter optional keywords separated by commas, then tap **Run local test**. This reads the system SMS inbox and runs your current rules locally. The test leaves messages and read status untouched. No SMS is imported or sent to a model.

The report counts each message once. It also counts texts with recognized opt-out wording and shows how many of those were classified as notifications, transactions or junk. With keywords entered, compare the additional messages that would go to Junk using any of your keywords alone or requiring sales or opt-out wording too. Existing rules and protections apply. The totals describe the filter’s decisions. You decide which texts are unwanted. The test never saves a rule.

## Smart filtering

**Test → Check latest MMS** or **Check latest SMS** runs a read-only preview on the newest message of that type. Only the text and a prior-reply indicator are used for local AI. A message without readable inline text cannot be previewed. Use **Test → No keyword → Check with local AI** and compare with **Follow-up** to see how the models handle a pitch and a reply.

**Settings → Smart filtering** controls the offline classifier, reply history, AICore review and automatic movement to Junk. Built-in checks must be enabled. New messages follow this process.

1. Apply explicit trust, sender and area decisions, learned corrections and strong fraud or alert protections. Recruiting language combined with an invitation or opt-out is a signal. A word like “paid” in a pitch may describe work. A separate account alert still gets protection.
2. A small Rust nearest-neighbor classifier runs on receipt and works offline. It uses word pairs and character fragments weighted by inverse document frequency. It compares messages with synthetic examples and recent corrections. It can identify likely pitches without a matching keyword. This is a small initial model with no measured population-wide accuracy.
3. A previous outgoing message is supporting evidence of a conversation. The app looks for an earlier response to the address or in the thread. It excludes common standalone SMS opt-outs where available. Applications submitted on websites are invisible to this app. A plausible follow-up can stay visible even without a prior text.
4. Eligible unread, unarchived messages enter a persistent review queue. A background job requests an intent label and leaves the local result intact on failure. [Android’s ML Kit guidance](https://developers.google.com/ml-kit/genai/#background_usage) explains why AICore can reject a background request even with unrestricted battery use. The optional second model can finish these reviews.
5. Agreement between models, or a pitch supported by other evidence, can move a message to recoverable Junk. A previous conversation, a specific response or conflicting evidence can keep it visible. Explicit personal overrides still apply. Use **Correct category** to train from mistakes.

### Background & models

Open **Settings → Background & models** to see battery exemption, pending work, latest review and the synthetic test result. The app runs when there is work. On Android 12 and newer it requests [expedited scheduling](https://developer.android.com/reference/android/app/job/JobInfo.Builder#setExpedited(boolean)) for new reviews and falls back to a standard job if unavailable. Android controls job timing. Earlier decisions, manual changes and read or archived messages are protected from delayed updates. A queued check can resume after process restart.

Use **Model server** to save a compatible chat endpoint and the case-sensitive alias that your server accepts. You can change the underlying model on the server without editing this connection. The app sends the saved alias each time. HTTP is allowed only for literal private, loopback or Tailscale addresses in this client. Use HTTPS or a trusted encrypted network. A saved key stays encrypted with Android Keystore. The app sends the key only to the configured service and does not follow redirects. Changing a server address requires entering its key again.

| Automatic mode | What happens for future eligible messages |
| --- | --- |
| Phone only (initial) | Local classifier and optional AICore only. |
| Fallback | Ask the selected model when AICore is disabled, unavailable or unsure. |
| Both | Request independent decisions from both models. Conflicting evidence keeps the message visible. |

Enabling server review allows automatic requests for new eligible messages. Each request includes the message text with common links, phone numbers, longer number strings and email addresses masked, plus an indication of prior replies. Remaining words can still identify people. The sender field and conversation history are excluded. Switching to **Phone only**, selecting **Local only** in Models or changing the preferred connection disables the previous routing authorization. No endpoint or key is built into the APK.

The test buttons use a built-in recruiting pitch. Switch on **Use application reply** to try a response to a submitted résumé. **Test both here** runs while the app is visible. Background tests minimize the app and wait at least ten seconds before checking. Tests use the saved connection when selected and leave inbox contents and automatic review preferences untouched.

### MMS text

**Settings → MMS attachments** opens supported existing parts with Android viewers and offers manual download of new carrier notifications while Spam Denied is default. Download only recognized messages. Carrier support and formats vary. The built-in reader handles ordinary WSP multipart messages with supported text and media. Sending MMS requires a compatible app. In companion mode, **Settings → Smart filtering → Monitor new MMS text** opts into saving filtered copies of incoming plain text downloaded after activation. The app schedules a [content-triggered Android job](https://developer.android.com/reference/android/app/job/JobInfo.Builder#addTriggerContentUri(android.app.job.JobInfo.TriggerContentUri)) and checks for changes again on opening. The boot receiver re-registers monitoring when enabled. The system can delay background jobs. Stopping monitoring keeps existing copies. This preference is device-specific.

Monitoring leaves system messages, attachments and the default app's alerts untouched. Optional notification dismissal is a separate setting and happens after posting. Carrier downloads, RCS and attachment processing are unsupported. The bulk SMS preview and history import use rules only.

## Managing unwanted messages

- **Rules → Add keyword** matches whole words or phrases, ignoring case and punctuation. Pick a category. For a broad topic, enable **Require sales or opt-out wording**. Preview the change and save for future messages or reclassify the existing inbox. Tap an existing rule to edit it. Its switch pauses or resumes it.
- **Rules → Area codes** covers phone numbers on incoming SMS and monitored MMS. Enter a North American area code. **Allow** keeps normal filtering. **Sales risk** moves unmatched ordinary texts to Promotion. **Block** routes texts to Junk and shows the content verdict. Exact trusted numbers are exceptions. Area rules do not cover chat names, short codes or numbers outside +1.
- **Rules → Filter settings** controls area rules, keywords, learned corrections, automatic checks and alert protection. Open a detection list to edit its terms or pause it. An empty list matches nothing. **Load original terms** loads the initial wording into the editor. Save to apply it.
- **Rules → Other rule** supports exact trusted senders, sender overrides, literal substring phrases and regular expressions. These advanced rules and exact learned corrections take precedence over contextual keyword protection. Use the keyword editor for broad business topics.
- **Settings → Message access** controls incoming SMS and alerts. Notification access for third-party chat apps is optional.

## Why STOP alone is insufficient

With initial settings a recognized opt-out line alone does not move a message into Promotion or Junk. Sales language with an opt-out goes to Promotion. An optional switch sends that combination to Junk. Recognized banking, code and service texts are protected by default from keyword and opt-out filtering. An explicit area block, a stronger scam signal or a higher-priority personal rule can still apply. Choosing an unrestricted keyword such as “stop” may catch ordinary conversations.

For example, create a **healthcare** keyword, require sales or opt-out wording and choose **Junk**. Test the synthetic pitch and appointment reminder. Add a separate **tree trimming** keyword if desired. Neither term is installed as a personal rule.

On upgrade, the untouched example pairs from the earlier test build are retired. Personal rules stay in the database. Area codes restored from old backups are imported paused for review, since those backups cannot distinguish old presets from saved choices. New encrypted backups include the rule switches and detection lists. CSV and configuration exports are readable private data. Backups exclude API keys and automatic server authorization.

## Model review

Choose **Settings → Models**. AICore availability and the reported model name depend on the phone. Use **Check device model** to see what is available. Download runs only on request. The **Guide** and Rust filter work without a model.

| Mode | What happens when you tap Ask |
| --- | --- |
| Phone API first (default) | AICore answers when available. On failure you get offline help and, if configured, a preview for the preferred provider. |
| Both - preview external review | AICore runs first. The provider preview includes the local answer for comparison. If AICore fails, only the current question and selected text are included with the instructions. |
| Phone API only | AICore or the offline guide handles the question. Provider preview and sending are disabled. |

Save the exact model ID and your own API key to select the preferred provider. OpenAI supports Responses and Chat Completions. Anthropic uses Messages. Each preview shows the destination, model and exact prompt. Close the preview to stay local. Tap **Send to** for manual questions. Automatic message review and built-in connection tests use the settings above. Message text can contain sensitive data even when the sender field is omitted.

The optional explanation when opening a message uses AICore. Replies in the assistant are advisory. Smart filtering runs separately. The app checks the proposed phrase against the message and compares the category with the content decision before area rules. You can review or edit a proposed rule and preview the effect on history. A disagreement leaves the decision to you.

## Build a test APK on Windows

The Rust packager uses Android platform 35, build-tools 35.0.0, NDK r27c, JDK 21, Rust with both Android targets, and curl. Set `JAVA_HOME`, `ANDROID_HOME` and `ANDROID_NDK_HOME` to the installed directories. Set `KEYSTORE` outside the repository to a single-key **test** PKCS12 file, with `KEYPASS` supplied by the environment. Use the same test key for later test updates.

    rustup target add aarch64-linux-android x86_64-linux-android
    cargo test --locked
    cargo test --locked --manifest-path pack/Cargo.toml
    cargo run --locked --manifest-path pack/Cargo.toml

The packager validates the Maven inputs against `modules.sha256`, cross-compiles both native libraries, packages classes and notices, aligns the APK and verifies the signature. Output is `out/test/Spam-Denied.apk`. Keep signing keys and passwords out of source control.

## Build the original package ID on Linux

Use Linux x86-64 with Java 21, Rust 1.90, the Android NDK r27c, Bash, zip, unzip and curl. Supply a single-key PKCS12 keystore with matching key and store passwords. Keep it outside the project. Reuse the same key for updates. A new key cannot update an existing install.

    rustup target add aarch64-linux-android x86_64-linux-android
    export ANDROID_NDK_HOME=/absolute/path/to/android-ndk-r27c
    export KEYSTORE=/absolute/private/path/filter.p12
    read -rs KEYPASS
    export KEYPASS
    bash build.sh

The first build fetches the pinned SDK components and libraries. Output is `out/Spam-Denied.apk`. SDK bindings for the optional on-device prompt feature are packaged in the APK. No browser or scripting runtime is required. The shell files are build tools only.

The headless UI controller accepts a screen action, state, preferences, form values and optional platform replies. It returns native control descriptions and recorded platform requests. For example, this input opens Settings without touching a phone.

    {"op":"ui_preview","action":["settings"],"state":{},"prefs":{"filters":{}},"fields":{},"replies":[]}

The Rust command-line program accepts one JSON request per line through `cargo run --locked`. It has no implicit access to the phone. Rules have the form [kind, value, category]. Categories 0–4 are General, Promotion, Notification, Transaction and Junk. Keyword matches whole words. Lead additionally requires sales or opt-out wording.

    {"op":"classify","message":["Marketplace","Healthcare. Reply STOP"],"rules":[["Lead","healthcare",4]]}
    {"op":"batch","rows":[["Store","Flash sale. Reply STOP"],["Bank","Payment received. Reply STOP"]],"filters":{"junkOffers":true}}
    {"op":"filter_lists"}
    {"op":"screen","message":["Supplier","Thanks for the details you sent. Are you free tomorrow?"],"replied":true,"intent":"REPLY"}
    {"op":"audit","rows":[["Clinic","Healthcare appointment. Reply STOP"],["Agency","Healthcare. Text STOP"]],"keywords":"healthcare"}

## Area history and recovery

Area history ranks up to 1,500 recent SMS by the number classified as promotions or junk before the area policy. Review the count of other texts and distinct senders before changing a rule. This helps prevent a block from manufacturing its own evidence. Nothing is sent to a provider by this view.



## Local integrations

The headless executable also handles newline-separated JSON-RPC 2.0 requests over standard input and output. The MCP subset supports initialize, ping, tools/list and tools/call with the filter and draft_reply tools. The ACP subset supports protocol 1 initialize, session/new and text session/prompt with a session/update response. A2A message/send accepts a first data part with the same input fields as the CLI, or text for guide questions. These local adapters have no sockets, phone permissions, access to credentials or implicit access to the Android archive. They do not provide an HTTP server or remote administration.

## Keyword replies and spam reports

These controls require a build from the current source. Open **Junk → Keyword replies** or **Settings → Keyword replies**.

1. For automatic screening of matching unknown senders only, turn on **For unknown numbers without a custom mode, only answer keyword matches** first. Check **Global AI replies** and **Allow replies to unknown numbers**. Saved contacts, custom conversation modes and other automations have separate settings.
2. Open **Background replies and model**. Check SMS permissions and choose Both if you want the configured external model to handle background requests. A phone-only request may wait until the app opens. A custom conversation model takes precedence.
3. Choose mortgage, health coverage, neighborhood services or a new rule. Set the trigger phrases and the goal. Each phrase matches whole words, ignoring case and punctuation. If several rules match, the first enabled rule in the list wins. A current case takes priority for that number.
4. Add exception phrases or numbers, such as the school name and office number. Grant contact access if skipping saved contacts. **Test match** checks typed phrases and numbers without sending. Enable the rule, choose whether to silence alerts and enable **Let AI reply, including to Junk** if desired. Save. Presets are initially disabled. Replying may tell a solicitor that your number is active.
5. Check **Junk → Spam reports**. Copy the timestamped evidence, save a text file or draft a complaint with the phone model. No complaint is filed automatically. The displayed number can be spoofed and sender claims need verification. Reports reference original message rows, so save evidence before deleting a conversation.

A case follows the same number for 24 hours by default. The initial budget is eight automatic replies per case. Both are editable. The AI asks for missing details one incoming message at a time. It can finish early. A manual send or **Stop this case** stops keyword replies. While the case remains open for collection, further replies from that number are logged without restarting the interview. Only one-to-one SMS and downloaded MMS text from phone numbers are eligible. These rules silence this app's message alerts only. Other apps can still notify. Existing cooldowns, sensitive-text preferences, contact exclusions, draft-only mode and automation pause or dry run apply. Cloud processing shares case text and the goal with your chosen provider according to your model and masking settings.
