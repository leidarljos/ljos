`scripts/changelog-check.py` reads an empty issue.
`.feature` and `.feature.rst` are fragments.
`.feature.1.md` and `.removal.txt` are fragments.
A newline inside the issue is read.
`123.feature.rst` stays a `feature` fragment.
`123.feature` is a `feature` fragment.
`123.feature.bugfix.md` is a `bugfix` fragment.
The type is the rightmost `directory` part with a part before it.
A trailing newline stays on the last part.
`123.feature.bugfix\n` is a `feature` fragment.
`123.misc.feature\n` is a `misc` fragment.
`123.feature\n` is unread.
