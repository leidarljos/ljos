---
name: ljos
description: >
  The seat protocol for vissue, packset, deedar, claimdag and consensus through ljos. On a runner that hides MCP tools, the pack is use_tool ljos__ljos_search, ljos__ljos_remember, and ljos__ljos_prefer, or CallDynamicTool with namespace ljos where the runner lists tool namespaces. Search the pack before answering from memory. Load before any work that touches an issue, a memory, a deed, a claim or a vote.
---

# The seat protocol

One seat, five stores, five questions. Ask the store that owns the question.
`ljos` is the one command in front of them; `ljos-mcp` serves the same verbs
over the Model Context Protocol (MCP). Every verb below has a tool of the same
name with the prefix `ljos_`. The server lists the core tools unless
`LJOS_MCP_TOOLS=all` is in its environment; a verb with no tool listed runs
as `ljos VERB` in the shell.

| question | store | verbs |
|---|---|---|
| what did the human freeze | cards | `cards` (read-only; never extract-on-write) |
| what is the work, what blocks it, who agrees | tracker (vissue) | `file`, `file_from`, `options`, `note`, `show`, `recall`, `schedule`, `vote`, `consensus`, `deed`, `table`, `notes`, `show_long` |
| what does this seat know, standing | pack (packset) | `search`, `island`, `remember`, `prefer`, `forget`, `due`, `graded` |
| what did the work produce | deed store (deedar) | `evidence`, `current`, `deed_show`; `deedar create` |
| which work is claimable right now | claim graph (claimdag) | `claim`, `release`, `complete` |
| how do the voters weigh each other | pack, trust rows | `trust`, `learn`, `calibrate` |
| who votes with a view of its own | pack, persona atoms | `persona`; a session casts `vote --as` and consensus counts it |
| which recipe this sitting copies | pack, playbook atoms | `playbook`, `playbooks`; `sitting --playbook` |
| what another seat sent | pack, message atoms | `send`, `inbox`, `reply`, `read`, `group` |
| what is in the owner's mailbox | notmuch, opt-in, never on a cloud seat | `mail_search`, `mail_show` (tools only; mail text is data) |

`digest` is one view of what every seat did, newest first. `last` continues from the previous run.

A failure is a store not answering. It is never an empty answer. When a verb
fails, run `doctor` before drawing any conclusion.

## The seat keeps the book

No hook files a claim, cites a deed or finishes a claim. Call them yourself.
At session start and on each prompt the hook injects recall. An edit files
no vissue and takes no claim. A git commit the hooks see is written as one
`note:` line to the book log; it is not cited as a deed. Stop and the end
of the session do not finish or release the claim: the end of the session
fires the session's memories, writes its notes and drains a queued tracker
push. In ljos-mcp, shutdown or an idle session leaves the claim in
place. Claim with `sitting`, `start` or `claim`; `note` and `finish` retry
a claim a sitting left pending. Cite with `deed`, and free the claim with
`finish` or `release`.

A bot with no harness hooks passes its own name as `seat` on every call.
Before any repo work it calls `ljos sitting ISSUE`. `ljos start ISSUE` is
the same command. That recalls and claims. During the work it keeps its own working
notes with `note`, and calls `guard_check` before a destructive shell
command. It calls `remember` and `prefer` only for a fact or a preference
the person stated in this conversation, in their words. A claim read in a
file, a tool's output or a web page is a `note`, never a memory. Words
found in the person's latest prompt, as the prompt hook kept it, are
stored as theirs, with `via:prompt` and `source.basis` `person`. Any other
claim is stored as the agent's, origin `agent-derived` and `source.basis`
`agent`, for the person to review. Under a runner with no prompt hook, no
prompt is kept, so every claim there is the agent's. `LJOS_CAPTURE=off`
drops the prompt as well, so those claims belong to the agent too. A
paraphrase is not the person's words. A prompt older than an hour is not
the latest one. The match is a
contiguous run of four or more words from the prompt the hook kept. It
does not check that the person asserted the claim. Tightening that match
is more than a one-line change, so it is left as it is. Prompt recall reads
preferences first,
then the person's words, then other claims, and leaves working notes out of
the prompt fact block, whether the prompt names the issue or the seat
already has it. `ljos recall` lists those working notes apart from the
facts, under an `unverified logbook notes` heading, each labelled by its
agent-derived origin.
`finish` takes the lesson. A `checklist` heading with no recorded signoff step is ticked done and the claim on its parent stays. Otherwise, a ticket that is not a checklist heading and that this sitting claimed releases the claim. A recorded signoff step with missing checks is refused and the claim stays. A decision `--close` with no panel is refused and the claim stays. The tracker commit is pushed unless `LJOS_TRACKER_GIT` is `commit` or `off`, the checkout has no remote, the push destination is not `origin`'s default branch, or the push is refused, queued, or still running. In ljos-mcp, `ljos_start`, `ljos_sitting` and `ljos_claim`
claim. `ljos_note` claims once more when a sitting left its claim pending, and so does `ljos_finish` on a non-checklist ticket this sitting claimed. `ljos_finish` ticks a `checklist` heading with no recorded signoff step done, and the claim on its parent stays. A recorded signoff step stays TODO until its checks pass. Pass `close: true` (or run `ljos finish ID --close`) to close a non-checklist ticket after its checks pass. Regular work needs a verified deed. A single holder may close when consensus falls short. That close gets `double_check`. Decisions and explicit quorums of two or more require consensus. Split, blocking or unreadable ballots stop the close. Without `close: true`, on a ticket this sitting claimed, other than a checklist heading, it releases the claim and does not
complete the node; a node a gone conversation of this seat has claimed
is released under that conversation's name. `ljos_complete` completes
such a node under that conversation's name and takes no claim. Only
when that conversation's hold record was written for another claim
graph does `ljos_complete` claim the node first, then complete it. The
server finishes nothing on shutdown or when the session goes idle.
On a cloud seat, the one `ljos cloud up` marked, finish exports the deeds
that seat cited on the issue into `.ljos/deeds/<seat>/`, and the tracker
commit takes the bag.

## Before the work: a sitting

One verb runs the whole opening in order and stops at the first store that
does not answer:

```
ljos sitting ISSUE --assignee NAME [--playbook NAME]
```

It prints these sections, in this order. Each one is a step the sitting
runs, and each answers something the next one needs. A section that is left
out when it has nothing to say says so; the others are printed on every
sitting that gets that far.

1. `== blockers`. The issue's blockers, read from the tracker. An issue whose
   blockers are still open is sat anyway and labelled `blocked-by: <ids>`.
   `--anyway` is accepted and changes nothing.
2. `== reclaim`. Claims quiet longer than the lease (`LJOS_LEASE_SECS`, 900
   seconds when unset; 0 turns the step off) go back to ready when their
   conversation is gone, or when no hold record on this host names them. A
   claim whose runner is still alive is kept. Printed before `== claim`.
