`CONTRIBUTING.md` now says all prose, changelog fragments included, is
wrapped with `snapper -w 72`, so a fragment must pass
`snapper --check -w 72`.
Each sentence starts on its own line and wraps at 72 columns.
The guide used to ask for one sentence per line, and that check
rejects the line once a sentence runs past 72 columns.
