A non-text `XDG_ACTIVATION_TOKEN` is logged once by each `ljos-hud`
command that reads the variable.
A `--show`, `--toggle`, or detach used to write the line again when it
peeked the token and then took it.
A peek removes a non-text value, so a detached child does not log it
again.
