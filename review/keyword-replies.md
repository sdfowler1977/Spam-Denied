# Keyword replies

Baseline d2cae6915ea6f60b3063b38e3e5903beaaceae7a remains available. The release binary and signing inputs are unchanged.

Rust defines the rule editor, normalization, match priority, exclusion checks, case lifecycle, private case context, send eligibility, suppression before alert delivery and export contents. SQLite creates three additive tables, indexes and a cleanup trigger. Cases reference message IDs and never copy message bodies. Global automation processing retains consent handling and cancellation of pending follow-ups before deferring to a keyword case. Reacting to an ordinary unrelated message remains configurable.

Android supplies the existing SMS row ID after submission, contact permission state, the keyword-only preference and the plain-text document picker. Android assigns separate job IDs to list refresh and automation timer jobs. These framework calls require the existing managed adapters. A native equivalent could replace them by retaining the same JSON effects and SMS callback contract. No extra permissions, service or server were added.

The controller tests exercise a real in-memory SQLite store with simulated clock, carrier and model effects. For device acceptance, enable one rule with a controlled sender and verify lock-screen silence, follow-up without repeated keywords, provider selection, failed carrier status and text export. Repeat with a saved contact, an excluded number, denied contact permission and an unrelated school message. Verify an excluded message follows the normal alert preference. Check the model's actual answers and compare any complaint draft against the transcript. No external messages or filings were made during development.
