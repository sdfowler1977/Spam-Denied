# Chat UX fixes review

The previous implementation is recoverable from `edff57b` on `origin/main`. Package ID (`local.filter`), signing compatibility, version metadata and `distribution/Spam-Denied-0.01.016.apk` are unchanged.

## Ownership and contracts

Rust owns the navigation, session restoration rules, scroll intent, attachment classification and bubble action descriptions in `src/ui/inbox.rs`, `src/ui/mod.rs` and `src/ui/parity.rs`:

- **Notification and thread landing (`openNotice`, `thread`, `forwardSend`):** Rust expands `threadLimit` when more than 60 newer messages arrived after a tapped notification and emits the `scrollBottom` effect before rendering. `Panel.draw` uses `chooseScroll` and guards same-view redraws with `ready = same && placed && list.getChildCount() > 0`, preventing the `Notice.onCreate` → `onResume` pre-layout redraw from reading `(first=0, last=-1)` and snapping to the top.
- **Active chat preservation (`restoreSession`):** Rust validates and restores a persisted active conversation (`thread`, `source`, `threadLimit`, `threadSearch`, parent list `page`/`filter`/`filters`/`filterChosen`/`search`/`searchFilter`/`limit`) while clearing transient selection state and omitting `scrollBottom` so scroll position is preserved. `Panel` flushes the live `composerField` draft synchronously to SQLite, records the current list offset (`remember`), saves `navigation`/`scrolls`/draft selection in `onSaveInstanceState`, and persists `activeNav`/`activeScroll` across `onPause`/`onStop` while clearing it immediately whenever `state.thread` becomes empty (explicit Back, archive, delete, or tab switch). `.Notice` sets `android:windowSoftInputMode="adjustResize"` to match `.Panel`.
- **One-tap picture enlarge (`attachment_kind`):** Rust classifies attachments (`image`, `video`, `audio`, `file`) by MIME type with extension fallback, attaches direct `tap` actions (`openAttachment` / `playAudio`), and omits `View full message` (`bubble[13] = null`) for visual media bubbles. `Panel` never renders `View full message` above pictures or videos, removes the redundant `Open image -` label below inline pictures, and opens pictures directly in an in-app full-screen `ZoomImageView` dialog (`ImageDecoder` with EXIF rotation, animated GIF/WebP playback, pinch/double-tap zoom, and `FLAG_SECURE` parity) without `Intent.createChooser`.
- **One-tap video autoplay:** `Panel` renders inline video preview tiles with `MediaMetadataRetriever` thumbnails and duration badges and opens videos directly in an in-app full-screen `VideoView` + `MediaController` dialog that seeks to 0 and starts playback automatically in `OnPreparedListener` and on start. Dismissing stops and releases playback cleanly (`stopPlayback`) so tapping the video again later opens and autoplays immediately every time. `MediaFiles` and `Platform` (`carrierView`, `showPart`) allow common photo/video extensions and route media directly through `openAttachment`.

## Rust alternatives and migration conditions

- Native `ListView` layout placement, Activity lifecycle callbacks (`onCreate`/`onNewIntent`/`onSaveInstanceState`/`onResume`/`onPause`/`onStop`/`onDestroy`), `SharedPreferences`, `ImageDecoder`, `MediaMetadataRetriever`, `VideoView` and `MediaController` are Android framework APIs with no direct pure-Rust equivalent that preserves Android accessibility, IME composition, hardware video decoding and Activity task restoration.
- All product decisions (which conversation opens, whether scroll jumps to bottom vs restores, which fields restore vs clear on session recovery, which attachments are visual media vs documents, and when `View full message` appears) remain in Rust and are covered by real SQLite controller tests.
- Replace these adapter pieces when an equivalent native Android surface supports accessible scrolling lists, IME composition, hardware media decoding and Activity state restoration while preserving these contracts.

## Verification

- `cargo test --locked`: 207 Rust tests passed (including 4 new real-SQLite integration tests for notification/thread scroll-to-bottom, active chat session & draft restoration with Back exit, one-tap picture enlarge without `View full message`, and one-tap repeatable video autoplay).
- `cargo test --locked --manifest-path pack/Cargo.toml`: 2 packager tests passed.
- `cargo check --locked --lib --target aarch64-linux-android` and `x86_64-linux-android`: passed.
- Exact `ecj-3.38.0.jar` (`-1.8`) + `javac -source 8 -target 8` against API 35, `r8.jar` / `d8 --min-api 29`, and `aapt package` on `AndroidManifest.xml` + `res/`: passed.
- Host JVM tests exercised compiled `Panel` static scroll/session/media helpers (`chooseScroll`, `encodeScrolls`/`decodeScrolls`, `attachmentKind`, `extForMime`, `formatDuration`).
- `apksigner verify --verbose --print-certs distribution/Spam-Denied-0.01.016.apk`: v3 signature verified (`b7ee4c88...8f68`).
- Device/handset checks (not runnable on this host without the release signing keystore and NDK r27c): live notification tap landing on physical handset, Z Flip7 fold/unfold & app-switch round trip, pinch-to-zoom on real carrier MMS JPEG/HEIC/GIF, and hardware `VideoView` playback & repeat tap on real carrier MP4/3GP/MOV clips.
