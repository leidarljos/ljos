`ljos reap --idle -5m`, `ljos release --older-than -1d` and
`ljos habit steps --every -2` now say that the flag does not accept
that value.
`ljos habit steps -3` takes the number as a reading.
`ljos trust alice bob -0.5` prints the same line as the `--` form.
`ljos file --body -5m` keeps the no-flag line.
The joined `--idle=-5m` line stays the handler line.
`ljos habit steps -2 --every -2d` names that flag too.
`ljos release --stale --days -1 --older-than -1d` does as well.
