`ljos search` and `ljos_search` say when another seat's row appears on a meaning search of now at the default floor.
The list is the cases the keep rule uses, including a first hit that shares `pr` or a version at cosine 0.66 and a query made only of weak words.
A topic word is a word of 3 or more characters that is not a stop word.
`the`, `test`, `code`, `error`, `keep`, `work`, and `task` are stop words.
A version such as `0.13.8` splits into shorter pieces, so it is not a topic word.
On a search of now, at `--min-score 0`, another seat's row that does not name the subject stays off under cosine 0.66.
It stays when its text shares a topic word and it is filed on the current ticket's project or a project the query names.
On `ljos_search`, that project is one the query names.
The score rule counts a distinctive topic word, and it also counts `test`, `error`, a two-letter word such as `uv`, `pr`, `ox`, or `go`, and a version.
The half is half of the score-rule terms, rounded up.
A later row that shares only `test` and `error`, only `pr` and `ci`, or only `0.13.8` is left out before that half is read.
Filing that row on the project does not put it back.
A word shorter than 3 characters is not a topic word.
It keeps a row that is not the encoder's first hit only when the query spells it and it is an alias, as `uv` does at cosine 0.66.
A version such as `0.13.8` does not.
A spelled `go` does not count as that alias.
A spelled `uv` counts toward that half.
The cosine 0.80 example is a weak topic word such as `file` or `note`.
On a query made only of weak words, this seat's covered topic-word row stays when its score clears the floor or its cosine is 0.66 or more.
Another seat's covered topic-word row stays at cosine 0.66 or more.
Under cosine 0.66 that covered row stays when its score clears the floor and it names the subject.
It also stays when the floor clears and it is filed on a project the query names, or, on `ljos search`, the current ticket's project.
`ljos_search` says to pass `project` to keep one project's rows.
