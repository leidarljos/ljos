A git hook ljos does nothing for, such as `reference-transaction` or
`post-index-change`, exits at once and prints nothing.
A git hook does not send the note queue or report what it still holds.
One commit ran about ten hooks at 3 to 4 seconds each and printed 2 to
3 lines per hook.