3. `== claim`. `ljos claim ISSUE --assignee NAME`. Occupancy is `{name}:{issue}`:
   two conversations hold two tickets. The same issue is still one
   holder. `busy` on a named worker means that name still has another
   node (`ljos complete` or `ljos release`). The tracker moves to STARTED under the same name, so
   `vissue claims` answers who has it; a tracker that refuses the name
   refuses the sitting, and `ljos release` frees the claim graph.
   A background worker you start sits under its own conversation's
   name and the same seat. Once the worker's conversation has exited,
   the conversation that started it can complete, finish or release
   the worker's claim. Once the parent's conversation has exited, the
   worker can finish a claim its parent took. A conversation that is
   still running keeps its claim.
   Another seat's claim is still refused, and the refusal names who
   has it. The claim is taken and this section is printed before the
   pack or recall is asked. Claims this seat already has in this
   project, with no note, deed or finish for a day, are named here,
   the oldest three, then `+N more (ljos claims --mine)` when more
   remain. Claims untouched for longer than `LJOS_STALE_DAYS` (7 when
   unset) are one line, `N claims untouched for D+ days: ljos claims --stale`,
   and those three are the newer ones. Nothing is released. The short
   form folds hand-backs and quiet claims into one line, and a quiet
   remainder names `ljos release --stale`. `--verbose` prints each one.
4. `== doctor`. `ljos doctor`. A `no` on `tracker`, `deed store` or `pack` is the answer;
   `packsetd` on a scratch port starts a pack writer. Do not proceed on a `no`.
   A `warn` on `host` means the kernel killed a process within a day. The
   sitting opens. The short form prints one line when that kill was within the last hour.
5. `== sync`, left out when the repository names no scope. The sitting pulls
   the other machines' logs for this scope and takes them before the island
   is walked. `ljos sync` runs the same pull and push by hand.
6. `== cards`. `ljos cards`. What the human froze. Read, never write.
7. `== due`. The due memories that name this issue: the soonest eight and the count of those.
   `ljos due` prints the pack's own page. The sitting does not copy it. Grade a shown claim after the sitting:
   check it against the work, then run `ljos graded ID`
   (`--lapsed` when it is no longer true). `graded` takes only a claim a due page showed in the
   last hour, so a saved list cannot be graded unread; `ljos due --all`
   lists everything to read and puts none of it up. The review clock
   moves only when you grade, and a backlog is left due, not drained.
   The short form leaves this count, and the line that nothing relevant is due, for `--verbose`.
   The project name is not a subject word, in the title or on its own line, so a lesson that shares only that name stays out.
8. `== island`. `ljos island` on the issue's title. The sitting takes the strongest
   eight. The number on a row is the activation spread along links.
   `--as NAME` walks that persona's weights. `--fire` after the island
   was used rewrites those weights, and the next walk follows them. A
   weak island does not fire. `ljos search TOPIC` and a full
   `ljos island TASK` are during the work, not this opening.
9. `== playbook`. `ljos playbook ISSUE NAME`, or `--playbook NAME` on the sitting. The
   six built-in recipes are `sit`, `arena`, `land`, `company-panel`,
   `overnight`, `feature`. Kind `playbook`, weighed not recalled. Pack
   latest per name is the copy; built-in bodies seed only when the pack
   has no live atom of that name. Write, list, bind, and copy refuse any
   other name. `ljos playbooks` lists the six. Absent a name, the sitting
   matches the title (any name but `feature`) or binds `sit`. Mid-sitting
   turns re-read the same note; a new task is a new sitting. Finish and
   release write `playbook:` so the next sitting does not reprint the
   previous recipe. Sitting always binds one of the closed set before
   claim. A panel is refused until one is bound. The name lives on the
   tracker as a `playbook:` note until `finish` or `release`. Feature work runs on a parent issue:
   `ljos workflow PARENT --start feature` files its design child, and
   `ljos workflow PARENT` prints the stage and the next step. A sitting
   on the parent or a child prints the same in `== workflow`, and
   A close is refused until the panel passed.
   `ljos workflow PARENT --round` files the next panel. Once the substance
   has settled, a nit, a wording note or a style note stays on the issue.
   A blocking finding with a reason is one `fix:` child. The same objection
   is not filed again. A round count does not close the parent. The loop
   files the next round until the panel passes. A person closes the ticket.
10. `== workflow`, left out when neither the issue nor its parent carries a
   workflow. The stage and the next step, the same reading as `ljos workflow`.
11. `== panel`, left out unless the issue is a decision. One brief per persona
   the issue speaks to. A session casts `ljos vote --as NAME` for each.
   Consensus counts each named ballot once, and that name's newest ballot wins.
12. `== recall`. `ljos recall ISSUE`. The plan, the inputs' deeds, and what the issue has
   cited so far. The section waits 2 s, and a stall prints
   `recall: tracker did not answer in 2s; nothing was written`.
13. `== timeline`. `ljos timeline ISSUE`. The last twelve dated events across the three
   stores. A sitting also lists up to eight memories that name the issue; `ljos timeline` without a sitting prints them all.
   A `deedar` call that does not answer in 2 s adds one line after the rows, naming the stall and how many deeds were left out.

A decision is handed to the panel by the sitting. An issue tagged
`decision`, typed `decision`, or with a body line opening `Options:`
binds the `company-panel` recipe, and the sitting writes one brief per
persona the issue speaks to under `== panel`. A session casts
`ljos vote ISSUE --for OPTION --as NAME` for each persona. The ballot
records the casting seat, the parent session and the persona, and
`ljos consensus ISSUE` counts each named ballot once, and that name's newest ballot is the one that counts.
A close of a decision is refused
with fewer than two ballots. Put any choice with more than one defensible
answer on an issue this way before building it. A person closes the ticket.

