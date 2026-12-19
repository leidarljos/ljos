In sidecar log mode, `ljos finish` drops `async git flush scheduled`.
It also stops printing `sync: off` beside that tracker status line.
The tracker line states local save and scheduled commit or push work.
It shares push-eligibility checks so skipped pushes report why.
Default output prints one sentence when that push will be skipped.
Passing atom sync reports `sync: skipped (tracker_git=...)`.
The atom log stays unsealed until `ljos sync` runs.
