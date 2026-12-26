Re-onboarding repairs an older ljos hook command, including an
unquoted program path with spaces, and drops that hook from an event
that was not asked for without removing a foreign hook beside it.
A path is requoted only when it names the file as written, so a
wrapper such as `/usr/bin/env ... /bin/ljos hook` or a path the shell
expands stays as the user wrote it.
