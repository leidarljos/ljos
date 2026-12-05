`ljos search` and `ljos_search` state four cases in which another seat's row appears.
`ljos_search` states those cases on a meaning search of now.
On `ljos search`, half coverage keeps a row that either names the subject or is filed on the current ticket's project or a project the query names.
On `ljos_search`, half coverage keeps a row that either names the subject or is filed on a project the query names.
A common weak word keeps another seat's row at cosine 0.80 when the query also names a distinctive term.
A shared alias keeps another seat's row at cosine 0.80 on any rank.
At the default floor, when the query also names a distinctive term, a weak-word row stays off under cosine 0.66 for this seat and under 0.80 for another seat.
At the default floor, another seat's row that shares no word stays off under cosine 0.80, and must also be the encoder's first hit unless it shares an alias.
On `ljos search`, at `--min-score 0`, another seat's row that does not name the subject stays off under cosine 0.66.
That holds unless its text shares a query word of 3 or more characters and it is filed on the current ticket's project or a project the query names.
On `ljos_search`, that row stays when its text shares a query word of 3 or more characters and it is filed on a project the query names.
A two-letter word such as `uv` and a version such as `0.13.8` stay query terms.
On a meaning search, a word shorter than 3 characters is not a topic word, so it does not by itself keep a row that is not the encoder's first hit.
On a search of now, a busy or starting pack gives word matches (ranks by words), and the reading says so.
`ljos_search` asks to be called at the start of any task, before reading code or files.
`measurements/mcp-size.txt` records the tool-list digest after that wording.
`scripts/mcp-size.sh` with `tiktoken` 0.12.0 counts 10,994 core tokens and 25,498 for all 59 tools on `o200k_base`.
