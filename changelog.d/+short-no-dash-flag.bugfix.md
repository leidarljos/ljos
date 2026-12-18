A short spelling of a flag that takes no dash word was still the
closest-flag line.
`ljos list -n --hello` named `--help` and told the person to run
`ljos list -n --help`, which still lacks the count.
That word now gets the unknown-flag line, as it does after `--limit`.
The same line is used for `-t` on `file`, including a cluster whose
last letter is that flag.
A short flag that does take a dash word still names the closest flag.
`ljos file -p --hello title` is that case.
A switch after the short flag still keeps clap's missing-value error.