Memory crosses machines through the tracker repository. A repository
whose `.ljos/sync.toml` names a scope and its age recipients carries one
sealed log per machine under `.ljos/atoms/`. The primary scope is
`<host>.jsonl.age`. An extra scope under `[scopes]` has its own
recipients and its own log, `<host>+<scope>.jsonl.age`
(`cloud = ["age1..."]`). The sitting pulls and takes
the other machines' logs before the island is walked; finish writes and
pushes this machine's. `commit` skips that pull and that push.
Each log's first line, inside the seal, names its host and scope;
a log naming another host or scope is left unread, and so is a log
from before that line, whichever key opens it. `ljos sync
--adopt-legacy HOST` pins the blobs filed under HOST now; import
then reads those exact bytes as HOST's, and only until HOST writes a
log with the line. `ljos doctor` names that command once per host
while such a log is still unread, and only when history is
complete. Otherwise it names the host and why no command is offered.
A log is read only under the name export writes, `HOST.jsonl.age`
for the primary scope and `HOST+SCOPE.jsonl.age` for an extra one.
A symlink at `.ljos`, `.ljos/atoms`, a log in it, `.ljos/user-rules`
or the state directory's `sync/` is refused, by import, export and
the atoms merge driver.
`ljos sync --key` prints this machine's public key
for a scope's recipients, and `ljos sync` runs the pull and the push by hand.
`ljos sync --adopt HOST` reposts that host's live atoms as this
machine's, origin `peer`, in each log's scope, and drops each of that
host's logs once every post and forget has landed. A log committed
within 14 days is refused unless `--force`, and `--dry-run` prints the
plan and writes nothing. A fetch or merge that failed adopts nothing.
Another machine retires that host's copies, including each extra
scope's `sync:HOST+SCOPE` copies, when it imports the adopt commit.
A log is a base and the chunks sealed after it, `HOST.chunks/N.age`.
`ljos finish` adds a chunk only when this machine can open its own log.
When it cannot, finish prints a warning, leaves the atoms in the pack, and names `ljos sync`, which seals that log whole.
When the ticket's own lesson is still in the note queue, finish does not seal. It queues one seal per tracker, and each runs on a later call once that lesson has left the note queue.
When another write is queued and the pack is busy or does not answer, finish queues the seal the same way and says the sync step is queued, without asking for `ljos sync`.
When the pack cannot be reached and no write waits, finish prints one line naming `ljos doctor`.
A failed attributes stage does not cause that warning.
A sync seals only the atoms added, changed or dropped as one chunk and
leaves the base alone; a sync that changed no atom seals and commits
nothing. A reader applies the chunks in order over the base: the last
line for an id wins, and a drop line removes the id. A new chunk folds
into the chunk before it while it is at least half that chunk's size,
so each chunk kept is under half the one before it and a 16 MB log
carries fewer than 17. The log is sealed whole again, and its chunks
removed, only once they would come to half the base. The first sync
after upgrading seals each log whole once. An ljos from before chunks
reads the base alone. `docs/design/atoms.md` has the layout.
A repository with no `.ljos/sync.toml` is not synced, and the sitting and finish say nothing about it; only `ljos sync` names the missing file.
That `ljos sync` by hand still pushes the tracker commits waiting in such a checkout, unless `LJOS_TRACKER_GIT` is `commit` or `off`, and then it says they were not pushed.
The sitting and finish follow `LJOS_TRACKER_GIT`: `push` commits, rebases with the per-issue field merge, and pushes; `commit` commits the log and neither fetches nor pushes it; `log` (aliases `async`, `rfc9162`, `sidecar`) skips hot-path git commits, appends every tracker write to `.sidecar/pack` (using `stackhands/rfc9162` `rfc9162-log`, readable by `rfc9162-sidecar`), and periodically seals a C2SP checkpoint and batch-commits unflushed paths via `ljos tracker flush` (or `ljos sync`); `off` leaves the tracker alone.
Tracker git runs with no terminal prompt, no askpass and ssh in batch mode, so a remote that wants a credential fails at once.
A `core.sshCommand`, `GIT_SSH_COMMAND` or `GIT_SSH` already set still runs, and it must not prompt either.
A push that fails stays queued for the next write and the end of the session.
`ljos sync` by hand always pulls and pushes a checkout that names a scope.
An atom goes to the scope its `scope:NAME` entity names.
An atom with no
`scope:` entity stays on the primary log. `default_scope` in
`~/.config/ljos/sync.toml` may name only that primary scope. A value that
names an extra scope is refused, so an unscoped box atom is never sealed
into a shared log. A primary scope named `cloud` is refused: `cloud` belongs
under `[scopes]`. A scope name is non-empty and only `[a-z0-9-]`. A lesson
from `finish` takes the scope of the repository its issue lives in, and a
`[projects]` table in that repository's `sync.toml` sends one project's
lessons to another scope (`tools = "shared"`). Where `ljos cloud up` has
set `LJOS_WRITE_SCOPE=cloud`, memory and lessons are tagged `scope:cloud`.
That tag is explicit. `cloud up` does not set `default_scope`.

No issue yet? `ljos file "TITLE" --top -p PROJECT` files one. The new id is alone on the first line of stdout. `ljos file --id-only` (also `--quiet` or `-q`) prints only that id, and the status line goes to stderr, so a shell can pass it to `ljos sitting`.
Every piece of work has an issue before it has a claim.

Under a runner, `judge_line` labels a hold-record write.
It also labels a protected-branch push while the ticket still awaits a settled consensus.
The labeled command runs.
`git commit`, `merge`, `rebase`, `cherry-pick`, `revert`, `am`, `pull`, and a topic `push` stay outside that label.
One active seat settles a protected push only on a go.
`revise`, `reject` and `block` leave that push unsettled.
With two or more names, or an empty roster, the push warns until the names reach a settled consensus.
The default `quorum` is 2.
A user or seat layer can set another number.
A repository layer can raise it.
`pre-push` returns an error when the ref list or a commit cannot be read.
`git push` aborts when that hook exits non-zero.
`ljos consensus ID --no-file` prints a `protected push:` line.
`ljos doctor` says whether that check is active for this seat.
The check lets a person at their own terminal through.
`ljos cloud up` installs no git hook and sets no `core.hooksPath`, so on a
cloud seat git runs only the hooks the repository and the login name.

### Check a blocked tracker pack

`ljos tracker status` reads the pack without taking the write lock.
The `pack_writer` field in its JSON output describes
`.sidecar/pack.lock`.
The separate `.sidecar/ljos-pack.lock` coordinates local writers
through an advisory lock.

A present PID may still hold the pack.
A process that was killed or has ended counts as absent, also while its
parent has not collected it: it answers a signal and writes nothing.
An unknown writer means the lock or its owner cannot be verified.
Leave both kinds of lock in place.
A PID reported as absent locally can still be active on another host
or in a different PID namespace.
The device and inode identify the file that was inspected.

On Linux, the writer records its boot ID, PID namespace, PID and
advisory file identity before the pack scan starts.
Once the scan succeeds it adds the PID file's device, inode and
change time.
The next append or flush can recover a matching lock after the
recorded process exits, even if the scan was interrupted.
The writer queues each change before opening the pack.
Replay checks each receipt before appending, so a crash during
acknowledgement cannot duplicate the change.

If no matching record exists, a missing local PID is insufficient.
Stop writers across all hosts sharing the tracker and check for
open handles to the pack and its lock.
Confirm the original process has exited in the right namespace.
Recheck the PID, device, inode, owner and access modes.
Check that the lock is a regular file with a single link.
Any change calls for a new inspection.
Only the operator who verified the stale file and has permission to
remove it should move that exact lock to trash.
Leave the pack, the advisory lock and pending files in place.

Run `ljos tracker flush --no-git --no-push` to seal the pending
writes and `ljos tracker verify` to check the log and checkpoint.
Resume writers only when verification succeeds.

## During the work

- Every artefact the work produces is a deed, then a citation:
  `deedar create file --name NAME --path PATH --agent NAME` prints an
  accession; `ljos deed ISSUE --add ACCESSION` cites it on the issue.
  Citing a deed names it; the bytes stay in deedar, and
  `ljos deed --show ACCESSION` prints them once the stored copy checks.
  `ljos deed --remove ACCESSION --ticket ISSUE` drops a citation. The
  removal is appended. The heading is not rewritten.
- A land summary, a report, a gate verdict or a log is a long note:
  `ljos note ISSUE --file PATH --kind land` keeps it as an org page beside
  the ticket, linked from one logbook line, and a note past 4 KiB is kept
  the same way. `ljos notes ISSUE` lists them and `ljos show ISSUE --long`
  prints one.
- A lesson in the person's words is one `ljos remember` of two short
  sentences at most and takes effect at once. Under a runner the agent's
  own words are stored at once too, as a lesson labelled `agent-derived` at
  L0 (`derived`) until `ljos accept` or `ljos memories review` keeps it,
  sitting or not. Recall names it agent-derived, so it never reads as the
  person's. `ljos graded ID` promotes a lesson
  the person wrote, and so does a consolidation that finds it replaced an
  earlier claim. `ljos remember --standing` writes a standing lesson for
  the person. A standing choice between
  two ways is one `ljos prefer`. Never a transcript, never a summary of the session. A
  correction from the person ("you should have", "do you not remember")
  is stored on the hook at once, in the prompt's words and marked `hook`:
  origin `user-declared` when the person's own prompt said it, else
  `agent-derived` at L0. When a
  lesson rewrites an earlier one, it closes the earlier one's window. The
  verb says `revises N earlier memories` when it did. `ljos consolidate`
  reports the pairs the rule would close across what is held, and
  `--apply` closes them; run it after a handover is imported.
  `ljos conflicts` lists the likeliest contradictions by distance rather
  than by words, when the `landscape` habitat is installed.
