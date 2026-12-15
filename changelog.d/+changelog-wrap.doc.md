`CONTRIBUTING.md` now asks for each changelog fragment to be wrapped
with `snapper -w 70`, not `-w 72`.
Towncrier indents every later line of an entry by two spaces.
A fragment line of 70 columns is then 72 columns in `CHANGELOG.md`,
and the changelog passes `snapper --check -w 72`.
A towncrier template in the repo puts the pull request links of an
entry on a line of their own.
`scripts/changelog-wrap-check.py` checks the fragments and the draft,
and CI runs it.
