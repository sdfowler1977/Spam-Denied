# Messaging and background reply review

The source baseline is 5211c680ff020fa5b16b10aa68ff9701b9901d31. Existing APK, application ID, signing inputs and version metadata are unchanged. Build from source with the original application ID and release key for an in-place update. The builder should allocate the next release version.

## Boundaries

Rust owns message segmentation fallback, attachment selection, model selection, prompt budgets, privacy masking, retries, eligibility, generation checks and the SQLite migration from 12 to 13. The new attempts column starts at zero and preserves existing jobs. Waiting for foreground uses due = -1. Foreground resume restores eligibility for scheduling. Each attempt checks the original incoming message and current settings again. Only generation errors can trigger automatic retries.

Android renders native controls, opens individual read-granted parts and supplies lifecycle, SIM, provider, alarm, model SDK, HTTP and carrier results. The outgoing MMS packet is readable by the system through its private URI grant. The attachment viewer rejects packet paths. SMS callbacks identify the attempt, generation and previous cooldown. The final result updates the message and corrects the matching failed attempt count. Rust alone cannot register framework receivers, implement Android views, issue URI grants or invoke the managed phone model. Replace these adapter calls when equivalent native APIs are available, keeping the Rust operations and regression suite.

## Reproduction for the release builder

1. Upgrade a populated version 12 database. Check contact exclusions, saved drafts, messages and pending replies.
2. Receive a long MMS with portrait image, second file and a long caption. Rotate, enlarge text and inspect the timestamp, full text and both files. Open from the bubble and from Details.
3. With phone state permission absent, send short GSM, multipart GSM and Unicode SMS on a Samsung phone. Verify one send per tap, the selected SIM and carrier callback. Disable radio, fail a send and retry after restoring service. Retry a picture and confirm the same file and recipients.
4. Configure a controlled test contact and a short cooldown. Test Phone API only, External API and Both with the app visible, locked and after reboot and unlock. Confirm no external requests on Phone API. Check delayed replies after foreground return, network loss and HTTP 429. Test Junk enabled and disabled, sender exclusion, newer messages, manual takeover and simultaneous alarm and job execution.
5. Check the external server request with masking enabled, including attachment text and tone samples. Change the provider while a job is pending and verify that the old selection cannot send context to the new provider.

Rust and SQLite tests exercise controllers with recorded platform effects. Android ARM64 type checking, Java compilation and D8 verify build compatibility. Physical radio, carrier, wake-up timing, device rendering and live model behavior require handset verification.
