A spaced copy of a verb name, such as `ljos mesh " mesh"`, pointed at
`ljos help` instead of `ljos mesh --help`.
Usage error lookup now trims each argument when locating the failing
word, so the verb stays in the command path.
An extra word after the issue on `ljos notes` or `ljos workflow` now
prints the plain extra-word line naming that verb and its `--help`
command, including repeated words such as `ljos notes demo demo` and
empty trailing words.
A second ticket id in that place prints the line that names the issue
help and its example command, as in `ljos notes demo-kiln demo-tile`.
An issue word spelled like a subcommand, such as `import` after
`notes --json` or `define` after `workflow --`, is read as the issue.
An extra word after it names `notes` or `workflow`.
A separate value of `--start`, `--file`, or `--var` that is spelled
like a subcommand, such as `define`, `render`, or `revise`, stays that
flag's value.
An extra word, an empty word, or a second ticket id after it names
`workflow`.
