`ljos file` with no `-p` now says which setting named the project,
`LJOS_PROJECT` or, for `--top`, the `vissue identity` default.
The line names the project the ticket is filed in.
`Software/seatproj` reads `seatproj`, and `seatproj` reads `Seatproj`
when the tracker already has a project spelled that way.
When the tracker prints no `project:` line, the added line names that
same project.
The identity line says whether `default_project` or `prefix` named it.
A checkout already said so.
`ljos file --from` says it too.
A `-p` that you typed prints no such line.
