`ljos-hud --size WxH` and `--watch-secs N` set the window size and the
watch period.
`LJOS_HUD_SIZE` and `LJOS_HUD_WATCH_SECS` supply the defaults when the
flags are absent.
A blank variable counts as absent.
A flag wins over its variable.
A bad value is refused before a window opens, and the process exits 2.
That includes a value that starts with a dash.
`ljos hud` passes the two flags through when they are set.
