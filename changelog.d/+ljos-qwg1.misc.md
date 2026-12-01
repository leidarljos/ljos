`scripts/changelog-check.py` reports each `changelog.d` name that towncrier 26.9.0 strict mode rejects.
`ignore = []` in `towncrier.toml` makes `build.py` set `strict=(config.ignore is not None)`.
`find_fragments` raises `ClickException` for `123.feature\n`, `notes.txt`, `feature.124` and `default.md`.
A directory named `7.feature.md` is an error that names that directory.
`.gitkeep` and `README.md` stay in the skip set, matched with `fnmatch` on the lower-cased name.
The draft command is `towncrier build --draft --version <version>`.
