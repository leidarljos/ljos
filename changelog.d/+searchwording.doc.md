`ljos search` and `ljos_search` state when another seat's row appears on a meaning search of now at the default floor.
On `ljos search`, a row that covers at least half the terms the score rule counts, rounded up, stays when it names the subject.
It also stays when it shares a topic word and is filed on the current ticket's project or a project the query names.
On `ljos_search`, that half stays when it either names the subject or shares a topic word and is filed on a project the query names.
The score rule counts a distinctive topic word, and it also counts `test`, `error`, a two-letter word such as `uv`, `pr`, `ox`, or `go`, and a version.
A later row that shares only `test` and `error`, only `pr` and `ci`, or only `0.13.8` is left out before that half is read.
Filing that row on the project does not put it back.
At cosine 0.66 or more, a shared distinctive topic word keeps another seat's row.
A shorter alias the query spells, such as `uv` or `js`, keeps that row at cosine 0.66 or more.
A spelled `go` does not count as that alias.
The encoder's first hit at cosine 0.66 or more stays when it shares a term such as `0.13.8`, `ox`, `pr`, `ci`, `go`, `test`, or `error`.
A weak topic word such as `file` or `note` keeps another seat's row at cosine 0.80 when the query also names a distinctive term.
A shared alias keeps another seat's row at cosine 0.80 on any rank.
A spelled `uv` counts toward that half.
An alias the query does not spell does not count toward that half.
That alias still names the subject, so the row stays at cosine 0.80 or more.
At the default floor, when the query also names a distinctive term, a row that shares only a weak topic word stays off under cosine 0.66 for this seat.
Such words include `file` and `note`.
For another seat, that row stays off under cosine 0.80.
On a query made only of weak words, this seat's covered topic-word row stays when its score clears the floor or its cosine is 0.66 or more.
Another seat's covered topic-word row stays at cosine 0.66 or more.
Under cosine 0.66 that covered row stays when its score clears the floor and it names the subject.
It also stays when the floor clears and it is filed on a project the query names, or, on `ljos search`, the current ticket's project.
At the default floor, another seat's row that shares no query word stays off under cosine 0.80.
It stays at cosine 0.80 or more when it is the encoder's first hit, or when it shares an alias.
On `ljos search`, at `--min-score 0`, another seat's row that does not name the subject stays off under cosine 0.66.
It stays when its text shares a topic word and it is filed on the current ticket's project or a project the query names.
On `ljos_search`, that row stays when its text shares a topic word and it is filed on a project the query names.
A topic word is a word of 3 or more characters that is not a stop word.
`the`, `test`, `code`, `error`, `keep`, `work`, and `task` are stop words.
A version such as `0.13.8` splits into shorter pieces, so it is not a topic word.
A word shorter than 3 characters is not a topic word.
It keeps a row that is not the encoder's first hit only when the query spells it and it is an alias, as `uv` does at cosine 0.66.
A version such as `0.13.8` does not.
On a search of now, a busy or starting pack gives word matches (ranks by words), and the reading says so.
`ljos_search` asks to be called at the start of any task, before reading code or files.
`measurements/mcp-size.txt` records the tool-list digest after that wording.
`scripts/mcp-size.sh` with `tiktoken` 0.12.0 counts 11,082 core tokens and 25,586 for all 59 tools on `o200k_base`.
