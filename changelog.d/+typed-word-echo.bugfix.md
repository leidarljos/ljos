A usage line no longer repeats a typed word with a `_` in it, in mixed
case, or longer than 24 bytes.
That covers the no-command, help, shell and extra-word lines.
It also covers the lines for a lessons or issues word, a file type, a
hook runner, a proposals status, a search date, a calibrate method and
a supervise restart or exit kind.
A word with a digit in it, such as a date, is not named.
`ljos completions ba_sh` now says `no shell` and names `bash`.
