A process flag between a value flag and its value, such as `--seat` or
`--in-repo` between `--start` and `define`, no longer puts that value
on the command path.
The hint names `workflow`, as it does without the process flag.
Unknown-flag and missing-argument hints also skip a separate flag
value, so a value spelled `render` or `define` is not the command
path.
A dash word after the process flag, as in
`--body --seat alice --json`, gets the line that writes
`--body=--json`, as it does without the process flag.
