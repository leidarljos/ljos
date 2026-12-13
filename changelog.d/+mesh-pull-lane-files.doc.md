The mesh how-to names the `*.jsonl` files `ljos mesh pull` reads as lanes, and so does `docs/mesh.md`.
A pull skips a name that starts with a dot or ends in `.seed.jsonl`.
It reads only regular files and skips a symlink, a directory such as `folder.jsonl`, or any other entry.
It also skips a name that is not UTF-8, and a lane name that is empty, `.` or `..` after trimming, or has a slash, a backslash or a control character.