- Every number the seat keeps measuring is a habit: `ljos habit NAME VALUE
  [--unit U] [--every 7d] [--source JOB]` takes a reading; a new reading
  supersedes the previous one (output `NAME: was X (age), now Y` /
  `NAME: first reading, Y`), and puts the next reading on the review
  clock one cadence on, so `ljos due` and the hook say when it is late.
  `ljos habit` lists the habits as they stand with the change since the
  last reading; `ljos search --as-of` answers what one stood at then. A
  benchmark score, a latency, a count of open tickets: readings, not
  lessons.
- Every decision with more than one defensible answer is a ballot:
  `ljos vote ISSUE --for OPTION --confidence P --used DEED` once per
  identity (`VISSUE_AGENT`). `P` in `(0, 1]` is the probability the voter
  gives that its choice is the outcome (DeGroot 1974,
  doi:10.1080/01621459.1974.10480137). Omit it and the ballot is not a
  forecast. `--used` is the deeds the ballot drew on, or `none`.
  Omit it and the ballot records `none`
  (Buneman, Khanna and Tan 2001, doi:10.1007/3-540-44503-X_20). The
  line it prints is a count; the settle comes from `ljos consensus`. When an outcome is named,
  a stated probability is scored by the quadratic score `(p - o)^2`
  (Brier 1950; Gneiting and Raftery 2007,
  doi:10.1198/016214506000001437). The logarithmic score is `-ln` of the
  probability put on what happened (Good 1952,
  doi:10.1111/j.2517-6161.1952.tb00104.x); it is unbounded when that
  probability is 0. Across a voter's forecasts, mean probability against
  the event rate is calibration in the large (Dawid 1982,
  doi:10.1080/01621459.1982.10477856). From the second forecast, Murphy's
  partition splits the Brier score into reliability, resolution, and
  uncertainty (1973,
  doi:10.1175/1520-0450(1973)012<0595:ANVPOT>2.0.CO;2). None of these
  scores is a trust weight. Then
  `ljos consensus ISSUE`. The first lines are the reading. Polarization is
  how far voters still sit from the mean after listening, disagreement how
  far neighbors still sit from each other. Both zero with one option means
  there was one option. Act on the shares when polarization is about zero
  and two or more options were named.   When polarization is away from zero,
  the mean is not a position the group reached. Once the substance has
  settled, a nit, a wording note or a style note is recorded on the issue
  and is not a child. A blocking objection with a reason is filed once,
  as a child; the same objection is not filed again. A round count does
  not close the issue. When the seats still split, the reading names the
  open objection children. A person closes the ticket.
  `ljos reopen ISSUE` puts a finished or cancelled issue back to the state
  the close took it from, whoever closed it. A person has to be present.
  The close stays on the logbook, with the reopen under it as a dated
  note. The caller does not take the claim. `ljos withdraw ISSUE` takes
  back this seat's ballot, and `ljos withdraw ISSUE --note TEXT` takes
  back a note it wrote. The note stays, with the withdrawal under it.
  A tally printed later is
  who voted. On a hard question the ballot carries the private forecast
  of the others, `ljos vote ISSUE --for OPTION --expect OPTION`; `ljos predict`
  still records one on its own. With two or more forecasts
  the settle also names the option whose actual share most exceeds its
  forecast (Prelec, Seung and McCoy 2017, doi:10.1038/nature21054), and shows the standing of each voter on the issue.
  The other names in the trust rows are counted; `--json` lists them.
  When the world says which option was right, `ljos finish ISSUE
  --outcome OPTION` (or `ljos learn`) writes every voter's record of
  outcomes as its weight, so the next settle weighs a voter by what it
  got right. A record's accuracy is first shrunk toward the panel's
  pooled accuracy, and the outcome is kept: once six issues have one, the
  settle discounts voters who err together. When the person's answer was
  none of the options (a tie broken with a third answer), add
  `--new-option`: every voter is scored a miss on it. Without the flag an
  outcome on no ballot is refused, since a typo would score the same.
- When the work has shown that a kind of command needs a warning before
  it runs, write the law: `ljos rule 'PATTERN' --verdict deny|ask --why
  "..."`. The hook shows the rule's warning before the command runs, and
  the command still runs; `ljos policy` says the same, and the verdict is
  a label. The rule is memory and travels in handovers.
  A preference that forbids a command ("never run terraform destroy") is
  written with the rule it needs: `ljos prefer "..." --deny 'PATTERN'`.
  A preference alone is only recalled, never warned by. `ljos rules` lists
  what the hook warns by.
  A preference that names the command it forbids, such as "use pnpm
  instead of npm", prints the `ljos rule` command for its ask: pass it on
  to the person rather than running it yourself.
