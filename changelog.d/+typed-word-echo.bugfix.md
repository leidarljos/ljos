The lines for a mistyped command, a `help` topic, a shell, a lessons
or issues word, a file type, a hook runner, a proposals status, a
search date, a calibrate method and a supervise restart or exit kind
now name a typed word only when it is letters and `-`, in one case,
and at most 24 bytes.
So `tok_live_secret`, `ghp-AbCd...` and a date are no longer repeated.
A type line says `that word`, and the other lines leave the word out.
A plain word such as `bogus` or `ba-sh` is still named.
Flag names and some other value lines still repeat what was typed.
