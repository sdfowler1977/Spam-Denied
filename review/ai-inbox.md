# Conversation list and AI inbox

The previous implementation is recoverable from f9cab44974880cb49832c6ec7d024822abddaad4. No package, signing, version or distribution change.

## Boundary

Rust defines the ordered categories, gesture preferences, labels, action routing, SQL, AI case membership, takeover, summary prompt and masking, report evidence, company grouping and digest counts. The startup schema adds idempotent tables, triggers and a view without resetting user data. Displayed names and numbers are claims. Grouping is a local text heuristic with manual corrections.

- Panel renders card fields 10 and 11 as left and right action hints, returns swipeThread with the thread, physical direction and source from field 12, and handles native touch cancellation, slop and scrolling. Platform passes swipeLeft, swipeRight, yesterday, midnight and dailyDigest through the snapshot.
- Platform passes takeOver and the normalized conversation recipient to the serialized dispatch controller. Rust excludes the sender, invalidates outstanding generation, removes pending replies and automation timers for that key and closes active keyword cases. Scheduled manual sends are separate. Rust handles archive restoration and thread mute checks during live delivery, keeping group membership separate from direct messages.
- Rust requests digestSchedule with the switch value. Android persists it and uses an inexact local 09:00 alarm. Boot, package replacement and wall-clock changes restore the schedule. The receiver supplies local midnight boundaries to digest as epoch milliseconds. Rust counts a half-open interval and returns count and text. Android uses a private, tagged low-importance notification opening hubDigest via Notice. Disabling cancels it. The alarm requires no new exact-alarm grant.
- Summary generation reuses copilotReply with thread key, prompt and route. Empty route selects the phone. Explicit external selection must still match the configured model. Reports reuse the URL, clipboard, document export and SMS adapters.

A pure Rust timer cannot wake a stopped Android process. Native view events, activity lifecycle, alarm registration and notification channels use framework objects. Moving these calls into JNI today would still need the Android callbacks. Replace these adapters with equivalent native APIs when available, retaining the action contracts and controller tests.

## Verification

195 Rust tests and two packager tests passed. The Rust Android ARM64 check passed with warnings. The Android adapters compiled against API 35 and D8 emitted DEX at minimum API 29. The previously distributed APK verifies with v3 signing. That file does not contain this update.

The SQLite tests exercise gesture choices, sender and group isolation, selected categories, ordinary alerts, digest boundaries, report navigation, manual company labels, takeover and local versus external summary requests. Telephony and model callbacks are recorded in tests. Device checks remain for touch and accessibility, alarm delivery across reboot and sleep, live model responses, SMS and MMS, and cancellation during background generation.

## Adaptive conversation composer

The previous composer is recoverable at 132aba8868c0fd1a993358855015df98ca2daea7. Rust retains the existing composer fields 1–8 for body, hint, send, dictation, attachment selection, filename, draft and thread. Fields 9–13 carry the AI menu or group summary button, optional takeover button, status, remove-file action and maximum visible lines. The composer and suggestion output are the only persistent nodes in the conversation footer.

Panel measures the native EditText and action row with the actual available width, keyboard-resized height, focus, text metrics and layout direction. The empty bar expands when focused, populated, holding a file, displaying takeover or too narrow for the hint. Android keeps the same editor during expansion so cursor, selection and composing spans survive. Long drafts scroll after reaching the height budget. Tap the status to read it in full.

A Rust-only measurement pass would require exporting Android IME state and text metrics on every edit and returning layout instructions through JNI. Replace the native layout adapter when equivalent native editing, dictation, accessibility and measurement support can preserve these contracts.

196 Rust tests and two packager tests passed. ARM64 cargo check completed with warnings. Android resource packaging, API 35 adapter compilation and DEX generation passed. The existing distribution APK still verifies and predates this change. On a device, check typing and dictation, long drafts with the keyboard visible, selection across incoming messages, file removal and sending in direct and group conversations.
