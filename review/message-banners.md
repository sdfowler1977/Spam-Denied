# Message banners by category

Baseline cfd0bd16ccf90922bc3d897c0a82cec01b5e9cd9 preserves the previous notification implementation. Distribution, version and signing are unchanged.

Rust defines per-category banner defaults, settings, backup keys, thread overrides and channel selection. General alone starts with banners enabled. Banner switches and receipt alerts use separate preferences. Explicitly enabling banners enables receipt alerts for the selected category. Muting, silent cases and digest suppression run first.

The Android adapter calls message_channel with category, optional saved banner boolean and old channel importance. Rust returns an ID, display name and requested importance. It preserves the original ID for matching channel behavior and blocked original channels. Separate shade and banner IDs handle Android’s fixed channel importance. Previously customized Android channel behavior can still take precedence.

The delivery alert effect includes the message row, explicit thread-on override and preview text. The Android adapter resolves the contact, builds expandable text with a generic public version, and preserves Reply, Read and Trust actions. The messageChannels callback returns app permission, interruption mode and selected channel importance. openMessageChannel opens the selected Android channel. sampleNotification posts a tagged, timed local notification using the same preview builder without messaging actions or an inbox write.

The platform owns notification permissions, channels, PendingIntent, RemoteInput, interruption filters and settings activities. Rebuilding the system UI in Rust would not provide notification-shade access. Replace these adapter calls when equivalent native APIs are available.

198 Rust and two packager tests passed. ARM64 cargo check passed with warnings. API 35 adapter compilation and minimum API 29 DEX conversion passed. The existing distribution APK verifies and predates this update. Check real banners, shade expansion, lock-screen privacy and actions on a phone after rebuilding. Android and manufacturer settings can suppress heads-up presentation even with high importance.
