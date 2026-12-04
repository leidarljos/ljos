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

Run `ljos finish` with those arguments. A lesson is required. A `checklist` heading with no recorded signoff step is ticked done, and the claim on its parent stays. A recorded signoff step stays TODO until its checks pass. A ticket that is not a checklist heading stays open until a person, or a seat with the owner's grant, runs `ljos finish ID --close`.
