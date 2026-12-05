`ljos search` and `ljos_search` state when another seat's row appears on a meaning search of now at the default floor.
On `ljos search`, half coverage keeps a row that either names the subject or whose text shares a topic word and is filed on the current ticket's project or a project the query names.
On `ljos_search`, half coverage keeps a row that either names the subject or whose text shares a topic word and is filed on a project the query names.
At cosine 0.66 or more, a shared distinctive topic word, a spelled short alias (`uv` or `js`, not `go`), or a distinctive term on the encoder's first hit keeps another seat's row.
A weak topic word such as `file` or `note` keeps another seat's row at cosine 0.80 when the query also names a distinctive term.
A shared alias keeps another seat's row at cosine 0.80 on any rank.
An alias the query does not spell does not count toward half coverage, though a shared alias still names the subject.
At the default floor, when the query also names a distinctive term, a weak-word row stays off under cosine 0.66 for this seat and under 0.80 for another seat.
On a query made only of weak words, this seat's covered topic-word row stays when its score clears the floor or its cosine is 0.66 or more; another seat's covered topic-word row stays at cosine 0.66 or more, or under 0.66 when its score clears the floor and it names the subject or is filed on the current ticket's project or a project the query names.
At the default floor, another seat's row that shares no word stays off under cosine 0.80, and must also be the encoder's first hit unless it shares an alias.
On `ljos search`, at `--min-score 0`, another seat's row that does not name the subject stays off under cosine 0.66.
It stays when its text shares a topic word and it is filed on the current ticket's project or a project the query names.
On `ljos_search`, that row stays when its text shares a topic word and it is filed on a project the query names.
A topic word is 3 or more characters and not a stop word or a standing-rule word, so `the`, `test`, `error`, `keep`, and `0.13.8` do not qualify.
A two-letter word such as `ox` or `uv` and a version such as `0.13.8` stay query terms and are not topic words.
On a meaning search, a version such as `0.13.8` or a short word that is not a query-side alias (such as `ox`, `pr`, or `go`) does not by itself keep a row that is not the encoder's first hit, while a short alias the query spells (`uv` or `js`) still names the subject.
On a search of now, a busy or starting pack gives word matches (ranks by words), and the reading says so.
`ljos_search` asks to be called at the start of any task, before reading code or files.
`measurements/mcp-size.txt` records the tool-list digest after that wording.
`scripts/mcp-size.sh` with `tiktoken` 0.12.0 counts 10,995 core tokens and 25,499 for all 59 tools on `o200k_base`.
