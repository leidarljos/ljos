`ljos claims` with a flag that neither `ljos claims` nor `vissue claims` takes prints the mistyped-flag line and exits 2, where it printed the usage page of `vissue claims` and exited 1.
The closest flag comes from the flags of both commands, so `--rot` names `--root`.
After an unknown word, clap passes `--mine`, `--stale` or `--days` on to `vissue claims`.
If it is the first flag there that vissue refuses, a new line says it does not go with a vissue flag in those words, or with the words when none is there.
A `--` ends that check, also one typed right after `claims`, so `ljos claims -- --bogus` still reaches `vissue claims`.
