`ljos --seat ada log --seat bob` now lists bob's commits.
The `--seat` in front of the command took the name after it for the
command, so `log` lost its own `--seat`.