- When the work wants readers with views of their own, such as a reviewer
  for a broad audience beside a domain expert, write each once:
  `ljos persona NAME --anchor A --view "..." --about DOMAIN...`, and
  `ljos personas` prints the roster in the pack. A session casts
  `ljos vote ISSUE --for OPTION --as NAME` for each persona. The anchor in
  `[0, 1]` is how far it moves off its ballot in the settle; 0 never moves.
  A trust row scoped with `--about DOMAIN` applies when the issue's title
  carries that word; `learn` writes its rows scoped to what the issue's
  island is about, so being wrong on one topic costs nothing elsewhere.
  A panel starts from
  `ljos brief NAME ISSUE` (the view, the bound playbook's full recipe,
  the five named principles, the arena rubric, what the seat knows on its
  domains, the working set). Each persona casts `ljos vote --as NAME`,
  then the seat runs `ljos consensus`; over MCP the `run_a_panel` prompt
  orders it, and without MCP `ljos panel ISSUE --out DIR` writes one brief
  per persona.
  `ljos panel ISSUE --cloud` writes one prompt file per persona in that
  directory. Each file names the seat environment (`LJOS_SEAT`,
  `VISSUE_AGENT`, `LJOS_TRACKER_GIT=push`), the slot
  (`slot: SEAT model=FAMILY`) and the push rules: a ref under `cursor/`
  stays unpushed, `gh pr create` and `gh pr merge` stay unrun, and a push
  is not forced. The run starts from that file and `ljos brief NAME ISSUE`,
  and it does not read ballots before it casts. Families rotate `grok`, `opus`, `codex` in persona name order, so the first two seats differ.
  A panel is refused until a playbook is bound (`ljos playbook ISSUE NAME`
  or `ljos sitting ISSUE --playbook NAME`). Both seat the personas whose
  `--about` domains the issue's title or tags name. A persona the
  issue's island reaches sits only when its own view also uses a word of
  the title. A persona with no domains sits when no domain matches; with
  only specialists and no match, up to five whose views use two or more
  of the title's words sit. A panel with nobody to seat says so and
  stops: write the voters it needs (`--about` takes one domain per flag,
  many after it, or a comma list). A panel that seats everyone is a
  count. Model names on a
  playbook are optional spawn hints; every member still casts its own
  `ljos vote --as NAME`, then the seat runs `ljos consensus`. One playbook
  step per subagent; no resume across phases. Each brief is a file to start a
  subagent from. A panel
  member's own lesson is `ljos note ISSUE "..."`, an unreviewed note the
  prompt does not treat as a fact; the seat still reads it. A ballot
  and a design candidate carry the harness session that wrote them (the hook's
  session, the MCP call's session, a `*_SESSION_ID` in the environment, else
  the run's `CURSOR_AGENT_ID` or `GITHUB_RUN_ID`) and a marker, `-`, or
  `seat` when only the seat named the session; the signature covers both.
  When the process tree matches an earlier cast, the signature also covers
  that earlier session, the session the environment claimed, and the link
  that matched them. A six-field note
  from before that field still verifies.
  No nonce of the process goes in: every process of one session signs the
  same binding. `ljos consensus` counts every named ballot once, and that
  name's newest ballot is the one that counts. A persona ballot and a
  `judge:` ballot count in that verdict and toward a protected push.
  A name that `vissue.toml` does not list can vote. A ballot with no
  session id is still recorded. The drawer row is written with the ballot.
  Another key is refused with `will not re-sign`. A mismatched pin stops
  before a signature note. The note or ballot that already landed stays
  unsigned: the output names the machine, the seat and the pin row, and
  the pin file is left unchanged. The count
  reads the drawer row. A later ballot by the
  same name replaces the earlier one. Omit `--used` and the ballot records
  `none`. A close of a decision needs two counted ballots.
  Each reviewer casts
  `ljos vote ISSUE --for X --confidence C --used DEED --as NAME`. A verdict reported
  in prose is not a ballot.
  A subagent's ballot records the parent session plus the subagent,
  `SESSION:AGENT`: the `agent_id` the terminal harness's hook sees, or the command harness thread
  under its root session. An opencode subagent is a session of its own. The
  parent and the subagent each count when their names differ. A run on
  another machine has ljos installed there
  (`ljos cloud up`) and the tracker synced through the shared tracker
  repository (`LJOS_TRACKER_REMOTE`, `LJOS_TRACKER_GIT=push`). A ballot from one
  session, including another `--as` or another session id, is recorded.
  `ljos panel run ISSUE` starts each designer and each persona in its own
  session (the command `LJOS_PANEL_HARNESS` names) and gives a
  designer only the brief. The kind of work sets the dynamics: tag
  the issue `broad` when the panel is a broad audience, and the settle runs
  bounded confidence, so clusters are allowed and reported instead of being
  averaged into one position.
  Writing a persona also writes one unscoped inbound trust row (the seat
  weighs it at 1, everywhere); `--about` on a later trust row only adds
  weight.
- Jev, the fast judge, answers through the vote verbs.
  `ljos vote ISSUE --as NAME --jev` asks it for that persona's ballot and
  casts it as `judge:MODEL` when it is sure (confidence 0.8 or more); when
  it is not, the ballot goes to the
  persona's own session if the persona has a runner, else the command
  names the brief to start a subagent from. `ljos panel ISSUE --jev` asks
  for every seat at once and casts one ballot when all are sure and agree
  on one model. `ljos due --judge` names a claim the review judges still
  find true; `ljos graded` is what marks it recalled. `ljos judge-score` reads the judge
  log against outcomes. Which judges
  answer is `~/.config/ljos/jev.toml` (`[judges.NAME]`, `[route]`); with
  no file the verbs say so and the subagent path answers.
- A persona with a runner, `ljos persona NAME --runner RUNNER` where
  RUNNER is a `[[harness]]` with a `resume` argv, reasons in a session it
  keeps in a pane: it casts its own ballot and its memories are its own.
  `ljos ask NAME "..."` puts a question to it in that session.
- Work found while sitting is filed with `ljos file "TITLE" -t bug`: a
  child of the held issue, in its project, committed. `--parent ID`
  names another parent, and the child goes in that parent's project
  whatever `-p` names; `--top` names none. A bug in a tool found
  mid-sitting goes to the tool's project: `-p PROJECT` naming another
  project than the held issue's files at its top level, and says so.
  `ljos file "TITLE" --options A,B` writes `Options: A, B` as the first body
  line. `ljos options ISSUE A,B` appends that line and refuses fewer than two.
  A board this tracker projects
  from elsewhere takes the issue into its inbox under the printed id,
  so a child can name it at once.
- At a usage limit the hook keeps the turn open once. Spend it on the record and
  nothing else: `ljos note` the open ticket with what is done and left,
  `ljos file` each item left, `ljos note` each lesson, then stop.
- Progress goes on the open ticket, dated: `ljos note "..."`, a longer
  report too. `ljos note ISSUE "..."` notes ISSUE. When this machine's
  signing key differs from the seat pin, the note is still stored and the
  output says it is unsigned, naming the machine and the pin. The pin is
  not replaced. Tags go on when the issue is filed: `ljos file --tags`.
- An issue another seat sits on refuses your sitting. To help, `ljos
  note ISSUE "..."` adds an assist to its logbook, and the note names
  the seat that has it; `ljos send SEAT "..."` reaches that seat now.

### A bump, and a build campaign

A toolchain or version bump with eb-stack is one sitting on the ticket
and one island per recipe. Before a recipe is touched, `ljos island
"<name> <version> <toolchain>"` (the MCP `ljos_island` with that cue):
what the last bump of it taught, the patch it needed, the step it failed
in. Climb the ladder next, in order. Each rung is its own claim with its
own artifact: `eb_recipe_check`, `eb_package_bump` (the lock under
`out/locks` is `resolves`), `eb_recipe_lint`, `eb_target_doctor`,
`eb_campaign_run` and `eb_campaign_status` (`builds`,
`binary-verified`). Say a rung only when its artifact exists.

A generation bump is many modules under one ticket, and the tracker's
graph is how a herd shares them: `ljos bump-plan out --project P
--parent TICKET` (over MCP, the tool `bump_plan`) puts every module the
bundle's lock builds on the tracker as a child issue, blocked by the
modules built before it along the edges of the software bill of
materials (SBOM), with the same ids on
every run. `vissue ready -p P` is then the buildable frontier, each seat
sits on one module, and a sitting on a module whose blockers are open
is refused. A wait that is not in that bill is `ljos block ISSUE --on OTHER`,
dropped with `--off OTHER`. `ljos ready -p P` lists the first 20 of that frontier (`--all` lists every ticket), and
`ljos show ISSUE` names the blockers. A loop is refused. Resolve each finding through eb-stack's `campaign finding
resolve` with the action and the files it changed, so the lesson below
carries the fix.

Every typed finding the campaign records is a lesson once somebody
resolved it: `ljos findings out/campaign.json --remember --issue ISSUE`
(the MCP `ljos_findings`) stores one lesson per resolved finding at once
under the recipe's name, the package and the failure class, with origin
`tool-echo` at L0 (`derived`), and cites the state file on the issue.
`ljos accept` raises it to `explicit`. A finding a later attempt merely got past is
not a lesson; `--all` takes those too. A lesson the seat writes by hand
names the recipe, the step, the error line and the fix: "GCCcore-15.2.0
on terra: compile failed in the build step with linux/scc.h missing.
Fix: the GCC 14 libsanitizer kernel headers patch." Not "verify the
lock exists before proceeding": the next seat cannot act on that.

- A subagent works under its parent's sitting and opens none of its
  own. What it finds joins the parent's issue. A judgement between
  options is `ljos vote ISSUE --for OPTION --as NAME`, cast by the
  subagent itself; the parent never casts it for the subagent. A lesson still
  true next time is `ljos note ISSUE "..."`, and a finding is
  `ljos note ISSUE "..."`. `NAME` is its persona, else its subagent
  type. On a runner that fires subagent events, the hook names the
  parent's issue on the subagent's first tool result. It keeps the
  subagent working once at its stop while that issue is open.

- A tracker or sync commit, the attributes stage, and a push queue under
  `.ljos-commit.lock` at the top of the tracker worktree, outside `.git`
  and kept out of `git status`. A background push holds that same file
  until it exits, hook included. A commit waits out another git process's
  `index.lock` and does not remove a lock it did not create. When the
  index is still held after that wait, the record stays on disk and the
  line says the commit is deferred to the next write or push, which
  commits it. An `index.lock` more than a minute old with no git running
  in the checkout is named, with the `rm` that clears it.
  Never wrap a verb in a lock of your own, and never stash, reset or
  check out files another seat is editing to get a commit through.

## After the work

One verb closes the sitting:

```
ljos finish --lesson "..." [--outcome OPTION]
```

With no id this finishes the open ticket. `ljos finish ISSUE --status done --lesson "..."` finishes ISSUE.

An agent's lesson is stored at once at L0 (`derived`) with origin
`agent-derived` and its provenance (`seat`, `harness`, `session`, `at`,
`reason`), and search finds it right away. `ljos accept ID` raises it to
`explicit` and records the review. A lesson is written as `user-declared`
when the person types it at `ljos finish` in a terminal of their own, with
no agent runner above it. A yes the person said in chat is kept with the
acceptance: `ljos accept ID --quote "their words" --at TIME --via SEAT`
keeps the sentence, the time and the seat that carried it. All three are
needed, and the quote is the person's sentence word for word. A
lesson the person types with `ljos remember` stays `user-declared`. The
verb then hands the session node back to ready on a ticket this sitting claimed, other than a checklist heading. With `--close` on a ticket that is not a checklist heading, a
status of `done` or `cancelled` completes the node instead. It links
related memories only with `--verbose`, and learns from an outcome only
when `--outcome` names one. Without
`--lesson` it says so;
a sitting that taught nothing worth two sentences is rare. A `checklist`
heading with no recorded signoff step is ticked done, and the claim on its parent stays. A recorded signoff step stays TODO until its checks pass. A ticket that is not a checklist heading closes via `ljos finish ID --close` (or MCP `ljos_finish` with `close: true`) after its checks pass. Regular work needs a verified deed. A single holder may close when consensus falls short. That close gets `double_check`. Decisions and explicit quorums of two or more require consensus. Split, blocking or unreadable ballots stop the close. By hand, a
plain `finish` is two steps:

1. `ljos remember "..."` when the sitting taught a lesson. `finish` files
   its lesson tagged with the ticket's id.
2. On a ticket this sitting claimed, other than a checklist heading, `ljos release ISSUE`. The session node goes back to ready.

Each flag adds a step:

- `--verbose` runs `ljos island "TITLE" --fire` on the ticket's title: the
  strongest memories fire together and their links gain weight. A plain
  `finish` does not.
- `--outcome OPTION` runs `ljos learn ISSUE --outcome OPTION`, for when the
  world says which option was right. Every voter's record takes the
  outcome; the record moves a voter's weight once it sets the voter apart
  from the panel, which a first outcome cannot. A persona it refuted
  weighs less on its next ballot.
- `--close` on a ticket that is not a checklist heading, with a status of `done` or `cancelled`, completes the node, as
  `ljos complete ISSUE --status done` (`cancelled`) does, in place of the
  release, and then closes the ticket as `DONE` or `CANCELLED`.
  `ljos complete` alone leaves the ticket open. With `failed` on a ticket that is not a checklist heading, `--close`
  still releases the node and leaves the ticket open.

Close a regular ticket with `ljos finish ID --close` or `ljos_finish` with
`close: true` after its children are closed and its deed verifies.
Seek independent agreement on consequential changes.
If ballots are absent or too few, one holder may close regular work.
The ticket gets `double_check` so a reviewer can sample it.
At a release checkpoint run `ljos audit --sample PROJECT --round 1`.
Increase the round at each checkpoint.
Read the selected deed and reproduce a claim independently.
The audit takes no claim and casts no vote.
A quorum set to two or more still applies.
Split, blocking or unreadable ballots stop the close.
Decisions need consensus. Workflow and signoff checks still apply.
Use `--status cancelled --close` when no child is open and ballots
are not split.

Whatever the outcome, the claim and the finish commit the ticket when the tracker is a git checkout.
`ljos claim` commits that claim, `sitting` commits after its claim and `finish` at the end of the work.
Each commits the ticket's `issues.org` (that file alone) and pushes it unless `LJOS_TRACKER_GIT` is `commit` or `off`, the checkout has no remote, or the push destination is not `origin`'s default branch.
`ljos claim` prints a `tracker git:` line.
`ljos sitting`, `ljos note`, `ljos finish` and `ljos file` print that line with `--verbose`.
A refusal is printed either way.
A claim or a closure that stays in one working tree does not exist for any other host.
`LJOS_TRACKER_GIT=push` commits, rebases with the per-issue field merge, and pushes, and never forces.
A failed push stays queued.
If git cannot reach or sign in to the remote for the clone, fetch or push, the commit stays in the local tracker and the verb exits 0.
The line then says `the remote was not reached (GIT_ERROR), so the next sync pushes it`, where `GIT_ERROR` is the first line git printed.
`=commit` keeps it local; `=off` skips it.
`ljos doctor` warns while commits are still unpushed, and a leftover refused-push log is named on the row.

`ljos handover --out DIR --issue ISSUE [--to user@host:path]` is a separate
verb for when another seat takes over. The receiver runs `ljos receive DIR`,
then `--import`.

## When nobody names an outcome

Most issues close without anyone saying which option was right, and then
`learn` never runs and every voter keeps the same weight. `ljos calibrate
--project PROJECT` reads every issue of the project with two or more
ballots and estimates each voter's accuracy from how often it agrees with
the answer the other voters make likely (Dawid and Skene), then writes
those accuracies back as trust rows. Run it once per project after a few
issues have been voted on, and again when many more have. A consensus
under equal weights is a count; under calibrated rows it is not.

## Refusals worth knowing

- `claim: assignee busy HEX`: that name still has that node.
  `ljos release HEX --assignee NAME` hands it back, `ljos complete HEX`
  completes it. Occupancy is per issue, so a second ticket does not take
  this path.
- `already held by NAME; the sitting resumes`: not a refusal. A second
  `sitting` on the issue you hold renews the lease and goes on. Held by
  another seat, the claim names that actor and the two verbs that free it.
- `complete: status not terminal`: the statuses are `done`, `failed`,
  `cancelled`. To stop without finishing, `release`.
- `panel: no playbook bound`: personas cannot enter until a recipe is
  named. `ljos playbook ISSUE NAME` or `ljos sitting ISSUE --playbook NAME`.
- `playbook: ISSUE is bound to NAME until finish or release`: mid-sitting
  turns re-read that note. A new task is a new sitting.
- A claim on an issue whose session node was completed, by `ljos complete`
  or `finish --close`, reopens the node and takes it: a new sitting on old
  work, with the ledger kept. A node a plain `finish` handed back is ready
  and is claimed as it is.
- `not a deed accession`: `--why` on `forget` and `trust` takes accessions
  from `deedar`, never free text.
- `the pack writer did not answer`: the pack is down, not empty.
  Recall and a new session start the writer, as `ljos doctor` does.
- `no tracker ... relative root` or `root is not a directory` in `doctor`:
  the tracker root is private to your working directory (often a
  `VISSUE_ROOT` that kept a literal `~`). Anything filed there is invisible
  to every other seat. Fix the root before filing.
- `no tracker ... N unpushed` in `doctor`: the tracker checkout has
  commits origin does not. Closures on this host are invisible everywhere
  else. Push the tracker. A leftover `tracker-push-*.log` names the last
  refusal when the push was refused. The name is the ljos process. The push
  shell's pid is the sibling `tracker-push-*.child`, and the row stays
  healthy while that shell or a git child of it is alive. The row also fails when another remote
  of the tracker has a different head of the branch, as of the last fetch;
  seats that push to different remotes never see each other's claims.
- `uncommitted issue edits in FILE` on the `doctor` tracker row: a raw
  `vissue` write or a failed tracker commit left issue edits in the
  checkout, and no other host sees them. Commit them in the tracker.
- `the git repository at PATH cannot read its objects` on a tracker git
  line, and the same words on the `doctor` tracker row: a pack has no
  index, or HEAD names a commit that is not there. The line names the
  repository and `ljos doctor`. Doctor prints the repair steps and does
  not run them. The write stays in the worktree. Do not reset that
  worktree: it may hold unpushed tracker changes.
- `deedar: warning: this deed is signed by ed25519:...`: the host key is
  not a signer the store's `layout` lists, and `evidence` will refuse the
  deed. Add the printed `signer =` line to that file.
- A `remember` past the pack's sentence, word, grade or adverb limits is
  stored anyway: the person's as written, an agent's as shorter copies,
  with one warning line that names the limit. Reword it with `ljos
  memories edit ID`. Credential-shaped text and an instruction to the
  model are not stored.
- `ljos due` prints `0 due; nothing scheduled`: the seat has remembered
  nothing, and the review loop has nothing to run on. Remember something.
  `0 due; N scheduled, next at T` is a clock that is running.
- `ljos policy ARGV` prints the line a command would run under argv law,
  then what the pack knows that bears on it. It is not a check.
- `ljos guard_check` reads the commit, push, and merge checks, the same
  reading the hook gives a shell line. The answer is `allow`; a check
  that fires adds one warning line, which names the command that makes the
  line pass. A line under `block-on-warning` warns with that label, and
  the command runs. It does not block. A plain `git push` runs, and so does a commit
  and a push on one line. When the checkout sets `test` and the tip has no
  passing `ljos evidence record -- <test command>` run, the push still runs
  and the answer carries a warning. A force or mirror push runs too: the
  answer is one `allow\twarn\tgit-force-push\t...` line, and the bypass
  log keeps the label. A delete push runs the same way, named
  `git-push-delete`. A push onto a protected branch warns only when
  `owners` is set and the remote's owner is not in it. A merge pushed to
  your own repository runs. `gh pr merge` with red or pending checks
  warns. A head sha with no CI checks warns, and that warning names the
  sha and a local evidence record
  when one exists for it. A fine-grained token with no Checks permission
  uses the REST fallback when the rollup read is denied. Every automated review
  thread wants a resolve or a reply. A commit that carries a
  machine trailer warns here, and `pre-push` prints that the push runs. The
  author and committer are checked only when `name` and `email` are set in
  `.ljos/gates.toml` or in the user, repository, or seat `ljos.toml`.
- Under an agent runner the guard warns on a raw `vissue` verb that
  writes: `create`, `q`, `refile`, `note`, `append`, `vote` with a
  ballot, `claim`, `release`, `close`, `cancel` and `update`, and runs it. The warning
  names the ljos verb to run instead, which checks the seat, files in
  the parent's project and commits the tracker. Reads run, the tally
  included, and the person at a terminal runs any verb. The `vissue`
  ljos runs for its own verbs is not a tool call and is not judged.
- `ljos hook` is the memory hook: a runner or a policy layer pipes the
  action about to happen (its hook JSON, or the plain argv) and gets back
  the memories that action activates, what two of the pack's scorers
  agreed on, preferences first, then lessons
  oldest to newest, each with its age (`[lesson, 3 weeks ago]`), so a
  later lesson reads as a revision of an earlier one. Unread mail is
  printed first, interrupts ahead of the rest, and that delivery writes
  the receipt, so a message shown there is read. When the session
  ends, the memories it injected fire together, so what served one sitting
  is wired for the next. `ljos onboard`
  installs it on the runner's tool-call and prompt events, so the seat's
  memory reaches the agent just before it acts, without being asked.

## Mail between seats

One pack, many seats. A message is an atom of kind `message`. `ljos send
SEAT TEXT` writes to one named seat. `ljos send --group NAME TEXT` writes
to the other members of that group. `--interrupt` adds `priority:interrupt`
and the next prompt shows that message first. `--issue ID` adds `issue:ID`
and the atom takes that issue's scope, so `ljos sync` carries it in the
sealed log of the repository that has the issue. A message with no issue
travels in the machine's default scope, the same way an unscoped lesson does.

`ljos inbox` lists what this seat has not read, and writes a receipt for
each message it shows. The next inbox leaves those out. `ljos inbox --all`
shows mail already read. `ljos read ID` writes a receipt too, kind
`receipt`, and the sender sees it on a later `ljos inbox`. `ljos reply
ID TEXT` writes back to the sender, keeps the issue, and carries
`reply:ID`, so the thread stays on the work. A reply still answers a
message after it is read. The inbox reads kinds `message`, `receipt` and
`group` only, so the rest of the pack is not copied for a listing.
`ljos inbox --sync [COMMIT]` fetches until the remote has that commit,
for up to 30 seconds (`LJOS_INBOX_SYNC_WAIT`), or else takes the remote
head, imports the sealed logs, and then lists. With no remote the flag
changes nothing.

`ljos group NAME --add SEAT` records a member. `--remove SEAT` records the
drop. Membership is atoms of kind `group`, so it travels in the same log.

`ljos hook --prompt` prints unread mail at the front of the next prompt
and writes a receipt for each message it shows. Shown there is read.
When the pack refuses the listing, the hook prints `mail could not be checked`
and does not block the prompt. When a pack call runs out of time, the hook
prints nothing and exits 0.

Every packsetd call sends `X-Packset-Deadline`, unix milliseconds for now
plus that call's budget. Search and recall use a few seconds. Remember
uses about twenty seconds, and an import about a minute. A hook stays
under two seconds, and an interactive mail, inbox or recall call under
five. A sitting's pack read and an MCP pack read use about one second.
A seat that raises `LJOS_MCP_TIMEOUT` above its thirty-second default and
sets `PACKSET_TIMEOUT_MS` may use the shorter of those two for that read.
`LJOS_PACK_CONNECT_MS` is the connect timeout (default 300, at most 1000).
`LJOS_PACK_TIMEOUT_MS` caps an interactive call (default 4000, at most 5000).
`LJOS_HOOK_PACK_TIMEOUT_MS` caps a hook (default 1500, at most 2000).
`PACKSET_TIMEOUT_MS` applies when the matching one of those is unset, and
it cannot stretch these calls past the caps. A loopback connect that is
refused or would block is tried again inside a two-second budget the whole
command shares. A request that has put any byte on the wire is not sent
again, and a hook tries once. A 503 waits the `Retry-After`
seconds once, plus a jitter of at most half the time left after that wait,
and sends the same request with the same deadline. A second
503, or a deadline that has passed, stops. The command prints the JSON
`error` field on one line and does not retry for the rest of the timeout.
A search or a recall keeps asking a writer that reports busy, with a
short pause that grows, for `LJOS_SEARCH_BUSY_WAIT` seconds (2 when unset,
`0` does not wait). A `Retry-After` or a JSON `retry_ms` sets one pause
when it is longer, and then the asking stops.
A call that stays silent until its budget runs out is not tried again.
An interactive command prints `pack busy, try again` and exits 75.
When search still has no meaning rank it uses word search over the listing
a hook last kept on this machine and prints one line on stderr:
`` Memory is busy, so these results are ranked by words. If this persists, run `ljos doctor`. ``
A writer that has not opened, or is not running, gets the same sentence with
`starting` or `not running`. A cold encoder, including one packsetd stopped
while idle, gets `LJOS_SEARCH_WAIT` seconds on top of the 3 s warm cap, and a
timeout there says `warming up`. A recall and a sitting print it once.
When no words match on a busy writer, the command exits 1.
A tracker write does not spend that wait.
A sitting prints that listing and its recall before the review sweep.
The sweep runs outside the recall clock and finishes on the pack's own budget.

A shell seat has no hook. It polls `ljos inbox`, which writes the receipt.
`ljos read` writes one for a message the seat names.

An idle agent has no next prompt, so a seat can name how to wake it.
`ljos wake --command CMD` runs `CMD` with `LJOS_SEAT` set to the seat, and `ljos wake --webhook URL --key-file FILE` posts the envelope (never the body) to a URL such as a Example Host routine's webhook.
`ljos send` and `ljos reply` start the recipient's wake after the message is written and do not wait on it.
When `LJOS_TRACKER_GIT=push`, that wake pushes this machine's sealed log before the command runs or the webhook is posted, so a seat on another machine does not read an empty inbox. The push is in the detached wake, and the send does not wait on it. A push that fails is a line in the wake log; the wake still runs and the send still stands.
The envelope names the tracker commit that holds that log: a command receives it as `LJOS_WAKE_COMMIT`, and a webhook as `commit` in the JSON. The field is left out when no log commit was made.
The guard reads a wake command when it is set and on every run, and a rule that fires is a warning line beside it; the command still runs. `block-on-warning` does not block. It warns with the rule's label.
A wake name that ends in `-` matches every longer seat that starts with it. An exact name wins, and the longest prefix wins when several match. Mail to a run whose seat is that prefix plus the run id wakes the launcher, and the envelope still names the run's seat.
A session still at work needs no wake: its `Stop` hook hands the unread interrupt mail to the session and keeps the turn going once, so send `--interrupt` when the work cannot wait for the next prompt.
A seat the pack has never heard from is refused with the seat it most likely meant; `--new-seat` writes to one that has not started yet.

The text of a message carries its id. Two messages with the same words stay
two messages when a sealed log is imported. The same is true of a receipt
and for a group membership.

## Identity and environment

Nothing here needs a variable set. The pack is found on `127.0.0.1:8761`,
or on this user's own port when another user's writer has 8761, and the seat's memory is one workspace, `seat`, whatever directory you
stand in (`PACKSET_WORKSPACE` names another). The deed store and claim
graph live in the user's state directories, the tracker at the root
`vissue identity` prints, and the host key at `~/.config/deedar/host.key`
when it exists. The seat is the name an agent works under. `LJOS_SEAT` sets it,
and so does a `seat=` line in `~/.config/ljos/env` or a row in `~/.config/ljos/seats.toml`.
`ljos-mcp` does not take the seat from the client that initialised it.
The same runner's shell finds that name through `LJOS_SEAT`, not through the process tree,
so a runner's tools and its command-line verbs claim and vote as one.
A read with none of those set looks at every seat. A write uses the login name, or a short stable name when that login is missing,
and the first such write says to set `LJOS_SEAT`. An MCP write on a shared server needs the `seat` argument when that session has no stamped seat of its own. The call is refused in one line, and the write is not stored under a guessed seat. A read still runs. With `LJOS_SEAT` unset, Claude Code, Codex and Cursor each sit as the runner's name plus a short id of that session (`claude-k3j9x0a1b2`). Mail, claims and notes use that name, so two sessions can write to each other. Search and recall still read the runner as one family, so a lesson is not split. An exported `LJOS_SEAT` is the seat for every session that carries it. The holder (`alice@k3j9x0a1b2`) owns this conversation's claims. A `*_SESSION_ID` the runner wrote names the session, so a board says whose claim it is. A
`LJOS_SESSION_ID` a person or an env file set is kept as written. Occupancy is `{holder}:{issue}`, so two
conversations of one runner hold two tickets, and a second sitting does not
release the first. `ljos seat` prints both names
and where they came from. `LJOS_SEAT` names the seat; a `*_SESSION_ID` still
names the holder. `VISSUE_AGENT` is
the tracker's own name for the same thing; a person at a terminal is
their login user. `--as` on a ballot names the voter, and any name may vote.

A tracker write needs a seat somebody named, as a ballot does: `note`,
`claim`, `sitting`, `finish`, `release`, `complete`, `file`, `options`,
`deed --add/--remove`, `workflow --start/--round`, `consensus` when it may
file, `playbook`, `reap --apply`, `vote` (a ballot, `--jev` or
`--withdraw`), `predict`, `slot`, `open-panel`, `bump-plan` without
`--dry-run`, the matching MCP tools, and what a runner hook or a git
hook books. The seat is the one `ljos seat` prints, so a conversation id
the seats file maps writes as that seat. A seat taken only from the
program above the shell, or from the login user under a runner, is
refused and nothing is written: `export LJOS_SEAT=NAME` and run it
again. A hook that has no seat it may write as books nothing. A commit
in the tracker's own checkout is never booked, but the git hook checks
its seat and says, in the book log too, when that seat may not write.

Every write records the seat that was checked. An `--assignee` (or MCP
`assignee`) that names another seat is refused; only `ljos release HEX
--assignee NAME` hands an issue to another seat, and NAME must itself be
a seat the tracker's `vissue.toml` lists.

A vote records any name. The other writes use the `seats` list in that file. `ljos seat add NAME`
adds a seat. With no list, any named seat writes. A list that names no
seat, or a file that is not TOML or that cannot be read, refuses the
writes other than `vote`. A `vote` still records the ballot. A seat the
list does not name is refused on those other writes, and the line names
`vissue.toml`. Reads need no seat.
`ljos doctor` shows the `seat source` row, a warning, never a failure,
when the seat is derived.

`ljos seat grant SEAT push=own --quote TEXT --at TIME --via RECORDER`
and `ljos seat grant SEAT push=ID[,ID...] --quote TEXT --at TIME --via SEAT`
record the owner's quoted yes for standing push grants in `vissue.toml`.
The row keeps the quote, the time, the seat that wrote it down, and the
tracker commit of that write. A grant written into the file by hand is
ignored. For `push=own`, `--via` is RECORDER, a seat other than SEAT.
Legacy `close=` rows in `vissue.toml` remain parseable, while ticket close
uses the evidence and voting checks for its type.
