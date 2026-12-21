A non-UTF-8 `LJOS_HUD_SIZE` or `LJOS_HUD_WATCH_SECS` value in
`ljos-hud` now prints an error line naming the variable and exits 2,
where it used to count as unset.
A `--size` or `--watch-secs` flag still wins over that variable.
`SWAYSOCK`, `LJOS_HUD_SOCKET`, and `XDG_RUNTIME_DIR` use `var_os` so
non-UTF-8 paths stay intact.
`LJOS_HUD_TRAY` and `XDG_ACTIVATION_TOKEN` write a log line naming the
variable when the value is not text.
A non-UTF-8 `LJOS_HUD_LOG` is still treated as unset.
