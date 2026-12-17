`cargo deny` ignores RUSTSEC-2026-0374 (`basic-toml`) and
RUSTSEC-2026-0173 (`proc-macro-error2`).
Both are unmaintained, with no release to move to, and both arrive
through `i18n-embed-fl` under `age` 0.11.5, which `vissue-core` 0.28.0
pulls in.
