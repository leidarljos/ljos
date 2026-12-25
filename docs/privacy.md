# Privacy

Lessons, tickets, and shell warnings stay on the machine that runs ljos.

Jev is off until `~/.config/ljos/jev.toml` names a host.
A call to that host sends the prompt and the candidate memories.
A stop audit sends the turn's commands, their output and the last message.
A call leaves out anything shaped like a credential.
The answer is written to a local log, which does not keep the text that was sent.
With no file, ljos makes no such call.
