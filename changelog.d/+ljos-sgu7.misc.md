`scripts/changelog-check.py` folds an all-digit issue with `int` in each fragment key.
`007.feature.md` and `7.feature.md` share that issue.
An issue that starts with `+` is cleared and the counter comes from a per-category count.
`+a.feature.md` beside `+a.feature.0.md` stays two fragments.
A digit `int` cannot read, such as `²`, is an error that names the file.
The draft command is `towncrier build --draft --version <version>`.
