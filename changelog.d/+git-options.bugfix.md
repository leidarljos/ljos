A tracker commit that git does not finish in time is reported as not
written.
The report took the value of git's `-c` option for the command and
said that nothing was to be written.
The command check reads git's own options in one place, so
`git --attr-source HEAD push` is judged as the push it is.
