`ljos claims --mine` now names `--root` when `--seat NAME` or
`--in-repo` comes after the command, even with no in-repo tracker.
A `--seat` after `--` is no longer taken as the seat, so
`ljos claims -- --seat ada` passes `--seat ada` to `vissue claims`.
