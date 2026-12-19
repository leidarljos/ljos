`scripts/changelog-check.py` reads fragment text with
`encoding="utf-8"` and `errors="replace"`.
A plain string `template` adds `os.path.basename` to the skip set.
A `.gitkeep` directory and a `readme` directory stay skipped.
The `towncrier.toml` comment says `find_fragments` raises
`ClickException` for a name outside the skip set whose category is
absent from the configured types, and `.gitkeep`, `README.md` and the
rest are exempt.
A parsed directory reports the directory read error, and the fragment
key map records the neighboring file.
The draft command is `towncrier build --draft --version <version>`.
