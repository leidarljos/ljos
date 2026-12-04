---
name: finish
description: Close a sitting and record its lesson
# proseguard:off rgoswami.EmDashInText
argument-hint: <issue-id> --lesson <text>
# proseguard:on rgoswami.EmDashInText
allowed-tools: Bash(ljos:*)
---

Close the sitting named in the arguments.

Arguments: $ARGUMENTS

Run `ljos finish` with those arguments. A lesson is required. Without `--close` it releases the claim and leaves the ticket open. A `checklist` heading is ticked done, and any other ticket stays open until a person, or a seat with the owner's grant, runs `ljos finish ID --close`.
