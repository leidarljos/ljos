# Changelog

Versions follow Semantic Versioning.
1.0.0 defines the public API.
A break in that API is a new major version, a minor version adds
behavior, and a patch is a fix.
Terms used below: Model Context Protocol (MCP), trusted computing base
(TCB), heads-up display (HUD), software bill of materials (SBOM),
European Environment for Scientific Software Installations (EESSI).

<!-- towncrier release notes start -->

## 1.4.0 (2026-12-18)

### Features

- Resolve seat identity using the single configured roster name with an
  optional unique conversation hash (`cursor-<hash>` / `cursor@<hash>`
  folds to `cursor` with holder `cursor@<hash>`), eliminating
  unknown-seat refusals on hashed runner sessions.
- Serialize Git publication per repository (`leidarljos-klkf`), bind
  pre-push checks to the calling conversation (`ljos-m2id`), preserve
  original conversation identity on pending claim reconciliation
  (`ljos-l4vm`), and keep owner vault edits out of unapplied
  autostashes (`leidarljos-5m7z`).
- Add `LJOS_MCP_ROW_CAP` / `[mcp] row_cap` (`ljos.toml`) search row
  capping (default 4000, clamped at 100,000) and `ljos-hud` window-size
  and watch-period options.
- Fold hashed session names in seat hints when the base seat is known
  (`cursor-<hash>` becomes `cursor`) and cap the other names at eight,
  then say how many remain.
- Close a regular ticket on a verified deed when ballots are missing,
  short of quorum, or only the closer, unless an explicit quorum of 2
  or more is set, and tag that close `double_check`.

### Fixes

- Report ignored, clamped, and env-overridden config values in
  `ljos doctor`, name the project source in `ljos file` when `-p` is
  omitted, and close inherited regular-file descriptors across forked
  children with an async-signal-safe pre-fork descriptor scan limit.
- Quiet parked note-queue cooldown rows during `reference-transaction`
  hooks, accept writer-closed `supersedes` supersets, and compare `set`
  names case-insensitively (`ljos-87uf`).
- Union split-ledger `issues.org` review headings in `issue_spot` so
  scoped review ballots resolve on explicit prefixes (`ljos-81lq`).
- Preserve cross-row seat signing-key pins (such as `lab/ada`) without
  rewriting `.ljos-seat-keys`, and report unsigned tracker writes on
  stdout, `--json`, MCP output, and `ljos doctor` (`ljos-nyi1`).
- Cap `ljos-mcp` session buffers and propagate tool deadlines
  (`ljos-a37x`), harden `doctor`, `git_hooks`, `capture`, `mesh`, and
  `config_diag` with bounded timeouts and `--includes` support, and
  guard `ljos-hud` against non-finite anchors, non-finite weights, and
  out-of-range edge indices.
- Bound `ljos finish` ballot reads (`decision --close`, workflow parent
  panel checks, and `--outcome`) with call deadlines, refuse unattended
  decision closes when fewer than two ballots or a split exist or when
  ballot reads time out (`ballots-unread`), keep `ljos timeline` stall
  lines out of `shown N of M`, and document `LJOS_MESH_*` defaults and
  `--socks-port 0` fallthrough.
- Shard CI workspace tests (`lib`, `runner`, `rest`) via
  `scripts/test-shard.sh` with `--check` coverage enforcement.
- Keep `judge:` and `persona:` ballots distinct in a close quorum, so
  `judge:model-a` and `judge:model-b` are two voters, and so are
  `persona:saddle:inky` and `persona:flint:reviewer`.


## 1.3.2 (2026-12-17)

### Fixes

- A closest-flag line kept only the first letter of a short word it
  repeated.
  `ljos list -n5 --hello` told the person to run `ljos list -n --help`,
  which drops the count.
  It now says `ljos list -n<value> --help`.
  A cluster such as `-qp` keeps every letter.
- A short spelling of a flag that takes no dash word was still the
  closest-flag line.
  `ljos list -n --hello` named `--help` and told the person to run
  `ljos list -n --help`, which still lacks the count.
  That word now gets the unknown-flag line, as it does after `--limit`.
  The same line is used for `-t` on `file`, including a cluster whose
  last letter is that flag.
  A short flag that does take a dash word still names the closest flag.
  `ljos file -p --hello title` is that case.
  A switch after the short flag still keeps clap's missing-value error.
- After a flag that needs a count, a time or a priority, an unknown word
  that starts with two dashes gets the unknown-flag line.
  A word close to a real flag gets it too.
  `ljos list --limit --hello` no longer names `--help` as the closest
  flag, which would repeat the command without the count.
  This covers every numeric flag, and `--priority`, `--type`, `--kind`
  and `--deadline`.
  A switch after one of them keeps clap's missing-value error.

### Miscellaneous

- A test pins the closest-flag line after a joined value or a switch, as
  in `ljos list --limit=5 --hello` and `ljos list --json --hello`.
- A test reads valid text, a byte that is not UTF-8 and a torn
  character.
  The read fails with InvalidData.
- The encrypt-filing test asserts the pin's refusal line.
  When vissue takes `--encrypt`, it also asserts the sealed directory.
  The held-note tests assert the target issue.


## 1.3.1 (2026-12-17)

### Fixes

- A switch after `--limit`, `--priority`, `--type`, `--kind`, `--quorum`
  or `--deadline` keeps clap's missing-value error, as in
  `ljos list --limit --json`.
  An unknown word after any of them, as in `--priority --1`, gets the
  unknown-flag line.
  It no longer gets a joined `--flag=--word` form.
- A tracker note that starts with a dash is read back by its text.
  A stopped `vissue note` that landed is not written a second time.
- The Usage and missing-argument lines of `ljos send` write
  `<SEAT TEXT>`, and its `--help` Options line writes `--group <NAME>`,
  as the mail hint names them.
  The empty-message fallback names `NAME` too.
- The seat skill matches the protocol.
  It names `schedule` and the log mode.
  `ljos finish` defines a deed before that word is used.
  `ljos tracker` defines a pack before that word is used.
  The empty-home tool list includes `ljos_schedule`.
  `vissue-core` is 0.28.1.
  A nested ledger file named for the id after the last slash is found.
- The workspace links `packset-core` 0.19.3 only.
  `packset-client` 0.19.3 already pulled that crate.
  The direct pin was still 0.18.1.
  `Cargo.lock` held both, so the recall check failed.
- `cargo deny` ignores RUSTSEC-2026-0374 (`basic-toml`) and
  RUSTSEC-2026-0173 (`proc-macro-error2`).
  Both are unmaintained, with no release to move to, and both arrive
  through `i18n-embed-fl` under `age` 0.11.5, which `vissue-core` 0.28.0
  pulls in.
- `ljos send --group NAME` with no text now says the text is empty and
  names `ljos send --group NAME "TEXT"`.
  `ljos note` with no words now says `note needs <TEXT>.`
- `ljos_file` takes a title, body, tag or priority with a leading dash.
  `ljos file` joins tags, parent, priority and scope to their flags.
  `ljos_note` notes a text that starts with a dash.
  `ljos note ID -- --text` notes `--text`.
  `ljos note ID -- --` notes `--`.

### Miscellaneous

- A held-issue note with a `--` word is now tested on the real vissue.
  `ljos file --encrypt` is tested to keep the title off the plain board.
  The file reference says `--encrypt` and `--scope` need vissue 0.26.0
  or later.
- A test reads a long board of four-byte characters whole from the
  start.
  The test for a byte that is not UTF-8 checks the error kind and where
  the bad byte sits.
- The docs test for a stray end marker now says the block is replaced.
- The drain order tests now see a raw-URL `remote show` or
  `archive --remote`.
  The failed-commit test now fails the commit itself.
- The fake `vissue` in the seat bind test catches only
  `BlockingIOError`.
  The lock test stops waiting for the fake after 30 seconds, kills it
  and fails.
- The ljos-mcp size check runs after a passing or a failing test step.
  An earlier failed step or a cancelled job skips it.
- The ljos-mcp size check runs even when the workspace tests fail.
  A cancelled job skips that step.
- The second UTF-8 check in `read_fd_to_string`, after the bytes were
  cut at the last whole character, is gone.
  A board that ends inside a character still reads up to it.
  A byte that is not UTF-8 anywhere else still fails the read.
- `the_fake_vissue_waits_for_the_issues_lock` waits for a marker file.
  The fake creates it when it finds the lock held.
  The fake quotes a board path with a single quote in it.
  The test retries `flock` when a signal interrupts it.


## 1.3.0 (2026-12-17)

### Features

- Add `ljos schedule` and MCP `ljos_schedule` backed by `wavesched` and
  `vissue-core` 0.28.0 for conflict-free parallel execution waves,
  active claim fencing, `--parallel` plans, and post-shard file scope
  audits.
- Add git-free RFC 9162 tracker write logging (`LJOS_TRACKER_GIT=log`,
  aliases `async`, `rfc9162`, `sidecar`) over `stackhands/rfc9162`
  (`.sidecar/pack`, compatible with `rfc9162-sidecar`), with
  `ljos tracker status|log|verify|flush`, C2SP signed checkpoints,
  periodic async batched git commits carrying `RFC9162-*` trailers,
  `ljos sync` flush, and `ljos doctor` telemetry.
- `ljos finish --close` and MCP `ljos_finish` (`close: true`) now
  replace the owner-only close gate with evidence-based closing backed
  by deed provenance, consensus ballots, and workflow checks.

### Fixes

- `ljos file --priority --json` keeps clap's error for the missing
  priority, as `--priority --body text` does, instead of suggesting
  `--priority=--json`.
  A dash word after a short value flag or after a `--` copy gets no
  joined-form line, and tests pin both.
- A seat line keeps a note line that a writer outside the issues lock
  appends while the seat line replaces the board.
  A board that ends inside a character no longer loses the seat line.
- Treat a non-issue `:PARENT:` (such as a design-doc Org heading ID) as
  having no workflow skeleton run so ordinary tickets finish cleanly while
  signoff steps stay blocked.
- The mail words hint writes `ljos send SEAT TEXT` and
  `ljos send --group NAME TEXT`, as the help and the how-to do.
- The reference page names the mail words under unknown words.
- `ljos file --body=--hello` files `--hello` as the body.
  `ljos file --body --hello title` says to write `--body=--hello`.
  A decision prompt that starts with a dash is filed with that title.
- `ljos file --from rows.jsonl -- --from` now names `--from` as the
  extra word and exits 2.
  `ljos file` also files a title that starts with a dash.
  `vissue create` reads the word after `--` as the title.
  A plain title stays the words the person typed.
- `ljos mail`, `ljos mailbox`, `ljos message` and `ljos messages` now
  name `ljos inbox` to read mail and `ljos send` to send it.
  They still exit 2.
- `ljos note` and `ljos finish` drop a pending claim when the ticket is
  `STARTED` under this conversation, the file names another tag of the
  same seat, and the claim time is strictly newer than the file's mtime.
  That time is `claimed_at`, or, when the card has none, the latest
  `Claimed by` logbook line.
  When that order cannot be read, the claim is retried.

### Documentation

- The help reference and the check how-to show ljos 1.2.2 in their
  version and doctor samples.

### Miscellaneous

- Tests pin the joined-form line for a dash word after `--tags`,
  `--parent` and `--priority`, and clap's error for `-p` with no value.
- Tests pin the lines for a plain word, `-` and a second `--` after
  `ljos file --from rows.jsonl --`.
- The `ljos-mcp` seat-bind test no longer expects notes for two seats to
  commit in the order sent.
  It checks that one seat's notes keep their order.
- The docs sample region test finds an end marker only after its begin
  marker, so a page that lists them in the wrong order now fails it.
- The docs version check reads the `(cached)` column of the doctor row,
  and `scripts/ljos_version.py` sets the version in the doctor and help
  samples.
- The docs version check reads the cached column only after `crates.io`,
  and the bump keeps a `v` before a version.
  The sample generator takes the pages and marker lines of the doctor
  and help blocks from `scripts/ljos_version.py`.
- The drain order tests now also catch a `fetch-pack` or `clone`, and
  the order test keys on the commit whose argv ends in `.gitattributes`.
- The drain order tests now catch a fetch of any remote before the
  `.gitattributes` commit, an empty `.gitattributes`, and a fetch after
  a failed commit.
- The drain tests now check that a drain commits `.gitattributes` before
  its fetch.
- The fake vissue now locks the board, as the real writer does.
- The first-run tests now give each seat its own pack port.
  Two seats in one test run could get the same port and then fail on
  each other's writer.
- The live git stall drain test now commits the tracker attributes
  itself before the stall.
  It no longer depends on that commit finishing inside a 1 s budget on a
  slow runner.
- The read-back tests now fail when the tool bound or the retry clock
  stops capping the read.
- The docs sample writer looks for a region's end marker only after its
  begin marker, so a stray end line above a block no longer stops it.
- The docs sample writer tests also pin that an end marker with no begin
  marker stops the writer.


## 1.2.2 (2026-12-16)

### Fixes

- Offload blocking `ljos-mcp` tool handlers onto `tool_bound::blocking`
  while preserving call seat, conversation, and session bindings, key MCP
  call ordering per seat/session lane so distinct seats do not serialize
  behind one another, reuse pooled `packsetd` HTTP keep-alive connections
  with a half-open circuit breaker, add exponential retry backoff for
  deterministic note-queue mismatches, and memoize habitat binary version
  probes by `(mtime, size, ino)`.
- A tracker command that started and then stalled past its wait now has
  its ticket read back before the retry.
  A `release`, `update`, `close` or `cancel` that already landed does
  not run a second time.
  When the ticket cannot show whether the write landed, ljos stops and
  says to check `ljos show ID` instead of running it again.
- The lines for a mistyped command, a `help` topic, a shell, a lessons
  or issues word, a file type, a hook runner, a proposals status, a
  search date, a calibrate method and a supervise restart or exit kind
  now name a typed word only when it is letters and `-`, in one case,
  and at most 24 bytes.
  So `tok_live_secret`, `ghp-AbCd...` and a date are no longer repeated.
  A type line says `that word`, and the other lines leave the word out.
  A plain word such as `bogus` or `ba-sh` is still named.
  Some other value lines still repeat what was typed.
- The lines for a mistyped flag name, `supervise --failures`,
  `reap --idle`, the seat, group or id of `send`, `reply` and `note`,
  `finish --status`, a playbook, workflow or persona runner name now
  name a typed word only when it is plain.
  So `ljos search --tok_live_secret` no longer repeats the flag.
  A plain word such as `--josn`, `6h` or `bob` is still named.
  Other value lines still repeat what was typed.
- `ljos file t ""` and `ljos file -- t -- x` now name the extra word and
  a line that moves it to `--body`.
  The first used to print clap's raw error.
  The second named a flag that was never typed.
  `block` no longer takes a dash word after `--` as a ticket id.
  `ljos mesh upp -- x` names `ljos help mesh up` in place of a line that
  does not run.

### Documentation

- ljos reads the ticket back before it tries a stalled tracker write
  again.
  The troubleshooting guide now says so, and says what a write that
  cannot be read back does.

### Miscellaneous

- Six timing tests now allow a slow runner more time over the wait.
  They still fail if the wait runs to its longer fallback.
- Tests now check that a typed word or id with a letter or digit outside
  ASCII is never named back.
  `ljos search --café` and a flag with a Cyrillic letter print `<flag>`.
- Tests now check whether each late tracker stop killed its child.
  They also check that a late claim already on the ticket is not run
  again, and that a retry ending right at its budget still runs.


## 1.2.1 (2026-12-16)

### Fixes

- A `--seat` followed by `--` or another flag now exits 2 and asks for a
  seat name.
  Before, ljos took that word as the seat.
  A command typed after a leading `--` gets a line that moves it in
  front.
  That line names a command that runs, or the help for that command.
  A claims forward that vissue refuses is not named.
- A `LJOS_CLAIM_GRAPH_WAIT` too large for the clock no longer panics
  `ljos finish`; that wait bounds nothing, and a shorter armed budget
  still ends it.
- A `vissue recall` past `SITTING_TRACKER_RECALL` now prints its stall
  line under `== recall` whether or not the pack answered.
  Such a recall used to leave `== recall` empty under a stalled pack
  search, with the busy line as its only sign.
- A child deadline under an armed tool bound returns that stall line.
  `call_deadline::stop` runs when no tool bound is armed.
  A retry reads `wall_left` again and returns `{bin} timed out` when the
  next attempt exceeds the time left.
  A bound that reaches zero during the wait is marked spent, and
  `failure()` records the line that wait returns.
  `output_within` records the stall line it returns when the tool bound
  is spent.
  `bounded_output` returns `hook budget spent` when a thread wall is the
  clock, and the stall line when the call cap is the clock with tool
  time left.
  `ljos_note`, `ljos_digest`, and `ljos_finish` report a stalled read in
  the tool error or the text.
- A cold search takes the `min` of `COLD_SEARCH_BUDGET` (15 s) and the
  time left minus `SITTING_AFTER_LISTING`, and stays at least
  `SITTING_PACK_READ` (1 s).
  `SITTING_AFTER_LISTING` is `SEAT_ANSWER_BUDGET` plus `BALLOT_PROBE`
  plus three `HABITAT_PROBE` waits plus `SITTING_TRACKER_RECALL`, 10.4
  s.
  `LJOS_MCP_TIMEOUT_MS` or `LJOS_MCP_TIMEOUT` arms the CLI sitting wall
  for a CLI sitting.
  `ljos protocol` names the 2 s wait in `== recall` and the stall line
  `recall: tracker did not answer in 2s; nothing was written`.
- A command word repeated in another case, as in `ljos mesh MESH`, now
  names that command's help instead of a command near it.
- A finish whose claim graph does not answer now removes the ticket's
  claim-pending file, whether or not it hands the ticket back.
  Later notes and finishes on that ticket no longer claim it again.
  A finish no longer prints a claim-pending line for a claim it removes.
  A close the claim graph completes, or finds no node for, now removes
  the claim-pending file too.
  Later notes on the closed ticket no longer claim it again.
- A finish whose claim-graph call returns a stored `git timed out` or a
  git stall line reports the error and prints no local-claim line.
- A finished `ljos release` as `SEAT@TAG` keeps that tag when the
  tracker names another seat and the claim graph names someone else, and
  it prints the naming line for the gone record the graph does name.
  `ljos release --stale`, `ljos reap` and the `ljos_release` tool leave
  the tracker logbook alone when a release returns no text or only names
  the gone older-tag records it dropped.
  The line naming the caller's own gone hold calls it the caller's own
  hold.
- A lock wait under an MCP tool call marks the call failed only when its
  own time bound is spent, so a sitting whose lock wait runs out still
  returns the sitting.
  A tracker write under a sitting's wall that runs out of time returns
  to the caller, so the sitting still records its local claim.
- A mail command that asks the pack before it writes keeps its line that
  says nothing was written, instead of the line that names how to start
  or install packset.
  It still exits 75 when `packset ensure` can start the writer.
  The prompt hook's mail line carries the pack's error and names
  `ljos inbox` to check again.
  When the pack is not listening, the hook keeps that line, and the line
  that says the pack writer is not answering follows it.
  A writer with no version that stores the mail probe is asked to delete
  it.
- A mail command whose pack did not answer now says nothing was written
  and to run the command again.
  `ljos inbox --sync` fetches the tracker first, so its line says the
  pack did not answer after the tracker fetch, and does not say nothing
  was written.
- A missing repeated argument no longer ends in four dots.
  `ljos note` with nothing after it says `note needs <WORDS>.`, and
  `ljos send` and `ljos reply` print one period too.
- A pack reason that repeats
  `Reword the lesson and keep it with: ljos remember ` keeps the pushed
  line on `ljos_finish`.
  `finish_lesson` drops the trailing space on each copy of that suffix
  in the reason before it appends `sh_quote`.
  A quiet-graph `ljos_finish` with `outcome` clears the stored failure
  before the rest of the finish, and the answer carries the local-claim
  line.
- A quiet-graph finish waits for the tracker push at most
  `LJOS_TRACKER_PUSH_WAIT`, and stops sooner at `wall_left()` or the
  `ljos finish` budget.
  The background line reports that wait's whole seconds, and `under 1s`
  when the wait was shorter than one second.
  A tool-budget ballot read keeps the local-claim line after a quiet
  graph.
  A `raw_ballot_json` timeout appends the `ljos learn` line on a close
  and when the ticket stays open.
  An error from `bounded_output` on the tracker `git rev-parse` prints
  `tracker git:` and that error.
- A read of which seat has a claim now waits for one tracker verb wait
  at most.
  That is 15 seconds when unset, where it used to be twice that.
  A sitting gets a `LJOS_CALL_TIMEOUT` stall back again unless its claim
  wall still has a whole timeout left.
  Only a finish's claim graph wait still ends the process on that stall
  when the timeout fits inside it.
- A stalled push setup now aborts a rebase or merge left in the tracker
  checkout.
  It does so only when the commit lock is free.
  A failed fetch now names a failed `git rebase --abort` in the push
  error.
- A timed-out `vissue claim` is read back before it is run again, so a
  claim the stopped child already wrote is kept and `ljos finish` does
  not add a second `Claimed by` line.
- A tool call's wait now counts the time its child takes to start.
  On a loaded macOS runner one child took about 4 s to start, and a call
  with a 400 ms wait came back that late.
  A child still starting when the wait runs out is stopped before it
  runs the tool, or killed.
  A killed `vissue note` or `vissue claim` is read back from the ticket,
  as after any other stall, so one that was saved is not reported as
  lost.
- A tracker push that gives up names a failed `git rebase --abort` or
  `git merge --abort` in its error.
  A tracker push that ran out of time says `push stalled:` and no longer
  says `push queued:`.
  A finish treats only a `claimdag` timeout as a quiet claim graph, so
  `Connection timed out` keeps the finish error.
- A tracker verb that ljos tries again, such as the one behind
  `ljos note`, now tries again when the tracker was still starting as
  its wait ran out.
  It keeps the limits of a verb that stalled after the tracker started.
  Before this, a slow start ended the call at once.
- A usage line for an extra word no longer repeats a word with a `_` in
  it, such as `tok_live_...`, or a word in mixed case, such as
  `ghp-AbCd...`.
  It says `an extra word` instead.
- A word past the last one a verb takes is now named as an extra word,
  with that verb's help.
  For `ljos file`, the line also names a command that runs with a word
  after the title moved to `--body`.
  Before, the line said that word is not a command.
- After `mark_finish`, a rejected push in the push wait runs its fetch,
  rebase, push, and commit lock on that same instant, and a stall says
  the follow-up stopped and the checkout was left clean.
  A push still running when the wait ends keeps going in the background,
  in and out of `ljos finish`.
  MCP `ljos_finish` leaves that persist deadline unset, and `finish`
  arms it for the leftover push on the CLI and on MCP, where a stall is
  an empty string.
- An MCP tool call keeps `PACK_QUIET`, `QUIET_HELD`, `PACK_TIMED_OUT`
  and the degraded line on that call.
  `ljos_sitting` returns the line in `aside`.
  A command with no call scope still prints the line once on stderr.
- An empty `ljos_send` or `ljos_reply` text is now an error result that
  names the field.
  Before, an empty send answered with a policy label that read as
  success.
  The check runs before the pack is asked, so no label is recorded.
- The `ljos_finish` `next:` line says the tracker push failed when the
  follow-up stopped.
  A stalled queued push says the follow-up stopped and the checkout was
  left clean.
- The config reference lists `LJOS_MESH_SOCKS_PORT`,
  `LJOS_MESH_SHIELDS_UP`, `LJOS_MESH_SOCKET`, `LJOS_HOOK_TRACE` and
  `LJOS_SITTING_CLAIM_RESERVE`.
- The export miss line rounds a millisecond limit up, so a limit above
  zero and under 1 ms prints as `1 ms`.
  When an earlier command deadline ends sooner than `LJOS_EXPORT_WAIT`,
  the command reference gives that limit as `in N s` for whole seconds
  and `in N ms` otherwise.
- The read-back of a timed-out note or claim on a sealed ticket stops
  with the call, so an MCP server no longer exits a minute after a
  tracker stall.
  A playbook note that runs out of time is reported as a failure, so
  `ljos sitting` no longer prints the playbook as bound when the tracker
  never got it.
  `ljos claim`, `ljos claim --next` and `ljos finish` report a tracker
  write that ran out of time as a tracker failure, not as a slow claim
  graph.
  A playbook bind in a tool call whose bound already ran out reports
  that failure.
  The read-back of a sealed ticket starts no `vissue show` once the wall
  of the call is spent.
- The root `ljos --help` page names `status` on the doctor row and `ls`
  on the list row.
- Three claim paths now give `vissue claim` up to 4 s, not 2 s.
  They are the sitting's claim, the claim `ljos note` or `ljos finish`
  retries, and the tracker write after a quiet claim graph.
  A claim queued behind another writer's tracker commit then reaches the
  ticket instead of going claim-pending.
- Tracker verbs now wait on `vissue` for `LJOS_TRACKER_VERB_WAIT`
  seconds, 15 when unset, instead of at most 4.
  A slow tracker under load no longer fails every write.
  The wait still stops at `LJOS_TRACKER_LOCK_WAIT`, an armed budget,
  `LJOS_CALL_TIMEOUT`, and the time left in a CLI `ljos finish`.
  Readiness probes in a sitting wait `LJOS_PROBE_WAIT` seconds when it
  is set.
  A finish gives the claim graph `LJOS_CLAIM_GRAPH_WAIT` seconds, or 3
  while that is unset.
  When the claim graph runs past that wait, a finish without the
  quiet-graph line names the wait.
- When a tracker command was still starting as its wait ran out, the
  retry now reads the ticket back first.
  A `release`, `update`, `close` or `cancel` that already landed then
  does not run a second time.
  When the ticket cannot show whether the write landed, ljos stops and
  says to check `ljos show ID` instead of running it again.
  A command that started and then stalled still retries as before.
  A tracker wait over about 3.9 s now leaves room for one retry.
- When the claim graph is quiet, the `ljos sitting` line says the claim
  is saved in the tracker and the `ljos finish` line says the finish is
  saved.
  Both lines say there is nothing to run again.
  The finish line used to say the claim was still in the tracker.
  Now it appears only when the tracker wrote the release or the close.
  A `show` that stays quiet through its retries says nothing was
  written, so run it again.
  For a `note` that stays quiet through its retries, the line says the
  note may not be saved, so check `ljos show ID` and run the note again
  if it is missing.
  Any other tracker verb that stays quiet through its retries says the
  id may not have changed, so check `ljos show ID` before you run it
  again.
  When the claim graph gives no list, `ljos release --stale` says no
  claim was handed back and to run it again.
- `AGE-SECRET-KEY-PQ-1` identities, the post-quantum keys that
  `age-keygen` writes by default from age 1.4.0, now count as age
  identities.
  `ljos cloud up` refused such a key.
  A `cloud.age` that held one was left out when a scope cloud log was
  opened, so that log stayed unread.
- `drain_tracker_pushes` now writes a `tracker-push-*.log` when its push
  of the queued tracker commits stalls, so `ljos doctor` names the stall
  for the commits that stay queued.
  The persist follow-up that stops on a stall writes that log too.
- `ljos --seat ada log --seat bob` now lists bob's commits.
  The `--seat` in front of the command took the name after it for the
  command, so `log` lost its own `--seat`.
- `ljos --seat claims claims --mine --root` now names `--root`.
  The `--mine` and `--stale` line found the claims command by its name,
  so a seat named `claims` moved where it looked.
- `ljos claims --mine` now names `--root` when `--seat NAME` or
  `--in-repo` comes after the command, even with no in-repo tracker.
  A `--seat` after `--` is no longer taken as the seat, so
  `ljos claims -- --seat ada` passes `--seat ada` to `vissue claims`.
- `ljos claims --mine` or `--stale` with a word that goes to
  `vissue claims` now exits 2.
  The line reads the first word after ljos's own flags, `--json` and a
  `--days` value.
  It names that word when it is `--agent` or a `vissue claims` flag.
  Any other word gets the line that says the words are passed.
  `ljos claims --mine demo` and `ljos claims --mine demo --root` both
  get it.
  `ljos claims --mine --root` and `ljos claims --agent ada --mine` named
  `--by` and `-p`, and exited 1.
  An own flag after an unknown word now skips the value after `--agent`
  and stops at `--`.
  So `demo --agent --json --mine` no longer names `--json`.
  A `--` where that value goes stops it too, so
  `demo --mine --agent -- --root` no longer names `--root`.
  A flag value, or a word after `--`, now goes to `vissue claims` as
  typed.
  So `--prefix --agent` keeps `--agent`.
  `--no-rote=/x` now suggests `--no-route`, which takes no value, in
  place of `--no-route=<value>`.
- `ljos claims` with a flag that neither `ljos claims` nor
  `vissue claims` takes prints the mistyped-flag line and exits 2, where
  it printed the usage page of `vissue claims` and exited 1.
  The closest flag comes from the flags of both commands, so `--rot`
  names `--root`.
  After an unknown word, clap passes `--mine`, `--stale` or `--days` on
  to `vissue claims`.
  If it is the first flag there that vissue refuses, a new line says it
  does not go with a vissue flag in those words, or with the words when
  none is there.
  A `--` ends that check, also one typed right after `claims`, so
  `ljos claims -- --bogus` still reaches `vissue claims`.
- `ljos digest --since` with a value it cannot read names `--since`, the
  day and time forms and `ljos digest --since last`, and exits 2 where
  it exited 1.
- `ljos evidence record -- COMMAND` runs the command and stores a
  passing run for the current tip, as the command reference says.
  With `test` set in `.ljos/gates.toml`, a push whose tip has no passing
  run of that command now carries a warning that names it.
  A force, delete or dry-run push does not add that warning.
- `ljos file --from` checks the type of each row as `-t` is checked: a
  row whose type the tracker does not know files nothing, and ljos exits
  2 naming the row.
  A known row type is filed in lowercase.
- `ljos file --from` now names a row it cannot place or file by its
  parser row number.
  The CSV header is row 1, and a blank JSON Lines line is counted.
  A `-t` typed with the hidden `--type-checked` flag is filed in
  lowercase.
- `ljos file -t` with a type that is neither built in nor already on the
  tracker exits 2 before it files anything.
  The line lists every type it takes, and the closest one when one is
  near.
  A type is matched in any case and filed in lowercase.
  The `ljos_file` and `ljos_file_from` tools refuse the same types and
  name `issue_kind`.
- `ljos memory export` reads the pack again until `LJOS_EXPORT_WAIT`
  seconds pass when `--out` has no earlier export, whether the status
  probe misses or the listing fails.
  The command exits 1 and leaves that file as it was, and the line names
  the pack-only lessons in the newest export of this machine and seat.
  `--tracker-only` writes the tracker rows and skips the pack.
- `ljos mesh pull` now skips a lane file or a lane tag with a newline, a
  tab or another control character, as `ljos mesh push` refuses such a
  lane.
  A control character in the C1 range, such as U+0085, counts too.
- `ljos mesh push` now refuses a seat or lane with a newline, a tab or
  another control character, as it refuses one with a slash.
  `ljos mesh pull` does the same for the seat.
- `ljos mesh push` reads the pack until `LJOS_EXPORT_WAIT` seconds pass,
  and exits 1 with `<lane>.jsonl` left as it was when that wait ends.
  A pack port refused because another user listens on it is a missed
  read for `ljos mesh push` and `ljos memory export`.
  `PACKSET_URL=off` pushes the tracker rows on `ljos mesh push`.
  The command in the `ljos mesh push` stop line puts a seat, directory
  or lane in single quotes unless it is a plain shell word.
  `ljos mesh push` checks the seat and the lane before it reads the
  pack, and its stop command carries the trimmed lane.
  The command in the `ljos mesh pull` stop line puts the seat and the
  directory in single quotes unless each is a plain shell word.
  An `LJOS_EXPORT_WAIT` too large for the clock is a wait with no end of
  its own, and an earlier command deadline still applies.
- `ljos note ID` with no text, or only spaces, says the text is empty
  and names `ljos note ID "TEXT"`.
  It exits 2, as an empty `ljos remember`, `ljos prefer` or
  `ljos search` does.
  It used to print a line with no command to run, pass the spaces to the
  tracker, or exit 1.
- `ljos reap --apply` whose pack did not answer the mail now says the
  claim was released and the mail was not sent, and names the
  `ljos send` to run.
  Before, it printed the mail line that says to run the command again,
  and a second reap finds the claim released and sends nothing.
- `ljos release ISSUE` frees the node an older same-seat `SEAT@TAG`
  keeps once that conversation is gone, including a release under the
  bare seat.
  When the tracker claim runs out of time, the message says the tracker
  timed out, and that release clears the pending line.
- `ljos send` with a seat or a group and an empty text, or only spaces,
  exits 2 and names the command to run, as an empty `ljos note` does,
  where it printed a label and exited 0.
  `ljos send SEAT` with no text exits 2 the same way, where it exited 1.
  `ljos reply ID` with an empty text, or only spaces, exits 2 the same
  way, where it exited 1.
- `ljos show` wraps a parent, child or blocker title under the title's
  first column, so the next line no longer reads as another row.
  A blank title, a title word wider than the room beside the text before
  it, or on a terminal a code span or other unbroken piece wider than
  that room, still wraps the whole row as before.
- `ljos status` runs `ljos doctor`.
  `status` stays a synonym and `stat` joins it, so `Status`, `STATUS`,
  and `stat` name `ljos doctor`.
- `ljos view`, `info`, `get`, `details`, `describe` and `children` point
  at `ljos show`; `info` used to point at `inbox`.
  `ljos unclaim` and `unassign` point at `ljos release`, not `claim`,
  and `ljos board` points at `ljos ready`, not `onboard`.

### Documentation

- Help pages that use `pack` define it before the first use.
  Help pages that use `sitting` define it before the first use.
- The `memory export` entries and the `LJOS_EXPORT_WAIT` environment
  rows say a value that is not a whole number of seconds, or is above
  18446744073709551615, gives the 10 s default.
  They also say whitespace around the number and one leading `+` are
  ignored, so `+7` gives 7 s.
- The command reference builds under `sphinx-build -n -W` again.
  The doc samples no longer change with the length of TMPDIR.
- The command reference no longer shows the end marker of its flag list
  as text.
- The command reference says where `ljos evidence record -- COMMAND`
  stores a passing run, and that it refuses uncommitted changes to
  tracked files and exits with a failing run's status.
- The mail how-to says the nothing-was-written line covers a pack that
  does not answer before the command writes.
  A message whose post fails after it went out prints
  `send: POST /v1/atoms failed`, and the how-to says that line does not
  say whether the message was kept.
- The mesh how-to names the `*.jsonl` files `ljos mesh pull` reads as
  lanes, and so does `docs/mesh.md`.
  A pull skips a name that starts with a dot or ends in `.seed.jsonl`.
  It reads only regular files and skips a symlink, a directory such as
  `folder.jsonl`, or any other entry.
  It also skips a name that is not UTF-8, and a lane name that is empty,
  `.` or `..` after trimming, or has a slash, a backslash or a control
  character.
- The two troubleshooting pages are wrapped at 72 columns, so a
  whole-page `snapper --check -w 72` passes on both.
  No words changed.
- When an earlier command deadline ends sooner than `LJOS_EXPORT_WAIT`,
  the `ljos mesh push` docs give that limit as `in N s` for whole
  seconds and `in N ms` otherwise.
- `CONTRIBUTING.md` now asks for each changelog fragment to be wrapped
  with `snapper -w 70`, not `-w 72`.
  Towncrier indents every later line of an entry by two spaces.
  A fragment line of 70 columns is then 72 columns in `CHANGELOG.md`,
  and the changelog passes `snapper --check -w 72`.
  A towncrier template in the repo puts the pull request links of an
  entry on a line of their own.
  `scripts/changelog-wrap-check.py` checks the fragments and the draft,
  and CI runs it.
- `CONTRIBUTING.md` now says all prose, changelog fragments included, is
  wrapped with `snapper -w 72`, so a fragment must pass
  `snapper --check -w 72`.
  Each sentence starts on its own line and wraps at 72 columns.
  The guide used to ask for one sentence per line, and that check
  rejects the line once a sentence runs past 72 columns.
- `ljos memory export` and `ljos export` say the pack is this seat's
  memory store.
- `ljos mesh acl` reads the policy fields in `mesh.toml`.
  `ljos mesh up` takes `ports.socks` and `shields_up` from a `mesh.toml`
  with every required field, no unknown field, and a swarm id of 1 to 53
  lowercase letters, digits and inner dashes, and only when no flag or
  environment variable supplies that field.
  A `mesh.toml` that `ljos mesh acl` cannot read leaves `up` on its
  built-in default for a field that no flag or environment variable
  supplies.
  `ljos mesh down` reads nothing in that file.
  `up` ignores `login_server`, `key_env`, `swarm` and the four box
  ports.
  The join key is `--key-file` or `LJOS_MESH_KEY_FILE`.
  The login server is `--login-server` or `LJOS_MESH_LOGIN_SERVER`, or
  `https://hs.grund.rgoswami.me` when both are unset.
  The hostname is `--hostname`, or the system hostname.
  When `--socks-port` is omitted or `0`, a zero or unparseable
  `LJOS_MESH_SOCKS_PORT`, after surrounding whitespace is removed, falls
  through to the file, and a padded positive port is kept.
  When `--shields-up` is omitted, `LJOS_MESH_SHIELDS_UP` is true only
  for `1`, `true`, `yes` and `on` after trimming and lowercasing.
  Any other non-empty value means false and leaves the file unread.
  A value that is blank after trimming falls through to the file.
  A missing `mesh.toml` names the policy read and those two defaults.

### Miscellaneous

- A stop now has a test for how soon it returns after its child exits.
  Another test checks that it gives a group the whole grace it was
  passed.
  The earlier tests passed with 1 s between checks of the child.
- Tests that read a sentence from the docs now compare the words of its
  paragraph, not one line.
  The troubleshooting registry test failed on Linux once that page was
  wrapped at 72 columns.
- The test that compares the README with the registry server name strips
  the `\r` that ends a line before it compares.
  Before, a README with Windows line endings failed it.
- The two tests that stop a process group now give its trap 10 s before
  the SIGKILL, in place of the 500 ms grace.
  On a busy host the trap could run after 500 ms, so the tests failed
  with no fault in the stop.
  The test for a group that ignores SIGTERM keeps the 500 ms grace, and
  now fails when the SIGKILL comes 5 s or more after the SIGTERM.
- Two tests that spend a tool bound during a child wait now wait for
  their stub to start.
  On a slow macOS runner the stub had not started within 400 ms, so the
  bound never ran out and the test failed.
- `HABITAT_PROBE`, `BALLOT_PROBE` and `SITTING_TRACKER_RECALL` are
  public, so a test stub can sleep under the wait ljos gives it.
  The cold sitting test's stubs read those waits, and the cwd probe
  tests stop a hung child after 20 s, above the 8 s bound one of them
  asserts.


## 1.2.0 (2026-12-08)

### Features

- Adopt Cap'n Proto wire protocols for the hook daemon, packset client,
  and policy daemon, with automatic fallback when a sibling binary
  speaks JSON.
  Add `ljos audit`, `ljos flow`, `ljos island --ppr`,
  `ljos policy explain`, `ljos policy --sarif`, `ljos calibrate --dmi`,
  `ljos doctor --json`, and token-budgeted hook context injection.
  Integrate in-repo tracker discovery (`--in-repo`), selective
  per-ticket encryption, and append-only encrypted secrets across CLI
  and MCP verbs.
  ([#119](https://github.com/leidarljos/ljos/pull/119))

### Fixes

- Memoize hook seat resolution, read `/proc` ancestry and loopback
  listener tables once, defer token-sidecar indexing and score directly
  over the raw sidecar, cache a compact versioned `-rows.json` listing
  sidecar, remove the unbounded retry in `failure_note`, and arm the
  context-event deadline watchdog for `PostToolUseFailure` so large
  packs no longer time out the hook.
- Preserve the working directory when probing `init` and `--in-repo`
  commands, and probe `ljos-policyd --help` before sending Cap'n Proto
  input over stdin.
  ([#119](https://github.com/leidarljos/ljos/pull/119))
- `ljos sitting` prints the busy line when a pack call timed out or went
  quiet.
  Time `doctor_seat` spends on the listing clock stays out of that line.
  `vissue recall` in `== recall` waits on `SITTING_TRACKER_RECALL`.
  A `vissue recall` past `SITTING_TRACKER_RECALL` prints its stall line
  under `== recall` when the pack answered.

### Miscellaneous

- Reduce `hookd` latency, `ljos-mcp` resident memory, and book-queue
  lock contention, and refresh MCP token-size measurements and reference
  documentation.
  ([#119](https://github.com/leidarljos/ljos/pull/119))


## 1.1.0 (2026-12-07)

### Features

- Install the release check in a repository-selected pre-push hook
  without changing Git configuration.
- Operators can inspect proposed ref updates and match a local standing
  rule acknowledgment to the ticket, repository and revisions they
  reviewed.
- `ljos-mcp --listen ADDR:PORT` serves the same tools over Streamable
  HTTP at `/mcp`.
  Every request carries `Authorization: Bearer`, and the token is the
  bytes in `--token-file`, a regular file of mode 0600 owned by the user
  running the process.
  The file is opened with `O_NOFOLLOW`, and a symlink or a fifo is
  refused.
  A trailing CR LF or LF in that file is dropped.
  A present `Origin` outside the allow list is 403 before the bearer is
  checked.
  A repeated or malformed `Authorization` header is 400 with
  `error="invalid_request"`.
  A request body larger than 4 MiB is 413, including a chunked body.
  `--tracker DIR` is the tracker copy the listener serves.
  `git fetch` of that copy and `git merge` fold its commits into the
  main tracker.
  `*.org merge=ljos-org` names the driver `ljos merge-org %O %A %B` when
  `issues.org` conflicts.
  `SIGTERM`, `SIGINT` and `SIGHUP` stop the listener accepting and let
  the call in progress write its result.
  The process then flushes the batch window's notes and exits 0.

### Fixes

- `ljos doctor` is now offline by default (`--offline`) and
  `ljos_doctor` over MCP never queries crates.io, so bots, scripts, CI,
  and ephemeral hosts cannot make accidental registry requests.
  Fresh 24-hour day-cache entries under `$XDG_CACHE_HOME/ljos` are still
  read locally.
  Explicitly opting in with `ljos doctor --check-crates` (alias
  `--do-cargo-check`) queries `https://index.crates.io/` with `curl -q`
  first and a descriptive `User-Agent`, still skips live lookups under
  CI, cloud automation (`CI`, `GITHUB_ACTIONS`, `AWS_EXECUTION_ENV`,
  `ECS_CONTAINER_METADATA_URI`, `KUBERNETES_SERVICE_HOST`, and similar),
  and temporary cache directories by default, and prints a `crates.io`
  notice or warning telling callers not to run it indiscriminately.
  `LJOS_REGISTRY_CHECK=off` (also set in the container image
  `Dockerfile`) blocks registry lookups even when `--check-crates` is
  passed, and `LJOS_REGISTRY_CHECK=on` forces sparse-index lookups
  alongside `--check-crates`.
  ([#111](https://github.com/leidarljos/ljos/issues/111))
- A counted `hold` leaves a protected push unsettled, so `pre-push`
  prints a warning and the push runs.
- A finish answer whose first line is exactly `ticked ` plus one issue
  id says the checklist heading is done and the claim on its parent
  stays.
  A structured finish answer reads that first line from the `text`
  field.
  A non-checklist ticket this sitting claimed retries a claim the
  sitting left pending.
  A parent card or a skeleton run that cannot be read keeps the signoff
  check in front of the tick.
  A grant that would drop a ticket is refused when a directory
  `list_projects` reads cannot be stated, or a present `issues.org`
  cannot be opened, and nothing is written.
  That refusal exits non-zero, and the stored label stays
  `grant-unverified`.
  When `vissue show` also fails, a missing id keeps `IssueNotFound` on
  the error.
  A checklist heading with a `kind: signoff` note and no skeleton run is
  ticked done.
  When `ljos_finish` does not answer in time, the next line says to
  check the ticket with `ljos_show` before calling `ljos_finish` again.
- A protected push bound to a release ticket reports an insufficient
  quorum before reading signing-key history when the available ballots
  cannot supply the required independent seats.
- A protected push with one active seat is refused when that seat's
  ballot is `revise`, `reject` or `block`.
- A seat records a `close=ID[,ID...]` grant naming itself, so
  `ljos finish ID --close` from a runner closes that ticket and notes
  the quote.
  A self-grant of `close=own` is refused.
- A ticket whose claim node is missing is minted and claimed again when
  the graph holds other nodes. claimdag 0.9 reports such a node as
  `VERB: unknown id HEX. claimdag list --all`, and `ljos sitting`,
  `ljos claim` and `ljos release` read only the older `not found`, so
  they stopped with `claim: could not read the node`.
- A tracker write no longer stalls on an `index.lock` left by a killed
  git.
  A command stopped at its deadline gets SIGTERM and half a second
  before SIGKILL, so git removes its own lock files, and an `index.lock`
  older than a minute with no git working in the checkout is moved to
  `index.lock.orphan-SECS` and the write retried.
- An ordered HTTP `tools/call` whose `_meta` is null takes its place in
  the call queue, and the server writes that place into `_meta`.
- Checkout-scoped consensus readings use the signed ballots on the
  configured release ticket.
  The report distinguishes ballot standing from the live sitting
  required by a protected push.
- Release checkouts can require a successful protected-branch decision
  with `git config --local ljos.requirePushConsensus true`.
  The Git hook returns a failure when the decision is outstanding.
  An owner rule for one branch covers only that branch in a multi-ref
  push.
- Run the pre-push check before a configured shell hook, then pass that
  hook the original arguments and input.
  The installer moves an appended check into place on reinstall.
- Scan only blobs introduced or modified by each commit when indexing
  slot start commits, preventing timeouts on large tracker repositories.
- Sending an interrupt or ticket message reports how many recipient
  wakes started when any were missed.
- Set `ljos.releaseTicket` in a repository’s local Git configuration to
  require its exact live, open ticket and that ticket’s signed consensus
  for a protected push under a runner.
  A command allowance for a branch carries no ticket signature.
  Checkouts using this setting require the ticket’s verified ballots.
  With Git worktree configuration enabled, the ticket can be scoped to
  one checkout.
- The Otherwise release sentence follows the checklist sentence and
  covers a ticket that is not a checklist heading.
  A recorded signoff step with missing checks is refused and the claim
  stays.
  A decision `--close` with no panel is refused and the claim stays.
  The short push sentence covers a push that is refused, queued, or
  still running.
  When `ljos_finish` does not answer in time, the next line names
  `ljos_show`.
  When `ljos finish` does not answer in time, the next line names
  `ljos show ID` on its own line.
  `finish_next_from` and `finish_close_line` read the status lines
  finish writes.
  A lesson that quotes the unclaimed phrase, the closed phrase, the
  not-closed phrase, or a push-failed phrase keeps the next line and the
  close line on those status lines.
  The span opens after
  `Reword the lesson and keep it with: ljos remember `.
  A pack reason is folded onto one line before it is spliced into the
  lesson line.
  A quiet-graph `ljos_finish` stays a success and carries the
  local-claim line.
  A success answer that matches no status line says the claim is
  released.
  `scripts/mcp-size.sh` with `tiktoken` 0.12.0 counts 11,183 core tokens
  and 25,687 for all 59 tools on `o200k_base`.
- The consensus tool reports the CLI's protected-branch decision
  alongside the push citation.
  Pass `cwd` to read the quorum and branches for a particular checkout.
- The release job uploads archives with `gh release upload` and fails
  unless each build-matrix `ljos` archive, each encoder-matrix
  `packset-embed` and `onnxruntime` archive, `install.sh`,
  `uninstall.sh`, and each `.sha256` is `uploaded` with the local size
  and a `digest` of `sha256:` plus the local sha256.
  A listed name in any other state, or with a different size or digest,
  is uploaded again with `--clobber`, and a replaced archive is uploaded
  again with its `.sha256`.
  `softprops/action-gh-release@v2` continues after an upload `404` whose
  documentation URL names `update-a-release-asset` and leaves
  `onnxruntime-aarch64-unknown-linux-gnu.tar.gz` off the release at the
  end of run `46262871200`, while its `.sha256` is present.
- When another seat passes `--via` equal to the target on `close=own`,
  the hint names `ljos seat grant` with `--via` set to the seat that is
  running.
  An honored `close=own` stays when a named grant would replace it, and
  the refusal says no `close=` value combines `close=own` with a ticket
  the seat neither filed nor claimed.
  An honored named list stays when `close=own` would drop an open ticket
  the seat neither filed nor claimed, and nothing is written.
  An honored named list stays when an open ticket on it is absent from
  the new list, and the refusal names that ticket and the merged
  `close=` list under a quote that covers every id.
  A grant that would drop a ticket is refused when a directory
  `list_projects` reads cannot be stated, or a present `issues.org`
  cannot be opened, and nothing is written.
  When a present nested `issues.org` cannot be opened, a grant that
  would drop a ticket is refused, and nothing is written.
  When the first line of the `ljos_finish` answer is exactly `ticked `
  plus one issue id, the tool result keeps that text and adds no close
  line.
  `ljos_finish` says a `checklist` heading with no recorded signoff step
  is ticked done, and the claim on its parent stays.
  A recorded signoff step stays TODO until its checks pass.
  A ticket that is not a checklist heading stays open until a person, or
  a seat with the owner's grant, runs `ljos finish ID --close`.
- `holder_parts` peels `@xx` as the conversation tag.
  One `judge:MODEL` with two `@` tags is one quorum name.
  Two model ids, `120b` and `34k`, stay two quorum names.
- `ljos finish` now checks live `claimdag` claims and host hold records
  before taking the unclaimed-TODO early return, so a split-brain
  sitting whose tracker stamp timed out still releases its claim instead
  of leaking it.
  `ljos sitting` only commits a `- Claimed by` logbook entry when
  `vissue claim` actually stamped the tracker.
  `seat_resolve` no longer lets sessionless `seat-writes.log` entries
  for per-conversation seats or harness seats hijack a person at their
  own login terminal, and `ljos finish ISSUE --close` from a person at
  their own login terminal (or a standing grant) completes and clears an
  agent's active claim before closing the ticket.
- `ljos search` keeps a two-letter word such as `uv` and a version such
  as `0.13.7`.
  `go` stays in the query, because it names the Go tool.
  `up`, `us`, `ok`, `vs` and `id` are left out of a query.
  A closer row comes ahead of a newer ticket from this seat that only
  shares common words.
  `--as-of`, `--source-machine`, `--source-seat` and `--import-id` keep
  this seat's rows first.
  An empty tracker, or one that cannot be read, keeps this seat's rows
  first, and the page says so.
  `ljos_search` says closer rows come first when `project` is set and
  the tracker orders the page.
  On a meaning search, a query that is a version such as `0.13.8` keeps
  the row that contains that version only when it is the encoder's first
  hit at cosine 0.66 or above.
  `ljos search` on a word ranking or a busy pack keeps that row without
  that pin.
- `ljos sitting --verbose` prints the version each binary on `PATH`
  reports, and `ljos_sitting` returns that full string.
  The short sitting's doctor section leaves an `ok` row out.
  `ljos doctor` and `ljos_doctor` read `https://index.crates.io/` at
  most once per seat crate per day and keep the highest release whose
  line has `"yanked": false`.
  `ljos doctor --verbose` prints that version on the row of each
  installed seat binary whose crate answered, and `--all` is that flag.
  The request sends
  `ljos-doctor/<version> (+https://github.com/leidarljos/ljos)`.
  The `crates.io` warn row is printed when every read missed, and a
  day-cache hit counts as a version.
  A release core is three numeric parts with no leading zeroes, and `+`
  build metadata is dropped.
  `curl` is started with `-f`, so an HTTP error is a miss.

### Documentation

- Help and the slot note name a partial read as `persona:CASTER:NAME`.
  The cloud page says `pins()` keeps the last pin line.
  A Jev ballot is described as stored under `judge:MODEL`.
  `ljos consensus` help says `vissue` is a step when it is on `PATH` and
  either `--compare` is given or no model crate is on `PATH`.
  With neither binary the command errors.
  The learning page states the one-active-seat exception on a protected
  push.
- The finish help line says a `checklist` heading with no recorded
  signoff step is ticked done, and the claim on its parent stays.
  On a ticket this sitting claimed that is not a `checklist` heading,
  the long help says the claim is handed back.
  `docs/orgmode/reference-mcp.org` and `docs/source/reference-mcp.rst`
  say `ljos_note` claims once more when a sitting left its claim
  pending, and so does `ljos_finish` on a non-checklist ticket this
  sitting claimed.
  A recorded signoff step stays TODO until its checks pass.
  A ticket that is not a checklist heading stays open until a person, or
  a seat with the owner's grant, runs `ljos finish ID --close`.
  `commands/finish.md` and the land recipe say a `checklist` heading
  with no recorded signoff step is ticked done, and a ticket that is not
  a checklist heading stays open until that close.
  `protocol.md` and `docs/orgmode/explanation.org` say a `checklist`
  heading with no recorded signoff step is ticked done.
  `docs/orgmode/getting-started.org`, `docs/orgmode/seat.org`,
  `docs/orgmode/reference-commands.org` and
  `docs/orgmode/reference-mcp.org` say a `checklist` heading with no
  recorded signoff step is ticked done.
  `docs/orgmode/reference-commands.org` and
  `docs/orgmode/reference-mcp.org` say a ticket this sitting claimed,
  other than a checklist heading, releases the claim.
- Under a runner, `judge_line` labels a hold-record write.
  It also labels a protected-branch push while the ticket still awaits a
  settled consensus.
  The labeled command runs.
  `git commit`, `merge`, `rebase`, `cherry-pick`, `revert`, `am`,
  `pull`, and a topic `push` stay outside that label.
  One active seat settles a protected push only on a go.
  `revise`, `reject` and `block` leave that push unsettled.
  With two or more names, or an empty roster, the push warns until the
  names reach a settled consensus.
  The default `quorum` is 2.
  A user or seat layer can set another number.
  A repository layer can raise it.
  `pre-push` returns an error when the ref list or a commit cannot be
  read.
  `git push` aborts when that hook exits non-zero.
- `ljos search` and `ljos_search` say when another seat's row appears on
  a meaning search of now at the default floor.
  The list is the cases the keep rule uses, including a first hit that
  shares `pr` or a version at cosine 0.66 and a query made only of weak
  words.
  A topic word is a word of 3 or more characters that is not a stop
  word.
  `the`, `test`, `code`, `error`, `keep`, `work`, and `task` are stop
  words.
  A version such as `0.13.8` splits into shorter pieces, so it is not a
  topic word.
  On a search of now, at `--min-score 0`, another seat's row that does
  not name the subject stays off under cosine 0.66.
  It stays when its text shares a topic word and it is filed on the
  current ticket's project or a project the query names.
  On `ljos_search`, that project is one the query names.
  The score rule counts a distinctive topic word, and it also counts
  `test`, `error`, a two-letter word such as `uv`, `pr`, `ox`, or `go`,
  and a version.
  The half is half of the score-rule terms, rounded up.
  A later row that shares only `test` and `error`, only `pr` and `ci`,
  or only `0.13.8` is left out before that half is read.
  Filing that row on the project does not put it back.
  A word shorter than 3 characters is not a topic word.
  It keeps a row that is not the encoder's first hit only when the query
  spells it and it is an alias, as `uv` does at cosine 0.66.
  A version such as `0.13.8` does not.
  A spelled `go` does not count as that alias.
  A spelled `uv` counts toward that half.
  The cosine 0.80 example is a weak topic word such as `file` or `note`.
  On a query made only of weak words, this seat's covered topic-word row
  stays when its score clears the floor or its cosine is 0.66 or more.
  Another seat's covered topic-word row stays at cosine 0.66 or more.
  Under cosine 0.66 that covered row stays when its score clears the
  floor and it names the subject.
  It also stays when the floor clears and it is filed on a project the
  query names, or, on `ljos search`, the current ticket's project.
  `ljos_search` says to pass `project` to keep one project's rows.
- `ljos search` and `ljos_search` state when another seat's row appears
  on a meaning search of now at the default floor.
  On `ljos search`, a row that covers at least half the terms the score
  rule counts, rounded up, stays when it names the subject.
  It also stays when it shares a topic word and is filed on the current
  ticket's project or a project the query names.
  On `ljos_search`, that half stays when it either names the subject or
  shares a topic word and is filed on a project the query names.
  The score rule counts a distinctive topic word, and it also counts
  `test`, `error`, a two-letter word such as `uv`, `pr`, `ox`, or `go`,
  and a version.
  A later row that shares only `test` and `error`, only `pr` and `ci`,
  or only `0.13.8` is left out before that half is read.
  Filing that row on the project does not put it back.
  At cosine 0.66 or more, a shared distinctive topic word keeps another
  seat's row.
  A shorter alias the query spells, such as `uv` or `js`, keeps that row
  at cosine 0.66 or more.
  A spelled `go` does not count as that alias.
  The encoder's first hit at cosine 0.66 or more stays when it shares a
  term such as `0.13.8`, `ox`, `pr`, `ci`, `go`, `test`, or `error`.
  A weak topic word such as `file` or `note` keeps another seat's row at
  cosine 0.80 when the query also names a distinctive term.
  A shared alias keeps another seat's row at cosine 0.80 on any rank.
  A spelled `uv` counts toward that half.
  An alias the query does not spell does not count toward that half.
  That alias still names the subject, so the row stays at cosine 0.80 or
  more.
  At the default floor, when the query also names a distinctive term, a
  row that shares only a weak topic word stays off under cosine 0.66 for
  this seat.
  Such words include `file` and `note`.
  For another seat, that row stays off under cosine 0.80.
  On a query made only of weak words, this seat's covered topic-word row
  stays when its score clears the floor or its cosine is 0.66 or more.
  Another seat's covered topic-word row stays at cosine 0.66 or more.
  Under cosine 0.66 that covered row stays when its score clears the
  floor and it names the subject.
  It also stays when the floor clears and it is filed on a project the
  query names, or, on `ljos search`, the current ticket's project.
  At the default floor, another seat's row that shares no query word
  stays off under cosine 0.80.
  It stays at cosine 0.80 or more when it is the encoder's first hit, or
  when it shares an alias.
  On `ljos search`, at `--min-score 0`, another seat's row that does not
  name the subject stays off under cosine 0.66.
  It stays when its text shares a topic word and it is filed on the
  current ticket's project or a project the query names.
  On `ljos_search`, that row stays when its text shares a topic word and
  it is filed on a project the query names.
  A topic word is a word of 3 or more characters that is not a stop
  word.
  `the`, `test`, `code`, `error`, `keep`, `work`, and `task` are stop
  words.
  A version such as `0.13.8` splits into shorter pieces, so it is not a
  topic word.
  A word shorter than 3 characters is not a topic word.
  It keeps a row that is not the encoder's first hit only when the query
  spells it and it is an alias, as `uv` does at cosine 0.66.
  A version such as `0.13.8` does not.
  On a search of now, a busy or starting pack gives word matches (ranks
  by words), and the reading says so.
  `ljos_search` asks to be called at the start of any task, before
  reading code or files.
  `measurements/mcp-size.txt` records the tool-list digest after that
  wording.
  `scripts/mcp-size.sh` with `tiktoken` 0.12.0 counts 11,183 core tokens
  and 25,687 for all 59 tools on `o200k_base`.
- `measurements/mcp-size.txt`, `README.md` and the index and
  introduction pages now give the counts `scripts/mcp-size.sh` measures.
  `scripts/mcp-size.sh` with `tiktoken` 0.12.0 counts 11,184 core tokens
  and 25,688 for all 59 tools on `o200k_base`.

### Removals

- Each named ballot counts once, and that name's newest ballot is the
  one that counts.
  A persona ballot and a `judge:` ballot count in `ljos consensus` and
  toward a protected push.
  A later `ljos vote` by the same name replaces the earlier ballot.
  `--used` may be omitted, and the ballot records `none`.
  Any name can vote.
  A ballot with no session id is still recorded.
  Another key is refused with `will not re-sign`.
  A mismatched pin stops before a signature note
  (`the signature was not written`).
  The count reads the drawer row.
  The protected-push signature gate is gone.
  `ljos record check` still audits that record.
  The quorum counts `holder_parts` names, so `inky@a1` and `inky@b2` are
  one name toward quorum and toward another name beside the pushing
  seat.
  The listing shows each ballot row.
  Family weighing stays on the advice settle.
  The push check counts every named ballot.
  Help, docs, and the end-to-end scripts describe this count.
  A launcher whose pin arrived after the first slot still records the
  slot.
  `LJOS_UNSIGNED_BALLOTS` is removed.
  An unsigned ballot stays on the drawer.
  A close still needs two counted ballots.
- `reads_that_spoil`, `ballot_traces` and `candidates_in` are removed.
  Nothing in production called them.
  `reads_that_spoil` was called by its own test.
  `CandidateNote`, `parse_candidate` and `candidate_verifies` were
  called by `verified_candidate`.
  `candidates_in` called `verified_candidate`.
  Nothing in production called `candidates_in`, so that cluster is
  removed.
  Tests no longer export `LJOS_UNSIGNED_BALLOTS`.

### Miscellaneous

- Restored binaries are kept when `--version` exits 0 and the first line
  matches the pin.
  On a miss or a mismatch the job fetches that row and builds it with
  `cargo build --locked`.
  `cargo test` on that job passes `--locked`.
- The cwd probe uses `HOME/.cache/ljos-cwdleak-guard` when the cargo
  target directory sits in a temp root, `HOME` is set, and that cache
  sits outside the temp roots.
  `cargo_target_dir` takes any non-empty runtime `CARGO_TARGET_DIR`
  before `option_env!("CARGO_TARGET_DIR")`.
  An absolute runtime value is that stored path.
  A relative runtime value is the layout root of this executable when
  that root is present.
  The compiled value counts only when the runtime value is empty: an
  absolute compiled value is that stored path, and a relative compiled
  value is that layout root when it is present.
  That layout root is the parent of `<profile>` on this executable
  (`<target-dir>/[<triple>/]<profile>/deps/<bin>`, or
  `<target-dir>/[<triple>/]<profile>/<bin>` when cargo linked the binary
  out of `deps`).
  A host build yields `<target-dir>`.
  A `--target` build yields `<target-dir>/<triple>`, the root of that
  build.
  A relative `CARGO_TARGET_DIR`, and an empty pair, name that layout
  root when it is present.
  Cargo chooses `<target-dir>` with `--target-dir`, then
  `CARGO_TARGET_DIR` joined to the `cargo` process cwd, then
  `build.target-dir`, then the default `<workspace root>/target` when
  all three are unset.
  `CARGO_BUILD_TARGET_DIR` sets the `build.target-dir` key.
  `cargo -C` (nightly, `-Z unstable-options`) changes the `cargo` cwd
  before `--target-dir` is joined.
  An absolute runtime `CARGO_TARGET_DIR` stays the stored path when
  `--target-dir` names another directory.
  When `current_exe` fails or `exe_layout_root` finds no root, the
  stored path is kept, and an empty pair stays `CARGO_MANIFEST_DIR`
  joined with `../../target`.
  The probe keeps the cargo target path when `HOME` is unset or that
  cache sits in a temp root.
  The guard assert then panics when the kept path sits in a temp root.
- The ed25519-dalek dependency is now 3, and the lock uses
  curve25519-dalek 5.1.0.
  That release patches RUSTSEC-2026-0620.
- The ljos crate requires curve25519-dalek 5.1, so a resolve cannot
  select 5.0.0.
- The macOS MCP job runs `mcp_stdio_faults` with `mcp_lifetime`.
  That job builds the pinned vissue and puts the binary on `PATH` for
  `show_over_mcp_prints_the_ticket`.
- The stdio fault listener continues after `accept` returns
  `ECONNABORTED`.
  Rust reports that errno as `ErrorKind::ConnectionAborted`, and the
  loop stays open for the next connection.
- `a_restarted_writer_is_reached_on_the_next_call` leaves the first
  listener's accept loop when a stop flag is set.
  The listener is nonblocking.
  Each iteration reads the flag, then waits in `poll` with a timeout of
  20ms, and `accept` runs when `revents` contains `POLLIN`.
  The check waits up to one second for that thread to leave the loop and
  then joins.
  If the wait expires, the check fails.
  The new listener is offered 16 connections, each with a 200ms connect
  and a `poll` timeout of 20ms on a nonblocking probe, and `accept` runs
  when `POLLIN` is set.
  If all 16 tries fail, the check fails.
- `buffered_response` rounds time left before its deadline up to a whole
  millisecond for `poll`.
  A remainder under 1ms stays a positive timeout, and
  `unwrap_or(i32::MAX)` caps the value when `i32::try_from` fails.
  `wait_exec_open` and `wait_rules_read` round a deadline remainder up
  the same way.
- `buffered_response` waits up to 2s for the loopback client to become
  readable and reads until EOF.
  The reply carries `Connection: close`, and the server stream is
  dropped after the write.
- `hashFiles` in the macOS MCP sibling cache key covers
  `.github/sibling-pin` and `scripts/mcp-sibling-pins.sh`.
  `runner.os` and `runner.arch` are joined into that key with
  `sibling-bin-` and the hash.
  A restored binary is kept when `--version` exits 0 and the first line
  is the pin.
  A cache miss saves under the primary key.
  After an exact hit of the base key that rebuilt a row, the run saves
  under the base key plus `-rebuilt` when that repaired key was absent.
  An exact hit of the repaired key never saves.
- `scripts/changelog-check.py` folds an all-digit issue with `int` in
  each fragment key.
  `007.feature.md` and `7.feature.md` share that issue.
  An issue that starts with `+` is cleared and the counter comes from a
  per-category count.
  `+a.feature.md` beside `+a.feature.0.md` stays two fragments.
  A digit `int` cannot read, such as `²`, is an error that names the
  file.
  The draft command is `towncrier build --draft --version <version>`.
- `scripts/changelog-check.py` reads an empty issue.
  `.feature` and `.feature.rst` are fragments.
  `.feature.1.md` and `.removal.txt` are fragments.
  A newline inside the issue is read.
  `123.feature.rst` stays a `feature` fragment.
  `123.feature` is a `feature` fragment.
  `123.feature.bugfix.md` is a `bugfix` fragment.
  The type is the rightmost `directory` part with a part before it.
  A trailing newline stays on the last part.
  `123.feature.bugfix\n` is a `feature` fragment.
  `123.misc.feature\n` is a `misc` fragment.
  `123.feature\n` is unread.
- `scripts/changelog-check.py` reports each `changelog.d` name that
  towncrier 26.9.0 strict mode rejects.
  `ignore = []` in `towncrier.toml` makes `build.py` set
  `strict=(config.ignore is not None)`.
  `find_fragments` raises `ClickException` for `123.feature\n`,
  `notes.txt`, `feature.124` and `default.md`.
  A directory named `7.feature.md` is an error that names that
  directory.
  `.gitkeep` and `README.md` stay in the skip set, matched with
  `fnmatch` on the lower-cased name.
  The draft command is `towncrier build --draft --version <version>`.
- `scripts/suite-e2e.sh` opens a sitting and waits for the session
  finish to complete.
  The fact checks after that wait read the notes.
  A finish under a runner records the refusal `seat_roster` prints.
- `serve_until_stop` answers on a live loopback listener after `accept`
  returns `EAGAIN`.
  `poll` reports `POLLIN`, a second `accept` on a `try_clone` takes the
  queued socket, and the next client receives the search body.


## 1.0.0 (2026-11-28)

### Features

- `ljos note ID --file PATH` keeps a land summary, a report, a gate
  verdict or a log as a long note: a plain org page at
  `notes/LEAF/SLUG.org` beside the ticket's issue file, linked from one
  stub line of under 200 bytes on the logbook.
  The page and the stub go into one tracker commit.
  The stub goes into the logbook, and the rest of the issue file keeps
  its bytes.
  Markdown is converted to org with pandoc, or with a small converter
  built into ljos when pandoc is missing or `LJOS_PANDOC` is `off`, and
  a log goes inside `#+begin_example`.
  A page is plain org that can be opened and edited in place; its path
  is its name, and the same body on the same ticket is noted once.
  A failed write removes its temporary and leaves no page and no stub.
  A body past 256 KiB is kept whole with a warning, and past 1 MiB the
  page keeps the first and last 128 KiB while the full body goes to the
  local deedar store and is cited on the ticket; `--refuse-trim` refuses
  instead.
  A binary or encoded body exits 1, writes nothing, and names
  `deedar create file`.
  A short `ljos note ID TEXT` past 4 KiB, or with a line past 2 KiB, is
  kept whole as a long note in the same way and says so, rather than
  being refused or dropped, and `ljos_note` does the same.
  `ljos notes ID` lists a ticket's long notes,
  `ljos show ID --long [NOTE]` prints one, and
  `ljos notes import DIR --ticket ID [--dry-run]` notes a kit's `.md`,
  `.txt` and `.log` files once each in one commit.
  `ljos search --long` searches the long notes through a gitignored
  local index that rereads a page whose size or modification time
  changed, and a plain `ljos search` never opens a note page or the
  index.
  The Model Context Protocol (MCP) server gains `ljos_notes` and
  `ljos_show_long`, and `ljos_note` takes `file`, `title` and `kind`.

### Fixes

- A closed port is close-on-exec, and inherit clears that flag for the
  child that listens on it.
- A colon-separated fingerprint is no longer scanned as a path at every
  colon, so the public-text check stays linear in the length of the run.
- A command that must not wait on its start directory parks in an empty
  directory named `ljos-cwd-` plus its process id.
  The exit handler removes that directory.
  `ljos hud` execs and skips that handler, so the `ljos-cwd-*` directory
  remains.
  A signal, `abort`, or `_exit` skips the handler as well.
  The directory is removed only when its device and inode are still the
  ones stored at create.
  A second park leaves the first directory in place.
  A forked child does not remove that directory.
  A working directory whose name merely starts with `ljos-cwd-` is not
  that directory, so a relative `TMPDIR` there is still used.
  The temp directory is opened without read permission, and when that
  open fails the parked directory is removed only after the same device
  and inode check.
  `TMPDIR` and `ISSUE_ROOT` keep the bytes they were given, including a
  leading or trailing space, a value that is only whitespace, an empty
  value, and a relative path.
  On park, an unset, empty, or whitespace-only `VISSUE_ROOT` is replaced
  by the root the seat's configuration names when `ISSUE_ROOT` is also
  unset or only whitespace, and that root differs from the start
  directory, sits outside any product checkout, and is on neither a
  network nor a Filesystem in Userspace (FUSE) mount.
  A root spelling that does not answer is not stored by applying `..` to
  the text.
  A relative or empty `TMPDIR` is not a temp root, so a home is not
  taken from those bytes and the command guard stays on.
  When `ISSUE_ROOT` is set to more than whitespace, the walk visits that
  root alone.
  `file -p` and `note` do not stat `PATH` while filing.
  A child that outlives the process starts in the tracker when five
  checks pass.
  The path must be absolute and outside the start directory, on neither
  a network nor a FUSE mount, stat as a directory within the 500 ms
  probe, and be searchable.
  Otherwise the child starts at `/`.
  A detached panel is not given the parked directory.
  After the parked directory is gone, the process still reads the
  directory it started in.
- A connect that times out with nothing listening is down, the same as a
  refused connect, and starts the writer.
  A listener that is up and slow stays busy, so doctor, wake, recall,
  search and mail do not start a second one.
- A connect to a port that is bound and not listening is refused on
  Linux and times out on Darwin, because Darwin drops the synchronize
  (SYN) packet.
  On macOS, unless `LJOS_PACK_CONNECT_MS` is set, only a loopback
  connect is capped: a loopback budget over 800 ms becomes 800 ms, any
  other loopback budget is capped at 400 ms, and a non-loopback wait
  keeps its budget.
- A held hook slot now ends at one deadline.
  Staying connected while its reads are interrupted no longer lets a
  peer keep the slot.
- On macOS a timed-out loopback connect is reported as a refused
  connection, so a held port with nothing listening reads as memory
  down.
- When the socket tables cannot be read, a loopback timeout stays a
  timeout, so ljos treats a listener that is up as busy and does not
  start it again.
  It is a refused connection only when those tables were read and
  nothing is listening on that port.
- A named seat skips the process-tree walk, which on macOS is one `ps`
  per ancestor inside the pack ceiling, so a saved preference is still
  in the next session's hook note.
  When a test thread is reused, it drops the wall, pack clock and tool
  bound that a previous test left, so the next pack read is not cut to a
  millisecond.
- A rerank that does not read a listing leaves a person the caller's
  search recorded.
  Stub atom ids are unique in the process, and a stub read retries when
  the kernel interrupts it.
- A seat announced by one test leaked into the next test, and the reset
  now stops that.
- An `ljos-mcp` test no longer leaves its announced seat for the next
  test.
  Release builds keep the one-time announcement.
- Parallel runs no longer exchange the process environment, working
  directory or temporary paths between tests.
  A test no longer outlives the fixture it waits on, and a network wait
  in a test stays bounded.
- Reads of the cloud config, the memories key prompt, and the hook
  daemon hold drain retry when a signal interrupts them, instead of
  treating the interruption as end of input or quit.
- The process-state isolation check no longer treats a comment, a string
  or a lookalike name as a guard.
  A test the check cannot read fails the check.
- `ljos hud` states one candidate and execs that path, so a second stat
  cannot make `--foreground` exit 127 or `--hide` exit 0.
  A set `LJOS_HUD_BIN` is the trimmed string, and the bytes in the
  environment are not rewritten.
  A value that is only whitespace counts as unset, and the sibling and
  `PATH` walk runs.
  A name with no slash is not looked up on `PATH` during the walk.
  The walk checks it as a regular file in the working directory after
  the park.
  When that check fails, `--foreground` exits 127, `--hide` exits 0, and
  no program from `PATH` runs.
  When `LJOS_HUD_BIN` is unset, the sibling beside this binary is tried,
  then each `PATH` entry in order, including an empty component, which
  is the working directory after the park, and an unset `PATH` adds no
  entry.
  A relative `PATH` entry is resolved from the directory the process is
  in after the park, in `PATH` order.
  The first regular file is kept, including mode 644, and a later entry
  is not stated.
  The probe budget starts with the stat itself.
  A stat still waiting to start does not count as a missing `ljos-hud`.
  A finished stat is kept however old its timestamp is, and the walk
  moves to the next entry when a stat is still running at the end of the
  probe budget.
  A slash-free name goes to `execvp` as the file and as `argv[0]`.
  When that file cannot be executed, `execvp` searches on.
  A mode 644 `ljos-hud` in an empty `PATH` entry is handed to `execvp`
  as `ljos-hud`, which keeps searching when the later script's
  interpreter is missing or not executable.
  On Linux an unset `PATH` searches `/bin` and then `/usr/bin`.
  On macOS it searches `/usr/bin` and then `/bin`.
  A path that contains a slash is that file and is not passed through
  `realpath`, so `.` and `..` stay in the text, and a symlink followed
  by `..` is the file the kernel reaches.
  The walk passes over a directory whose stat does not answer.
  A candidate is kept when stat accepted it, including when realpath
  would not answer.
  The heads-up display (HUD) is exec'd from the working directory the
  command already has, which is the parked directory when the command
  parked, and an absolute program keeps that directory.
  `--hide` with no HUD binary still exits 0.
- A piece that starts with a null byte (NUL) is no longer read as the
  stop word after that NUL, so `brine_\0the foo` keeps `\0the` and pairs
  it with the next word.
- `ljos finish` and `ljos sync` pack the tracker on the bytes its loose
  objects hold, not on the object count `git gc --auto` reads, so
  thousands of rewritten issue files no longer pile up unpacked.
  One `git gc` starts in its own session once the loose objects pass 32
  MiB, or the byte count in `LJOS_TRACKER_GC_BYTES`.
  The gc keeps the tracker commit lock and `ljos-gc.flock` until it
  ends.
  A tracker write waits for it, and a gc that cannot take the lock does
  not start.
  The gc passes `gc.pruneExpire=2.weeks.ago` and
  `gc.worktreePruneExpire=3.months.ago`, so a checkout config of `now`
  does not prune under it.
  The command that started it returns at once, its deadline does not
  stop the gc, and no second gc starts while one keeps the lock.
  `vissue note` fails a note past 4,096 bytes, or one with a line past
  2,048 bytes, before it reaches the ticket.
  The process exits non-zero instead of printing a label and exiting 0,
  and the line names the size, the cap and `ljos note ID --file PATH`.
  A ticket whose id has a `/`, such as `Software/ljos-3n59` in the
  nested project `Software/ljos`, gets its per-issue file under the name
  any other ticket gets, `issues/ljos-3n59.org`, and no longer
  `issues/Software%2Fljos-3n59.org`.
  When the layout name is free, a split or a new ticket moves vissue's
  file to that name before its first commit.
  A file already committed under the old name keeps its bytes and is
  still found, and so does a file whose layout name already exists.
- `ljos search` no longer builds a term bag of every tracked ticket.
  It reads each ticket's text once, through the same analyzer the bag
  uses, and builds only the terms the query can match, so it returns the
  same tickets in the same order.
  With the pack answering, a search of a generated 100 MB tracker takes
  about a tenth of its old time, also when tickets hold non-ASCII text
  such as `café`, an em dash or a curly apostrophe.
  One long token is read in linear time.
- `ljos remember` writes a non-public lesson into the note queue before
  it calls the pack.
  One non-public remember writes one queue row.
  A busy or absent pack leaves that row in the note queue and the
  command exits 0.
  The row records the persona, the transient horizon, the validity
  window, the issue and the atoms it closes.
  A busy pack prints `Queued; indexing waits for the pack.`
  A pack that does not answer prints that the write is queued for a
  later call.
  A `--public` lesson is not queued.
  When the pack is busy that command exits 1 and prints
  ``Nothing was stored. Run `ljos remember` again.``
  When the pack does not answer that command exits 1 and the line says a
  public lesson is not queued.
  `LJOS_SEARCH_BUSY_WAIT` bounds those retries, including a value past
  three seconds.
  The pause grows.
  A Retry-After in whole seconds, or a JSON retry_ms number, is one
  pause when it is longer than the growing pause and still fits in the
  time left in that bound.
  A later ljos command sends that row.
  It stays queued until the next ljos command.
  The same text queued again with a different seat, persona or horizon
  is sent as its own lesson.
  A pack that already stores the same text with a different persona or
  horizon still receives the queued lesson.
  When the pack answers a send with a different atom, that row stays
  queued and the command prints a warning.
  With `PACKSET_URL=off`, that lesson stays queued, the command exits 1,
  and the line names the queued lesson.

### Miscellaneous

- A debug build now fails a test that announces a seat without the
  process-state lock.
- A long-note test that only reads note text no longer races a test that
  changes the process environment.
- A move capture is read from the raw tokens of the test, so a borrow, a
  call or a macro around the closure still ends the guard.
- When the guard's name appears as any token in a move closure or async
  move block, including inside a macro, the block ends that guard.
  A leading let of the same name still leaves the outer guard in place.
- A move closure or async move block that names its guard ends that
  guard.
  A let chain keeps a later use of that new name off the outer guard.
- A scripted pack that confirms a promoted rule reports
  `embedder.answering` on `/v1/status`.
  The test waits for that field before it reads the prompt hook.
- A server test now checks that a write on the connection keeps the seat
  the server announced at connect.
- Any token of a guard's name in a move closure ends that guard,
  including a parameter or a field label.
  A let of the same name in the body still leaves the outer guard in
  place.
- Remember's pack-start check posts once while the pack is starting,
  retries, and then stores the lesson.
- Repeated cases are folded into one table each.
  A check that was the only guard of a behaviour stays.
- Search, doctor, sitting, hook, plugin, and terminal tests wait on a
  request, a poll count, or the child exiting.
  A quiet gap or a short wall-clock cap is no longer the signal those
  tests use.
- Tests no longer race on the shared process environment when the suite
  runs in parallel.
- Tests that need a closed pack port keep that socket until the check
  finishes.
- The closed-port wake test puts a packset stub on PATH, so it counts
  the writer start on a machine without the sibling tools.
- The pack-start test helper is a child subreaper and reaps only the
  descendants that run started.
- That helper signals only a process it spawned or a group it created,
  and it names a unix socket by the listening inode.
- The packaged release pin test no longer races other tests on the
  process environment.
- The process-state isolation check no longer passes a test that drops
  its guard before the test ends.
- Before the first socket closes, the test for a restarted writer binds
  a new listener on the same port.
- The restarted-writer check tells the new listener by its port and its
  receive buffer, then accepts one new connection.
  A TCP socket's inode is 0 on Darwin.


## 0.46.0 (2026-11-26)

### Features

- A project can keep a versioned workflow skeleton and run it as a
  ticket graph.
  `ljos workflow define` stores the Org file as a deed.
  `ljos workflow` with `--start` files one ticket per step, with block
  edges for dependencies.
  A signoff step waits for the other steps, open blockers, a consensus
  on `ship` and any required deed.
  `ljos workflow revise` folds notes from a run back into the next
  skeleton version.
  `ljos workflow render` writes a public Org page and checks it.
  A parent that already runs a skeleton cannot start the feature
  workflow.
  A dependency listed twice is refused when the skeleton is defined.
  Step kind is read from the ticket tags, so a later note cannot change
  it.
  A `--var` argument that is not key=value is refused without repeating
  the argument.
- Add `--public` to `ljos remember`, `ljos prefer` and `ljos rule`, and
  `ljos memories review --public ID`, to mark a lesson, preference or
  rule as one the person chose to publish.
  Nothing is marked unless it is asked for.
  Repeating a private lesson with `ljos remember --public` marks that
  row public.
  `ljos memories review --public` records a project from `-p` or the
  checkout when the row names none.
- Add `-p` and `--tag` to `ljos prefer` and `ljos rule` to record a
  project and tags on the row.
  With neither flag nothing is recorded.
- Add `ljos handbook` to write the lessons, preferences, rules, tickets
  and workflows marked public as one Org document.
  Nothing unmarked is exported.
  A marked item that reads as private stops the export.
  `ljos handbook` then names the item and the kind of match, and writes
  nothing.
  Refuse banned product terms and credential phrasing such as
  `the password is hunter`, `the pin is 4921`, `curl -u user:pass` and
  `sshpass -p`, in the public-text screen.
  The screen reads an address that follows a letter and a dot, as in
  `e.g.10.0.0.1`.
  A private quad inside a longer dotted run is refused, as in
  `1.10.0.0.5`, and only a public quad written in decimal is spared as a
  version, as in `v1.10.0.0`.
  A `_` beside a number or an IPv6 address does not hide it, as in
  `_10.0.0.5_` or `_2001:db8::1_`.
  The screen reads a numeric internet address as the C library's
  `inet_aton` does.
  Each part may be hex, octal or decimal, of any length, so
  `00012.0.0.1` and `0x0000000a.0.0.1` are refused.
  A private number of one to three parts, or a bare integer, is refused
  only beside an address word, a port, `//` or `@`, as in `ip 10.1` and
  `ping 167772161`.
  `//` and `@` count on either side of that number, and a letter
  directly before a private dotted quad does not hide it.
  A handbook line is bookkeeping only when it is a state change of the
  form `State "DONE" from "TODO"`, a `CLOCK:` line with an org time, or
  a noted, claimed or finished line that names one seat.
- `ljos start` and `ljos_start` print a Cloud-agent brief rules block
  for a cloud-agent phrase, a kit beside build, land, or handoff, a
  format-patch or patch-only task, a `--brief` flag, or a cloud label.
  The block is the stored lesson whose title or text is Cloud-agent
  brief rules, read through the recall a start already runs, and a
  lesson past 4096 bytes is cut.
  The built-in rules stand in when that lesson is absent, and the
  handoff directory in them is `LJOS_HANDOFF_DIR` or a placeholder when
  that setting is unset.
  An ordinary task, including one that only says brief, bundle, patch,
  kit, or handoff, prints nothing.

### Fixes

- A public lesson the pack did not take is not queued for a later
  replay.
- A seat with no absolute `HOME` checks every directory on the resolved
  `TMPDIR` path, not only the last one.
  Each must be owned by root or this user, and must not be group or
  world writable without the sticky bit.
- A seat with no absolute `HOME` is told its temporary state directory
  is removed when the command exits normally.
  A signal, `exec` or abort skips that removal, so the warning no longer
  says the state will be discarded.
- A seat with no absolute `HOME` makes its temporary state directories
  relative to the checked `TMPDIR` descriptor, and refuses them when
  their paths no longer name what it made.
- A seat with no absolute `HOME` refuses a `TMPDIR` that any user can
  write and that has no sticky bit, because another user could swap the
  state directory there.
  The refusal names `HOME` and `XDG_STATE_HOME`.
- A sitting on a decision now gives the panel its own pack budget, the
  interactive one, so the panel is written when doctor, sync and the
  earlier sections used up the sitting's one-second memory read.
  Before, a slow crates.io answer to doctor, or a loaded machine, left
  the panel with no time and it printed
  `the panel could not be written: persona: GET /v1/atoms?kind=persona failed: io: the pack did not answer`.
- A skeleton start that was cut short no longer leaves the parent
  unusable: the index records the run before the first tracker write and
  each step as it is filed, and the next start files the rest.
  A ticket filed just before the cut is taken up, not filed twice.
  A start cut short after the create takes up only the ticket that
  carries the token the index held before that create, and writes its
  step note.
  A ticket with the same step tags and no token is left alone.
- A workflow error about a skeleton that is not stored writes `<value>`
  for the name you typed.
- Applying a settled skeleton revision moves only the run the skeleton
  index recorded for the proposal, and only while that run still pins
  the version the proposal was filed against.
  Moving the proposal ticket under another parent, or applying it again,
  no longer moves any other run.
- Keep a workflow run bound to its first skeleton metadata and
  note-identified steps unless a settled revision replaces the skeleton.
- Keep workflow run state only in the skeleton index, validate every
  pinned step ticket, bound address scans, and preserve public
  fingerprints and trailing Rust paths.
- Make a hook stop after the first pack read that times out, so a hung
  pack costs one 400 ms wait instead of two.
- Mark a handbook workflow only with the exact header line
  `#+public: yes`, outside any block, and read its title from the same
  header.
  Another case, value, spacing, tab or trailing space does not mark it,
  and neither does a line that ends in `\r\n`.
  Replace the id of a ticket the page leaves out with
  `external dependency` in every string the handbook prints, with or
  without `--tree`.
  That covers lessons, preferences, rules, workflow names and titles,
  `--title`, and a ticket's title, body and notes.
  The match reads one canonical escape layer and ordinary line wraps.
  It also reads Org emphasis marks and `_` in place of the hyphen.
  The handbook replaces a known project name followed by a hyphen and
  the tracker's `id_length` characters of `0-9a-z`, letters alone
  included, and nothing else: `iso-8601`, `CVE-2024-3094` and `Nov-2026`
  stay.
  Write the `--out` file through a temporary file and a rename, so a
  failed write leaves the earlier file whole.
  Refuse a symbolic link, a file that is not regular and a read-only
  file as `--out`, name the path in a write error, and treat
  `--out /dev/stdout` as stdout.
  Resolve a directory `--out` to `faq.org` first, and check only that
  file for the export and for `--check`.
  The rename targets the path itself.
  It replaces a link swapped in after the check and does not write
  through it.
- Public render refuses Org export constructs, model names, credential
  shapes, mailboxes and private addresses.
  `workflow define` and `workflow revise --apply` take a skeleton lock
  and replace the index through a new file.
  A retried apply of the same body does not store another version, and
  an applied proposal is closed.
- Public render refuses a secret or an email split across two lines,
  including `(at)` and `[at]`.
  The public page lists workflow edges in an example block and is
  refused when that page contains a babel source block.
- Public render refuses secrets, private paths, characters outside the
  public set, unsafe `--var` values, and a `:ROLE:` that names a seat.
  A second `workflow revise --apply` on the same proposal is a no-op,
  and `--start` waits 30 seconds for the run lock.
- Refuse `--public` under a runner on `ljos remember`, `ljos prefer` and
  `ljos rule`, as `ljos memories review --public` already did.
- Refuse unsafe workflow starts before writing, serialize every start on
  one parent, validate workflow variables and sign-off steps, preserve
  fields when marking memories public, and keep public handbook prose
  and multi-project rows.
- Stop a usage error from repeating a value you typed.
  The line names the flag or the command word and writes `<value>` for
  the rest.
  The hint for `ljos completions` with no shell writes `<value>` for the
  value of a global flag.
- The doctor and sitting row for a crates.io that does not answer names
  `ljos doctor` as the next command.
  The first-run tests stub crates.io as unreachable, so their rows no
  longer depend on the network.
- The handbook and workflow screens now classify the same canonical
  text.
  They decode one layer of percent, HTML, `\u`, `\x` and
  quoted-printable escapes.
  They normalize line breaks and spaces and fold allowed symbols to
  plain keyboard characters for detection.
  They find a path, an email address or a secret cut by an ordinary line
  wrap.
  Addresses are found within one line.
  An address broken across lines on purpose is not caught.
  The screens refuse addresses in `10.0.0.0/8`, `127.0.0.0/8`,
  `169.254.0.0/16`, `172.16.0.0/12`, `192.168.0.0/16` and
  `100.64.0.0/10`.
  Every private dotted quad is refused.
  A public dotted quad is refused unless it is a resolver, a netmask or
  a version-context quad written in decimal.
  A netmask is ones then zeros, as in `255.255.240.0`, so `255.0.255.0`
  is refused.
  Version context is a version word before or after the quad, or a `v`
  glued to it, as in `v1.10.0.0`.
  A private number of one to three parts, or a bare integer, is refused
  only beside an address word before or after it, a port, `//` or `@`,
  as in `127.1 host`.
  A backtick or verbatim span does not hide an IPv6 address such as
  `::a`, and an IPv6 address after a dot, as in `x.::a`, is refused.
- The handbook export and `workflow render` refuse a character outside
  the public set, written or decoded from an escape, as `character`,
  with no placeholder.
  The public set is the printable keyboard characters, the line break
  and every other character the documentation uses.
- The identity check takes the GitHub <noreply@github.com> committer
  only on a merge whose one signature `gpg` reports with a `VALIDSIG`
  primary key fingerprint the gate pins, so a pull request merged on
  github.com passes and a GitHub-committed commit that is not such a
  merge fails.
  A merge signed by a key the gate does not pin, or by an expired or
  revoked key, fails with a message that names the commit, the key and
  the files to update when GitHub changes its web-flow key.
- The org export keeps the sentence that names the ljos version in a
  page description, including the getting-started sentence past 220
  characters.
  The doc export check fails when an org or reStructuredText page names
  an ljos version other than the crate version.
- The public-text screen reads every IPv4 and IPv6 literal with the
  standard parsers, at any start and end inside a run of hex digits,
  colons and dots.
  A non-public address is refused next to any letter, digit or
  separator.
  A run of any length is read in linear time, so a long OID, dot leader,
  hex dump or fingerprint is refused only when a piece of it is an
  address.
  A bare `::` after a separator, at a line start, or as a Rust path
  still passes.
- The public-text screen refuses non-public addresses after every
  separator and at word edges, while keeping numeric Rust paths.
- The public-text screen uses one range test for a non-public address.
  Loopback, unspecified, private IPv4, link-local IPv4 and IPv6, unique
  local, site-local, multicast, documentation, benchmarking,
  carrier-grade NAT, and the IPv4-mapped or IPv4-compatible form of any
  of those are refused.
  A zone suffix is stripped before the address is read.
  A Rust path, a version string or Title Case words spare a candidate
  only when that test is false, so `v10.0.0.1` and `V127.0.0.1` are
  refused and `Face::Fade` and `Dead::Beef` stay.
  A candidate starts at the beginning of a run and after every separator
  in it, a dot, a single colon, a slash, an equals sign, an at sign, a
  parenthesis, a bracket or a backtick, so `a.fe80::1` and
  `cafe.fd00::1` are refused.
  A lone `::` with no hex digit on either side inside the same token is
  not an address, so `term :: description` and the `` `::` `` token
  stay.
  `addr=::`, `ip=::` and `addr=::1` are refused.
- The shell guard now labels a write to every default curl config curl
  7.x through 8.23 reads, including `$XDG_CONFIG_HOME/curlrc`, which
  curl 8.10.0 and later opens.
  The files are
  `$CURL_HOME` (`.curlrc`, `_curlrc`, and `.config/curlrc`), `$XDG_CONFIG_HOME`
  with and without the leading dot, `$HOME`, the passwd home, and
  `.curlrc` and `_curlrc` under `%USERPROFILE%`, `%APPDATA%` and
  `%USERPROFILE%\Application Data`.
- The shell guard now treats an empty
  `$XDG_CONFIG_HOME` or `$XDG_DATA_HOME` as unset when it fills in a
  written path.
  An empty `XDG_CONFIG_HOME` no longer adds a relative `git/config` to
  the protected writes.
  A file named `_curlrc` stays a curl config on every platform, because
  a Linux build under WSL can run Windows `curl.exe`, which opens that
  name.
  The guard's notes on curl now say that `.config/curlrc` is read only
  when `XDG_CONFIG_HOME` is unset, and that curl 7.65 also opened
  `_curlrc` on MS-DOS.
- The sign-off gate reads its steps from the pinned skeleton and the
  step ids `--start` recorded in the skeleton index.
  Retagging a step, its kind, its quorum or its deed flag no longer
  skips or lowers the gate.
- The skeleton index refuses a stored skeleton body whose sha256 does
  not match, so an edited body cannot lower the sign-off gate.
- Ticket search loads the vissue corpus and shared Org setup files once,
  reuses that load for finish hints, and never retains claim facts after
  the search call.
- Ticket search reads the claim of a repeated ticket id from the heading
  it shows, not from another heading with that id.
  The search finish hint again names a ticket claimed by this
  conversation's `LJOS_HOLD` holder when that holder is not the seat
  name and no hold file names the ticket.
  That hint names finish only when the holder claims the heading search
  shows, not when it claims another heading with the same id.
- Tracker commits and merges take their author and committer from git
  config, not from identity the calling seat exports.
  A ticket commit, a tracker push's merge or rebase, the merge
  `ljos sync` and `ljos inbox --sync` make, and the user-rules merge and
  commit all drop `GIT_AUTHOR_*`, `GIT_COMMITTER_*` and `EMAIL`, and the
  `user`, `author` and `committer` names and emails and any include in
  `GIT_CONFIG_PARAMETERS` or `GIT_CONFIG_COUNT`.
  A non-UTF-8 `GIT_CONFIG_PARAMETERS` is read as bytes, as git reads it.
  A `GIT_CONFIG_COUNT` git would refuse is refused with one line that
  names it; `ljos sync` used to abort on
  `GIT_CONFIG_COUNT=99999999999999`.
  The doctor's `git identity` row asks git the way a tracker commit
  does, so an identity exported only in the environment is a warning.
- Use one credential matcher for the public-text export and for the
  prompt excerpt `ljos remember` keeps.
  An export now refuses what the excerpt already redacted: a
  key-prefixed word (also in quotes, brackets or Org marks), an
  assignment with a value (`password==x`, `secret::x`), and `pw:` like
  `pass:`.
  It also refuses a 24-character run of letters and digits, also when
  cut by `-`, `.` or `_` with an 8-character mixed piece, or cut over
  lines with neither half 24 long.
  The export still reads as prose a marker with no value, a capitalised
  `Token::Eof`, a slug with no mixed piece of 8 or more characters, and
  a hex run of 32 or more; the excerpt redacts those.
- Whether a pack answer carried the token is now kept for the thread
  that read it, so a person's preference stays on the prompt when
  another thread of the same process reads that pack by id at the same
  moment.
  Before, that other thread's refused bare read marked the shared socket
  as unproven, and the hook dropped the preference it had just found and
  printed no note.
- While `workflow revise --from` reads the stored skeleton, files the
  proposal and writes the index back, it keeps the skeleton lock.
  A `define` or `--apply` that ran in between is no longer overwritten
  by the older copy.
- Workflow rendering now refuses sensitive author text with
  line-specific diagnostics and keeps accepted prose unchanged.
- `ljos claim` with no id reads a claim refusal from the top error
  again, and reads the whole error chain only for the node-creation
  collision, so a deeper cause that mentions a claimed status stops the
  claim instead of passing the ticket over.
- `ljos habit NAME VALUE` says `was X (age), now Y` instead of
  `now closed`; the habit stays open.
- `ljos remember --public` refuses to mark a row that names another
  project, and leaves the row as it was.
  A public repeat that matches a private row in other words or through
  an alias publishes the words of the repeat, not those of the private
  row.
- `ljos search` prefers tickets in the seat's own project or repo over
  other projects' tickets.
  `LJOS_PROJECT`, the checkout's project, `vissue identity`, and the
  name of the git checkout name the seat's project; a project the query
  names counts the same, and a project the seat's facts name comes next.
  A ticket in a farther project comes after nearer ones, and one that
  misses a query word moves down: below the seat's memories when the
  seat filed, claimed or noted it, and to the end of the page otherwise.
  A word-ranked `ljos search "LTO metatensor link"` on seat amsel-paper
  had printed nine other repos' tickets that each shared one word with
  the query.
- `ljos search` reads each tracker ticket once per query, and works out
  once per query word whether that word is in every title.
  A query of two or more words that shares one word with many titles had
  re-read every title for each of them, so `ljos search "store mount"`
  took 36 s on 0.45.4 against 6.5 s on 0.44.0 over a tracker of about
  24,000 tickets.
  A long query with digits and hyphenated words, such as
  `ljos search "anneal 168 restack3 default-on gate"`, could run for
  minutes the same way; each title word is now read once however long
  the query is.
  Reading each ticket once does not by itself change which tickets a
  search prints or their order.
- `ljos workflow --start` refuses a step when more than one child
  carries the attempt's `filing-` tag, and the refusal now names that
  tag and every such child.
  It says to remove the tag from every one of them except the child to
  keep, then start again.
  Closing a child did not clear the refusal, because a closed child
  still matches.
- `workflow --start` finds the per-run lock directory of a tracker whose
  `.git` is a file without following a `GIT_DIR` exported to it.
  Two starts under different exported repositories now share one lock.
- `workflow --start` returns an error when the per-run lock file cannot
  be opened or locked.
  A mode `000` lock no longer lets concurrent starts file the same
  steps.
- `workflow define` writes the deed temp file with `O_EXCL` in the temp
  directory.
  A symlink planted at that path is not followed, so the link target
  stays unchanged.
- `workflow render --var` fills a placeholder in the skeleton title as
  well as in the steps.
- `workflow render` names the `--out` file it cannot read or write,
  instead of saying the store is not writable.
  It refuses an `--out` that is a symlink or not a regular file, and
  puts the page in place through a new temporary file instead of writing
  into the old one.
- ljos no longer panics when a variable in its environment is not UTF-8;
  the scans for runner sessions, turn ids and `LJOS_` settings skip that
  variable.

### Documentation

- The command reference says every `workflow-warning` exits 1, and the
  handbook and workflow how-tos describe the pinned sign-off gate.
- The handbook and workflow how-tos define the accidental-leak threat
  model, one-layer decoding and the public character set.
- The workflow how-to and `workflow render --help` describe a refusal,
  and the doc export check fails when `docs/source/howto-workflow.rst`
  drifts from the pandoc export.
  The check also finds Org pages that changed without their
  reStructuredText page.
  The base exporter exports both revisions of each such page, and the
  check fails if they differ.

### Miscellaneous

- A guard test seat directory reads its root under the env lock and
  takes a random name, so it no longer lands inside, and is removed
  with, the directory another test set as `HOME`.
- A test pins that the row written back after a refused public mark is
  not public.
- A workflow render test checks title, step title, role and body fields,
  then scans the rendered page, using a fixed seat roster.
- In the library tests the seat an MCP client announced is kept per test
  thread, so a test that announces a seat no longer makes
  `a_shared_name_does_not_occupy_the_whole_host` resolve that seat
  instead of `seat`.
- The bare-claim race test fails with the seat's output when a seat does
  not reach the upsert gate or does not exit within a deadline, instead
  of blocking until CI stops the job.
- The bare-claim race test has one deadline from its start, reaps a
  killed seat within a short grace, and stops reading a pipe an escaped
  process still holds, so nothing in it can wait without bound.
- The crates.io stand-in in the first-run tests writes down every URL
  the seat asks curl for, and the README walk and the confused-order
  walk fail when the seat asked for anything but a crates.io version or
  skipped that lookup, so a step that reads the network again shows as a
  failure instead of passing while the network answers.
- The docs screen test counts an email at `example.com` as a quoted
  example, so the sitting how-to that quotes `sha-2@example.com` passes
  it.
- The first-run check that crates.io did not answer installs the failing
  `curl` after the registry stand-in.
  Before, that stand-in replaced the stub, `ljos doctor` got an answer,
  and the check found no `crates.io` row.
- The first-run seat's `curl` stub runs the `curl` on the test's `PATH`
  for anything but crates.io, instead of `/usr/bin/curl`.
- The first-run test answers the crates.io version lookup doctor makes
  from a `curl` stand-in on the seat's `PATH`, so it no longer reads the
  public network and no longer fails when crates.io does not answer.
- The guard shim temp-home test takes the environment lock before it
  makes its directories.
  A test that points `TMPDIR` at a directory it deletes could otherwise
  remove them while the test ran.
- The guard shim test holds the environment lock, so its directories are
  no longer made under a `TMPDIR` another test points at a directory it
  deletes, and it no longer fails with `No such file or directory`.
- The org-lint harnesses load `ob-dot`, so Org 9.8, which maps `dot` to
  `graphviz-dot-mode`, does not call the dependency graph block an
  unknown language.
  The handbook unit test runs Org 9.8's misplaced-heading check itself
  on every Org version, with only the backslash that escapes a line
  starting with stars exempt.
  The macOS unit tests set `LJOS_TEST_REQUIRE_TOOLS=1`, and both CI jobs
  load `ob-dot` when they check the installed Org.
- The org-lint tests find `emacs` on `PATH` instead of `/usr/bin/emacs`,
  skip with one line naming `apt-get install emacs-nox` when it is
  missing, and fail with that line under `LJOS_TEST_REQUIRE_TOOLS=1`.
  The Linux cargo test job installs `emacs-nox` and the macOS job
  installs `emacs`, so all three org-lint tests run in CI.
- The tool-call record test points `TMPDIR` at a directory it does not
  remove recursively, so a test that made its temp directory there while
  it was set, such as the guard shim test, no longer loses its shim and
  working directory with `No such file or directory`.
- The tracker-place test
  `a_trackers_own_repository_is_not_a_product_checkout` takes the
  environment lock and clears the tracker variables before it runs.
  Without the lock it read the `VISSUE_PREFIX` another test sets for a
  moment, and its git steps could follow the `GIT_DIR` and
  `GIT_WORK_TREE` other tests export, so it failed now and then on a
  busy run.
- The twenty-call hook test bounds RssAnon plus RssShmem at the stdin
  read, and how much that grows afterwards.
  The caps are 4096 KB at the read and 1024 KB of growth.
  File-backed pages, including the debug executable, stay out of the
  figure.
  A call with no reading of the live child after stdin is closed fails,
  as does a call that exits before that read.
- `.gitignore` hides a `ljos` state directory inside a crate again, and
  the cargo test job fails when the suite leaves one in any crate.
- `CommitLock::acquire_by` keeps its `Option` return and its callers
  keep their behaviour.
  `CommitLock::try_acquire_by` returns the open or `flock` error for a
  caller that must not go on without the lock, and `workflow --start`
  uses it.
- `scripts/changelog-check.py` runs in the changelog CI job.
  It fails a patch version that has a `feature` or `removal` fragment
  waiting, and a release after 0.45.4 with a Features or Removals
  section under a patch number.
  It also fails a release, or a set of waiting fragments, that states
  one change twice, as 0.45.4 did for the `url` 2.5.9 bump.
  It fails when `CITATION.cff` `version` or `date-released` differs from
  the newest released heading.
  `CHANGELOG.md` 0.45.4 now says that bump once.
- `scripts/release-install-check.sh` now fails when
  `crates/ljos-cli/release-pin`, the copy the published crate embeds,
  differs from `.github/release-pin`.
  It also fails when the fallback list in `scripts/install.sh` names a
  different set of tools or versions.
  `CONTRIBUTING.md` and the pin file now name all three places the
  installer release pin is written.


## 0.45.4 (2026-11-24)

### Features

- An atom sync (kkma) now adds only a segment of the new atoms, and only
  a compacting sync folds the log into a new snapshot.
  A large store no longer pays for the whole log on every sync, and one
  piece that does not open no longer stops an export or drops atoms.
- `ljos deed --show ACCESSION [--out FILE]` prints a stored file's
  bytes, or writes them to a file, after `deedar evidence` passes and
  the copy in the store hashes to the digest the deed names.
  A missing or altered copy exits 1, names the deed, and prints nothing.
  The `ljos_deed_show` MCP tool reads the same way.
- `ljos file --from FILE` files one ticket per row of a JSONL or CSV
  file (title, body, tags, parent, priority, type) in one tracker commit
  and prints the new ids one per line, so 150 rows are one commit rather
  than 150.
  A row that cannot be filed files none of them: the error names the row
  and the tickets written before it are taken back.
  The `ljos_file_from` MCP tool takes the rows inline or a file path.
- `ljos table ISSUE --add FILE.csv [--name NAME]` checks a CSV (a header
  row, the same column count on every row, UTF-8, at most 8 MiB), stores
  it in `deedar` and cites it on the ticket in one tracker commit, so a
  scoreboard is one deed rather than one ticket per row.
  Adding the same name again makes the next version, which supersedes
  the one before, and `ljos current` on an older accession names the
  newer one.
  `ljos table ISSUE` lists the tables with rows, columns, version and
  accession, and `--show NAME [--version N] [--csv|--json]` prints one
  after the same check `ljos deed --show` makes.
  The `ljos_table` MCP tool does the same.
- A tracker board of 1 MiB or more is split into one file per issue
  under `issues/` on its next tracker write, in one commit with the
  board and every issue file, as `vissue migrate-ledger` does.
  A split whose commit fails is rolled back and the board stays one
  file.
  A split left on disk without its commit is committed whole before the
  next write.
  Files a killed split left are removed before the next split, and a
  write that waits out another writer's split still records its seat
  line.
  Each later claim, note or finish appends to that issue's file and
  commits it alone, so history grows by about the size of the event
  instead of the size of the board.
  `LJOS_TRACKER_SPLIT_BYTES` sets the size, and `0` never splits.
  A rebase that meets the same per-issue file on both sides keeps both
  sides' records.
- Tracker notes within 60 seconds of the checkout's last tracker commit
  now share the next commit, instead of making one commit each.
  A held note stays on disk and on the pending list until a commit
  carries it.
  The first note after the window commits it, and so do any other
  tracker write, a push, the end of the session and the exit of the
  process that wrote the note.
  Its body names every held note.
  Only a plain note waits.
  Claims, ballots, finishes, filings and notes on options commit at
  once.
  A push commits every held note, also one missing from the pending
  list, and a commit forgets only the held notes it carried.
  `LJOS_TRACKER_BATCH_SECS` sets the window, and `0` commits every
  write.
- `ljos` now wraps human prose to the terminal width.
  `ljos` wraps prose that it prints through its output module when the
  stream is a terminal.
  This covers messages, listings, pages, help and the panic message.
  On a terminal, a `COLUMNS` value that is a whole number from 1 up sets
  the width.
  `ljos` raises a width below 20 to 20 and lowers a width above 240 to
  240\.
  When `COLUMNS` is unset, 0 or not a whole number, `ljos` reads the
  terminal's own width with the same limits.
  `ljos` does not wrap on a terminal that reports a width of 0.
  `ljos` never wraps machine output, on stdout or on stderr.
  Before it dispatches a command or writes, `ljos` decides the output
  kind once from the command-line arguments.
  Machine output is any run with `--json`, `--porcelain` or `--out -`, a
  hook, the hook server, the tool server, and JSON lines and
  tab-separated rows.
  This includes hook queue admission and its fallback line.
  `ljos-mcp` never wraps anything it writes.
  Output to a pipe or a file is unchanged.
  A program that `ljos` runs with the terminal writes to it directly,
  and `ljos` does not wrap that output.
  The passphrase prompt on `/dev/tty` is not wrapped.
- `tcb_check_in_with_env` runs a guard check with extra environment set
  only on the `ljos-policyd` child.

### Fixes

- A project name written with a hyphen or an underscore in a sitting
  title, such as `oak-tree` on project `oak-tree`, counted as a title
  identifier, so `Fix the oak-tree draft` kept
  `The oak-tree damper needs oil.`.
  A title word is now the project name when its pieces, split at a
  hyphen, an underscore or a change of case and taken in lower case, are
  exactly the project's pieces, so `OAK_TREE`, `OakTree` and `a-b` on
  project `a-b` are left out too.
  A word with any other piece, such as `sha-2` on project `sha-1`,
  `oak_2` on project `oak` or `to-oak` on project `for-oak`, still keeps
  the lesson that names it, in the title, in the issue's body, or as one
  segment of a URL or a path such as `https://example.com/sha-2/issues`.
- A sitting read another ticket's id from a lesson with ASCII letters
  only, so `On café-1-wxyz the damper needs oil.` on `café-1-lk1e` was
  shown as if it were about this issue, and `école-2 must run weekly.`
  on project `cole` was dropped as a `cole` ticket.
  That id is now one of the same words the rest of the sitting reads,
  compared in lower case in any script, so the first lesson stays out
  like `On sha-1-wxyz the damper needs oil.` on `sha-1-lk1e`, and the
  second is shown.
- A sitting title or body word beside a dot, a colon, an `@`, an
  apostrophe, a `?` or a `#`, such as `sha-2` in `sha-2.txt`,
  `sha-2:8080` or `sha-2@example.com` on project `sha-1`, was not an
  identifier, so the lesson that names it was dropped, and a letter
  outside ASCII was cut from the word, so `école-2` was recorded as
  `cole-2` and `café-2` was dropped.
  A word is now a run of letters and digits in any script, or such runs
  joined by `-` or `_`, every other character ends it, and the word is
  kept as written, so those lessons are shown and `a-b`, `OakTree` and
  `sha-1` on their own projects are still removed.
- A sitting title whose only strong word was the project name, such as
  `Review the kiln` on project `kiln`, ended with no subject words and
  dropped a lesson such as `Review lessons weekly.`.
  The project name now comes out before weak words are judged, so that
  title has `review` as its subject, the same as `Review` on another
  project.
- A sitting's due list kept a lesson that only shared weak words such as
  review and order, and the due count listed those lessons with this
  issue.
  Due cards keep a lesson whose share of the issue's subject words,
  times the memory's weight, reaches 0.34.
  This seat's own lesson weighs 1.15, so a share of about 30 percent
  clears it, and a lesson of weight 1 needs 34 percent.
  The project name is not a subject word, in the title or on its own
  line, and a lesson that shares only that name stays out.
  An identifier in the title, such as review_order, keeps a lesson that
  contains that name.
  The timeline lists those related memories.
  The sitting's recall list uses that same rule, so a lesson that only
  shares weak words is not what the seat remembers for the task.
  A lesson filed on another issue in the same project follows that rule,
  and only a tag for this issue skips it.
  When the issue's text and history together have no strong word, the
  older word list is the subject.
  A pack read that fails still applies the same rule to the slot's word
  matches.
  When none of the due lessons name the issue, the verbose due section
  says nothing relevant is due, and the short form leaves that line out.
  An empty pack still says this seat has remembered nothing yet.
- A snapshot of this machine's atom log that `age` could not
  authenticate stopped every sync with new atoms with
  `failed to decrypt and authenticate payload chunk`.
  The next sync now seals the atoms the pack lists whole into one new
  snapshot once and prints a warning, as it does for a segment that does
  not open, so a peer takes the same atoms as from a log that opens, and
  an atom the pack no longer lists is dropped as on any sync.
- A sync past 64 atom segments folded them into a new snapshot, so the
  whole log was sealed into the tracker again every 64 changes.
  A sync now only adds a segment of the new atoms, and only
  `ljos sync --compact` folds.
- A sync skipped this machine's atom log whenever `plain.sha256` matched
  its atoms, so a changed hash in the checkout hid an added or dropped
  atom and was committed as it was.
  A sync now skips the log only when this home noted, in a signed note
  keyed to the bytes of the snapshots and segments, that they open to
  those atoms, and never reads what `plain.sha256` says.
- A sync staged every snapshot and segment of this machine's atom log as
  it was in the checkout, so a sealed piece that was changed or removed
  there was committed that way, even by a sync with nothing new.
  A committed snapshot or segment that differs from `HEAD` is now left
  out of the commit, and only `ljos sync --compact` commits a removal.
  A new snapshot or segment now takes the seq one past every piece in
  the checkout and in `HEAD`, and `ljos sync --compact` removes a piece
  only after it reads its new snapshot again and that snapshot, at a
  path `HEAD` does not have, opens to every atom the pack lists; a
  snapshot or segment that still differs from `HEAD` after the fold
  stops the compaction before it commits.
- A sync staged this machine's whole atom directory, so the temp file of
  a write that was cut off was committed, even by a sync with no new
  atoms.
  A sync now stages only the snapshots, segments and plaintext hash.
- A sync trusted any plaintext it had kept of a sealed atom log, so a
  changed or stale kept file could drop a new atom or keep a removed
  one, and the plaintext hash written after it kept the error after the
  files were removed.
  A kept plaintext is now used only when its signature, made with a
  random key kept in `sync/kept.key` below the state directory, agrees
  with the ciphertext it names, and is read again with `age -d`
  otherwise.
- A sync whose own atom log did not open on this machine removed the
  unread segments and sealed the rest of the log again, up to the whole
  log in one new segment.
  It now removes nothing and seals the atoms whole into one new snapshot
  once, or, when this machine's key is not a recipient, writes nothing
  and prints a warning that names `ljos sync --key`.
- A tracker write such as `ljos note` waits up to
  `LJOS_TRACKER_LOCK_WAIT` seconds, 20 when unset, for another writer's
  commit lock, as the docs say.
  It waited two seconds, while a background push keeps that lock until
  git exits, so a note during a push was left uncommitted until
  `ljos sync`.
- Atoms that waited while this machine's own atom log did not open were
  not exported by later syncs, even after this machine was a recipient
  again; only `ljos sync --compact` sealed them.
  A sync now seals them whole into one new snapshot once this machine
  can open what it seals.
- Drain PTY reader threads after child exit in terminal tests and make
  `search_raw_rows` and `old_terminal` deterministic offline without
  network fetches.
- Each sync ran `age -d` on every snapshot and segment of this machine's
  own log to find what was new, and a large log that did not open in
  time left the sync unable to add atoms.
  A sync now keeps the plaintext of each piece it seals, so its next
  sync reads its own log without `age -d`.
- The plaintexts a sync keeps of sealed atom logs were written as files
  of mode 0644 in a directory of mode 0755.
  They are now files of mode 0600 in a directory of mode 0700, as
  `age.key` is.
- Tighten identity-gate coverage for `noreply@github.com` committers,
  seed `old_terminal` from documented legacy atom fixtures, assert
  legacy atoms stay unverified through `ljos doctor`, punctuate the busy
  pack doctor row like other command tails, and make person gate and key
  tests assert PTY output that `finish_reading` drains.
- `ljos file --from` files a row with no parent under the held issue, as
  `ljos file` does, and says so on stderr; `--top` now works with
  `--from` to file such rows at the top.
  Before, the batch ignored the hold and refused rows with no project.
- `ljos file --from` files each row in its parent's project, as
  `ljos file --parent` does, instead of putting every row in the project
  of the first parent; a refused row takes back every project the batch
  wrote.
- `ljos file --from` refuses a CSV whose header names a column twice
  once spaces are trimmed, such as `title` and `title `, naming both
  columns, instead of keeping the second one's values.
- `ljos file -p .` and `-p ..`, a project name that folds to one of them
  under Unicode NFKC such as U+2024, and the same name on an MCP tool,
  are refused as project names, so a ticket is no longer written to
  `issues.org` beside the prefix directory, in the prefix directory, or
  under a dot-named project directory.
- `ljos mcp` refuses a tool call whose arguments include a name the
  schema does not list, names the unknown name and the accepted ones,
  and does not run the tool.
  Tools that take an issue id accept `id` as an alias for `issue`.
- `ljos seat add` and `ljos seat grant` run in a directory that only
  vissue would guess as the tracker now stop with the `No tracker found`
  line, and no longer write `vissue.toml` and a commit lock into a
  product checkout.
- `ljos seat add`, `ljos sync` and `ljos mesh pull` no longer create the
  default tracker directory under the data home when a checkout has its
  own untracked `vissue.toml` and `ljos onboard` has not run.
- `ljos sync --compact` removed every snapshot and segment of this
  machine's atom log even when one did not open on this machine, so
  atoms that only those pieces carried were lost.
  It now exits non-zero, names `ljos sync --key`, and removes nothing
  when the newest snapshot or a segment after it does not open in full.
  A damaged older piece no longer blocks it: once a sync has sealed the
  atoms whole into a newer snapshot that opens, `ljos sync --compact`
  folds from that snapshot and removes the damaged piece with the rest.
- `ljos sync` run in a checkout where no tracker is named now stops with
  the `No tracker found` line, and no longer writes `.gitattributes` and
  a commit lock into that checkout.
- `ljos table --add` no longer fails with `deed frozen` when a second
  table's name differs from the first only in case, `.`, `_` or `-`,
  such as `Scores` and `scores`: it passes deedar an accession of its
  own, with a short digest for a name deedar would fold, and refuses an
  accession another deed already uses.
- Keep runner stderr in call order when checking the final shell status.
  ([#18](https://github.com/leidarljos/ljos/pull/18))
- Write each concurrent hook trace row as one atomic append.
  ([#18](https://github.com/leidarljos/ljos/pull/18))
- Publishing an executable compiles on macOS.
  `st_mode` and rustix's raw mode are a `u16` there and a `u32` on
  Linux, and the permission bits pass through one conversion each way.
  ([#35](https://github.com/leidarljos/ljos/pull/35))
- A board split in a checkout reached through a symlink, as `/tmp` is on
  macOS, now commits the issues directory and its marker with the board.
  Paths are made relative to the checkout top with their existing part
  resolved, so a directory not made yet is still found under the top.
- A board split no longer leaves a sibling board it did not split on the
  tracker pending list, where a later push would commit another seat's
  change to it.
  Only the boards the split changed go on the list.
- A board split now writes its split marker before it adds its issues
  directory to the tracker pending list.
  A writer killed partway through the split no longer leaves a list that
  makes the next push commit issue files with no marker, and a push or
  flush drops such a directory from the list instead of committing it.
- A board split whose commit is refused is rolled back only when it is
  still exactly what the migrate wrote: the marker digest matches
  `issues.org`, the issues directory has one file per heading and
  nothing more, and no issue file has a record appended.
  A rollback no longer deletes a note or a new issue that reached the
  split first.
  The split is kept, and the write waits with it.
- A call that `env -i` starts under a `CURSOR_AGENT` shell now reads the
  hold its own `ljos sitting` wrote, so the doctor's sitting gate row,
  the `pre-push` sitting check and a stale-hold line from `ljos plan`
  find that sitting.
  Whether a call is an id-less Cursor agent, and whether `LJOS_HOLD` may
  name its claimant, is read only when the call's own environment
  carries a runner variable, the same rule the holder follows.
- A conversation id that only a parent shell carries no longer tags the
  holder, so `env -i HOME=... LJOS_SEAT=alice ljos seat` under that
  shell holds as `alice`.
  `ljos sitting`, `ljos seat` and the doctor's seat source row no longer
  name that parent's `CURSOR_CONVERSATION_ID`.
  The hold a sitting records, a hook's book and a blank
  `conversation_id` in a hook payload read the conversation the same way
  as the holder, so none of them names that parent's id either.
  A queued hook book is applied under the conversation the hook
  resolved, not one the drainer's environment names.
- A failed command's note shows the highest scored lessons.
  The pack's list order carries age, and a lower score listed earlier no
  longer takes a place ahead of a higher one.
- A first remember in a temporary home now prints only the memory-off
  error.
- A freshly written executable is published by rename from a temporary
  file written in another process, so a fork in this process does not
  keep a write descriptor on it.
  While another thread is still forking, that file now starts without
  failing with "Text file busy".
  `ljos offboard` publishes each file it puts back the same way.
  It no longer writes and chmods through a symlink left at the name of a
  hook that was not executable.
  When ljos removes its block from a git hook that keeps user lines, it
  publishes the hook the same way and keeps its mode.
  ljos flushes a copied executable to disk before the rename and the
  destination directory after it.
  Adding the ljos block to your own git hook now keeps its mode: a 700
  or 750 hook stays 700 or 750.
  ljos writes an executable inside a new directory of its own, beside
  the destination, before the rename.
  It never writes through a symlink another user left at a temporary
  name or makes it executable.
  A failed publish names the path it could not create or rename onto.
  When ljos rewrites a git hook, it drops setuid, setgid and sticky.
  When a hook lacks an execute bit, ljos gives one to its owner and to
  each class that can read it.
  `ljos git-hooks install` refuses a hook that is a symlink before it
  writes any hook.
  `ljos git-hooks uninstall` leaves a symlinked hook whose target has no
  ljos block and strips the other hooks.
  It refuses a symlink whose target contains the ljos block before it
  changes a hook, and the error names the link and its target and says
  to replace the link with a regular file.
  Rollback copies are flushed under unpredictable temporary names and
  published without replacing an existing final name, so a crash cannot
  leave a partial rollback at that final name.
  `ljos upgrade` skips a binary that already reports the release.
  It saves the old binary as `NAME.bak-pre-VERSION`.
  When that name is taken, it uses the first free
  `NAME.bak-pre-VERSION.N`.
  It reads the copy back before it replaces the binary, and names it in
  the output after the replace.
  An entry already at one of those names, of any kind, is left where it
  is and never counts as the rollback.
  Lint rejects rustix open, openat, chmod, link, symlink and rename
  calls.
  Each call except chmod can create or replace a hook, and chmod can
  change its mode.
- A loading encoder stays on the short doctor as info, so the first
  doctor does not count it as a row that needs action.
  Search still matches words until the encoder is ready.
- A search spends the start wait once, not once for `/health` and again
  for the search, so a pack that is slow to open no longer keeps a
  command waiting past `LJOS_SEARCH_WARMUP_WAIT`.
- A search, a recall and a sitting that meet a writer that is starting,
  busy or not running now answer with word-ranked hits from this seat's
  kept listing and print one stderr line that says which and names
  `ljos doctor`.
  The kept listing is named by the whole workspace, seat and token, so
  `a.b` and `ab` no longer share a file.
  A hook and a search open it without following a link and read it only
  when it is a plain file of this user, with one name, that no other
  user can write, in a directory of this user that no other user can
  write.
  Every directory above it, up to `$HOME`, must be this user's or root's
  and not writable by a group or another user unless sticky, and a link
  on that way, a linked `XDG_DATA_HOME` among them, is followed only
  when this user or root owns it and its target passes the same rule.
  A hook takes group and other write off that directory, and keeps
  nothing in a link.
  The listing is read only by a command that carries that token now, is
  used by a hook only when the file names this seat, and is written
  `0600` in a `0700` directory.
  A search no longer finds another seat's kept or attempt rows in the
  tracker's memory slot, and reads the slot's files only as plain files
  that not every user can write.
  A search, `ljos show`, `ljos forget` and `ljos memory integrate` read
  the slot's index and kept rows, and forget and integrate its receipts
  and watermark, only when the file has one name and no directory from
  the slot down to it is a link, so a pipe there, or where a slot
  directory belongs, no longer hangs them and a linked index or seat
  directory is not read.
  The `ljos doctor` line is quoted in whole code spans in help and docs.
- A seat that claims a ticket another seat minted and claimed a moment
  earlier is told who holds it, and no longer stops with
  `claim: could not mint a node`.
  A claim graph that cannot be read is reported as
  `claim: could not read the node` with the read's own error, and not as
  a failed mint.
  The node it holds is not minted over.
- A sitting that gives up on a tracker lock names the wall budget that
  ended the wait, such as the sitting wall budget.
  With no wall budget armed, the line still names the claim budget.
- A sitting whose pack read answers with no matching memories now prints
  `No matching memories for this task.` under its island heading instead
  of leaving that part blank, whether the writer searched or listed.
- A split commit stages the board, the split marker and each finished
  per-issue file.
  A young temporary a dead writer left in the issues directory, which
  the sweep keeps, is no longer committed with the split.
- A tracker checkout no longer stays "rebasing" after a sync is killed
  between replaying and restoring its autostash.
  The next tracker write clears that finished rebase with
  `git rebase --quit`, which keeps `HEAD` and the work tree and saves
  the autostash to `git stash list`.
  A rebase that still names a branch or a todo list, or was touched in
  the last two minutes, is left alone.
- A tracker commit that carries held notes now puts the count before the
  seat, `ISSUE VERB with N held by SEAT`, so `ljos log --seat` and the
  usage table count it.
  Subjects with the count after the seat, from older history, still
  read.
- A tracker file write that fails or panics no longer leaves a
  `.NAME.tmp.*` file beside the board.
  The first tracker write in a process removes such files in the board's
  directory and its `issues/` directory once they are an hour old and
  the process named in the file is no longer running.
- A tracker lock line for a wait of 1 to 99 ms past a whole second
  printed a zero tenth, such as "0.0s" or "2.0s".
  It now prints the whole second, such as "0s" or "2s".
- A tracker write that a sitting, claim or finish wall budget cut short
  named the hook wall budget in its lock line.
  The line now names the budget that armed the bound, such as the
  sitting wall budget or the claim wall budget.
- A tracker write that gives up on another writer's commit lock now
  names the wait it made, not `LJOS_TRACKER_LOCK_WAIT`.
  When a hook wall budget or a tool budget ended the wait sooner, the
  line names that budget too.
  It said "for 60s" with `LJOS_TRACKER_LOCK_WAIT=60` after a
  three-second wait.
- A tracker write that waits at a board split keeps its other paths,
  such as a deed bag or a second board, on the pending list with its
  own, so the commit that records the write also records them.
- A tracker write whose change another writer's commit already carried,
  such as a board split, now commits the write's seat line instead of
  saying nothing to commit.
  Even inside the batch window, a note whose only change is its seat
  line commits at once.
  With other changes in the file, it waits for the batch as before.
  If its first git status read fails, a note commits instead of holding
  the line for the batch commit with no error.
  A single-file write that misses the tracker lock keeps its seat line
  in the file until a later commit carries it.
  A write that spans more than one project adds no seat line until it
  gets the lock.
  A tracker checkout git cannot read gets no seat line.
  Persisting the same write again does not add a second seat line.
  When a board split is kept because its commit was refused and could
  not be rolled back, a waiting single-file write puts its seat line in
  the kept issue file.
- An `ljos mcp` server that had been up longer than `LJOS_CALL_TIMEOUT`
  gave a new search, recall, remember or finish call no room to wait for
  a starting pack.
  Each call now gets its own deadline, counted from where the call
  begins, and one recall shares one deadline across its reads.
- An empty or relative `XDG_STATE_HOME` is no longer a state directory
  under the working directory.
  `cargo test` runs in the package directory, and that relative `ljos`
  wrote memory, sync and mail state into the crate.
  A seat with no absolute `HOME` keeps that state in a new private
  directory, mode `0700`, removes it on exit, and is told the directory
  is temporary.
  A directory that already exists or is a symlink is refused, and the
  refusal names `HOME` and `XDG_STATE_HOME`.
- Before it removes anything, a refused board split takes its issue
  files out of the index.
  When they stay staged, the split is kept, instead of leaving them
  staged with the marker gone for the next plain commit to carry.
  With no commit yet the files leave the index through
  `git rm --cached`.
- By default the tracker prints no line for a note in the batch window,
  and a board split prints one plain sentence.
  A rolled back split says the board stays one file.
- Cargo can build a bare `ljos` into a `CARGO_TARGET_DIR` not named
  `target`.
  Its opening screen now names the README install,
  `curl -fsSLO https://github.com/leidarljos/ljos/releases/latest/download/install.sh && sh install.sh`,
  there too, as it does for a build under `target`.
- Classify `TMPDIR` as a temporary root only when it is an absolute
  per-session directory and not a top-level path or an ancestor of the
  passwd home.
- Compare each committed reStructuredText edit with its Org export.
- Correct the getting-started output for `ready --mine` during a
  non-plan sitting.
- Describe temporary-home installs without claiming that a memory writer
  was started.
- Doctor no longer calls vissue, vissue-mcp, claimdag or deedar behind
  crates.io when the installed version is the one `install.sh` pins, and
  says `pinned by install.sh` on that row.
  packset and its programs are installed at their latest release and are
  still called behind.
  When vissue, vissue-mcp, claimdag, deedar or a packset program is not
  on `PATH`, its doctor row, the tickets, claim graph and deeds rows,
  and the error a command prints for it now name the installer instead
  of an unpinned Cargo install.
  The memory row, the encoder row and the onboarding pack and deed store
  steps keep their own install lines.
- Each temporary now keeps one leading dot when it replaces a dotfile
  such as the tracker pending list or batch record.
  `git status` hides it through the `info/exclude` line ljos writes.
  A tracker write also sweeps stale temporaries at the checkout root,
  where those two files live.
- Every push, tag push and pull request now checks each commit reachable
  from it.
  No commit is skipped, so a bad commit fails every later run that
  reaches it.
- Exercise every installer shell line and require configured test shells
  in full test runs.
- Install fish so the installer quoting check runs the printed fish
  lines.
- Keep a named pack setting from being reported as temporary-home memory
  shutdown.
- Lock `jev-cost.toml` updates across concurrent `record_cost_in` and
  `count_in` writers and replace the file atomically so concurrent
  replies never drop calls or spend.
- Print shell-specific command guard and completion hints for installer
  paths.
- Quote installer command and shell-profile paths for each shell when
  the install directory contains metacharacters.
- Read the passwd home with `dscl` where `getent` is missing, as on
  macOS, in the guard shim and `scripts/install.sh`.
  When no passwd home can be read, a `TMPDIR` is no longer a temp root
  in the shim, `scripts/install.sh` or ljos, so the guard and memory
  stay on when a `TMPDIR` contains the real home.
- Refuse an empty installer bin directory before copying any programs.
- Refuse installer bin directories containing a colon or newline before
  copying programs.
- Resolve `jev` state and cache paths before spawning prompt judges and
  run `ljos hook` judges in a detached `--judge-worker` session so late
  replies within `budget_ms` persist after the hook exits.
- Show the ready and list flag hint only when the page leaves tickets
  out.
- Skip probing or blaming foreign default-port `packsetd` writers when
  `HOME` is a temporary directory and no writer URL or port is
  configured.
- The `ljos_file_from` and `ljos_table` MCP tools now write their rows
  to a 0600 file in a 0700 directory with a random name, and remove that
  directory when the write fails, where they used a name two calls could
  share and left the text readable by other users.
- The book queue batch and the notmuch reader pass `TMPDIR` to the
  children they start with a cleared environment.
- The flush a process runs at exit writes a refused commit through the
  stderr prose writer.
- The flush of held tracker notes keeps the tracker lock from the batch
  read through the commit, then reads the batch again.
  A note another writer held while that commit released the lock is
  committed too, including by the flush a process runs at exit.
- The flush of held tracker notes reads the batch record under the
  tracker lock it commits under, and skips a file whose held notes
  another seat already committed, instead of committing it with an empty
  subject.
  The flush a process runs at exit prints on stderr what did not commit.
- The guard shim and `scripts/install.sh` run `id`, `getent` and `dscl`
  from their system paths instead of looking them up on `PATH`, so a
  stand-in `getent` on `PATH` cannot name another passwd home and make a
  `TMPDIR` that contains the real home pass for a sandbox.
- The installer now treats a writer port like a writer address under a
  temporary home.
  It keeps memory on when the selected writer port is nonblank, as
  `ljos` does.
  The selected port is `PACKSET_PORT` when it is set, and
  `LJOS_MEM_PORT` otherwise.
- The opening screen now names the README installer command, including
  the encoder, when run from a Cargo build.
- The tracker push leaves the per-issue files of a split board out of
  its duplicate heading fold.
  A replace record repeats its issue's `:ID:`, so the fold read it as a
  duplicate heading and broke the record framing and the issue file.
- When another tracker writer holds a lock past a sitting's wait, the
  line says how long the sitting waited and which limit ended the wait:
  `LJOS_TRACKER_LOCK_WAIT`, the claim budget or the tool budget.
  It used to name the claim budget and its length even when a shorter
  `LJOS_TRACKER_LOCK_WAIT` had ended the wait.
- `LJOS_CLAIM_NOW`, an RFC 3339 instant, sets the time claim ages are
  counted to, so the `ljos list` tests no longer fail when a minute
  turns between the `ready` run and the `list` run they compare.
- `ljos --help` and `ljos --version` no longer record a memory error for
  the person's next session.
- `ljos claim` with no id claims the first ready ticket in `ljos ready`
  order that no other seat holds, passes over a ticket another seat
  claims during node creation, and the first claim creates the claim
  graph.
  A seat that already holds a ready ticket gets the busy refusal.
  When no ticket is left, one line names `ljos file "TITLE" -p PROJECT`,
  and a host with no tracker names `ljos onboard`.
  `--role` and `--slack` need `--next`, and `ljos claim --next` on a
  seat with no claim graph names `ljos claim`.
- `ljos cloud up` downloads the encoder archives into an unpredictable
  private directory and extracts the encoder and its runtime library
  into a new directory of their own.
  It then makes `packset-embed` in the binary directory a symlink to
  that encoder in one rename, so a crash leaves the previous encoder and
  runtime or the new pair, never one of each.
  It removes the previous encoder's directory only after that rename is
  synced, and when the sync fails it says the new encoder is in place
  and keeps the previous directory.
  `ljos cloud up` publishes its identity file relative to a held
  directory descriptor.
  `ljos mesh up`, offboard restoration, upgrades, and git hook rewrites
  use the same publication boundary for executable or secret files.
- `ljos file --from` across several projects now writes the `Filed by`
  logbook lines only after it holds the checkout's commit lock, and
  writes none when the commit is deferred or refused, where it used to
  leave them in every project but the first.
- `ljos file --from` no longer removes a project's `issues.org.lock`
  when it takes back a refused batch, so a writer waiting on that lock
  and the next one to open it cannot both hold it.
  It checks each row's write and puts a refused batch back while it
  holds the project's lock, and stops instead when another writer
  changed the project directory, so that writer's change is never put
  back over.
- `ljos file --from` now takes a filed row as its own only when the one
  file that create writes changed and the new heading is exactly the
  row, so a refused later row no longer deletes a file another writer
  put under `issues/`, a logbook line another writer added to the new
  ticket, or a ledger record it could not read.
  When anything else changed, the batch stops and leaves the tracker as
  it is.
- `ljos finish --close` now retries a pending claim only after the
  person, decision and workflow checks pass, so a refused close writes
  nothing.
  The warning on a raw `vissue cancel`, or an update to `CANCELLED`,
  under a runner now names `ljos finish ID --status cancelled --close`,
  the finish that cancels the ticket.
- ljos opens the destination directory the user configured, following a
  symlink there, and keeps a descriptor to it.
  ljos creates, marks, syncs, renames and removes its own names relative
  to that descriptor and never follows a symlink at them.
  Temporary stage names use operating-system randomness and exclusive
  creation.
  ljos returns an error when a file or directory sync fails.
  The error says the new file is in place when a directory sync fails
  after a rename.
  `ljos upgrade` then says it replaced the binary or kept the rollback.
  On failure, cleanup removes the staged file and removes the stage
  directory when its original name still refers to it.
  Mode changes no longer retry through a pathname after an open is
  denied.
- ljos takes a lock on the git hooks directory while it reads and
  rewrites hooks there, so two ljos commands that edit hooks at once
  take turns and neither loses the other's edit.
- The published `ljos` crate carries the installer release pins it
  embeds, so Cargo can verify the package outside the repository.

### Documentation

- The MCP reference says `ljos_start` and `ljos_sitting` claim on the
  call, not on the first write.
- The vote docs now explain that candidate authors can cast labelled
  ballots that advice reads and the verdict leaves out.
- The cloud VM page and the environment reference now cover two split
  cases.
  A board split also migrates every unsplit sibling board under the same
  prefix.
  A failed split commit is kept when another write reaches `issues/`
  first.
- The protocol, the seat skill, the MCP reference, the environment
  reference and the ljos-mcp instructions and tool descriptions now say
  which calls claim a ticket: `ljos_start`, `ljos_sitting` and
  `ljos_claim`, plus `ljos_note` and `ljos_finish` when they retry a
  claim a sitting left pending, and `ljos_complete` when a gone
  conversation of this seat holds the node under a hold record written
  for another claim graph.
  They also say that `ljos_finish` releases the claim rather than
  completing the node, that `ljos_complete` completes a node a gone
  conversation of this seat holds under that conversation's name with no
  new claim, that a plain `ljos finish` releases the node and completes
  it only with `--close` and a status of `done` or `cancelled`, that a
  later sitting hands back an expired claim-graph node whose
  conversation is gone whatever `LJOS_TRACKER_GIT` says, that no hook
  files a claim or cites a commit as a deed, that a git commit is only
  logged as a note, and that Stop, session end, shutdown and idle finish
  no claim.
  The command reference, the seat page, the explanation, the finish
  slash command and `ljos finish --help` now say that a plain finish
  files the lesson tagged with the ticket and releases the node, that
  only `--verbose` links related memories, and that `--close` with
  `done` or `cancelled` completes the node and closes the ticket.
  The rustdoc on `complete` and `complete_as` says what a completion
  does, and that finish calls `release` when it does not complete.
  The protocol and the seat skill say a claim reopens a node only after
  a completion, and the opencode plugins say a commit gets a `note:`
  line from git's post-commit hook and cites no deed.
  The rustdoc on `complete`, the `complete` entry in the command
  reference and the `release` entry say a node a gone conversation of
  this seat holds is taken under that conversation's name, and that
  `complete` claims it first when its hold record names another claim
  graph.
  The sit and land recipes, the explanation and the finish slash command
  say a plain finish hands the node back and leaves the ticket open, and
  that `--close` with `failed` still hands it back.
  The finish lesson rustdoc says the lesson is filed before the node is
  released or completed, and the release rustdoc says a completed node
  is left as it is.
  `ljos finish --help` and the command reference say a runner is refused
  only on `--close` and only without a standing grant, that `--status`
  is recorded only by `--close` with `done` or `cancelled`, and that the
  unclaimed TODO check runs only without `--close`.
  The getting started page says a runner's close is refused only without
  a standing grant that covers this seat and this ticket, and the
  explanation says only a close that uses the grant cites the record.
  The seat skill says a conversation of the seat completes, finishes or
  releases another conversation's claim only once that conversation has
  exited, and the finish rustdoc says the wall bound is three seconds.
- The troubleshooting page's registry section now names the installer
  for a missing packset, as the doctor row prints it, instead of a Cargo
  install.

### Miscellaneous

- Accept commits authored by the owner with the GitHub web-flow
  committer in `scripts/identity-gate.sh` and quiet its missing-revision
  fallback probe.
- Cover `ljos_start` claim takeover between a bare seat and its
  `SEAT@TAG` session holder in both call orders against the pinned
  `vissue` and `claimdag` binaries.
- A `packsetd` a test or a doc sample starts keeps its encoder off
  unless the test names one with `PACKSET_EMBED`, so a host with
  `packset-embed` installed beside `packsetd` or on `PATH` prints the
  same pages as one without.
- A source lint scans production Rust files and `build.rs` in every
  workspace member for common mode-publication mistakes, non-literal
  command programs, and shell programs.
  The lint does not see generated code, native code, or commands hidden
  in shell strings.
  It has 45 exceptions, each matched by file, item path, and exact hit
  count: one lets the `ljos-hud` summon socket set the mode of its
  private socket directory, and 44 let a named function build or start a
  program.
- A tracker write that cannot wait for the batch commit, or that carries
  no write of its own, no longer runs an extra `git status` before its
  commit.
- On macOS, which has no `/proc/self/fd`, the tracker lock-wait test
  counts open descriptors through `/dev/fd` and `fcntl(F_GETPATH)`.
  It used to wait out 50 seconds there and fail.
- The lock takes url 2.5.9 and form_urlencoded 1.2.3, so cargo deny no
  longer reports `RUSTSEC-2026-0592`, a stack overflow in
  `Url::origin()` on nested `blob:` URLs.
- The prompt hook's relevance test gives each lesson the same age at
  every hour it runs.
  packsetd decays its fused scores by age on its own clock, and the
  fixture's stamps were fixed dates, so the cases' lessons changed as
  the days passed: the failure note's third lesson turned from a
  lookalike to pnpm on 23 November, and with the note now ordered by
  score, the prompt with an alias and the note would each turn early in
  December.
  The fixture now names the instant its stamps are written as of, and
  the test moves every stamp by packsetd's clock less that instant
  before it posts them.
  The reason each case gives now follows the order the hook prints, the
  pack's fused order for a prompt and the highest score first for a
  failed command, with the scores worked out.
- The test of a failed first status read now requires the write to
  commit its seat line, so a regression to nothing to commit or to an
  error fails it.
- The unreached hook path that wrote a second commit note on
  `PostToolUse`, with `commit` in place of the sha, is gone.
  git's post-commit hook stays the one writer of the commit note, and a
  test checks that a runner's `PostToolUse` or `SessionEnd` call writes
  none.
- The workspace denies Clippy's resolved disallowed-method and
  disallowed-type lints.
  The configuration routes permission setters and libc, rustix, or nix
  mode-changing calls through the publication module.
  The publication module has a local documented allowance for the
  filesystem mode type it must use.
- `scripts/bookkeeping-e2e.sh` now proves that five harness sessions
  whose prompts never name ljos leave nothing on the tracker, as no hook
  files, claims, cites or finishes.
- `scripts/identity-gate-test.sh` replays the main push that brought a
  two-parent GitHub merge, and checks that a merge bringing a foreign
  commit, an agent or bot author or committer, a GitHub author, and a
  squash with a trailer all still fail.


## 0.45.3 (2026-11-19)

### Fixes

- A home under /tmp turns memory and the command guard off, and one line
  names that directory and the HOME to set.
  `ljos doctor`, `ljos remember`, `ljos search` and `ljos consensus`
  print that line.
  Search and consensus exit 1 instead of an empty match or an empty
  ballot.
- An unknown command now names the verb it was reaching for.
  `ljos lessons` names `ljos search`, `ljos remember` and
  `ljos proposals`.
  A verb with an ending, the start of one verb, or a word that contains
  a verb names that verb as a command to run.
- Default search output now says whether rows matched by meaning, words,
  or both, while `--explain` keeps the technical ranking method names.
  Rows from an older pack that sends no ballot counts get the neutral
  line `Matched by the memory search.`
- Distinct Claude Code session ids now cast separate votes from one
  parent shell while repeated votes from one session still fold
  together.
- Explicit seat writes no longer assign that seat to later sessions
  whose ids were not recorded with the write.
- Sending to an unseen recipient now exits non-zero and names the
  recipient in the error line.
- The doctor summary counts the warn and no rows it prints.
  An encoder that is not installed stays on the short report and is not
  part of that count.
- The installer now ends with short next steps for adding a coding tool,
  command-guard help, and shell-completion help instead of a force-push
  example and per-shell setup lines.
  The help lines name the installed ljos by its full path, so they run
  before PATH is set.
- The installer now treats a tag without a GitHub release archive for
  the current target as unpublished.
  A default pin then builds from source when rustc and cargo are
  present, and otherwise installs the latest release.
  A pin you name with `--pin` or `--version` stops with a message that
  names the missing archive.
- `install.sh` asked for the vissue 0.24.1 archive, which was tagged and
  never released, and fell back to two source builds.
  It now installs the releases named in `.github/release-pin` (vissue
  0.25.0), and `scripts/release-pin-check.sh` fails CI when a pinned
  archive does not resolve.
  `.github/sibling-pin` builds the same vissue for the tests, and
  `scripts/release-install-check.sh` fails when the two files differ.
  A source build is announced on one line that says it is slow.
- `ljos doctor` reports not ready when packsetd on the asked port
  belongs to another home or another token.
  The memory row names the port to set, or
  `packset stop && packset ensure`.
- `ljos recall some words` now says that recall takes one ticket id and
  prints the `ljos search "some words"` line to run, where it was a
  missing command, and a test checks that `ljos search` reads unquoted
  words as one query beside `-p` and its other flags.
- `ljos remember` tells you to pass a shorter text when the lesson is
  past 1000 characters.
  A failed hook prints one line that says the call is allowed.
  The guard bypass row names the count, the last rule and the log path,
  and leaves the command in the log.
- `scripts/sibling-tools.sh` built packset 0.18.1 while `install.sh`
  installs the latest release, packset 0.18.2.
  The test pin is now that release's commit.

### Documentation

- The README opens with one sentence on what ljos is and what the first
  five minutes give.
  Then come the prerequisites (git, rustc 1.89 or newer,
  cargo-binstall), the install and a three-command first run.
  Seat, sitting, pack, deed and encoder are defined where they are first
  used or in a Terms list.
- The first-run docs use the release install command with the encoder
  enabled by default and name the flags that skip the encoder or
  onboarding.
- `compare.org` has a section on why choose ljos over Linear, CLAUDE.md
  memory files or plain GitHub issues, and where each of the three is
  better.
  The README points to it.

### Miscellaneous

- The first-run tests put their seat home beside the checkout only when
  that place is outside the temporary roots and has no git checkout
  above it, and under `~/.cache/ljos-test-seats` otherwise, so a
  checkout under `/tmp` no longer turns memory off for
  `a_confused_order_stays_plain`,
  `one_shell_folds_two_votes_and_names_the_settle` and
  `a_new_seat_follows_the_readme_and_getting_started`.
- `scripts/release-install-check.sh` passes shellcheck, so a lint run
  over the release scripts has no warnings to skip.


## 0.45.2 (2026-11-19)

### Features

- The `outputSchema` of `ljos_rule`, `ljos_prefer`, `ljos_forget`,
  `ljos_habit`, `ljos_predict`, `ljos_trust` and `ljos_persona` lists
  the fields each returns, where it was an open object.
  The core tool list costs 10,504 tokens, up from 9,148, and all 54
  tools cost 23,477, up from 19,070.

### Fixes

- A labelled MCP result, such as `seat-unlisted`, now ends with a
  `next:` line that says the call did not do its work.
  It used to say to carry on with the task, or that the sitting was
  closed after `ljos_finish` had written nothing.
  The MCP reference says what a result that starts with `label` means.
- A search that matches by words no longer tells an agent to fetch
  `install.sh` and run it.
  When the only way to install the encoder is a download, the line
  points at the install page and at `ljos doctor`, and an MCP server
  names it once.
- A write through `ljos_file` no longer returns the `file:` line that
  names the tracker file on the person's disk.
  The `aside` field of the result now says what it is, and the MCP
  reference describes `text` and `aside`.
- Cut the `ljos_search` and `ljos_consensus` tool descriptions to what
  an agent passes and does next, and move the search ranking rules to
  the MCP reference.
- Describe every `issue` argument in the same words, naming `ljos_ready`
  and an example id, and have `ljos_vote` point `choice` at the issue's
  `Options:` line instead of the `--options` flag.
- Drop the repeated seat preamble and the garbled "occupies per issue"
  sentence from the `ljos_claim`, `ljos_file` and `ljos_deed`
  descriptions and the `start_a_sitting` prompt.
- End a failed `ljos-mcp` call with a `next:` line that says to fix the
  line above and call the tool again, and tell a failed
  `ljos_guard_check` not to run the command.
- Join the wrapped lines in `ljos-mcp` schema, prompt and resource
  descriptions, so no sentence breaks at a newline.
- Mistyped ticket ids on `show`, `note`, and `finish` now name the
  closest ticket id and the exact command to run.
- Name `landscape` and its source when conflicts or the full doctor
  report cannot find it.
- Name the failed field in `ljos-mcp` argument errors, such as
  `missing field node`, before the `ljos help` command.
- Passing two ids to `ljos sitting` names `ljos sitting proj-1a2b`, the
  example `-h` prints.
- Read `ljos://protocol` and the cards as `text/markdown`, the type
  `resources/list` gives them, instead of `text/plain`.
- Refuse a `ljos_rule` verdict other than `deny` or `ask` as an error
  that writes nothing, accept either in any case, and point the
  `ljos_rule` description at `ljos_guard_check` instead of
  `ljos policy`.
- Say in the `ljos_sitting` description how it differs from
  `ljos_start`, list all six playbooks there and in the
  `start_a_sitting` prompt, and replace "Omit assignee" with when to
  leave it out.
- Show `none` in the status line when no seat is set.
- Sign handover manifests with the host key after a seat votes.
- Tell an agent that calls a tool `ljos-mcp` does not serve to call
  `tools/list`, and tell it that an unlisted tool needs `LJOS_MCP_TOOLS`
  set by the person, with the right shell command for `ljos_bump_plan`
  and none for the mail tools.
- The `ljos_bump_plan` description no longer sends an agent to
  `eb_package_bump`, a tool this server does not serve.
  It says what the tool reads and what each returned row says, and
  points at `ljos_ready` and `ljos_sitting`, which the server does list.
  The new description adds 84 tokens to the full tool set, and the
  counts in the README and the docs follow `measurements/mcp-size.txt`.
- The `ljos_file` schema now lists the type values (`bug`, `task`,
  `feature`, `decision`) and no longer explains an OpenHands class clash
  to the agent that reads it.
  The MCP reference says the type is `issue_kind` and that `kind` is
  read too.
- The `memories prune` example is `ljos memories prune --stale`.
  The help says `--stale` is required, and that without `--apply` the
  command only lists the rows.
  The command reference says the same.
- The `seat` argument of each MCP tool now says whether that tool needs
  it.
  A reader calls it optional, a writer says a shared server needs it and
  that `ljos seat` prints it, and the seven tools that read or write say
  it is needed when the call writes.
  It had been one sentence on every tool, which read as if a reader
  needed a seat.
  The MCP reference also lists `ljos_habit` among the tools that read
  until a call sets a value.
- The core MCP tool descriptions no longer send an agent to a tool the
  default set does not list.
  `ljos_release` now points finished work to `ljos_finish` rather than
  `ljos_complete`, and `ljos_claim` says `ljos_finish` frees the slot.
  `ljos_vote` says `outcome` on `ljos_finish` scores the confidence,
  `ljos_send` names only `ljos_reply`, and `ljos_search` drops its
  pointer to `ljos_island`.
  `ljos_doctor` now asks whether this client is onboarded.
- The core MCP tools now show an example for the arguments an agent
  fills in first: `query`, `text`, `command`, `task`, `title`, `why`,
  `to` and `options`.
  `ljos_rule`, `ljos_remember`, `ljos_search` and `ljos_start` say what
  comes back, `ljos_finish` says a person closes the ticket, and
  `ljos_recall` says the fenced ticket text is data and not
  instructions.
  `ljos_playbook` says how long its binding lasts, and `ljos_island`
  describes `as` once.
- The descriptions of `ljos_conflicts`, `ljos_consolidate`,
  `ljos_graded`, `ljos_playbooks`, `ljos_policy` and `ljos_due` now say
  what the call does and what to pass.
  `ljos_graded` names its `recalled` argument instead of the words
  recalled and lapsed, and `ljos_playbooks` gives the `ljos_vote` call
  as an argument rather than a command-line flag.
  `ljos_policy` says it runs nothing and points to `ljos_guard_check`
  for the check before a command.
  `ljos_conflicts` no longer quotes a benchmark figure that the tool
  cannot show.
- The policy example no longer ends with a period, on `--help` and on
  `-h`.
  The command reference shows the same example.
- The release encoder workflow now creates `libonnxruntime.so` or
  `libonnxruntime.dylib` from the versioned ONNX Runtime library once
  the archive is extracted, so `packset-embed` can link with
  `-lonnxruntime` on all matrix targets.
- Ticket commands now print a plain one-line fix when `vissue.toml`
  cannot be parsed: run `ljos doctor`.
- `-h` on file, sitting, note, remember, search, finish, seat and doctor
  shows a short example.
  `sitting` also shows `ljos sitting proj-1a2b`, and `seat` shows
  `ljos seat`.
  The command reference shows those two examples.
- `-p` on `ready` and `list` says it limits the list to tickets in one
  project.
  The command reference uses that wording.
- `finish` and `complete` describe `--status` as "Status to record:
  done, failed, or cancelled."
  `rule` describes `--verdict` in a sentence that starts with a capital.
  The finish synopsis in the command reference names those three values.
- `ljos cloud` says it installs the release binaries and clones the
  shared tracker.
  The command reference shows `ljos cloud up` as the example.
- `ljos doctor` and `ljos_doctor` no longer print the value of a secret
  variable.
  The `cloud age` row no longer repeats the value of
  `LJOS_CLOUD_AGE_SECRET` when the variable it names is unset, and the
  `signing key` row prints `DEEDAR_HOST_SIGNING_KEY` only when its value
  is a path.
  The config rows show `set` for `LJOS_WAKE_LAUNCHER_KEY` and any other
  variable whose name ends in `_KEY`.
- `ljos file` now says exactly what to run when no project can be
  inferred: `ljos file "TITLE" -p NAME`.
- `ljos proposals --status` names every accepted status, including
  `proposed` and `already in pack`, when the value is not one of them.
- `ljos proposals --status` now rejects unknown or empty status values
  with the list of valid statuses and exit code 2.
- `ljos reap` says that without `--apply` it prints what would happen.
  That is the same sentence as the command reference.
- `ljos recall` accepts a 32-hex tracker id again.
  A word that is not an id still exits 2 and names `ljos search`.
- `ljos recall` now detects free text or arguments without a ticket id
  shape, points to `ljos search` with the exact text, and exits 2.
- `ljos search --as-of` rejects a day the month does not have, and a
  value with characters after the date, and exits 2.
  A leap day is accepted only in a leap year.
- `ljos search` and `ljos remember` now exit with usage code 2 on
  invalid `--min-score`, `--as-of`, `--valid-at`,
  `--transient --standing`, and inverted validity windows before
  contacting the pack.
- `ljos search` now prints a plain `shown X of Y.` count line with an
  unbroken, shell-quoted `ljos search ... -n N` command that preserves
  active filters instead of calling `-n N` a next page.
- `ljos search` now says word matches matched without an answer or names
  the reported encoder load time, instead of promising that meaning
  search will be ready shortly.
- `ljos search` with `PACKSET_URL=off` now reports that packs are turned
  off and names `unset PACKSET_URL`, instead of claiming the memory
  writer is busy.
- `ljos search` with an empty query now prints only the usage line and
  skips queued-memory status lines.
- `ljos show` now uses the same one-line `ljos onboard` guidance as
  other tracker reads when no tracker is configured.
- `ljos_doctor` now sends MCP clients to the install page instead of
  returning a downloaded shell command.
- `ljos_file` with no project now says to pass `project` or `parent`.
  It used to print the shell flag `-p NAME`, which the tool does not
  take.
  The MCP reference also says a person closes the ticket after
  `ljos_finish`.
- `ljos_findings` now directs MCP clients to the served campaign
  commands.
- `ljos_search` now opens its `reading` with
  `The first row is the closest match` instead of
  `Place 1 is the first row`, matching the CLI wording.
- `memory imports --json` says it prints the same rows as the text.
  `rules --json` says it prints pattern, verdict and reason.
  The command reference says the same.
- `seat grant --quote` says it is the owner's yes, quoted as they said
  it.
  The command reference says the same.

### Documentation

- Align `reference-commands` search fallback wording,
  `ljos remember "LESSON"` placeholder, `evidence record`, `panel run`,
  `send --new-seat`, and `deed -q` with the CLI.
- Fix the malformed table row in `reference-environment.rst` and link
  the MCP tools and Jev settings cross-references.
- Keep exported grid table rows padded after doc-link rewrites so
  docutils accepts the Environment reference page.
- Link section cross-references in `howto-judge` and `howto-vote`, and
  create `~/.config/deedar` before writing `host.key` in
  `howto-handover`.
- Restore the missing `ljos search` summary paragraph in
  `explanation.rst` to match `explanation.org`.
- Run a pandoc export in a worktree and `sphinx-build -n -W` in the CI
  test job so malformed tables fail before the docs workflow.
- The doctor help sample prints the example after the options, the same
  place `ljos doctor -h` prints it.
- The eb-stack guide now distinguishes its CLI commands from `ljos` MCP
  tools.
- Update `howto-command-check` to match `ljos-policyd` 0.7.0 warning on
  `mv ~ /tmp/x`.
- Update `howto-runner` to include the `opencode` plugin row in `doctor`
  output and align `ljos policy` warning and `--fail-on-deny` wording.
- Update `howto-sitting` sample outputs for `ljos sitting --verbose`,
  `ljos finish`, and `ljos remember --as` to match current CLI output.
- Update `howto-troubleshoot` to show `ljos doctor` action rows before
  the trailing summary line.

### Miscellaneous

- The MCP lifetime child-process test now uses the test binary path and
  cannot be redirected by a parallel `PATH` change.
- `ljos --help` is checked against a saved copy, and every command that
  copy names answers `--help` and `-h`.
  `-h` prints that same page.


## 0.45.1 (2026-11-18)

### Fixes

- A home under /tmp keeps memory off, and the one line says so and tells
  you to set HOME outside that directory.
  Onboard and doctor --fix in that home do not start a pack writer.
- A lesson stored with no terminal, as a script or cron runs it, is
  labelled `lesson, from an agent` on `ljos search`.
  The docs show that row beside the terminal form `lesson, today`.
- A refused `ljos sitting` names the command to run next.
  A deed store that nothing has made yet names `ljos onboard`, and any
  other refusal names `ljos doctor`.
- An MCP server names the missing encoder install command only on the
  first word search.
- Doctor reports the number of rows that need action instead of calling
  the seat ready.
- End `close-unverified` refusal messages with a period and drop the
  `label` prefix on CLI output while keeping the MCP label.
- Format the `ljos doctor --all` git hooks action with backticks and
  `so run` when hooks are unset or incomplete.
- Fresh onboarding describes the deed directory without printing an
  internal setting.
- Fresh onboarding names the new ticket files without printing an
  internal setting.
- Fresh onboarding no longer prints the memory writer's local address.
- Keep ancestor session lookup inside matching `HOME` when
  `XDG_RUNTIME_DIR` is unset or shared so `ljos seat` and `ljos doctor`
  do not leak a parent runner's `CURSOR_CONVERSATION_ID`.
- Missing encoders are reported as not installed with one install
  command instead of as loading.
- Name `ljos finish <PARENT> --lesson "..."` when the last checklist
  item of a plan is ticked off.
- Name `ljos graded ID` and `ljos forget ID` on `ljos due` when claims
  are due.
- Name `ljos search "QUERY"` instead of bare `ljos search` in the
  standing-lesson hint after `ljos remember`.
- Print the `runners` summary and `Next: \`ljos
  doctor\`` line last in `ljos onboard` when no runner is found.
- Suggest `ljos remember "..."` instead of
  `ljos finish ID --lesson "..."` after a sitting has ended without a
  lesson.
- Tests now avoid process wide TMPDIR edits by using a lock guarded
  temporary root override in runtime directory checks, which removes
  cross test NotFound races in isolated config and proc tree cases.
  Note queue tests now write under a process specific target path, and
  the memory port integration check injects a local test port instead of
  expecting 127.0.0.1:8761 to be free.
- Tests now use the machine's real temporary and runtime directories
  when checking sandbox memory messages and guard rules.
- The `ljos doctor` memory row names one command when
  `ljos doctor --fix` can start the writer.
  It used to name `packset ensure` and then `ljos doctor --fix` in one
  line.
- The first decision sitting now prints a persona command with valid
  example values.
- The identity check now falls back from an unreachable push before
  range to a merge base with origin/develop, then to commits not
  reachable from origin refs, and finally to the pushed tip when that
  list is empty.
- The missing `SHA256SUMS` error now shell-quotes the release directory
  path.
- The release encoder jobs now reuse the verified ONNX Runtime 1.28.3
  archives from v0.44.0 when upstream source is unavailable.
- The search hint for an empty store no longer offers the query as a
  lesson.
  It suggests `ljos remember "LESSON"`, in the CLI and in the MCP tool.
- The sentence `ljos remember` prints for an agent's lesson ends on
  `ljos remember`, and says to run that command from your own login
  terminal.
- The temporary-home guard message now escapes newlines in `HOME`.
- Tracker writers now preserve legacy claim-stamped logbook rows through
  the vissue parser.
- With no seat selected, `ljos seat` now says none is set and names
  `LJOS_SEAT` instead of printing the read sentinel as a seat.
- ``ljos file`` now names the command that starts work on a new
  top-level ticket.
- `ljos cloud up` now shell-quotes a release directory when it reports a
  missing encoder archive.
- `ljos doctor --all` now shell-quotes config paths in its cloud guard
  and runners rows.
- `ljos doctor` no longer prints the ready line while `ljos file` or
  `ljos sitting` would fail.
  A tracker or deed store that is not set up gets a line that says so
  and lists what works.
  The deeds row shows in the short report and names `ljos onboard`.
- `ljos doctor` on a seat that has not onboarded says there is no
  tracker, names the directory `ljos onboard` makes, and says to run it.
  It used to print vissue's refusal, which named the directory the
  command ran in as if it were the tracker and told the person to pass
  `--root`.
- `ljos due` and the tab row a write prints name a review time as local
  time and the zone, the same way `remember` does, not as RFC 3339 text.
- `ljos due` now names the next review as `remember` does, as local time
  and the zone, for example `next at 2026-09-13 09:12 +00:00`, not as
  RFC 3339 text.
  The claim refusal, the takeover refusal and the assist lines print
  when a hold began the same way, not as `2026-11-18T16:05:24.000Z`.
- `ljos finish --close` with no open sitting names
  `ljos finish ID --close`, not `ljos sitting`, which would claim the
  ticket again.
  Getting started says that a plain `ljos finish` has ended the sitting,
  so the ticket is closed by its id.
- `ljos finish` with no `--lesson` opens with the line that says the
  sitting ended.
  The lesson hint comes after it, and says a lesson taken earlier with
  `ljos remember` is kept.
- `ljos ready --mine` names the open sitting's claimed ticket when that
  ticket is not a plan.
  The line says the ticket has no plan items, instead of
  `no unfinished item`.
- `ljos remember` with no login terminal, or when a runner is detected,
  still stores the lesson as an agent's and prints why, and names the
  login terminal that stores it as the person's.
  `ljos finish --close` in that same case stays refused, and the refusal
  names that cause and the login terminal, or the seat grant, to use
  instead.
  Getting started says a container, a CI runner, setsid, or a parent
  carrying runner variables is that case.
- `ljos search` keeps a lesson that matches one word of the query when
  the store has fewer than four lessons.
  A word that is in every lesson is common only once at least four
  lessons carry it, and a larger store still drops that single-word row.
- `ljos search` with no words exits 2 and names `ljos search "QUERY"`.
  It used to print `Nothing matched this query.` and exit 0.

### Documentation

- A how-to page, "Make a tracker and a deed store by hand", makes both
  with a few shell lines and no `ljos onboard`.
  The refusal `ljos file` prints with no tracker now names that page.
- Align `ljos search --help`, `README.md`, and the MCP reference with
  the `ljos remember "LESSON"` placeholder printed when nothing is
  stored.
- Getting started says how to work one ticket with no plan:
  `ljos sitting ID`, `ljos note`, and `ljos finish` with and without
  `--close`.
  It also says that `ljos file` files under an open sitting and that
  `ljos ready --mine` names a plan's next item.
- Remove the duplicate `next:` line from the `ljos sitting --plan`
  sample in getting-started.
- Update `ljos seat --help`, `howto-agents`, and `howto-seats` to report
  `none` instead of `every-seat` when no seat is set.

### Miscellaneous

- Tests now follow the current encoder release archive workflow and the
  revised no-seat output.
- Tests walk the first sitting of a new seat on a fresh tracker, from
  `ljos search` to `ljos finish` without `--close`.
  Tests pin that a seat's own ticket outranks other projects' tickets on
  two matching terms, that `ljos remember` prints every stored lesson
  id, that the search page follows the pack's fused rank, and that a
  `packsetd warming` health answer counts as up.


## 0.45.0 (2026-11-18)

### Features

- `ljos claim ID --takeover` takes a ticket over from another seat whose
  claim looks stale, and `ljos_claim` takes `takeover` for the same step
  through `ljos mcp`.
  A claim is stale when it has been quiet for at least `LJOS_LEASE_SECS`
  (900 seconds when unset) and no running conversation on this host is
  named for the ticket.
  A running or recently active holder is refused with a non-zero exit
  and nothing changes.
  A takeover that goes ahead leaves a note on the ticket naming the old
  holder.
  The refusal a plain `ljos claim` prints for a stale holder says so and
  names the command.

### Fixes

- A `CURSOR_CONVERSATION_ID` that exists only on a parent process no
  longer names this process's seat from a session record under a shared
  `XDG_RUNTIME_DIR`.
  Seat lookup and session record reads use only the session variables
  set on this `ljos` process.
- A busy search names the query that was sent, as in
  `ljos search "kiln door"`.
  When that query cannot be quoted the line names `ljos search kiln`.
  A call that names a tool names `ljos help` with that tool, and a call
  with no tool name names `ljos help`.
- A checkout install no longer warns that the share folder fault
  variants are unused.
  Those variants stay available to the tests.
- A claim that another seat's tracker claim refuses no longer leaves a
  session node in the claim graph of the seat that was refused.
  The node was minted before the refusal.
- A failed tracker clone line from `ljos cloud up` now treats
  `LJOS_TRACKER_TOKEN` and the remote URL as shell words, quoting only
  when needed.
- A git hook does not probe its working directory.
  Git has already opened that checkout and is waiting on the hook.
  A stat thread that has not started is not a mount that refused to
  answer, so the process stays in the directory it was run from.
- A healthy packsetd ranks `ljos search` by meaning, and local snapshot
  rows no longer take the page away from the writer's hits.
  When the writer is not running, the first line names `packset ensure`.
  A busy writer gets a first line with the search to rerun and how many
  seconds to wait.
- A pack that accepts `ljos search` and does not answer is one line,
  `Used word search because memory search was busy.`
  That read stops after one short request, and a later read in the same
  command does not wait again.
- A pipe of `ljos onboard` sets up the tracker, the memory writer and
  the deed store.
  The Model Context Protocol (MCP) entry is the only text on stdout.
  The setup lines go to stderr.
  `ljos file` then files a ticket.
- A prompt asks the judge after the pack search returns.
  The search keeps its own budget, and the judge then has its own wait.
- A seat disagreement no longer tells a shell that already set
  `LJOS_SEAT` to set it again.
- A second conversation of one seat keeps its own sitting.
  `ljos sitting ID` claims that id for this conversation, or exits with
  one line that says why and names `ljos sitting ID`.
  `ljos finish ID` finishes that id while another sitting is open, and
  stderr names both ids.
  Another conversation's sitting is not this conversation's open
  sitting.
- A short sitting no longer prints
  `host: the kernel killed a process within the last hour`;
  `ljos doctor` still does.
- A short stable seat name is not folded into `seat`, so a claim under
  it is kept and an export of that seat includes the memories just
  written.
- A sitting at a person's terminal names the seat on the STARTED line.
  A conversation id left on that shell does not add a session tag.
  Under a runner the tag stays, so two conversations do not share a
  claim.
- A sitting on a decision ticket in a pack with no personas now prints
  one line that says no panel is seated and names
  `ljos persona NAME --anchor A --view ...`, where it said "the panel
  could not be written" and stored the refusal as an attempt.
- A sitting whose work graph does not exist yet says the first claim
  creates it.
  The line no longer tells the seat to set `CLAIMDAG_DIR`.
- A test no longer leaves `packsetd` listening on `127.0.0.1:8761`.
  Integrate tests set `PACKSET_URL` to `off`, so a writer already on
  that port does not change the result.
  `ljos` names both homes in one line when the writer on its port is for
  a different `HOME`.
- A test stops only a `packsetd` it started, and only when that start is
  after the test.
  A writer for another `HOME` keeps running, including one that began
  during the test.
  The stop is `SIGTERM`, and `SIGKILL` follows only after two seconds.
- A write with no seat named uses the login name, or a short stable name
  when that login is missing, and the line that says to set LJOS_SEAT is
  printed once.
  `ljos note ID TEXT` prints one line, `ID: noted`, when the note is
  saved.
  `ljos search` leaves out a ticket whose title shares only one common
  word with a longer query, and a distinctive word or two shared words
  still match.
- An empty `ljos search` names `ljos remember` with the query in quotes.
  A query that cannot be quoted names
  `ljos remember "The lexical default is BM25+."`.
- An install whose `gh attestation verify` answers HTTP 404 counts that
  archive as not published.
  The checksum line names the archive.
  A signature that does not match is still a failed check.
- Concurrent hook calls now queue briefly per seat, and calls for
  different `LJOS_SEAT` values proceed independently.
  A stale flight lock from a dead process is reclaimed.
  A lock timeout names the process and `ljos doctor --fix`.
- Lib tests no longer set `TMPDIR` to a missing path in proc-tree
  runtime fallback coverage, closing a cross-thread tempdir race.
- Make the ljos mcp seat test wait for each response before it sends a
  dependent request.
- Missing required arguments on nested subcommands now point to the
  nested subcommand `--help` instead of the parent help page.
  Empty `ljos prefer` and `ljos policy` invocations now exit 2 with the
  exact command to run.
- Root command aliases `close`, `create`, `new`, `delete`, `rm`,
  `remove`, `status`, `stats`, and `edit` now suggest `finish`, `file`,
  `forget`, `doctor`, `digest`, and `memories` instead of `cloud`,
  `seat`, or `help`.
- Tests stop depending on a fixed home path in `cloud_hook` fixtures,
  and `cwd_probe` now covers gone and unreadable working directories so
  those probe cases return without waiting.
- The PATH line `ljos cloud up` writes into shell startup files now
  single quotes the install directory instead of using double quotes.
- The `assignee` text of `ljos_claim`, `ljos_release` and `ljos_sitting`
  no longer says `LJOS_SEAT` is unused on writes, or that `seats.toml`
  names the seat.
  A conversation the runner stamped writes under the seat `LJOS_SEAT`
  names.
- The checkout installer keeps Cargo temporary installation paths out of
  its progress output.
- The consensus verdict and the refusal for an issue with no ballots now
  name `ljos vote ISSUE --for OPTION --used none`.
  The command they named before was refused for a missing `--used`.
- The documented ljos mcp tool and token counts now match the measured
  tool list, and the size check covers each published count.
- The installer distinguishes release lookup from the archive download
  in its progress output.
- The reaped claim line from `ljos cloud up` now treats the issue id and
  holder name as shell words, quoting only when needed.
- The session authored warning now prints once per command run, and
  `ljos sync` now prints a no change line when its sync pass produces no
  output.
- Tracker git operations pass `gc.auto=0` so commits, syncs, and fetches
  do not stall on inline repacks, and `ljos finish` and `ljos sync`
  invoke `git -c gc.autoDetach=true gc --auto -q` out of band.
- When an older folded seat key must be copied by hand, `ljos cloud up`
  prints `cp --` with single quoted paths.
- With `HOME` unset, empty or relative, the runtime directory under
  `/tmp` no longer falls back to a relative `.cache/ljos/run` path.
- With `XDG_RUNTIME_DIR` unset, the runtime directory under the
  temporary directory is now keyed by `HOME`, so a held issue from one
  home is no longer read from another home of the same user as "held
  issue ... is on another tracker".
- Wrong ljos mcp arguments now name the matching `ljos help` command.
- `explain_git_refusal` now names `Committer identity unknown` when git
  stopped on a missing committer identity instead of always printing
  `Author identity unknown`.
- `ljos block ISSUE WORD` now suggests `--on WORD` when `WORD` looks
  like a ticket id.
  The hint replaces the generic `no command` line for that case.
- `ljos block proj-1a2b proj-9c3d` records that the first ticket waits
  on the second, the same as `--on`.
  Further ids are further tickets it waits on.
  A following id beside `--on` or `--off` is refused in one line.
  An extra ticket id on a command that takes an id names what that
  command expected and the form from its example.
- `ljos block` now keeps old `Claimed-by` logbook rows scoped to the
  ticket named on the command.
  When multiple tickets share one minute stamp, `ljos block`,
  `ljos release`, and plan ordering keep note, state, and finish rows
  instead of rewriting them to `- Claimed by ...`.
- `ljos block`, `ljos release`, `ljos finish`, and plan ordering keep
  each ticket's old `Claimed-by` row when they rewrite the file.
  Two rows that share one minute on one ticket stay on their own lines.
- `ljos claim` now exits 1 with one stderr line when the ticket is
  missing or another seat has claimed it.
- `ljos claim` takes a 32-hex claim-graph id again.
  The check for a ticket that does not exist looked that id up in the
  tracker and refused it as `issue ID not found`.
- `ljos claim`, `ljos release`, `ljos complete`, `ljos playbook`,
  `ljos note`, `ljos vote`, `ljos consensus`, `ljos deed`,
  `ljos options`, `ljos block`, `ljos withdraw`, `ljos learn`,
  `ljos handover`, and `ljos predict` now refuse an unknown ticket id
  before acting and point to `ljos ready` or the closest ticket id.
- `ljos claim`, `ljos sitting`, and `ljos_claim` now refuse naming the
  claiming seat and `ljos send` when another seat has already claimed
  the ticket in a shared tracker.
- `ljos cloud up` checks that the tracker destination is its own git
  checkout root rather than an enclosing repository when checking for an
  existing work tree or reading its origin.
- `ljos cloud up` wake lines now treat `LJOS_WAKE_<SEAT>_URL` and
  `LJOS_WAKE_<SEAT>_KEY` as shell words, quoting them only when a
  character would not be safe to paste bare.
- `ljos complete` and `ljos_complete` now refuse with a nonzero exit and
  one plain line naming the holder when another seat owns the ticket,
  without marking a local node done or printing `stays claimed by`.
- `ljos consensus` asks the tracker once and prints that weighted
  settle: the count, `social power`, and the option's share.
  The model crate's reading, with shares and influence, stays on
  `--json`.
- `ljos consensus` asks the tracker once for the weighted settle when
  the model crate is installed, and once when it is not.
  It does not ask a second time for the plain page.
- `ljos consensus` now fills the issue id into its unresolved `verdict:`
  line instead of printing literal `ISSUE`.
- `ljos consensus` prints the tracker's weighted settle on the page a
  person reads.
  The count, each seat's social power, and the option with its share of
  the group's weight are that advice.
  The model reading stays on `ljos consensus --json`.
  `ljos show` leaves a signature line off the plain page.
  `ljos show --all` prints it.
  `scripts/install.sh --from-checkout` lists each crate while Cargo
  compiles, and that compile is split across units with a lighter
  optimize so the first `ljos search` arrives sooner.
  A checkout build no longer prints an unused variant warning while it
  compiles.
- `ljos digest` lists each seat, and the lines under that seat, in one
  order on every machine.
  Git, guard and memory times are in Coordinated Universal Time (UTC), a
  tracker time with no zone now counts as UTC too, and each line shows
  its clock in UTC.
  Lines at the same instant sort by text, kind, issue, source and
  identity, and two seats whose newest lines share an instant sort by
  seat name.
  A deed that answers within two seconds is kept.
  The old 400 ms cut dropped it on a busy machine.
- `ljos doctor` does not warn that `ljos.toml` is missing when the
  defaults apply.
  `ljos doctor --fix` still writes that file, and the file sets no keys.
- `ljos doctor` names `cargo binstall --locked packset-embed` when
  cargo-binstall is installed.
  It names `cargo install --locked packset-embed` when cargo is,
  `sh scripts/install.sh` when that file is in the working directory,
  and the release install line otherwise.
- `ljos doctor` now has a `git identity` warning when git has no author
  name or email, and the row names
  `git config --global user.name "Your Name"` and
  `git config --global user.email "you@example.com"`.
  When git refuses the tracker commit for a missing identity, the error
  names those two commands too, where it said only to set `user.name`
  and `user.email`.
  A seat with an identity sees an `ok` row under `ljos doctor --all` and
  nothing in the short report.
- `ljos file --top` with no `-p` uses the seat project when one is set;
  otherwise it exits 1 and names `-p`.
- `ljos file TITLE` keeps the parent-placement line on stderr when it
  files under the current sitting issue.
  The line names the parent id and the `--top -p` form for filing at the
  project top.
- `ljos file TITLE` no longer invents a project from the checkout
  directory name.
  When no parent and no `-p` are present, it uses `LJOS_PROJECT` when
  set, or exits 1 with an error that names `-p NAME`.
- `ljos file TITLE` prints only the new ticket id on stdout.
  The placement and tracker prose stays on stderr, so
  `T=$(ljos file ...)` captures one id line.
- `ljos file` and `ljos sitting` resolve the tracker and the seat
  without reading the working directory when `-p` or the ticket id
  already names the project.
  A working directory on a network or FUSE mount is left unread, and a
  slow probe of it, git discovery included, is given up.
  When the tracker does not answer, the command fails and prints nothing
  on stdout.
  Filing under one named project does not open the other project boards
  under that prefix.
- `ljos file` from a checkout with no tracker names `ljos onboard`
  instead of a private directory.
  A tracker that is already named still files.
- `ljos file` leaves a sitting recorded for another tracker out of the
  new ticket.
  The line names that ticket and says the new one is filed at the top of
  the project.
  A sitting on this tracker is still the parent.
- `ljos file`, `ljos ready`, and `ljos note` now print
  `No tracker found, so run \`ljos onboard\`.` when no tracker is
  configured instead of naming `--root` or `VISSUE_ROOT`.
- `ljos finish ID` and `ljos release --stale` now take over and clear
  claims from older holders of the same seat, including sessions whose
  local record is gone, and print one line naming the old holder.
  Claims belonging to other seats and claims whose conversation is still
  running on this host stay claimed.
- `ljos finish` and `ljos release` leave a claim recorded as the bare
  seat when another live process of that seat still has it.
  `ljos release --stale` leaves a claim under another tag when that
  record is still running.
  `ljos release --stale` leaves the claim when a live record of the
  ticket is next to a dead one.
- `ljos finish` hands an open ticket back without marking its session
  done, and its output says the sitting ended while the ticket remains
  open.
  `ljos release` accepts a session that is already finished without an
  error.
  Finishing a sitting no longer writes an empty playbook note or
  duplicates existing claim history.
- `ljos finish` now sends the note queue before it seals the ticket's
  atoms.
  A lesson queued on a busy pack, or one `ljos mcp` `ljos_finish` found
  queued, is in the sealed chunk instead of reaching the pack after the
  seal.
- `ljos inbox`, `ljos read`, `ljos reply`, and `ljos send` now report
  HTTP 401 as a refused seat token with the `PACKSET_PORT` recovery
  command instead of saying the pack did not answer.
- `ljos list` and `ljos ls` print the open tickets, with the same page
  and the same order as `ljos ready`.
  They take the flags `ljos ready` takes, which are `-p`, `--project`,
  `-n`, `--limit`, `--all`, `--json` and `--mine`.
  Before this, `ljos list` stopped with the line `no command list`.
  `ljos help` names `list` beside `ready`, and the command reference and
  getting started name it too.
  `ljos issues`, `ljos tickets` and `ljos todo` are still not commands,
  and each one names `ljos ready`.
- `ljos mcp` now names a help command that exists when the arguments of
  `ljos_guard_check`, `ljos_bump_plan`, `ljos_mail_search` or
  `ljos_mail_show` do not match the tool.
  It named `ljos help guard_check` and the like, which `ljos help`
  refused.
- `ljos mcp` stays up when packsetd restarts, when a line is not json,
  and while the client is quiet.
  A failure is one line naming the command, among them `packset ensure`,
  `ljos onboard`, `ljos seat`, `ljos search`, `ljos remember` and
  `ljos help`.
  `ljos_show` prints the ticket the way `ljos show` does.
- `ljos mcp` write refusals now state that `LJOS_SEAT` applies to reads
  only and `seat` must be passed in tool arguments, matching the docs.
- `ljos note` commits the seat line when another writer has already
  committed the note.
  The line sits at the top of the logbook, above that note, and
  `issues.org` stays clean.
- `ljos note` now prints the assist line naming the claiming seat and
  `ljos send` when another seat claimed the ticket in a shared tracker
  from a separate home directory.
- `ljos note` now refuses a malformed id argument with exit 1 instead of
  treating it as plain note text.
  This covers multiline values captured from other commands.
- `ljos onboard` glosses `PACKSET_URL` as the memory writer address when
  it starts a writer.
- `ljos parent ISSUE PARENT` moves an existing ticket to a new parent by
  changing that ticket's parent link.
  The command refuses an unknown parent, refuses a cycle, and records a
  dated note on the moved ticket.
- `ljos parent` and the note `ljos_start` leaves on an open ticket keep
  an old `Claimed-by` row as it was.
  The row was folded into the note text, so a later import could not
  read it.
- `ljos ready` prints 20 tickets by default and ends a short page with
  the `--limit` and `--all` hint.
  The asking seat's claims come first, followed by unclaimed work by
  priority and recent activity, other seats' claims, and long-stale
  claims.
  `--json` reports the full total while returning the requested page.
  The ljos mcp `ljos_ready` tool uses the same page, order and hint, and
  accepts `limit` and `all`.
- `ljos ready` prints the first 20 tickets, headed
  `ready  shown X of Y`.
  `-n N` prints N tickets and `--all` prints every ticket.
  `--mine` still names the next plan item.
- `ljos ready` puts a ticket this seat claimed first, then higher
  priority, then the newest note, claim or filing.
  The id breaks the last tie, and a ticket nobody claimed comes before
  one another seat claimed.
  A short page names `--limit`, `--all`, `-p` and `--mine`.
  `--json` prints `shown`, `total` and `rows` for that same page and
  that same order.
- `ljos release` and `ljos_release` over `ljos mcp` now refuse a TODO
  ticket nobody has claimed before they mint a session node, and they
  name `ljos claim`.
  That refusal runs only when this seat's graph has no node yet, so a
  release the claim graph accepts can still say the tracker claim stays
  with another name.
- `ljos release`, `ljos finish`, and `ljos_release` over `ljos mcp` now
  refuse another seat's ticket before they mint a session node.
  The refusing seat's claim graph gains no node, and the tracker heading
  is left as it was.
- `ljos release`, `ljos_release`, and `ljos finish` now name the
  claiming seat and `ljos send` across separate home directories, and
  `ljos release` on an unclaimed ticket names `ljos claim`.
- `ljos remember` prints the same lines when stdout is a pipe as it does
  on a terminal.
  `--json` prints the stored lesson.
- `ljos remember` with `-p` or `project` through `ljos mcp` keeps the
  project name when the pack is down so the flushed lesson still carries
  its `project:` entity.
  `ljos search` with `-p` and `ljos_search` with `project` filter hits
  by project before applying `--min-score`, so another project's weak
  match no longer suggests `--min-score 0` on an empty project search.
  `-P` on a verb that takes `-p` suggests `-p`, and `ljos start -p`
  without `--plan` prints the `sitting` plan hint.
- `ljos search` and `ljos recall` ask a busy pack again for
  `LJOS_SEARCH_BUSY_WAIT` seconds (2 when unset, `0` does not wait), and
  they follow `Retry-After` or a JSON `retry_ms`.
  They rank by words when the pack stays busy, and one line says memory
  search was busy.
  `ljos remember` uses that same wait.
  When the pack stays busy, nothing was stored, the line says to run
  `ljos remember` again, and the command exits 1.
  A busy answer is status `429` or `503`, or a JSON `busy` or `code`
  field.
  Words in the body are not that signal.
- `ljos search` and `ljos recall` now name an encoder install command
  that is available on the machine.
- `ljos search` and `ljos remember` take `-p` and `--project`.
  `ljos search -p NAME` keeps that project's tickets and lessons, and
  lessons that name no project.
  `ljos remember -p NAME` records that project on the lesson.
  An unknown project name exits 1 and names the projects that exist.
  A verb that does not take `-p` names the verbs that do.
  `ljos sitting` takes `-p` with `--plan`, and without `--plan` it names
  those verbs.
  `ljos_search` and `ljos_remember` take the same `project` argument.
- `ljos search` drops a row that only shares a stopword or a common weak
  word.
  It also drops a row under 34 that does not name a subject word.
  A word match and a meaning match both print a score from 0 to 100.
  A meaning row from another seat that only shares a generic word is
  left out unless the encoder's similarity is high.
  `--min-score` sets that line, and `--min-score 0` prints every row.
  When the floor removes every row the line is
  `No relevant matches for "QUERY".` and it names `--min-score 0`.
- `ljos search` names `ljos finish ID --lesson "..."` when the first row
  is a ticket this seat claimed.
- `ljos search` no longer prints backend receipt tab rows before ranked
  hits.
  `ljos mcp` search drops those rows from tool output.
  `ljos search --json` keeps backend receipt tab rows in `receipt_rows`.
- `ljos search` places a ticket this seat filed, claimed, or noted with
  this seat's rows when the title, body, or notes match the query.
  The newest note weighs more than an older note on that ticket.
  A ticket in a project this seat works in, from its notes or the
  tracker in the working directory, sorts before another project's
  ticket that only shares a generic word such as docs, release, or
  video.
  An untagged ticket is not this seat's.
  A pack memory with no seat tag is this seat's own store.
  A tracker roster that names only this seat is where an untagged ticket
  is local.
- `ljos search` prints one line when the memory pack is busy and the
  rows are word matches.
  When no words match, that one line says so and the command exits 1.
- `ljos search` prints the formatted page.
  Raw rows are `ljos search --porcelain` or `ljos search --json`.
  A receipt and another seat's mail stay off that page, on a word search
  fallback and on a shared pack.
- `ljos search` prints the full page hint once on the count line when
  more rows may exist.
- `ljos search` ranks a ticket this seat claimed above another project's
  ticket when the body or notes contain the query terms and the other
  title only shares a generic word.
  `ljos remember` keeps one or two sentences as one lesson.
  A longer text is stored as one claim per pair of sentences, and the
  command prints each stored id and text.
- `ljos search` reads a starting pack from `/health` or a JSON `code`,
  not from words in the answer.
  Search ranks a query with busy, try again, or starting as usual.
  When the pack stays starting, search ranks by words and one line says
  memory is still starting.
  `ljos recall`, `ljos remember`, `ljos finish` and the agent search
  tool use that same signal.
- `ljos search` retries a busy packsetd for about two seconds, so it
  still answers by meaning while packsetd serves another seat.
  When that wait runs out, one line says word search was used because
  memory search was busy.
  A tracker write does not spend that wait.
- `ljos search` says meaning search will be ready shortly only while the
  encoder reports that it is warming.
- `ljos search` shows the asking seat and the named ticket project
  first, removes weak common-word matches from other seats, and labels
  strong cross-seat matches.
- `ljos search`, `ljos recall`, the search tool and hook context follow
  the pack fused order (score fusion, then diversity, then spaced
  recall).
  This seat's rows come before another seat's rows.
  The rank line names that fused order.
  A packsetd that answers `packsetd warming` stays up for ensure,
  doctor, search, remember, the search tool and admission.
  `ljos doctor` shows `warming` and the time from `eta_s`.
  Search does not say memory is starting while that daemon answers a
  search.
- `ljos seat` names `export LJOS_SEAT=NAME` when the seat is the most
  recent write on this machine.
- `ljos show ID` opens a memory when the id is a full atom id, the eight
  hex characters `ljos search` and `ljos remember` print, or a `local:`
  id.
  An unknown id says it is neither a ticket nor a memory and names
  `ljos search`.
  `--json` prints the same record.
- `ljos show proj-1a2b` prints the ticket body under the header, then
  the most recent notes, newest last, each with its age and seat.
  The page keeps eight notes and names the earlier ones with
  `ljos show proj-1a2b --all`.
  `--verbose` prints every note, the same as `--all`.
  `--json` adds `body` and `notes`.
- `ljos show` wraps the full ticket title at eighty columns without
  cutting it, and prints the claim seat and age when claimed, the parent
  ticket, child tickets, blockers, the full body, and the notes in order
  with each note's time, age, and author seat.
  Long note lists print the eight newest notes and name `--all` for the
  rest.
  `--json` carries `claim`, `parent`, `children`, `blocked_by`, `body`,
  and `notes` with each note's `time`.
  The `ljos_show` tool on `ljos mcp` returns the same ticket page.
- `ljos sitting "My title"` without `--plan` says how to start a plan
  with `--plan` when the title is not a ticket id.
  A ticket id the tracker does not have still names `ljos search`.
- `ljos sitting --plan` accepts `--top` with the same meaning as on
  `ljos file`.
- `ljos sitting --plan` now prints the next checklist item once.
- `ljos sitting --plan` on a `--no-embed` install prints
  `matched by words (encoder not installed)` instead of internal memory
  jargon.
  `ljos search` tells a new reader the first row is the closest match
  and says how many checks picked each hit.
  `ljos remember` names the prompt hook only when one is wired, and
  otherwise says the lesson is in `ljos search`.
  Doc samples were regenerated.
- `ljos sitting --plan` prints one line with the age of a conversation
  ticket older than a day and `ljos sitting ID` to switch.
- `ljos sitting --plan` with no tracker set up now stops before it
  writes anything and names `ljos onboard`.
  It used to make `Software/<project>/issues.org` under the working
  directory, then exit 1 on a deed store that was not there.
  `ljos mcp` `ljos_start` with an items list gives the same answer.
- `ljos sitting` now runs claim and refusal checks before binding a
  playbook, so a sitting refused on another seat's ticket writes no
  `playbook:` note and no local playbook record.
- `ljos sitting` on an id the tracker does not have names that id and
  names `ljos search`.
  `ljos mcp` `ljos_sitting` does the same, and the working directory is
  left as it was.
  `ljos note` on that id, in a product checkout, stops before `vissue`
  can create `vissue.toml`.
- `ljos sitting` on an id the tracker does not hold names that id and
  does not write into the working directory.
  `ljos note`, `ljos finish`, `ljos claim` and `ljos file --parent` do
  not start a tracker in that directory.
  A product checkout is left as it was when vissue would have
  initialised one there.
- `ljos sitting` selects related lessons from the ticket title and
  project, preferring the asking seat while keeping labelled strong
  matches from other seats.
- `ljos_claim` describes `takeover` in its `ljos mcp` tool description
  and resolves legacy issue aliases with `on_disk`.
  `ljos claim --takeover` documentation fixes the inline literal markup
  around `LJOS_LEASE_SECS=0` and `--takeover`.
- `ljos_claim` over `ljos mcp` now uses the same missing ticket line as
  `ljos claim`, including `ljos ready` and the closest id.
- `ljos_claim`, `ljos_release` and `ljos_complete` over `ljos mcp` now
  refuse a ticket id the tracker does not have, as `ljos claim`,
  `ljos release` and `ljos complete` do.
  `ljos_claim` used to mint a session node for a mistyped id, and
  `ljos_release` told the caller to `ljos claim` a ticket that does not
  exist.
- `ljos_doctor` over `ljos mcp` checks the sibling `ljos` binary instead
  of comparing `ljos` against `ljos-mcp`, so a clean install no longer
  reports `seat binary` as failing.
- `ljos_doctor` over `ljos mcp` now marks each optional row with
  `optional` true, so an absent `packset-embed`, `ljos-hud`, cloud
  guard, runners or git hooks row with `ok` false no longer reads as a
  failure.
  The encoder install command in that row, and in `ljos doctor`, no
  longer changes with whether `ljos mcp` started in a checkout with an
  `install.sh`.
- `ljos_note` with no open sitting says to start one with
  `ljos sitting`.
  The next line names that call instead of `ljos_finish`.
- `ljos_remember` prints the same lines as `ljos remember`, including
  whether the lesson is standing.
  An omitted transient flag stores a standing lesson, and passing
  transient true still stores an episode.
- `ljos_search` names the missing encoder with the same install command
  as `ljos search`.
  The reading talks about the score on each row.
- `ljos_vote` schema help now notes that `choice` accepts any option
  from `--options`, not only `accept` or `reject`.
- `ljos` now checks tool-call records in both the active
  `XDG_RUNTIME_DIR` path and the default runtime path, so overriding
  `XDG_RUNTIME_DIR` does not hide an existing record.
  When a tool-call record cannot be found after a recorded write fault,
  `ljos` now names each `tool-calls` path it checked.
- `ljos` now retries a slow tracker call before failing, and
  `ljos search` retries a busy memory search before falling back to word
  matches.
- `ljos` with no arguments leaves off `sh install.sh --no-embed` when
  the binary is the installed program.
  A binary built under a cargo target directory still names that
  command.
- `scripts/install.sh --no-embed --no-onboard` names `ljos onboard` on
  the Next line.
  An install that already ran `ljos onboard` still names `ljos doctor`.
- `scripts/install.sh --no-onboard` does not run the
  `ljos policy -- git push --force origin topic` sample.
  An install that runs `ljos onboard` still prints that sample.
- `scripts/install.sh` run from a checkout names
  `sh scripts/install.sh --from-checkout` to build that checkout's ljos
  and ljos-mcp and to install the sibling tools.
  The published release remains a complete install.
  The installer checks one archive's build attestation while the next
  archive downloads, and checks a shared archive once.

### Documentation

- The README opens with what ljos achieves and how it compares with the
  other tools.
  The docs index and the introduction use the token counts in
  `measurements/mcp-size.txt`.
- The command reference no longer says the hud socket goes in the
  runtime directory that is keyed by `HOME`.
  Without `XDG_RUNTIME_DIR` the hud socket is `~/.ljos/run/hud.sock`.
- The docs and the README now match what the built binary prints and
  lists.
  The Model Context Protocol (MCP) page sorts all 54 tools into writers
  and readers as the server does.
  It also names the mail tools, the fault lines and the 0.66 cosine
  floor.
  The introduction and the comparison quote 22 core tools, and
  `scripts/mcp-size.sh --check` now checks those lines.
  Bob's refused claim is shown as the bare stderr line with exit 1, and
  `label claim-conflict:` is named as the `ljos mcp` form.
  The architecture page names the eight events Claude Code gets and the
  six events Codex gets, and the editor hook list adds session start.
  The recall demo, the `ljos remember`, `ljos habit`, `ljos onboard`,
  `ljos policy`, `ljos git-hooks status` and `ljos doctor` samples show
  the lines the commands print.
  `ljos remember --help` and `ljos seat --help` say a write with no seat
  uses the login name, not `unknown-` and the host name.
- The getting-started install note says there is no network, or the
  release download fails.
  An empty search says a match-mode line is not printed.

### Miscellaneous

- A sitting on an issue id the tracker does not have leaves every file
  as it was.
  That is true of `ljos sitting` and of the `ljos mcp` sitting tool, in
  a product checkout, in a tracker, and beside a seat roster in
  `vissue.toml`.
  The refusal is one line, and it names the id and `ljos ready` when the
  tracker can be read.
  The tests compare the bytes of each file in the product checkout, the
  tracker and the config directory before and after, so an edit to
  `vissue.toml` fails them as well as a new file.
- A test renders a board with old `Claimed-by` rows through `ljos block`
  on and off, and the rows come back byte for byte.
- Cover opencode CLI and `ljos mcp` lesson writes against `packsetd` in
  an integration test.
- The `ljos mcp` restarted-writer test waits for its port when a
  parallel test has it bound, so the test no longer fails with
  `Address already in use`.
- `ljos sitting demo-none` still says the ticket was not found and names
  `ljos search`.


## 0.44.0 (2026-11-16)

### Features

- `ljos release --stale` releases this seat's claims that have been
  quiet longer than the hand-back window and whose conversation is not
  running.
  `--older-than` sets that window, and `--dry-run` prints the count and
  changes nothing.
  The ticket stays open.
  A sitting that still keeps quiet claims names `ljos release --stale`.

### Fixes

- A claim whose recorded process has exited says the ticket is still
  held.
  The line names `ljos release` and `ljos sitting`.
- A finish lesson in the unit tests waits for the stub's answer.
  A two second cap was queueing the sentence while that stub had not run
  yet.
  The judge and the static guard are decided by the stand-in finishing,
  not by the runner's wall clock.
- A one-word search that hits nothing names `ljos remember` with that
  word in quotes.
  A query names a shorter search when the query has more than one word.
  An empty store names `TEXT`.
- A search that shows rows while the encoder is loading says they are
  word-match results.
  The command to rerun stays on that line only when the search shows
  nothing.
- A search waits for the encoder when the memory server reports a
  remaining load that fits in `LJOS_SEARCH_WARMUP_WAIT` (5 seconds, `0`
  does not wait), and not past `LJOS_CALL_TIMEOUT`, then ranks by
  meaning.
  A remaining time that is missing or longer than that budget still
  falls back to word matches.
  A tracker ticket whose title matches is still included on that word
  page and on the meaning page after the wait.
  `ljos search --json` adds `waited_ms` when that wait ran.
- A search waits while the pack is starting, on
  `LJOS_SEARCH_WARMUP_WAIT` (5 seconds, `0` does not wait), and not past
  the call deadline.
  An empty page is printed only after the pack has answered, in the same
  words as any other miss.
  When the budget runs out the line is
  `Memory is starting, so try again in a few seconds.` and the command
  exits non-zero.
  The Model Context Protocol (MCP) search returns that sentence as an
  error.
  `ljos remember` and a finish lesson wait the same way.
  A pack that is already open and busy still queues the lesson, and
  finish still closes.
- A search with no hits prints no match-mode line.
  The line says nothing matched.
  The line names a shorter query when one content word is shorter than
  the query.
  That command is plain text, and it sits on its own line when the
  sentence would split it.
  The json output adds a suggestion field with that command when it is
  named.
- A sitting whose pack is busy, unreachable, or out of time says these
  are word matches, and the sitting continues.
  `ljos finish --lesson` queues that lesson when the pack cannot take
  it.
  `ljos remember` queues that lesson too.
  The line names the one write that is waiting.
  The next call that reaches a healthy pack sends each queued lesson
  once.
- A stored lesson past the reading score says it was saved, names the
  sentence to change, and gives the score and the aim of 14.
  A single short sentence prints no hint.
  Two short sentences print no hint.
  That hint is absent below 20 words, after removal of identifiers,
  paths, code spans, commit hashes and version strings.
  `ljos remember --json` carries `grade`, `target` and
  `flagged_sentence`.
- A timeline note keeps `[end HASH]` whole when the row wraps.
  The getting-started timeline sample is that command's output.
- A tracker git step that fails on a bad object, a missing object, or a
  pack with no index names the repository and `ljos doctor` instead of
  git's raw error.
  `ljos doctor` prints the repair steps and does not run them.
  The tracker file is still written when that git step fails.
- A tracker write prints nothing about tracker git or the sealed log
  when the write commits.
  So does a push that is pushed.
  A refused commit, a refused push, or a push that was skipped is one
  sentence that names the command to run.
  That sentence does not name a host directory or a segment file.
  `ljos file`, `ljos note`, `ljos sitting` and `ljos finish` print those
  lines with `--verbose`.
  `--json` keeps them in `tracker_git` and `sync`.
- A unit test's silent pack no longer makes another thread queue its
  lesson.
  Each test thread reads its own config directory, so one rewrite does
  not stop the others.
- A word search keeps a row that shares any query term, ranks more
  matched terms and rarer terms higher, and treats a word form such as
  narration and narrated as the same word.
  The broader query it names is a term that occurs, so a term with no
  row is not suggested.
  `ljos search "GPRidge video narration"` finds the ticket GPRidge
  narrated video set while the encoder is loading and after it has
  answered.
- An MCP search and an MCP recall append one line to `recall.log`, the
  same line `ljos search` and `ljos recall` append.
  The seat on that line is the one the call named, or the one the
  session or the environment names.
  The line stays the time, the seat, the verb and the text, so a reader
  that matches `search` or `recall` still counts it.
- An MCP write takes the `seat` argument on that call, or the recorded
  seat of that session.
  A shared server does not reuse a seat from another call, from
  `LJOS_SEAT`, or from a seats file.
  A write with neither is refused in one line that names `seat`, and a
  read still runs.
  `ljos_finish` says in one line whether the ticket was closed, and why
  not.
- An external call stops at `LJOS_CALL_TIMEOUT` seconds, 60 when that is
  unset.
  A child that does not answer is killed, including its process group,
  and one line names the part and what was not written.
  After a few seconds one line says `waiting on <part>...`.
- Ordered MCP answers leave in the order the calls were read.
  A fast refusal no longer passes a call that was read ahead of it.
- The search page no longer prints a ranker score that does not order
  the rows.
  The legend is one line, and `ljos search --explain` says how a meaning
  score and a word score differ.
  Rows shown while the encoder is loading say they are word matches and
  that meaning search will be ready shortly.
- Tracker verbs write the org file without waiting on packsetd or a
  quiet claim graph.
  A sitting still writes the tracker when its claim graph does not
  answer within about two seconds.
  The sitting says so in one line.
  `ljos note` and `ljos finish` keep that write when the pack is down,
  and queue the lesson instead of failing.
  `ljos remember` queues a lesson and exits 0 when the pack is busy.
  `ljos search` falls back to word-ranked local rows when the pack is
  down or the encoder is loading.
  A tracker commit waits about two seconds.
  The commit defers after that wait.
  The next writer commits what was left.
  `ljos file` prints the new id alone on the first line of stdout, and
  `--id-only` prints only that id.
  `ljos start` is `ljos sitting`.
- `--verbose` does not print a cause whose text is already in the error
  line.
- `ljos cards` names the directory when `USER.md` and `MEMORY.md` are
  missing.
  A working directory of `.` no longer reads as the parent.
- `ljos doctor` names `ljos onboard` when the working directory is not a
  tracker.
  The troubleshoot page quotes that line.
- `ljos file -p` drops a leading segment that repeats the tracker
  directory or its org prefix.
  `ljos file -p` refuses any other slash.
  A new issue id does not contain `/`.
  A held issue the tracker does not have is cleared before any filing
  line, and the ticket is filed at the top of the project.
  A ticket that already sits under a doubled project path is found by
  its old id and by that id with the leading segment removed.
- `ljos file` says a new ticket is not under a held issue in another
  project.
  The line names the held issue's project and `ljos file --parent`.
- `ljos file` with no seat named prints the same line as
  `ljos remember`: the write uses `unknown-` and the host name, so run
  `export LJOS_SEAT=NAME`.
- `ljos list`, `ljos ls`, `ljos issues`, `ljos tickets` and `ljos todo`
  name `ljos ready`, and `ljos claims` lists what is held.
- `ljos mcp` answers initialize and tools/list with the tracker unset,
  the pack writer unset, the claim graph unset, and the seat unset.
  A note returns one sentence naming VISSUE_ROOT when the note needs a
  tracker.
  Discovery does not start packsetd.
  Discovery does not reach the network.
- `ljos mcp` answers tools/list at once on a machine with no seat, no
  PACKSET_HOME, and no packsetd.
  The search returns a tool error that names the next command for a
  missing writer, for a writer that never answers, and for a 401 answer.
- `ljos note` and `ljos finish` with no id write on the open sitting.
  An empty id is refused and the tracker is left alone.
  A note or finish on another ticket still writes, and one line names
  the open sitting.
- `ljos onboard` gives deedar, `DEEDAR_URL`, `PACKSET_URL` and
  `VISSUE_ROOT` a few-word gloss the first time it names them.
- `ljos onboard` with no coding tool names the tracker, the memory
  writer and the deed store it sets up, and names `ljos doctor` as the
  next command.
- `ljos prefer` repeats the `ljos remember` wording when the seat is
  absent.
  The stored row begins with `unknown-` followed by the host name.
  Set the seat with `export LJOS_SEAT=NAME`.
- `ljos ready` and `ljos show` keep the ticket title on the same line as
  the id and the priority.
  A title that does not fit the 80-column line ends in `...`, and a
  blank title is `(no title)`.
  Claims, plan and workflow lines, timeline and sitting headings, and
  the digest use that same line.
  JSON still carries the full title.
- `ljos ready`, `ljos claims` and `ljos show` age a claim from the two
  instants.
  A claim from earlier the same day is minutes or hours, and a recorded
  time ahead of now is `just now`.
- `ljos search` includes a tracker ticket whose title matches the query,
  and then one whose notes match.
  An exact or near-exact title is the first row, while the encoder is
  loading and after it has answered.
  The row names the ticket id and the title, so `ljos recall ID` opens
  it.
- `ljos search` prints each memory id as the shortest prefix that one id
  in the store starts with, plain or `local:`, in the text page, the
  JSON page and the MCP search tool.
  That prefix keeps at least eight hex digits, and `ljos forget` accepts
  it, including a prefix longer than 32 characters.
- `ljos sitting` prints the claim, one line for handed-back and quiet
  claims, the memories, and the close.
  Hand-backs, a commit that completes, a routine sync line, `gen=` and
  the due count wait for `--verbose`.
  A host warning is one line, and only when the kernel killed a process
  within the last hour.
  `ljos note`, `ljos finish` and `ljos file` leave a completed commit
  off the default output.
  A refusal is still printed, and `ljos file` still prints the new id
  alone as the first line of stdout.
- `ljos statusline` at a terminal prints a usage line and exits.
  A runner whose program is missing says it is not on PATH and names
  `ljos onboard`.
  `ljos cloud up` names `LJOS_TRACKER_REMOTE` and
  `LJOS_CLOUD_AGE_SECRET` when both are unset, and exits 0 because the
  binaries are installed.
  The how-to pages show the lines those commands print.
- `scripts/install.sh` run from a checkout says it installs the
  published release, and names `cargo build --locked --release -p ljos`
  to build that checkout.

### Documentation

- The getting-started remember sample uses `unknown-laptop`.
  The suffix is the host name, and the sample does not use a runner name
  there.
- The getting-started search sample is the terminal transcript,
  `lesson, today`.
  A runner still prints `lesson, from an agent`.
- The vote how-to passes `--used none` on a persona ballot.
- `ljos` with no arguments lists install, doctor, remember and search,
  in that order.
  A read with no seat named says it uses every seat, because no seat was
  named.


## 0.43.2 (2026-11-14)

### Features

- A sitting and an inbox fold claims untouched for longer than
  `LJOS_STALE_DAYS` (7) into one line that names `ljos claims --stale`.
  `ljos claims --stale` lists those claims, oldest first, and
  `ljos release --stale --yes` hands each one back to TODO.

### Fixes

- A cgroup path that spells a runner is not a runner by itself: a person
  at a terminal stays the person unless a runner process is an ancestor
  or, away from that terminal, the runner's session variable is set.
  `ljos finish` with no lesson names `ljos finish ISSUE --lesson "..."`,
  with that issue's id filled in.
- A repeated `ljos memory import` and `ljos memory integrate --all`
  still do no packset calls and take no writer lock, including when a
  lesson is queued and packsetd is busy.
  `ljos memory export` leaves the file in place when its lessons are
  unchanged, prints `seed unchanged: N memories`, and reports
  `memories`, `unchanged` and `path` with `--json`.
  A busy packsetd is not waited out on that path.
  `ljos mesh pull` of unchanged lane files does the same: no packset
  call and no writer lock.
- `install.sh` prints each archive name, and its size when the server
  sends one, before that download starts.
  When no checker is installed, the closing line names
  https://cli.github.com for `gh` 2.49+ and the cosign installation
  page.
  `ljos doctor` prints each row as that check finishes, and prints the
  ready line when the checks are done.
- `ljos finish` on a TODO ticket that nobody has claimed, and with no
  lesson, leaves the ticket as it is, exits 1, and names
  `ljos sitting ISSUE`.
  A lesson passed to that finish is still stored, and the ticket is not
  closed.
- `ljos search` and `ljos doctor` name `packset stop && packset ensure`,
  or a free `PACKSET_PORT`, when a writer for another home answers 401.
  `ljos onboard` does not report that writer as up.
  A search that shares no word prints the no-hits line and does not add
  the encoder install line.
  A missing ljos.toml row puts `ljos doctor --fix` in backticks.
- `ljos uninstall` names the seat programs it leaves, `packset stop`
  while the memory writer is still running, and `ljos uninstall --all`
  to remove those programs.

### Documentation

- A preference stored at a terminal is `preference, today`.
  The getting-started page names that row, and the runner's
  `preference, from an agent, not checked`.
- The short doctor prints an encoder row when search matches words, and
  the getting-started sample shows that row between the seat and the
  sitting gate.


## 0.43.1 (2026-11-14)

### Fixes

- A second `ljos memory import` of a file already stored prints
  `nothing new: N rows already present` and does not take the writer or
  call packset.
  `ljos memory integrate --all` records a watermark, and a second run of
  an unchanged import does no work.
  `--json` on `ljos memory import` and `ljos memory integrate` adds
  `imported`, `unchanged`, `skipped` and `reason`.
- A word search ranks by BM25 over split identifiers, with a title or a
  tag counted above the body, a bonus when the query words sit together,
  and a small boost for this seat.
  A query whose rows do not cover enough of its words prints
  `No close matches for "..."`, and names a broader query.
  `ljos search --json` adds `close_matches` when that happens, and keeps
  `ranking` and `reading`.
- `ljos doctor` prints one encoder row when the encoder is loading, has
  failed, or is not installed, and leaves a ready encoder off that list.
  A search that falls back while the encoder is loading names the
  remaining time when packsetd sends `embedder.remaining_ms`, and the
  command to rerun, in one sentence.
  A failed or missing encoder names the command that fixes it.
  The wait stays `LJOS_SEARCH_WAIT`.
- `ljos proposals` answers an empty queue without reading the pack or
  taking the writer lock.
  Open rows are matched from the lesson index or a filtered search, not
  a scan of every memory.
  A busy memory service is given one second, then the list is the local
  snapshot and the line is
  `memory service busy; listed from the local snapshot`.

### Documentation

- The two-agents how-to quotes the word-ranking score this build prints
  for the lesson stored in the other session.


## 0.43.0 (2026-11-14)

### Features

- A mistyped command or flag prints one line naming the closest real
  command or flag and the corrected command, and exits 2.
  `ljos find` names `ljos search`, `ljos add` names `ljos remember`, and
  `ljos note-add` names `ljos note`.
  `ljos help search` prints the help for search.
  `ljos completions` prints a script for bash, zsh, fish, powershell and
  elvish, with seat names and open ticket ids when the tracker is small
  enough to read.
  Getting started and the command reference name the file each shell
  reads.
- Search, recall, memories list, show, ready, due, timeline, hubs and
  island fit an 80-column terminal.
  Each page names the place or the age, the seat and the ticket, and how
  to see rows past the limit.
  `ljos show`, `ljos due`, `ljos timeline`, `ljos hubs` and
  `ljos island` take `--json` for the same rows.
- `ljos mesh pull` stats each lane export and skips a file whose size
  and modification time are unchanged, instead of reading it again.
  A file whose time changed but whose bytes did not is hashed and not
  imported again.
  Each export is stored before the next is read, so a pull that stops
  keeps the finished exports and the next pull continues.
  On a terminal, one line per export shows the count.
  The seed is rewritten only when its bytes change.

### Fixes

- A failed `install.sh` names the next step.
  An unsupported system names Linux and macOS on x86_64 and aarch64, and
  `cargo install --locked` for the seat programs.
  A missing curl, wget, tar, sha256sum or shasum names that tool.
  A checksum mismatch or a truncated download removes the partial file
  and says to run `sh install.sh` again.
  A bin directory that is not writable names `--bin-dir`.
  A bin directory that is not on PATH names the line for bash, zsh and
  fish, and the script leaves shell profiles unchanged unless
  `--modify-path` is given.
  A second run over the same version says that version was reinstalled,
  and a run over an older one names both versions.
  A pinned version with no release says so and names the releases page.
- A failed command prints one plain sentence on stderr, then the command
  that fixes it.
  A bad flag value exits 2.
  A missing program, an unknown ticket, a pack turned off, a store that
  is not writable, a full disk, and a failed upgrade download each name
  that next command.
  `LJOS_DEBUG=1` or `--verbose` prints the cause chain after the line.
- A search before anything is stored names `ljos remember` as the next
  command.
  Remembering a lesson that is already stored names `ljos search`, and
  does not call that lesson unreviewed.
  A remember while the memory writer is busy names `ljos search` when
  the lesson is queued, and `ljos doctor` when the lesson could not be
  kept.
- A search that ranked by words because that is how the source is read
  says `matched by words (local snapshot)` or
  `matched by words (encoder not installed)`.
  The line that says to rerun stays for an encoder that is still
  loading.
  `ljos search --json` keeps `lexical` or `semantic` in `ranking`.
- A search while the encoder is still loading waits a few seconds for
  semantic ranking, and the fallback line says to rerun and about how
  long that takes.
  `LJOS_SEARCH_WAIT` sets that wait, in seconds.
  The default is 3.
  `0` does not wait.
  Starting the memory writer starts the encoder load, instead of leaving
  it until the first search.
  `ljos doctor` says whether the encoder is loaded, loading, or failed,
  and a failed row names the reason.
  `ljos search --json` keeps the ranking mode in `ranking`.
- A version this script names, when that release is not published, no
  longer stops `install.sh`.
  With Rust installed, that version is built from source.
  Without Rust, the latest release of that program is installed, and the
  line says so.
  A version you name that has no release names the releases page and
  `sh install.sh --version VER` or `sh install.sh --pin REPO=VER`.
  A directory that exists and still refuses a new file is named, and
  that check does not need `touch` on `PATH`.
- `install.sh` installs vissue 0.24.0 from its release archive.
  The sibling pin and the script's fallback name that version, whose tag
  is 42b15346589fee20cdf62e5984452e099fe67b35.
  vissue 0.23.1 published no GitHub release, so the script used to build
  that crate or take a later tag.
  CI builds packset and packsetd at 0.18.1 in place of 0.17.3, which
  published none, and ljos builds against packset-client 0.18.1.
  A listing from that writer is chunked, and a sentence past the word
  limit is stored with a warning instead of refused.
  `ljos upgrade` installs packset from its latest release, and packset
  0.18.1 starts the encoder when packsetd begins listening.

### Documentation

- The getting-started settle sample is the weighted settle this build
  prints, with social power and holds.
  `cd "$HOME"` comes before `ljos doctor`, so a checkout's gate file is
  not the config row in the sample.
  The homepage doctor sample includes the missing `ljos.toml` row.
  A claim conflict names the time the holder took the ticket, and a
  wrapped timeline row continues after `|`.


## 0.42.1 (2026-11-14)

### Fixes

- A handoff that has gone away or stopped answering stops
  `ljos mesh pull`, `ljos mesh push`, and a memory export or import that
  writes that folder.
  The line names the folder, the error in words, and the command to run
  once the mount answers, and the command exits 1.
  The count is printed only when the write finished.
  The file is written under a temporary name in that folder and renamed
  into place.
  `LJOS_SHARE_WAIT` is how long one operation may sit, 60 seconds when
  unset.
- A hook call parses its own flags and does not build every other
  command, so its peak resident set stays under 30 MB.

### Documentation

- Each command's help says what it does in plain words, what each flag
  changes, and one example.
- Old how-to fragments for wiring a seat into a runner or an editor open
  Another runner and Cursor on the runner how-to.


## 0.42.0 (2026-11-13)

### Features

- A typo, a key in the wrong section, or a value of the wrong type
  produces a warning.
  So does a missing or unreadable path, a file that does not parse, an
  unknown `LJOS_` variable, or a project file that shadows the home
  file.
  Invalid config text names the file, the line and the column.
  An unknown key or `LJOS_` name names the nearest valid one, and a
  wrong type names the key and the expected type.
  `ljos doctor` names the file or the environment variable that set each
  value.
  A hook and the MCP server print the warning and keep going.
- `ljos completions` prints a bash, zsh or fish completion script.
  Seat names and open ticket ids are completed when the local tracker is
  small enough to read.
  `ljos` with no arguments prints the first commands and where the
  command reference is.
  Each command's help includes one example.
  `install.sh` prints the line that enables completion.
  It does not write that line into a shell startup file.
- `ljos doctor --fix` creates a missing ljos home and config file, moves
  a stale lock or pid file aside when its process is gone, starts
  packsetd with `packset ensure`, and records a runner session seat.
  A row it can repair ends with `run ljos doctor --fix`.
  The command prints one line for each repair and one line for each
  problem it left.
- `ljos offboard --harness` is the same flag as `--runner`, matching
  `ljos onboard`.
  `ljos cards --cards` and `ljos sitting --dir` name the same card
  directory.
- `ljos recall` adds a Code context section when
  `graphify-out/graph.json` is in the repository.
  The section lists matching nodes with file and line, and a few edges
  tagged EXTRACTED or INFERRED.
  `--no-graph` and `LJOS_GRAPHIFY=off` leave it out.
  A graph file whose schema version is not 1 is refused in that section.
  `ljos_recall` returns the same section.
- `ljos` with no arguments prints what ljos is, the seat it would use
  and where that seat came from, then search, remember, file and doctor.
  The last line names the command reference.
- `sh bench/hf/run.sh` repeats the LongMemEval_S BM25+ CPU run and
  writes `out/summary.json` and `out/per_question.csv`.
  `sh bench/hf/upload.sh` publishes those files, the card and `run.sh`
  as a public dataset.

### Fixes

- A down writer stops `ljos mesh pull` on one line that names the cause
  and `ljos mesh pull` again.
  A lesson the writer did not take stays out of the seed so the next
  pull imports it.
  `ljos memory integrate`, and a directory passed to
  `ljos memory import` or `ljos memory export`, name the command that
  fixes the failure.
- A failed `ljos_finish` says the sitting is still open and to call it
  again.
  It no longer says the claim is released.
- A later write in the same second is the recent seat.
  An older line with no fraction of a second still reads as the start of
  that second.
- A lesson the pack refuses for length is kept on this machine only, and
  `ljos remember` says the hook does not show it and that `ljos search`
  still finds the copy.
  `ljos search` marks that row `kept locally`, and the score line says
  `local, not in the pack`.
  A text of more than two sentences says it was stored as several claims
  because a lesson is at most two sentences, and names `ljos search`.
- A missing `ljos memory import` file is one line, and it names
  `ljos memory export --out`.
- A missing program in an ljos-mcp tool result names `ljos doctor` for
  the install.
  It no longer adds `cannot find binary path`.
- A missing handoff directory and a down writer under a temporary home
  use the same next command as the other writer lines.
  `ljos search`, `ljos remember` and `ljos recall` exit 75 when that
  line names `packset ensure`, and exit 1 when packset is not on PATH.
  `ljos memory export`, `ljos memory import`, `ljos memory integrate`
  and `ljos mesh pull` name exit 1 in command help, matching the command
  reference.
  The doctor page, the install page and the homepage quote those lines,
  and they no longer state a runner count or the packset LongMemEval
  figures.
- A missing pack writer answers an ljos-mcp tool and the doctor with the
  install line or `packset ensure`.
  The answer no longer repeats `Connection refused (os error 111)`.
  The doctor `pack token` row says the token was not checked when that
  writer is down.
- A missing runner command names the install and the onboard to run
  after it.
  `ljos doctor` prints that row as a warning, and the seat stays ready.
- A mistyped command or flag names the closest one and the command to
  run, and exits 2.
  An unknown ticket id, and an id that matches more than one ticket,
  names the next command and exits 1.
  `ljos remember` with an empty text or a text past 1000 characters
  exits 2 and names the command to run.
  A search with no hits and a recall of an empty pack name the next
  command.
  A write with no seat, a seat the tracker does not list, and a ticket
  another seat already claimed each name one next command.
  A half-written user-rules file names the rewrite command, and so does
  a damaged note queue.
- A pack writer for another home is left out of the down line when this
  seat did not ask for its port and did not start it.
  The line names the port that was asked for, or the writer this seat
  started.
  An empty home asks for a port that is already in use.
  A writer on the default port is not that seat's writer.
- A recall whose writer stays down after it is started names
  `packset ensure`, instead of saying only that the pack is busy.
- A runner session id is read from this process only.
  An id that exists only on a parent does not name the seat.
- A search with no pack token names `PACKSET_HOME`, `PACKSET_TOKEN_FILE`
  or `PACKSET_TOKEN` in the tool result.
  The same line is what stderr prints.
- A seat setup makes the state directory, so the first doctor does not
  warn that it is missing.
- A seat that adds someone else is told to add itself, and can add
  itself afterwards.
  A missing memory id, card, wake, mesh directory, campaign file or
  encoder names the next command.
  The installer's force-push sample is not written to the bypass log.
  Common commands include an example in their help.
- A session id does not replace a person's recorded seat.
  It still replaces another runner's session seat left by the last
  write.
- A session id in this process names the seat when another runner wrote
  last on this machine.
- A write in a session uses that session's seat.
  The unknown-host line is printed only when the write really uses that
  seat.
- A writer that refuses this seat's token names `packset ensure`, and
  the lesson is not queued for a send that would be refused again.
- An exported `LJOS_SEAT` stays quiet when the only other name is the
  runner session.
  The session id still tags the holder.
  A seat from a map, a record or the client still warns.
  `LJOS_SEAT` still writes.
- An onboarded tracker keeps memory imports and mesh seeds under that
  tracker, even before `vissue.toml` exists.
- An unlisted seat that adds another name is refused as `seat-unlisted`
  and exits 2.
  The line still says to add this seat first, then the other name, and
  it names `vissue.toml`.
- Doctor and onboard name the stores memory, tickets, deeds and the
  signing key.
  The signing key row no longer calls the key a 32-byte seed.
- Error, warning and hint lines are one sentence, then one next command
  written as `, so run` and the command in backticks, ending with a
  period.
  The no-hits line for the search `which fusion` stays as it is, and the
  README quote of it stays valid.
  A source check refuses a period followed by `Run`.
- Search says a row was matched by words or by meaning, and whether an
  agent wrote it.
  The order in the list is not a judgement of whether the sentence is
  true.
- Tests of the MCP server with an empty home create their own temporary
  directory.
- The README quickstart test accepts a ready line that omits the command
  guard.
  That happens when the home is temporary and the doctor says the guard
  stays out of that sandbox.
  The README still quotes the line from a home where the guard is on.
- The installer makes the state directory, so the first doctor does not
  warn that it is missing.
  When no coding tool is installed, the script names the ticket tracker,
  the memory writer, and the deed store.
  The deed store keeps signed records of the work.
- The installer names the cause and the next command.
  It does this for a failed download, an unsupported OS, a missing curl
  or tar, a bin dir that is not first on PATH, a repeated install, a
  running server, or a hand edit in the way.
  `ljos upgrade`, `ljos onboard`, `ljos offboard` and `ljos uninstall`
  print the same kind of line.
- The installer's force-push sample keeps the pack home, so it does not
  warn that the search has no token.
  The bypass log still goes to the sample directory.
- Two sessions of one runner no longer share a seat when `LJOS_SEAT` is
  unset.
  Claude Code, Codex and Cursor each sit as the runner's name plus a
  short id of that session.
  Mail names the session it came from, and an unknown recipient lists
  every seat.
  Search and recall still read the runner as one family.
  An exported `LJOS_SEAT` is the seat.
- `install.sh` installs vissue, claimdag and deedar at the versions in
  `.github/sibling-pin`.
  `--latest` leaves an unpinned repository at its latest release.
- `ljos consensus` opens with which option the ballots pick, and whether
  that clears a push.
  The count and the weighted settle stay on the lines under that
  verdict.
- `ljos doctor` names a missing seat, a tracker root that is missing or
  not writable, a missing program, and a registry that did not answer,
  each with the command that fixes it.
  That tracker case exits 1.
  A seat nobody named stays a warning.
- `ljos doctor` prints the seat source row in every case, including a
  named seat and a recent write.
  A read that matched no rule still says it uses every seat.
  A write that matched no rule names the `unknown-<host>` seat it fell
  back to.
- `ljos file` outside a git checkout names the default project and
  `ljos file TITLE -p NAME`.
- `ljos file` prints `project: NAME` when the tracker leaves that line
  out.
  The id stays on standard output, and the project line is the first
  line of the rest.
- `ljos finish` on a ticket claimed by another seat says that seat and
  `ljos send`.
- `ljos finish` says the ticket is finished.
  Whether related memories were linked is printed with `--verbose`.
- `ljos hook` reads a bare command on stdin as an argv and prints the
  lessons that bear on it.
- `ljos memories review --edit` says `ljos memories list` leaves a kept
  row out, and names `ljos memories list --all` and `ljos forget` for
  the new id.
  An id that matches nothing names `ljos memories list --all --user` and
  `ljos search`.
  A search with no pack token says the rows are stored lessons, and
  prints that once.
- `ljos memory integrate --dry-run` reports a text the pack already
  holds as held, which is what an apply that posts nothing does.
- `ljos mesh up` and `ljos mesh status` exit non-zero when they cannot
  do what was asked.
  `ljos mesh status` names `ljos mesh up` when tailscale is not on PATH.
  `ljos mesh down` still exits 0 when the machine is not on the mesh.
- `ljos onboard --harness claude` writes the MCP server into
  `~/.claude.json`.
  The `claude` program is not required, and other keys in that file
  stay.
  `ljos onboard --harness codex` writes the skill into
  `~/.agents/skills`.
  Claude Code, Cursor and Codex each print the files and
  `ljos doctor --all` as the next command.
  Running the command again leaves those files as they are.
- `ljos onboard` on a machine with no coding tool says to install an
  agent, then run `ljos onboard`.
  `ljos onboard --example` lists the names.
- `ljos onboard` says the deed store lists the signing key, and does not
  print the key.
- `ljos ready --mine -p PROJECT` names only that project's plans.
- `ljos recall` of an id the tracker does not hold names `ljos search`,
  `ljos ready` and `ljos file`.
  An issue with no lesson of its own says so and names `ljos search` and
  `ljos remember`.
  `related` lists lessons matched by the title or the tags and not filed
  on the issue.
- `ljos remember` says a paragraph was stored as several claims because
  a lesson is at most two sentences, then names `ljos search` once.
- `ljos remember`, `ljos search`, `ljos recall`, the prompt hook and the
  pack tools name what is down and the one command that fixes it when no
  writer answers.
  A lesson stored while the writer is down is said to be queued, and the
  next run sends it.
  `ljos mesh push` names a queued lesson instead of `pushed 0 memories`.
- `ljos search`, `ljos recall`, `ljos ready` and the prompt hook fit an
  80-column terminal.
  Each human page names its section, says shown N of M, and names the
  command that lists the rest.
  A pipe and `NO_COLOR` carry no colour codes.
  `--json` and the MCP rows are unchanged.
- `ljos seat` names the variable in this process that gave a session its
  seat, including after a write.
  A session with no id says so on that line, and the notice names
  `export LJOS_SEAT=NAME`.
- `ljos show`, `ljos finish` and `ljos file --parent` name `ljos ready`
  when the ticket id is not in the tracker.
- `longmemeval_s_recall` accepts packset-core 0.17.6, which is the crate
  the lock names.
  Its download is revision `98d7416c24c778c2fee6e6f3006e7a073259d48f` of
  `xiaowu0162/longmemeval-cleaned`, and the sha256 pin is unchanged.

### Documentation

- A how-to for two agents on one repository: the seat each session gets,
  mail between them, and how they split the tickets.
  Search and recall stay one family for a runner.
  A session with no id is fixed by `export LJOS_SEAT=NAME`.
- A how-to page covers installing graphify, running `/graphify`, and
  reading the code context from `ljos recall`.
  The comparison page notes that graphify maps the code, and ljos
  remembers what agents learned and tracks their work.
- Command help opens with one plain line.
  Each of the ten daily commands shows an example.
  The command reference names their flags and exits, and notes that
  `ljos inbox` writes a receipt.
  A test fails when that flag list and command help differ.
- Getting started names the deed store, the search row typed at a
  terminal, and the line bob's claim prints.
  Running doctor in a checkout that has `.ljos/gates.toml` names that
  file.
- Getting started shows the missing config row doctor prints, and the
  search miss with its backticks.
  The hook sentence uses the word runner.
- The README and the getting-started page list each install failure and
  the command that fixes it.
- The README and the getting-started page quote the lines a current
  install prints.
  A clean doctor warns when no seat is named.
  Votes cast from one shell are counted on that shell, and the consensus
  sample includes the push lines and the influence line.
  The runner count, the LongMemEval figures and an unmeasured cosine are
  no longer stated as results of this tree.
- The README and the runner how-to give one command for Claude Code, one
  for Cursor and one for Codex.
  Each section says to run `ljos doctor --all` and read the runner mcp
  row.
- The README links the LongMemEval_S retrieval dataset and the command
  that repeats the run.
- The README names the doctor's `sitting-gate` row the way the command
  prints it.
  A search that shares no word with the stored text is quoted with the
  next command that line names.
- The README opens with the two-command install and a recorded recall.
  `ljos onboard` finds Claude Code, Cursor and Codex and registers each
  one.
  A lesson comes back on the next prompt with no seat, sitting or
  ticket.
- The README's recorded recall shows the 80-column hook page.
- The command reference lists `ljos show` and `ljos memory export`,
  `import`, `integrate` and `imports`, including the mesh seed path.
- The doctor how-to says what `ljos doctor --fix` repairs and what it
  leaves alone.
- The environment reference lists every `ljos.toml` key and every
  `LJOS_`, packset and vissue variable with its default.
- The getting started search sample, the hook sample and the recall
  how-to quote the 80-column pages.
- The getting-started doctor sample uses the idle sitting-gate word and
  the config row a clean install prints.
  A search with no shared word prints `No hits for "...", so run ...`.
  The force-push hook sample says when `sitting-gate` is added.
  The graphify page names `graphify update` and a pip install.
- The getting-started ticket transcript includes the claim's tracker
  commit, and the lines a plan sitting prints.
- The how-to pages for seats, runners, recall, memory, handover, doctor,
  mesh, sittings, mail, votes, personas, judge and eb-stack follow the
  commands as they print.
- The memory how-to and the command reference say when a long sentence
  stays out of the pack, and what `ljos recall` prints for a missing id,
  an issue with no lesson, and a related lesson.
- The mesh and memory pages quote the pull stop line and the import,
  export and integrate lines.
- The page quotes the doctor rows.
  Those rows cover a missing writer, seat, tracker or binary.
  They also cover an MCP entry, and a registry that did not answer.
- The seat pages no longer treat the client name as the seat.
  The protocol and the claim tool match that.
  `LJOS_SEAT`, a `seat=` line or `seats.toml` names it.
  A write with none of those uses `unknown-` and the host name.
- The tools page names ljos_mail_search and ljos_mail_show, and
  ljos_finish takes issue and lesson.
- `ljos onboard` at a terminal onboards every runner it finds.
  A pipe, or onboard in json form, prints the ljos-mcp entry to paste.

### Removals

- The identity check no longer compares a commit's author date with its
  committer date.
  A wrong author, a wrong committer, or a message trailer still fails.

### Miscellaneous

- A missing memory import file is labelled `input-warning`, and
  `ljos search --attempts` shows that label.
- A test that needs age-keygen, packsetd or pinned vissue checks for the
  tool first and skips with one line naming the tool, the version and
  the command that installs it.
  LJOS_TEST_REQUIRE_TOOLS=1 fails that test on the same line, and the
  cargo test job sets it.
- The MCP tool list measures 8,057 tokens for the core set and 18,011
  for all fifty-two tools.
- The README quickstart commands are run, in order, on a fresh seat.
- The release installer check expects the missing-archive line for an
  install from archives on disk.
  A missing download names the rustc a source build needs.
  Cargo is not started.
- The seat setup test restores the environment variables it changed.


## 0.41.11 (2026-11-13)

### Fixes

- A tool-call record is kept under the home cache as well as
  `$XDG_RUNTIME_DIR/ljos`.
  A later ljos whose `XDG_RUNTIME_DIR` differs from the hook that wrote
  the record still finds it.
- A write names `unknown-` plus the host only when that is the seat it
  uses.
  A conversation that already has a seat record is not described as
  unknown.
- Protected branch names are joined with "or", so two branches read as
  `develop` or `main`.
- `ljos search` says the encoder is unavailable when packset reports it
  is not installed.
  A cold encoder that is still loading keeps the loading line.

### Documentation

- The getting-started transcript includes the sitting-gate row, the
  degraded-memory line, and the push lines `ljos consensus` prints
  before the settle.


## 0.41.10 (2026-11-12)

### Fixes

- A tracker commit refused the tracker's own checkout, and named that
  checkout as a product.
  A checkout counts as the tracker when VISSUE_ROOT names it, when it is
  the seat's tracker, or when is_tracker holds.
  A checkout that already holds an issue id counts as well, and a board
  with no id stays a product.
- A tracker verb run from a product checkout uses the seat's tracker
  when VISSUE_ROOT is unset.
  When the seat has no tracker outside that checkout, the verb refuses
  in one line that says to set VISSUE_ROOT, and it does not write or
  commit there.


## 0.41.9 (2026-11-12)

### Fixes

- A logbook note that still carries an old `Claimed-by` stamp renders
  back as the same line.
  The stamp is no longer folded into the note, so a later import reads
  the line it was given.
- A tracker commit stages and commits only the paths that write changed.
  Another seat's dirty file, including one left on the shared pending
  list, stays in the worktree.
- Read-only `du` is allowed with any flags and with globs, including
  `du -sh ~/.local/share/*`.
  `wc`, `stat`, `ls`, `file` and `head` stay allowed over those same
  globs.
- The rm, git and find shims keep running when the passwd home lookup
  fails.
  They use `$HOME` when that entry is missing, and with neither home
  they print one warning and do not refuse the command.
- The tracker lock stays on the checkout that holds the tracker's path.
  Tracker git calls ignore an inherited `GIT_DIR`, `GIT_WORK_TREE` and
  `GIT_INDEX_FILE`.
- `ljos finish` takes over a claim another conversation of the same seat
  left, by the same rule as `ljos claim`.
  When it cannot, the error names `ljos claim` and then `ljos finish`,
  which is the sequence that does.


## 0.41.8 (2026-11-12)

### Fixes

- Rerank tests and the guard home test create their own directory
  instead of /home/ubuntu.
- The mcp lifetime lists a process's children on macOS with
  proc_listchildpids.
  Linux still reads /proc.
- The seat hook takes a flight lock per seat.
  A lock whose process has exited is taken again.
- `ljos_sitting` on an issue the tracker does not hold returns an error
  that names that issue.
  The call writes nothing in the product checkout.
- `ljos_start` files and claims one issue for the conversation.
  The next write notes on that issue, so a second issue is not filed.


## 0.41.7 (2026-11-12)

### Fixes

- A sitting or claim that sends no conversation id sits as the seat.
  The holder is stable for that seat, the same sitting `ljos sitting`
  takes when `LJOS_SEAT` is set and no conversation is named.
  A call that passes `_meta.conversation_id` still sits as that
  conversation.
- `ljos mesh pull` leaves a lane row already in the pack unchanged, by
  the text's SHA-256 or by the lane and the row id, and counts it as
  unchanged.
  The same pull integrates `imported,unintegrated` rows into the seat,
  deduplicated against the seat's existing memories, and relabels them
  `imported,integrated` with `lane:` and `seat:` tags so search ranks
  them.
  A later import of the same lane file is unchanged as well.
- `ljos search` drops another seat's hit that neither names the subject
  nor reaches encoder cosine 0.66.
  That cosine is the line already used when the encoder lists a hit at
  the top.
  When those were the only rows, the command says nothing relevant was
  found.
  A busy pack still answers by words, and a hit that names the subject
  stays.


## 0.41.6 (2026-11-12)

### Fixes

- A packsetd that streams an atom listing with chunked transfer encoding
  is read as the JSON.
  Mail, the lean listing, search and status use that reader, so
  `ljos inbox` and `ljos finish` no longer stop on the chunk sizes.


## 0.41.5 (2026-11-12)

### Fixes

- A busy or memory-pressure 503 from packsetd queues the lesson.
  A content refusal names size or policy.
  A duplicate prints the atom id already in the pack.
  Search says a queued lesson is safe and will be sent automatically.
- `ljos-mcp --version` and `--help` print and exit before the server, a
  pack connection, or a read of stdin.
  `ljos doctor` gives each subprocess probe a short timeout and prints a
  row when one does not answer.
  `ljos sitting` stops the related-memory search at fifteen seconds when
  the encoder is cold, prints `memory skipped: packsetd busy` when the
  pack answers 503 or does not answer, and continues.


## 0.41.4 (2026-11-12)

### Fixes

- A sitting reads related memories with one `GET /v1/search` built from
  the ticket title and body, with a small limit and its own one-second
  deadline.
  A writer with no search is asked for a limited listing instead, and a
  body over the cap is not ranked.
- `ljos doctor` treats an `mcp.json` command that is a shell wrapper as
  this install when the wrapper runs this `ljos-mcp`, or when
  `ljos-mcp --version` matches.
  A different binary still warns.
- `ljos search` and `ljos sitting` send a lesson queued while the pack
  was busy, under the same admission and deadline as `ljos remember`,
  and say when it is still waiting.
- `ljos search` gives a cold encoder time to load and asks once more.
  The ranking line names the ranker that ordered the printed rows.
  A hit whose score is only the word-rank floor, 0.20, is left out, and
  this seat's own memories stay ahead of another seat's on a tie.


## 0.41.3 (2026-11-11)

### Features

- Each packsetd call sends X-Packset-Deadline as unix milliseconds, now
  plus that call's budget.
  A 503 waits Retry-After once and sends the same request again with the
  same deadline.
  A second 503, or a passed deadline, stops and prints the JSON error
  field on one line.
  A sitting pack read and an MCP pack read use about one second.
- `ljos sitting --plan TITLE -- ITEM...` files the parent and its
  checklist in one tracker commit, claims the parent, and prints the
  ids.
  `ljos ready --mine` names the next unfinished item, and
  `ljos finish ITEM` ticks that item off.
  A sitting asks the pack once, so a busy pack costs about a second, and
  the short form is one degraded-memory line plus a quiet-claim count.

### Fixes

- A sitting's island lists related memories from its one pack read,
  ranked by the ticket's words.
  The read is not asked again.
- An MCP pack read stays about one second.
  A seat that raises `LJOS_MCP_TIMEOUT` above thirty seconds and sets
  `PACKSET_TIMEOUT_MS` may use the shorter of those two for that read.


## 0.41.2 (2026-11-11)

### Features

- `ljos mesh pull --seat SEAT --from DIR` imports lane JSON Lines
  (JSONL) files into a seat, skips duplicate texts, and writes a stable
  seed.
  `ljos mesh push --seat SEAT --to DIR` writes that seat's memories to
  the handoff as one lane file.
  A pull or a push takes a file lock, tags each lesson with its source
  lane, and retries a pack that answers 503 or stops on 408.

### Fixes

- A pack read with its own short budget no longer fails the whole MCP
  tool call when it times out.
  The call still stops when its own bound runs out, and that line still
  names packsetd.
- An MCP tool call stops at 30 seconds, or at `LJOS_MCP_TIMEOUT`
  seconds, or at `LJOS_MCP_TIMEOUT_MS`.
  A pack, a git command, a habitat child or a lock that is still going
  returns one line naming what timed out.
  `ljos_note` with no issue stores the note with the label
  `unattached-note` and succeeds.
  The server instructions say to use `LJOS_SEAT` when it is set,
  otherwise the seat from `seats.map`, and that `ljos seat` prints the
  name.
  `ljos remember` prints the warning for a sentence over 29 words only
  when `--verbose` is set.
- CI runs the release installer's archive path against a local directory
  of the archives the release workflow publishes, for all four targets,
  and the release job requires those ljos archives to be in the dist it
  publishes.
  A missing archive on a machine whose rustc is older than the crate's
  floor stops in one line that names that version, and cargo is not
  started.
- Exporting a seat's memories and importing them into a fresh pack keeps
  each lesson once, and importing that file again does not add a copy.
- The installer fetches `vissue-v<version>-<target>.tar.gz`, the archive
  the vissue release publishes.
  `ljos file` reads the id from the heading line vissue prints after
  `project: NAME`.
  A tracker commit with no git author names `user.name` and
  `user.email`.
  The installer's force-push sample asks about a topic branch, and the
  warning is `git-force-push`.
- `ljos forget` retires an imported memory by its short id or its full
  id.
  The row stays in the slot, marked retired, and search leaves it out.
  An id that names that memory is not also looked up as a tracker issue.
- `ljos search` and recall rank a plain-language task by the lesson that
  names its concept, including a name the task did not use.
- `search`, `remember`, `file`, `note`, and `finish` need only
  `LJOS_SEAT`, ask no question, and say in one line when the pack is
  down.

### Documentation

- The README and the getting-started page lead with the measured
  results, set ljos beside the other memory and tracker tools, and then
  follow the tutorial, the how-to guides and the reference.
  The first sitting is install, `ljos remember`, `ljos search` and
  `ljos file`.
  The sample output is from a run of those commands, and the cold hook
  figures name the measurement they come from.


## 0.41.1 (2026-11-11)

### Fixes

- A command with no seat no longer stops.
  The seat is `--seat`, then `LJOS_SEAT`, then a `seat=` line in
  `~/.config/ljos/env`, then the seats map for the agent or conversation
  identifier, then the parent process seat record, then the single seat
  that wrote most recently from this machine.
  Search, recall, status and doctor read every seat when none of those
  match.
  Remember, note and file write as `unknown-` plus the host name, label
  the memory `seat:unresolved`, and print one line that names the seat
  and how to set one with `--seat` or `LJOS_SEAT`.
  Doctor shows which rule picked the seat.
- The encoder job stores the repository in `_ljos` under the workspace,
  so `apt-mirror.sh` can run.
  A path under the runner temp directory is outside `GITHUB_WORKSPACE`,
  and `actions/checkout` refuses it.

## 0.41.0 (2026-11-11)

Develop tagged 0.41.0.
The GitHub release was not published: the encoder job failed when the
checkout path sat outside the workspace.


### Features

- `ljos --help` groups commands under Start, Daily, Tracker, Memory,
  Coordination and Admin.
  The commands a new seat needs come first.
  Commands a runner or git calls, and other rarely typed ones, stay off
  that list and still run.
  `ljos help --all` lists every command.
- `sh install.sh --no-embed` is the one-command install.
  It fetches the release programs and checks each SHA-256.
  It sets up the tracker and memory.
  Search matches words, and the encoder is not installed.
  `sh install.sh` with no flag still installs the encoder.
- `ljos memory export --machine NAME` sets the machine in the file.
  The default is `LJOS_SYNC_HOST` when that is set, and otherwise the
  hostname.
  `ljos memory import --as-machine NAME` stores that machine for the
  import.
  The file bytes stay as they are, so the import id stays the digest of
  the file.
- ljos builds against packset 0.17.6.
  Each pack request sends `X-Packset-Deadline`.
  Search and recall use a short deadline.
  Remember and import use a longer one.
  A pack that answers status 503 is retried after the Retry-After time,
  with jitter, inside that deadline.
  A write that is still busy is queued, or exits 75 with
  `packsetd busy, retrying later`.
  A busy read stops with `packsetd busy`.
  Status 408 means the deadline passed before the request ran, and ljos
  does not send it again.
  `ljos doctor` and the status line show `ok` or `busy, retrying` from
  `GET /stats`.

### Fixes

- A lesson proposal records the seat that filed it, and `ljos proposals`
  shows that seat.
- A main conversation listed in `seats.toml` is that seat when
  `LJOS_SEAT` is unset.
  An unresolved seat names the conversation id, and `seat-unresolved`
  and `seat-unlisted` exit 2.
  Failed commands stay stored as attempts and are left out of
  `ljos search` unless `--attempts` is set.
  A missing deed tells you to cite the `id=` line `deedar create`
  prints.
  `ljos sitting` and `ljos recall` read the pack listing once per
  command.
  A busy `ljos remember` tries the pack three times inside twenty
  seconds, queues the lesson, and exits 75.
  Default `ljos search` keeps this seat's lessons and preferences that
  share a topic word.
  A refused packsetd connection prints one line and exits 75.
- A read does not create the note-queue directory or its lock.
  They appear when a lesson is queued.
  A conversation record that names another seat stays filed under that
  conversation.
- `ljos onboard --dry-run` says "would write" for each path.
  It writes nothing.
- `ljos remember` warns in one line when a sentence runs past the pack's
  word limit, and the line says to split that sentence into two.
  The remember how-to states the limit of 29 words a sentence.
- `ljos-mcp` does not take a seat from the Model Context Protocol
  client's name.
  A saved seat record is filed under that conversation's id, so another
  conversation does not read it.
  A conversation id with no seat is `seat-unresolved`.
- `ljos memory export --out` writes the file in place when rename fails
  with an input/output error (EIO), a cross-device link (EXDEV), an
  operation not permitted (EPERM), or an operation not supported
  (ENOTSUP).
  The file is read back, and the temporary file is removed.
- `ljos memory export` leaves out a row whose entities name another
  seat.
  A row with no seat tag is exported only from this seat's import or
  export directory.

### Documentation

- CITATION.cff names leiðarljós (ljos), Rohit Goswami, the Massachusetts
  Institute of Technology licence and this version.
- Old `howto.html` and `reference.html` section links open the page that
  section moved to.
  The warm prompt hook median on 10,000 lessons is 139.1 ms, the figure
  in `prompt-hook.rows-10000.after`.
  The docs build fails on an unresolved internal link or old section
  anchor.
- The docs open with what ljos does and what it has measured.
  A new page compares ljos with beads, Mem0, Letta, Zep, Basic Memory
  and git-bug.
  The README leads with the measured results and a short comparison.

### Miscellaneous

- Linux release archives of ljos are built on Ubuntu 22.04, so their
  glibc floor is 2.35.
  The encoder archives stay on Ubuntu 24.04, because that release's
  protoc is the one the Open Neural Network Exchange (ONNX) Runtime
  build requires.


## 0.40.0 (2026-11-10)

Develop's work since 0.38.0 that 0.39.0 did not ship.
A guarded call still runs.
`block-on-warning` does not block.

### Features

- `ljos recall` searches on an issue's tags as well as its id and its
  title.
  A short title still shows the same number of related memories.
  An issue with no tags, or tags the tracker does not return, is
  searched as before.
- `ljos note TEXT...` notes on the issue the seat has claimed, and says
  which issue took it.
  `ljos note ID TEXT...` still names the issue when the first word is an
  id that `vissue create` mints.
  `ljos_note` does the same when the issue is omitted or blank.
  A claim that was labelled claim-pending is retried on that note.
- `ljos mesh up` joins the Headscale mesh and `ljos mesh down` leaves
  it.
  The join takes a key file and a hostname, and it does not advertise
  tags.
  Without a usable tunnel device the daemon runs in userspace mode.
  A failed join prints one line and exits 0.
  `ljos mesh status` still prints the nodes the daemon reports.

### Fixes

- `ljos release` and `ljos complete` fail at once on a blank id and say
  the id is empty.
  The `ljos_release` and `ljos_complete` tools do the same, before they
  ask the claim graph.
- A blank claim id now fails at once and says the id is empty.
  Both `ljos claim ""` and the `ljos_claim` tool do this.
  Only an omitted id claims the next ready node.
- A slow claim graph now ends `ljos claim` with no id inside the sitting
  claim budget.
- `ljos file` names the held issue it filed under, on stderr.
  With no hold and no project named, it files in the checkout prefix
  that `vissue identity` prints.
- A pack read keeps the budget of the thread that asked.
  Another thread's spent pack clock no longer makes a live pack look
  unverified.
- `ljos mesh down` sends SIGKILL after the grace only while the pid
  still names the tailscaled ljos started, or names no process at all.
  On macOS, a process that writes to the pack runs `ps` once per
  tailscaled pid file to decide the `source.mesh` label, not once per
  write.
  `ljos mesh up` says so when the tailscaled pid file has no start time,
  even when that tailscaled already answers.
  `ljos mesh up` keeps a tailscaled whose start time cannot be read
  running and writes its pid alone.
  Its line says that writes carry no `source.mesh` label and that
  `ljos mesh down` signals nothing.
- `ljos mesh up` prints the node name, its mesh IPv4 and IPv6, and the
  name and addresses of each peer.
  A node that is already up prints that same line.
- `ljos cloud up` removes the pre-push hook and the `core.hooksPath`
  values an earlier `cloud up` set, and leaves any other hooks path
  alone.
  On a cloud seat the shell guard warns and still runs the line.
  It also warns on `--no-verify`, a `core.hooksPath` override and any
  gitconfig write.
  It warns on a write to the push allowlist and on a write to a curl or
  wget config.
- A vote finds where slots began by reading the tracker trees, so it no
  longer runs a pickaxe search over the whole history.
  A partial read decides nothing for that vote, and the next vote
  continues the read.
- A vote whose slot read cannot read a commit tree records the ballot
  under the protected label.
  A later vote on a new commit continues that read from the rows already
  walked.
- A session that filed a candidate can cast.
  The ballot is stored with an `authored:` label and one warning line.
  Consensus still names that authorship, and the settle outcome is
  unchanged.
- A tracker push still says the remote was not reached when the seat
  locale is French.
  The background push holds its lock with `flock(2)`, without the
  `flock` command, and sets `LC_ALL=C`.
- Tracker git over ssh runs in batch mode.
  An exit-128 error that did reach the remote is reported as a refused
  push.
  A manual `ljos sync` in a checkout with no scope follows
  `LJOS_TRACKER_GIT`.
  An empty `core.sshCommand` falls through to batch ssh.
- `ljos accept` takes several ids and prints one line each: accepted,
  already in pack, not found, or refused with the pack's measured value
  and limit.
  The outcome is written on the proposal, with the time.
  A new proposal names the seat that filed it, and `ljos proposals`
  lists and filters them.
- `ljos sync` seals a changed atom into a new segment and leaves every
  sealed file as it was.
  An unchanged plaintext writes nothing.
  The check is a hash of the plaintext, not the ciphertext.
- `ljos doctor` reads an encoder version only from a successful
  `--version` line that names the program.
  A `packset-embed` that does not start is reported as not runnable,
  with its first error line, so a loader token such as GLIBCXX_3.4.34 is
  not the version.
- A first sitting creates the claim graph when the directory holds no
  snapshot.
  A sitting on an issue the tracker does not hold exits with that issue
  missing.
  An empty remember and an accept of an unknown id each exit with one
  line.
- A prompt ranked by words alone injects a lesson only when it shares
  two non-stopword terms at the lexical score line, or one rare term.
  Generic tokens such as push, box and release, and a repo slug that
  sits in many memories, do not carry that match.
  A prompt that arrived from a script is labelled as not saved as the
  person's preference, and the hook still answers.
- A prompt the hook does not store as the person's words is one plain
  label, printed once after the recalled lessons.
  Nothing is refused, and the decision is the same.
- Plain `ljos doctor` says when ranking is lexical, and still exits 0.
  `ljos search` and `ljos recall` name the ranking on stderr, or as a
  JSON field with `--json`.
- Import keeps the exported id, and a later export of that import lists
  the same ids, kinds, text and entity labels.
- A preference this seat stored reaches the next prompt and sitting it
  bears on, with its origin named beside the line.
  `ljos accept` keeps that memory and makes it standing, so the hook
  shows it.
- `ljos proposals amend` records a revised text and runs the readability
  check without accepting.
  `ljos accept` stores that text, and a repeat of an unchanged refusal
  does not check it again.
- `ljos proposals` marks an open proposal whose text and kind already
  match a pack atom as already in pack, and counts those rows.
  `--settle` records that outcome and the time.
  A readability refusal quotes the sentence.
- `ljos protocol` prints a short form a seat can read at session start.
  `ljos protocol --full` prints the whole protocol.
  Skills and `ljos://protocol` still carry the whole text.
- A sitting prints its doctor headline, mcp warning and encoder line
  once per session, and again only when that text changes.
  A seat that is not a cloud seat is not told to run `ljos cloud up`.
  A sitting lists the same memories as `ljos recall`.
  `ljos finish` says the sitting ended and the ticket is open for
  review.
  `ljos file` prints the new id on stdout and the rest on stderr.
  `ljos remember` stores the text as typed, and search shows one row for
  that text.
- A search hit is a lookup.
  Only a memory handed to a prompt or to `ljos recall` counts as
  recalled.
  A listing shows the two counts apart.
  An older mixed total is labelled and left as it was written.
- `ljos doctor` names each ljos whose version differs from the one the
  hooks run, and says to put the new binary first on PATH or point
  LJOS_BIN at it.
  A sitting says so in one line.
  A hook stays quiet.
  Nothing is rewritten.

### Documentation

- The notes say a hosted VM, the model, and the agent's branch prefix.
- `AGENTS.md` lists the check commands.
  It also says where the fragment, version-copy, doc-sample and identity
  rules live.
- The cloud notes list a write to the push allowlist and a write to a
  curl or wget config with the other shell-guard warnings.
- The pre-push hook refuses a pushed commit whose message carries a
  machine trailer.
  The Stop hook hands unread interrupt mail to the session and keeps the
  turn going once.
  A person at their own terminal is not checked.
- The contributing notes state that the identity check compares author
  and committer dates as seconds since the epoch.
  The date test reads those seconds with git log, so it runs on macOS.

### Miscellaneous

- `ljos recall` lists ten of an issue's own memories, the ones that
  match the issue, and says how many it left out.
- The static check test reads the stand-in policyd marker before it
  judges the clock.
  The clock bound is half that stand-in's sleep, so a call that reached
  the binary still fails it.
- The cargo test job and a local run build the sibling tools with
  `scripts/sibling-tools.sh`.
  These are vissue, claimdag, deedar, packset, packsetd and
  ljos-policyd.
- A push to develop or main gets a continuous integration (CI) run that
  goes to the end.
  A later push no longer cancels it while it waits.
  The docs workflow does the same, and main's Pages deploys still run
  one at a time.
  Once its SIGINT handler has reaped a writer, the packsetd test
  helper's drop sends no SIGKILL to that writer's pid.
- CI installs the compiler rust-toolchain.toml names, and each workflow
  file keeps a single actions/checkout pin.
- Tests keep the seat records they write in their own runtime directory,
  so a test run under a runner passes in any order.
  The test puts `XDG_RUNTIME_DIR` back when it ends.
- Runner session ids are read as `LJOS_SESSION_ID`, and other names with
  the old prefix are neutral too.
  The blank-claim test's watchdog waits past the stalled claim graph and
  is cancelled when the test ends, so it never signals another test's
  pid.
  The workflow check prints a YAML error once, looks up a step id inside
  its own job, and reads both yml and yaml workflow files.

## 0.39.0 (2026-11-06)

### Features

- The README says what ljos is in one sentence, that a shell warning
  does not stop the command, and where the tool-list token counts are
  measured.
- `ljos memory export`, `import`, `integrate`, and `imports` keep a
  seat's lessons in a local file under the tracker.
  A lesson the pack's prose check would split stays stored whole.
  That check's label stays with that lesson.
  A waiting note no longer stops later notes in the queue.


## 0.38.1 (2026-11-04)

### Features

- `ljos mesh status` prints each node the daemon reports, with its tags.
  A node id may be a number or a string.
  The example status document is not read by the command.
- `ljos upgrade` installs each seat program from its own release.
  One line names the old version and the new one, or `current`.
  A missing release or a bad checksum is a warning.
  The other programs still move.
  `--only NAME` moves one program.
  The old binary is kept as `NAME.bak-pre-VERSION`.
  Intel macOS and aarch64 Linux use a published archive too.

### Fixes

- A lib test that edits the process environment holds `test_env_lock`.
  The mock atom-read budget is this thread's, not a process variable.
  A test waits for a condition inside a named deadline.
- A tracker commit no longer stops when git still holds `index.lock`,
  including while a background push runs.
  The write stays on disk, the line says the commit is deferred to the
  next write or push, and that next write or push commits it.
  ljos does not remove an `index.lock` it did not create.
  `ljos finish` warns when this machine's log cannot take a chunk,
  leaves the atoms in the pack, and names `ljos sync` as the command
  that seals the log whole.
- An unverified user rule is a warning labelled unverified-rule, and the
  command runs.
  A confirmed user-rule deny or ask is a warning labelled user-rule.
  A missing verdict is a warning.
  A cloud seat still cannot force-push, delete a remote ref, or push
  outside its allowlist.
  A blocked issue is sat and labelled blocked-by.
  A claim that misses its budget is labelled claim-pending and retried
  on note or finish.
  A down memory pack or encoder is labelled memory-unavailable, and
  sitting and search continue.
  A slow pack names memory pressure from the kernel and is not restarted
  for being slow.
  Search prints a word ranking after a few seconds instead of hanging.
  ljos file uses the checkout's project, or an explicit -p, and says
  which one and why.

### Removals

- A guarded call always runs and shows the rule's warning.
  Approvals are removed.
  block-on-warning no longer blocks.
  It warns with the rule's label, and the call runs.


## 0.38.0 (2026-11-03)

### Features

- `ljos mesh up` and `ljos mesh down` join and leave the swarm's
  Headscale tailnet.
  `ljos mesh acl` prints its policy.
- `policyd_config = "PATH"` in the user's or the seat's `ljos.toml`
  names a policyd config.
  The hook, `ljos policy`, `ljos doctor` and the guard shims then ask
  `ljos-policyd check --config PATH`.
  With `block-on-warning true` in that config, the warned command still
  runs. ljos warns with the rule's label.
  It does not block.
  A check that fails open still allows.
  It is off by default: with nothing named, `check` is asked as before
  and every warning stays a label.

### Fixes

- A long-running ljos process, such as `ljos-mcp` or `ljos-hud`, checks
  which user owns the pack's port again on each search or request.
  When the writer stops and another user's process takes its port, the
  seat's token no longer goes to that process.
  It goes to the writer again once the writer is back.
- A second `ljos sitting` on a ticket the seat already took resumes that
  hold when both shells carry a `sand-sub` id.
  It no longer files a `subtask TAG on PARENT` child the seat never
  asked for.
- A sitting prints the atom listing and recall before the review sweep.
  A writer still going can no longer spend the recall budget.
  `ljos search` and that recall ask a busy writer again on the existing
  backoff.
  When the ranked search does not answer they say
  `ranked by words; the pack search did not answer in time`.
- CI builds vissue, claimdag and deedar from the commits in
  `.github/sibling-pin`.
  A test that needs one fails when that version is not on PATH.
- Memory verbs store at once from any caller.
  Each row says whose words it stores.
- Syncs now fold small atom chunks together.
  The whole atoms log is resealed only when the chunks would reach half
  the base.
- Tests that start packsetd use one helper, with a temporary home and a
  port the writer binds itself.
  The writer stops when the test drops it, panics, or is signalled, so a
  run leaves no packsetd on the default port.
  A test build does not run packset ensure or packset start, so those
  commands do not leave a writer on that port.
- The hook relevance, sync, user rules and tracker push tests start
  packsetd through the shared helper.
  The hook relevance seat still uses the writer's token, its stand-in
  encoder, and the port lock.
- The packsetd test helper kills a writer before it clears that writer's
  node.
  A SIGINT between those two steps can no longer leave the writer
  running.
- The packsetd test helper no longer mistakes another test's stub pack
  for the writer it started.
- The rm, git and find guard shims read `policyd_config` only at the top
  of `ljos.toml` or under `[gates]`, as the hook and `ljos policy` do.
  Under `[identity]` or any other table it no longer names a config for
  them.
- Tracker git never prompts: every clone, fetch and push runs with
  `GIT_TERMINAL_PROMPT=0` and no askpass program.
  `ljos sitting` and `ljos note` against a remote that wants a
  credential commit to the local tracker and exit 0.
  They print
  `the remote was not reached (...), so the next sync pushes it`.
  `ljos sync` by hand pushes those commits once the remote answers, also
  in a checkout that names no scope.
- `ljos cloud up` keeps the seat from `LJOS_SEAT` instead of naming one
  from the run id.
- `ljos consensus` asks for the correlation reading once six issues have
  a named outcome, not five.
  At 5% no pair of voters passes the Fisher test in consensus on five
  shared outcomes or fewer.
  `ljos learn` says six.
- `ljos consensus` weighs each model family as one voter in the model
  crate's settle, and ballots that name no family share one `unknown`
  family.
- `ljos digest` reads introduced issues only inside the requested
  window.
  A day or `last` no longer diffs the whole tracker history.
- `ljos doctor` warns when `policyd_config` names a file that is
  missing.
- `ljos file`, `ljos note` and `ljos sitting` run in a product checkout
  no longer write or commit tickets there.
  An untracked `vissue.toml`, an empty `Software/`, or the boards a
  cloned project carries no longer make a checkout the tracker; the
  write goes to the configured tracker, or names the one it looked for.
  `ljos cloud up` takes a workspace checkout for the tracker only when
  its `vissue.toml` is committed or its origin is `LJOS_TRACKER_REMOTE`.
  The git hooks take a repository for the tracker by the same rule, and
  a tracker whose projects sit under `VISSUE_PREFIX` passes it.
- `ljos mesh up` and `ljos mesh down` signal tailscaled only when its
  pid file still matches the running process.
  The `source.mesh` label ends when tailscaled does.
- `ljos remember` with no sitting stores a standing lesson, and
  `--as NAME` puts it in `persona-NAME`.
  A note needs a ticket, and packsetd refuses one, so a seat could not
  store a lesson.
  Each persona's brief lists the memories it activates for the ticket,
  so two personas read different lists.
  `ljos vote ISSUE --against REASON --child ID` records a no ballot only
  when `ID` is an open child of `ISSUE`.
  `ljos finish ISSUE --close` is refused while a child of `ISSUE` is
  open.
  A later ballot for a persona keeps the drawer name already on that
  issue, so a withdraw replaces it.
- `ljos_guard_check` now shows the warning ljos-policyd prints for a
  heredoc program, such as `rm-rf-outside-tmp`.
  It used to show a bare `allow`.
- ljos runs `rm -rf` and `find -delete` outside `/tmp`, and a force or
  mirror push, instead of refusing or asking.
  Each prints one `allow\twarn\tRULE\tWARNING` line and leaves a `warn`
  row in `$XDG_DATA_HOME/ljos/bypass.jsonl`, from the hook,
  `ljos policy`, the guard shim and the gate client alike.
  An older `ljos-policyd` that still prints deny or prompt on those
  rules gets the same warning label.
  Naming a `policyd_config` with `block-on-warning true` does not block.
  It warns with the rule's label.
  The ask pack leaves a forced recursive delete of a home or system tree
  to the guard.
  A push that deletes a remote branch runs with `git-push-delete`
  instead of asking.
  A protected branch takes a force, mirror or delete push once the
  sitting's consensus settles, as it takes an ordinary push, and no
  later.
  The seat guard used to refuse a command that deletes or moves a tree
  holding the person's key directory, such as `rm -rf /`, `rm -rf ~` or
  `shutil.rmtree(os.path.expanduser('~'))`.
  Such a command now runs too.
  It prints `allow\twarn\tuproots-person-key\tWARNING` and leaves the
  same `warn` row.
  The warning names the tree and the key directory.
  That warning says `moves` for a move call that code renames, such as
  `from shutil import move as m`, and `deletes` for a renamed delete
  call.
  A command runs with `changes-person-key` instead of being refused when
  it changes the key directory, a file in it or the directory above it,
  such as `rm -rf ~/.config`.
  A change to the runtime directory where the hook keeps the person's
  latest prompt runs the same way, with `changes-kept-prompt`.
  So does a write from a command or a file tool to another seat file,
  with `writes-seat-file`: an ljos binary, a hook or the file that
  registers one, the ljos config or an approval.
  A tool call's `ljos prefer --review --keep ID` runs with no warning,
  since the rule is kept as the agent's.
  It runs with `prefer-keep-faked-terminal` when run under `setsid`,
  `script` or `env -i`, as if from the person's terminal.
  That warning says the rule is kept as the agent's and stays
  unverified.
  A `policyd_config` holding `block-on-warning true` reaches only the
  commands policyd warns on. ljos warns with its label there.
  It does not block.

### Documentation

- Version lines and the doctor, version and help samples in the docs are
  now generated, and CI checks them.

### Removals

- An agent can now accept its own proposal with `ljos accept`, which
  makes the lesson `explicit`, because the refusal that stopped it is
  gone.
- `ljos cloud up` no longer installs a pre-push hook or sets
  `core.hooksPath` at any level.
  Commits and pushes on a cloud seat run only the hooks the repository
  and the login already name.
  `ljos doctor` reports the push allowlist and no longer checks a hook.

### Miscellaneous

- A test now covers a malformed tool call to ljos-mcp followed by end of
  input.
- CI fails on a fragment name that is malformed or has an unknown type.
- CI runs every test binary after one fails, so a job names every
  failing test.
  CI builds ljos-policyd at the v0.7.0 commit instead of develop.
- Each prompt in the hook relevance tests now has a committed list of
  the lessons `ljos hook` must print.
  The tests search packsetd with its token and a stand-in encoder.
  They fail a hook that drops the dense ballot or replays a cached
  search.
  They also fail one that rewrites a lesson or breaks ties against
  packset's order.
- Fixtures and doc examples drop the remaining real model names, the
  consensus test again checks that a judge label folds to its model
  family, and `scripts/suite-e2e.sh` with `REAL=1` takes its runner and
  model from `REAL_RUNNER` and `REAL_MODEL`.
- Outside a hook, `ljos search` reads the pack listing straight into the
  fields it uses.
  It checks which user owns the pack's port once per search, not on each
  of its requests.
  On a pack of ten thousand claims a search takes about three quarters
  of the time, and prints the same hits.
- Test fixtures and doc examples use neutral model names such as
  `model-a`.
- The handover scope tests find packsetd and the pinned vissue in
  separate PATH directories, as CI installs them.
- The lock takes async-executor 1.14.1 and clipboard-win 5.4.3 in place
  of the yanked releases.
  cargo deny no longer ignores `RUSTSEC-2026-0381`, which matches no
  crate, and no longer allows the unused `Unicode-DFS-2016` licence.
- The packsetd test helper keeps one node per writer it starts, in place
  of a fixed 128 slots.
  It reuses a node once its writer stops.
  A Registry owns that list, and a test checks the reuse with fake
  process ids.
- The prompt hook now reads only the fields it uses from each claim in
  the pack listing.
  On a pack of ten thousand claims a warm prompt takes about seven
  tenths of the time, and prints the same lines.
- The prompt hook parses the pack listing once and shares it between its
  readers.
  It ranks the stored claims once.
  On a pack of ten thousand claims a warm prompt takes about a third of
  the time.
  A cold one takes about half, and both print the same lines.
- The writer and SIGINT tests in the packsetd test helper pass on macOS.
  The pinned deedar build in the cloud finish tests runs under the env
  lock.
  The sibling pin tests no longer fail with ETXTBSY when another test
  forks.
  Clippy on Rust 1.97 accepts the SIGINT handler cast.
- With `LJOS_HOOK_TIMING` set, the prompt hook prints
  `hook-timing rerank N claims walked`, how many stored claims its
  rerank stage walked.
  The rerank stage finds its hits' rows by id and walks none.
  The growth test checks that the count does not move when the pack
  grows tenfold in claims the prompt does not share.
  Before, it timed the stage against a bound.


## 0.37.0 (2026-11-02)

### Features

- A lesson from `ljos remember`, `ljos prefer` or `ljos finish --lesson`
  that says a live memory again in other words reinforces that memory
  and prints `reinforced ID instead of adding a copy`, so a sitting's
  recall shows other lessons, not copies.
- Words-only recall splits code identifiers into words and ranks the
  seat's own pack with BM25.
- `ljos sitting` and `ljos inbox` name this seat's claims that have had
  no note, deed or finish for a day.
  `ljos claims --mine` lists every one of them.

### Fixes

- A sitting prints each fact once: missing ljos-mcp, ljos-policyd and
  MCP tools are one `without:` line, and the tracker line gives its
  counts without the long fix.
- A sitting prints its blocker section and the claim before the slower
  sections run.
  A tracker lock still held past the claim budget stops the sitting with
  exit code 1, names the lock, and leaves the ticket unclaimed.
- Tests no longer write `core.hooksPath` into the checkout's git config.

### Miscellaneous

- The version is written by hand only in the workspace `Cargo.toml`.
  cog writes every other copy from it, and CI fails when one differs.
  The README and the docs no longer name an older release as the current
  one.

## 0.36.7 (2026-11-02)

### Fixes

- A sitting takes the claim first and prints each section as it is
  ready, so a slow encoder no longer leaves it silent.

## 0.36.6 (2026-11-02)

### Fixes

- A rules file caught mid-rewrite no longer denies a benign write.

## 0.36.5 (2026-11-02)

### Fixes

- `ljos upgrade` leaves an install already at the release untouched, so
  the kept old binaries survive a second run.

## 0.36.4 (2026-11-02)

### Fixes

- A sitting's timeline and due list show only memories that overlap the
  ticket.

## 0.36.3 (2026-11-02)

### Fixes

- A sitting shows the memories that overlap its ticket, and none when
  nothing does.

## 0.36.2 (2026-11-02)

### Fixes

- A sitting opens on a commit-mode tracker whose remote cannot be
  reached.

## 0.36.1 (2026-11-02)

### Fixes

- A sitting opens when mcp.json names an ljos-mcp that does not exist.
- The inbox reads mail again from a pack that answers.

## 0.36.0 (2026-11-02)

### Fixes

- `ljos inbox` reads mail, receipts and group membership, writes a
  receipt for each message it shows, and leaves the rest of the pack
  unread.
- When the pack stays quiet, mail, inbox and recall print
  `pack busy, try again` and exit 75.
  A hook that runs out of time prints nothing, exits 0, and is not tried
  again.
- A hook returns inside two seconds.
  It does not wait out a quiet pack, and session end reads the
  transcript tail in a detached process.
- `ljos sitting` opens when `ljos-mcp` or `ljos-policyd` is missing or
  silent, and says so on one line.
- `ljos search`, `ljos remember`, `ljos consensus` and `ljos sitting`
  return when the pack accepts and stays silent.
  `ljos note` returns when claimdag or the tracker does not answer.
- When `LJOS_SEAT` and this conversation's seat differ, ljos names both,
  keeps `LJOS_SEAT`, and does not stop.

## 0.35.10 (2026-11-01)

### Features

- The doctor's policy row reads `ljos-policyd version` lines of the form
  `(phronesis 0.2.9)` and names the phronesis version linked; such a
  build was taken for one without phronesis.
- The prompt hook searches the pack once when Jev is on: the judge reads
  the hits the local search found instead of running the same search
  beside it, which cost the hook the slower of two identical searches
  (about 190 ms against 115 ms).


## 0.35.9 (2026-10-31)

### Features

- A gate reads an issue from the one project that holds it, kept while
  that project's files keep their signature, and casts a ballot or lists
  children in process when the issue is found; a `vissue` child it still
  runs is pointed at that layout with routing off.
  A repeated tracker read inside one hook answers from the first.
- A gate whose hook fails before a verdict (a panic, a store down,
  Cursor's deadline) answers allow with the note that says why nothing
  judged the call, and exits 0.
  It answered deny and exit 2.
- A rule with the verdict `allow`, written with
  `ljos rule --user PATTERN --verdict allow --why ...` at the person's
  own terminal, clears the seat's asks and denies for the command lines
  it matches, the protected-push check in the pre-push hook included
  (over `git push REMOTE BRANCH` or `git push REMOTE LOCAL:BRANCH`).
  For those lines policyd is not asked either: the person's word is the
  verdict, and the book records that it was theirs.
  An agent cannot write one.
- An approval request now waits a day for the person instead of fifteen
  minutes, `ljos approve latest` takes the newest waiting request
  without an id, and a person at a terminal that a runner variable
  marks, with no passphrase set, is asked for a yes at that terminal
  instead of being refused.
  A passphrase, once set, is asked for instead.
- The consensus verb reads the pack once for the kinds the reading uses
  (trust rows, outcomes, forecasts) instead of the whole pack twice, and
  the doctor asks the registry for every seat binary at once.
- The seat's hook fails open on every runner.
  Onboard writes no `failClosed` for Cursor and no `onFailure: block`
  for Claude-shaped hooks, and removes the marks an earlier onboard
  wrote.
  A `ljos` that is missing, crashes or times out lets the call run.
- `ljos remember` splits a paragraph or a session into claims of at most
  two sentences under the pack's 500-character cap and stores each,
  where the whole text was refused and stored nowhere.
- `ljos uninstall` takes ljos off a machine: every runner offboarded,
  the global git hooks put back, the hook server stopped, the ljos
  programs removed, and a stub named `ljos` left behind that answers
  every hook with an allow, so a session that cached the hook path is
  not blocked.
  `--all` removes the other seat programs, `--purge` the state.
  The release ships `uninstall.sh`, which does the same on a machine the
  binary was deleted from by hand.

### Fixes

- A here-document delimiter in its own word, and the value of a python
  flag, were read as a script file.
  The body then ran as shell, so `import` was ImageMagick's `import`.
  The delimiter and that value are not a script.
  `import` in command position, a body fed to a shell, and the text of
  `python3 -c` are judged as before.
- A tool call still in flight is not idle: the memory drop waits for it
  to end instead of trimming the allocator under a call that outlasts
  the idle window.
- The encoder archive check reads a bsdtar listing, so `ljos cloud` no
  longer refuses every archive on macOS because its tar takes neither
  `--full-time` nor `--quoting-style`.
  Symlink and hard link members are still refused.
- The guard no longer refuses reads of sitting records, hosted builds
  and agent notes, reads a substitution assigned to a name as that
  assignment and not as its operands, and hands a heredoc program
  between commands to the TCB as its own argv.
- `ljos block` records that one ticket waits on another, in the
  tracker's blocker list.
  `ljos ready` leaves out a ticket that still waits on an open ticket,
  and `ljos show` names those tickets.
  A loop is refused.
- `ljos doctor` asks crates.io for every seat binary at once instead of
  one after another, so the rows wait for the slowest answer.
  A note queue row written just before the doctor ran is no longer
  called damaged because the registry lookups had used up its five
  seconds.
- `ljos file -q` and `ljos deed -q` print only the new id.
  The status line, the file and the tracker lines go to standard error,
  so a shell capture is the id a sitting can take.
- `ljos-mcp` started by a shell whose last command is `sleep`, such as
  `sh -c 'ljos-mcp & sleep 600'`, exits when the client behind that
  shell exits.
  The shell runs `sleep` in its own process, and the server took `sleep`
  for its client.

### Documentation

- The refusal for a token on the command line names a push through
  GIT_ASKPASS or a git credential helper.
  The guard page says the same, with placeholders and no token.

### Miscellaneous

- ljos builds against the packset 0.17.0 client and core crates, the
  writer release whose search meets each MMR pair once.
- ljos builds against vissue-core 0.23, the tracker crate release whose
  store reads the project an id names first; every tracker call ljos
  makes exists there unchanged.


## 0.35.8 (2026-10-31)

### Fixes

- With a tracker commit unpushed, the doctor asked for each leftover
  push log whether its shell still had a git child, and read every
  process's record once per log: 717 logs on one seat made the doctor
  take six to eight seconds.
  The process table is read once for the whole loop.


## 0.35.7 (2026-10-31)

### Features

- A prompt hook recorded the origin of every listed claim after each of
  its two searches, reading the clock once per claim; the pass runs once
  per hook process now, with the clock read once, and a write to the
  pack starts it over.
- A prompt hook tokenised every stored claim in every hook process, a
  quarter of the hook's own time, because the memos that remember a
  claim's words, abbreviations and terms die with the process.
  The listing a hook keeps on disk now has a token sidecar beside it,
  one line per claim under the pack stamp and the release's version, and
  a hook that reads the listing from disk seeds its memos from it.
- A prompt hook tokenises every stored claim once per process, and each
  word was checked against the stop lists by a scan of the list, tens of
  thousands of scans a prompt; the lists are sets now.
  The words of a claim are remembered per text like its match tokens, so
  the three passes that ask for them tokenise it once, the document
  frequency no longer sorts a copy of token lists that arrive sorted,
  and the listing the due line and the mail share is handed over by
  reference rather than copied.
- A release ships packset-embed 0.17.0, whose encoders use at most four
  ONNX Runtime threads for a query and whose cross-encoder uses at most
  eight: a dozen-token query on a twelve-core laptop went from 31 ms
  with a tail to 86 ms to 19 ms.
- A tool-call hook whose kept rules were more than three seconds old
  listed the pack's rules and preferences again, two listings and their
  proof, on most tool calls of a working session.
  The freshness mark now names the pack's last-write stamp, and a hook
  asks the pack's status first: while the stamp stands, the kept rules
  and preferences are what the pack would say, and the two listings are
  not made.
- The doctor ran each runner's `registered` command on every call;
  `claude mcp get ljos` starts a Node runtime and was 1.7 s of a 2 s
  doctor.
  A pass is kept for an hour under the command's words, the way a
  probe's pass is kept for a day; a failure is not kept.
- The doctor's sync import opened every host's chunks with `age` on each
  call, about 1,500 runs here with nothing new.
  What age gave for one ciphertext under one set of identities is now
  kept by digest in the same state tree that already holds the taken
  records' plaintext, written and read the way they are, and only by an
  import; a later import reads it without a run.

### Fixes

- A background or refused tracker push left its log and child record in
  the runtime directory for the doctor to read, and nothing removed
  them: 406 pairs on one seat.
  The next push prunes every exited log before it; a push still running
  keeps its own.


## 0.35.6 (2026-10-31)

### Features

- A prompt hook ranked every stored atom lexically before asking whether
  the encoder was loaded, and threw the ranking away whenever the
  encoder was warm, which is every prompt after the first minutes.
  On a machine whose encoder answered warm in the last ten minutes the
  ranking is made only when the encoder turns out cold.


## 0.35.5 (2026-10-31)

### Fixes

- The doctor's headed-history answer is trusted without listing the
  log's history again: a negative answer is kept with HEAD, the
  reachable commit count, the identities and every object the walk saw,
  and stands while all of them do; a positive answer stands while its
  object is in the history.
  On this seat the warm doctor went from 3.3 s to 2.1 s.


## 0.35.4 (2026-10-31)

### Features

- A hook read the whole pack up to five times in one call: once each for
  its rules, its preferences, its due count, its recall and its
  consolidation pairs.
  One listing now serves a hook process for two seconds, so a prompt
  hook reads the pack once and parses it once.
- A prompt hook pulled the whole pack listing, about a megabyte the
  writer builds in a fifth of a second, on every prompt for its lexical
  fallback, and asked the same search and the same status twice.
  The listing is kept on disk under the pack's last-write stamp and
  reused while the stamp stands, and a hook answers a repeated search or
  status read from the answer it already has.
- A prompt hook spent a fifth of its time building phrase acronyms and
  match tokens for the same few hundred memory texts on every lexical
  pass, and for the prompt once per text.
  Both are remembered per text for the life of the process, bounded, so
  each text is tokenised once.
- A tool-call hook asked the pack for its rules and preferences on every
  call, two listings each time, and walked PATH for the same programs
  several times a call.
  The rules and preferences a hook read stand for the hooks of the next
  three seconds, kept beside the rules file; a write to the pack through
  this seat drops them at once.
  Program lookups and the process tree are read once per hook.
- A tool-call hook read each ancestor's process record from several
  walkers, resolved every install root once per ancestor, read the
  kernel socket tables on each connection to the pack, and looked the
  account up six times.
  Each is now read once per hook.
- `ljos doctor` took nine seconds here.
  Most of it was the sync check reading and decrypting every committed
  version of every host's atoms log, thousands of `age` runs, on each
  doctor, and a runner probe that starts the runner's own MCP server.
  A log found headed is remembered while that object is in the history,
  a history with no headed blob while HEAD stands, and a probe that
  passed is remembered for a day.

### Fixes

- A command a bash `sh -c` line execs in its own place, such as
  `sh -c 'ljos claim ID'` under a runner, holds under the conversation
  id it was started with.
  A runner above it that carries only `CURSOR_AGENT` no longer turns the
  claim into the bare seat.
  A shell a runner started keeps the id bash gave that runner on its
  command line.
- A commit under a sitting on an issue held in a second tracker root
  waited about 45 s and the hook timed out: the gate looked the issue up
  through the router, which reads every project under every root, and
  then asked vissue, which walked again.
  The hold record now carries the tracker root and prefix, and the gate
  reads that tracker first.
- A recorded grant could not close a ticket from a runner.
  The command guard refused the finish close before finish read the
  grant.
  The guard now leaves that command to finish.
  A close with no grant is still refused and the ticket stays open.
  A raw tracker close under a runner is still refused.
- A seat with no recorded model family counts as its own family again.
  Two standing seats can clear a protected push.
  Two seats of one recorded family still cannot.
  A refused push names the reason after the settled-consensus line.
- On macOS the process walk reads past an ancestor another user owns,
  such as launchd or a root login process, from the short process record
  any user may read.
  The walk used to stop below the first such process.
- The atoms merge driver finds a merge file reached through a symlinked
  directory, such as a macOS temp path under `/var`, inside the work
  tree git names by its real path.


## 0.35.3 (2026-10-30)

### Fixes

- A best-effort row keeps waiting while other writers append, and stops
  after 500 ms in total, or after 250 ms with no new row.
- A best-effort state-log row (a bypass or hook-trace line) gave up on
  its lock after 50 ms, and a writer the scheduler had set aside on a
  busy machine held it longer than that, so the row was dropped.
  The budget is 250 ms; with no contention nothing waits.
- A best-effort state-log row (a bypass or hook-trace line) slept up to
  8 ms between lock tries inside its 50 ms budget, so on a slow machine
  with many hooks writing at once a row could run out its budget while
  the lock was free, and was dropped.
  The pause now stays at 2 ms, so the row is written.
- A guard fault no longer tells the agent to set
  `LJOS_GUARD_FAIL_OPEN=1`, a switch 0.35.0 removed.
  The refusal says the line ran with the warning and that the person
  repairs the guard with `ljos doctor`.
  The doc comments on the TCB verdict say the same.
- A panel that started 1 of its 44 members still reported success.
  Now the panel counts the seated members that opened and names the
  rest.
  It fails unless all of them opened.
  A member that exits early is named and not counted, even when it exits
  0\.
  In the start loop, an exit 0 counts only with a ballot on the ticket.
  `ljos panel run` fails when a session fails.
- A protected branch list with no space after the comma was read as one
  name.
  The list now keeps each name, including single quotes, a trailing
  comma and Windows line endings.
- A protected push is refused when the tracker read misses its bound,
  before the consensus checks, and the message says to retry.
  A push onto another branch still continues, and bookkeeping stays
  skipped.
- A push refuses a commit whose message has a by-trailer, a made-with
  line, or a generated line at the start of a line, or a machine account
  mark anywhere on a line, including when a tab separates the mark.
  A Tests paragraph, a note paragraph, and a generated phrase
  mid-sentence are still allowed.
  A new branch is checked only for commits the remotes do not already
  have.
  `ljos cloud up` unsets only the hooks path that has a commit message
  hook it did not write, and leaves its own hooks path in place.
  Doctor reports that foreign path as not ok.
- A user-rules file rewritten in place was read as corrupt when the
  writer paused for more than 80 ms between its truncate and its write,
  and a GitHub write the rules do not cover was refused in that window.
  The read now waits 250 ms for the bytes to change before it treats the
  file as corrupt, and re-reads a changing file for up to 600 ms.
- On macOS a state log swapped for a Unix socket was reported as a raw
  OS error instead of the state refusal, because opening a socket fails
  there with EOPNOTSUPP rather than ENXIO.
  Both now read as a log that is not a regular file.
- On macOS the git shim read ljos-policyd's refusal as having no rule,
  said the guard was unhealthy, and ran the command.
  The shim took the verdict apart with `head`, `cut`, `sed` and `tr`,
  and BSD `cut` drops a final line without a newline.
  The shim now reads the rule and the `protected_branches` list in the
  shell.
  A force push onto a protected branch asks on macOS as it does on
  Linux, and on a PATH that has git but not those tools.
  `ljos onboard` rewrites the installed shims.
- Several hooks creating the same new state log at once could lose one
  row on macOS: APFS answered one creating open with ENOENT while
  another writer's create was landing, and the proposal or bypass row
  was dropped.
  The creating open is retried a few times before the error stands.
- `ljos consensus` on a decision with many children read every ticket of
  the family again and again, and took minutes on a large tracker.
  Now it reads each ticket once per run and prints the same reading.
- `ljos finish` sealed every atom in the pack into the tracker log,
  which was 17k atoms on one finish, and later sealed none.
  It now seals the atoms of its own ticket as one chunk over the log,
  and `ljos sync` still seals the rest.


## Unreleased

### Fixes

- On macOS a terminal prompt is read without waiting for output to
  drain.
  A command is stopped in this process when its time is up, and the
  macOS job installs age before the tests.
  A temporary tracker is not the repository around it, and a temporary
  path still counts when a symlink hides the real directory.
  A state row gives up its lock after one wait, even when the holder
  changes.
  A short tar listing is used when the long options are refused, and a
  symlink in it is still refused.
  A bag copy fails when the stage directory cannot be written, and a
  process walk stops when a parent cannot be read.
  Git is judged in the directory the command names.
  A large digest is checked by what it prints.
- A pre-push sitting check does not refuse the push when it misses the
  adopt lock or the tracker.
  It names the sitting already open, prints that the tracker or lock was
  slow, and the push continues.
  The tracker wait is about two seconds.
  The lock wait is four hundred milliseconds.
- A person prompt test fails when a later prompt never arrives.
  The five second cap still applies after the prompt is up.
- A cast launched by Python, or from a binary whose argv0 is not ljos,
  binds by the resolved executable and the shell above that launch.
  Renaming the session and the seat still leaves one voice.
  Every ballot is recorded, and a write is not refused.
- A raw drawer row plus a signature on an unverified seat stays one
  voice with that seat.
- A subagent of a root session counts with its parent.
  The 0.35.1 note said the agent runner's row does not bind it, which
  was wrong.
- The passphrase line cap is 240 bytes, so the tty never drops the
  newline on macOS.
- An lsof listen row is read from the field before the listen mark.
- A slow pre-push check is judged by the push continuing and by the
  sitting it names.

## 0.35.2 (2026-10-30)

### Fixes

- Session-end extraction runs again unless `LJOS_EXTRACT=off`.
  A mined sentence is still a tracker note, and no prompt hook injects
  it.


## 0.35.1 (2026-10-29)

### Features

- `ljos seat grant SEAT close=ID[,ID...]` records a quoted yes that a
  seat may close those tickets.
  `--ids-file PATH` reads the same list, one id per line, and the row
  stores the ids.
  The commit, the quote, the time and the recording seat are checked the
  same way as `close=own`.
  A hand-written row does not count, and a ticket the list does not name
  is refused.
  The close note cites the grant.

### Fixes

- A ballot is recorded as the caster's persona ballot when its as option
  names a standing seat, the person, or a persona mark.
  The note keeps the persona, the caster and the parent session.
  It is not that seat's ballot, and it is signed with the caster's key.
  A withdrawal takes back a ballot that caster cast, and leaves another
  seat's ballot in place.
  Every ballot is recorded.
  Ballots count as one voice when they share a session id, a parent, a
  calling shell or the root session of one agent runner.
  That voice counts once in the tally, the settle and a protected push.
  When those ballots disagree, the latest one is the voice.
  The note keeps the session the environment claimed, and the ballot is
  signed as the earlier voice.
  `ljos consensus` names the ballots it folded and why, including the
  shell or the agent runner.
  A subagent of that root session is not bound by the agent runner's
  row.
  A seat is its own voice only when the cast has no shell, no agent
  runner and no earlier row.
  Nothing is refused when the ballot is written.
- A `prompt` verdict from ljos-policyd asks the person.
  A program that names a credential path waits for the person to approve
  it.
  A deny still wins over that ask, and a prompt with no token stays a
  fault.
- `ljos consensus` no longer waits out a silent pack once for every read
  it makes.
  The first read still uses its budget.
  A later read in that run returns at once, so the waits are not added
  together.


## 0.35.0 (2026-10-29)

### Features

- Onboard records runner file backups, and `ljos offboard` restores them
  while preserving later edits.
- The PreToolUse hook can now fix a command instead of only refusing it.
  When ljos-policyd answers `allow<TAB>rewrite<TAB>LINE`, the guard
  judges LINE again.
  Claude Code, Codex, Grok Build and Cursor's `preToolUse` run an
  accepted LINE as an updated tool input.
  Cursor's `beforeShellExecution` and the relayed runners cannot take a
  new input, so they refuse the call with "Run `LINE` instead".
  A LINE the guard refuses or rewrites again refuses the call.
  In every refused case the original line does not run.
  A uv refusal of `python x.py` stays a refusal, and it now names
  `uv run x.py`.
- The digest and the sitting header name unpushed tracker commits and
  uncommitted edits, and the command that fixes them.
  Finish pushes those commits when the tracker config allows a push.
- The guard can answer a call with another call to run in its place,
  such as `uv run pytest` for a bare `pytest`.
  That swap now shows one line saying which call ran and which was asked
  for.
  Each swap is kept in `$XDG_DATA_HOME/ljos/rewrite.jsonl`, a row per
  call, so a session can be read back afterwards.
  `rewrite = false` in a repository's `ljos.toml` runs its lines as they
  were written.
  A call the switch declined is kept too, so the log shows what would
  have been swapped.
- `ljos accept ID --quote "..." --at TIME --via SEAT` writes a proposed
  lesson on a yes the person said in chat.
  Before, an acceptance needed a terminal of the person's own, since an
  agent could otherwise accept the proposal it filed.
  The seat that heard the yes passes on the words, the time they were
  said, and its own name.
  All three are needed, and the acceptance keeps them, so it can be read
  back and disowned.
  A quote of fewer than four words, a time ahead of now, and a quote
  with no time or no seat are refused.
  Running `ljos accept ID` in a terminal still needs no quote.
- `ljos digest` lists what each seat did, newest first.
  `last` continues from the previous run.
  JSON and the MCP tool print the same view.
- `ljos person-key set` keeps an argon2id hash of a passphrase the
  person types twice on their own terminal.
  When a runner variable is the only reason ljos refuses a commit or a
  push that needs a sitting, ljos asks for that passphrase on the
  controlling terminal.
  A right answer lets that one command through.
  A runner in the process tree or its scope is never asked.
  Five wrong answers in 15 minutes stop the prompt until the window
  passes.
- `ljos person-key set` writes 32 random bytes to `person-key.pepper`
  beside the hash, mode 0600, and argon2id takes them as its secret.
  A copy of the hash alone can no longer be guessed.
  A process of the same Unix user can still read both files and guess
  offline.
  A key kept without a pepper does not verify: run `ljos person-key set`
  again.
- `ljos reopen ID` now puts any finished or cancelled ticket back to
  work.
  It used to undo only a close this program wrote, from the seat that
  wrote it, so a hand close or another seat's close stood.
  The ticket goes back to the state the close took it from, and the
  reopen is a dated note beside the close.
  `ljos withdraw ID` takes back this seat's ballot on a ticket, as
  `ljos vote ID --withdraw` does.
  `ljos withdraw ID --note TEXT` takes back a note the seat wrote.
  The note stays on the logbook with the withdrawal under it, so a
  reader sees both.
  A note ljos keeps for itself, such as a ballot signature, is not a
  note a seat takes back this way.
- `ljos reopen` puts a ticket back to the state before a close this
  program wrote.
  The writer is the seat on that tracker commit, or on the logbook line
  this program stamped.
  A note is not that record.
  Another seat is refused.
  The caller does not take the claim.

### Fixes

- A ballot signature left on an issue's parent or design child, and
  bound to that issue, now refuses a second ballot from the same
  session.
  A signature for a sibling still does not, so a session that voted on
  one issue can vote on the next.
- A consensus pause was only printed.
  The next reading sat another round and the ticket never named it.
  The pause is written on the ticket once.
- A detach test enters a fresh cgroup whose name is a runner.
  Joining the namespace root with claude selects
  /sys/fs/cgroup/claude/cgroup.procs, and that write is rejected when
  the directory is already populated or the child is not a domain that
  can take a process.
  A transient scope is created by the same move, under its own
  run-*.scope name.
- A full child list or a spent budget no longer asks for a close.
  The objections stay listed and the ticket stays open.
- A nested split counted only the issue it was reading, so a tree of
  dissent children filed past the descendant limit.
  The count now starts at the top of that tree and pauses there.
- A new person passphrase hash is argon2id at 64 MiB, three passes and
  four lanes, and `ljos person-key set` takes at least 16 bytes.
  A hash kept by an earlier ljos is below that cost and no longer reads
  as a key: run `ljos person-key set` again from your own terminal.
- A placeholder filed for a sitting stays open when a later commit names
  another ticket.
- A quoted here-document fed to `python3 -`, `node`, `perl` or `ruby` is
  judged as that program only, not also as shell.
  A line that sources a file before such a heredoc is no longer refused
  because `import` reads as ImageMagick's `import`.
  A body fed to a shell, or piped on to one, and the substitutions of an
  unquoted body are judged as shell as before.
- A raw tracker close is answered with `ljos finish`, not
  `ljos finish --close`.
  A raw cancel names `--status cancelled`.
  The command line flag stays for the person.
- A runner can close a ticket without naming vissue as the command.
  An interpreter, a copied binary, a substitution, and an in-place edit
  of issues.org are refused on the guard path.
- A seat named in the tracker's vissue.toml can file, note and vote when
  LJOS_SEAT is that name.
  `ljos seat add` writes the row.
  No seats file is required.

  `ljos seat grant` records a quoted yes that a seat may close tickets
  it filed or holds.
  The row keeps the quote, the time, the recording seat and the commit.
  A hand edit is ignored.
  The close note cites the grant.
- A sitting ending, an idle sweep, or a dead owner no longer marks a
  ticket DONE.
  A placeholder filed in that sitting and never worked on stays open.
  The person closes with `ljos finish --close`.
- A sitting printed the pack's best connected memories whatever the task
  was.
  A sitting on a parser bug opened with a disk audit and a credential
  rotation.
  The island rows are now held to a relevance floor against the
  sitting's own title.
  The sitting says how many rows it left out.
  A review backlog no longer floods the same output.
  Past forty due, the sitting prints the count and the verb that works
  through them.
- A test harness leaves a host cgroup that names a runner, and drops
  runner variables the host left on it.
  The product still treats a path component of a cloud runner's named
  workload cgroup as that runner.
  The release binary does not link that move.
- A tracker log that a merge or a checkout replaced kept its digest, so
  ljos sync left the other seal in place while the atoms matched.
  The digest now names the sealed file too.
  The first sync after upgrading seals each log once, since older
  digests do not name it.
- A workflow plan at the child cap or the descendant limit filed what
  fit and dropped the rest without a name.
  The plan now stops at the smaller room and names every objection it
  did not file.
- An objection past the child cap is written on the parent, and the
  reading pauses for a person.
  It is not only printed.
  The parent stays open.
- At the descendant limit the reading pauses for a person and does not
  file another child.
  The parent stays open.
  The workflow note no longer says the loop closes itself.
- Fix session cast refusal to read withdrawal cuts from each family
  issue logbook.
  Add a regression test with parent and child notes where a withdrawn
  child ballot can be cast again.
- Name the issue in new ballot-withdrawn notes and match withdrawals by
  issue plus voter.
  Keep legacy notes scoped to the logbook issue and add CLI and MCP
  tests for child withdraw with parent signatures.
- Seat-facing text no longer points at a close flag.
  A person closes the ticket.
  The flag is named only when a person is present.
- Session-end extraction stores each fact as a note on the open sitting,
  which packset requires.
  With no sitting it prints why and does not post, because packset has
  no note that names no ticket.
- Sharing user rules from inside a git hook, or with `GIT_DIR` exported,
  no longer stages, commits or pushes in the caller's repository.
  The fetch, merge, commit and push now run in the tracker checkout.
- Sharing user rules no longer runs the login's git hooks or the ones
  `ljos git-hooks install` writes.
  Under an automated runner with no live sitting, that pre-commit
  refused the user-rules commit in a repository that was not a tracker
  checkout.
  The rules never reached the tracker.
  The push still runs the pre-push `ljos cloud up` installs.
- The lean listing retry count no longer depends on a token file in the
  login pack home.
  With a token, the first successful answer is a rejected bearer check
  and the listing is another request, so the same test saw three
  requests once and four the next time.
  An empty pack home has no token, and each try is the listing.
- The ljos-atoms merge driver exported this host's log into the work
  tree and then copied the file git asked for.
  A rebase that replayed this host's digest stopped on "Your local
  changes would be overwritten".
  The driver now seals the log in memory from the pack and writes only
  the file git hands it.
- The person key directory is opened once, refusing a symlink in its
  place, and the key, its pepper and its failure count are read,
  written, renamed and removed through that descriptor with
  `O_NOFOLLOW`.
  A directory or file swapped for a symlink between a check and its use
  is no longer followed, and a link in place of any of them is refused.
- The person passphrase buffer and the argon2id output are locked in
  memory with `mlock` while they live, and zeroed before they are
  unlocked, so they are not written to swap.
  When `ulimit -l` refuses the lock, ljos warns once and goes on
  unlocked.
  The derived output is now compared in place, without a copy into the
  hash crate's `Output`.
- The person passphrase is read into one buffer sized for the longest
  line, so a long line no longer leaves an unzeroed copy behind when the
  buffer grows.
  The argon2id working memory and output are zeroed after
  `ljos person-key set` and after each prompt, on an error as well.
- The release runner test builds ljos and ljos-mcp when those release
  binaries are missing.
  cargo test does not build that profile, so the check stopped before it
  could read the binary.
- The seat guard does not expand a `~user` path, and judges it by its
  file name instead.
  A recursive delete or move of `~user` or `~user/.config` is now
  refused when that name is on the way down to the person key.
- The seat guard makes brace expansions before it checks for a tree
  above the person key, so `rm -rf ~/{.config,x}` and
  `rm -rf {~,/tmp}/.config` are now refused.
  A brace expansion that names only trees beside the key, such as
  `rm -rf {~,/tmp}/x`, still passes.
- The seat guard matches a glob against the files on disk, and follows
  each match that is a symlink.
  A recursive delete or move such as `rm -rf /tmp/links/h*`, where `h`
  links to the home, is now refused.
- The seat guard reads a tree call written without parentheses, such as
  Ruby's `FileUtils.rm_rf Dir.home` or Perl's `rmtree $ENV{HOME}`.
  It also reads one with a blank before them, such as
  `rmtree ($ENV{HOME})`.
  It follows the names code gives a tree call, as in
  `from shutil import rmtree as r` or `r = shutil.rmtree`.
  These calls on a tree above the person key were allowed before.
- The seat guard reads the code `python3 -c`, `perl -e`, `ruby -e`,
  `node -e` or a heredoc fed to them runs, and refuses a call that
  removes or moves a tree above the person key, such as
  `shutil.rmtree(os.path.expanduser('~'))`, `FileUtils.rm_rf(Dir.home)`
  or `fs.rmSync(os.homedir(), ...)`.
  The path is built from the call's string literals, the ways code names
  the home, path joins and simple assignments.
  These calls were allowed before.
  A call on a tree elsewhere under the home still passes.
- The seat guard reads the options of `rm` and `mv` the way GNU does
  before it checks for a tree above the person key.
  An abbreviated long option such as `rm --recur ~` or
  `mv --targ /tmp ~`, and a grouped short option such as `mv -t/tmp ~`
  or `mv -ft /tmp ~`, are now refused.
  Removing a project directory, `/tmp/x` or `~/scratch/x` still passes.
- The seat guard reads the words an inline program is handed after its
  code.
  `sh -c 'rm -rf "$1"' _ ~` is read with `$1` replaced by `~`, and so
  are `$0` to `$9`, `${N}`, `$@` and `$*`.
  Interpreter code whose tree call takes `sys.argv[1]`, `$ARGV[0]` or
  the like is refused when a handed word is a tree above the person key.
- The seat guard refuses a recursive delete or move of any directory
  that holds the person key directory, resolved the same way as before:
  `rm -rf ~`, `rm -r ~/..`, `find ~ -delete`, a `find` that runs `rm` or
  `mv`, `mv ~ x`, `rsync --delete` into the home,
  `rsync --remove-source-files` from it, and `trash` or `gio trash` of
  it.
  These were allowed before.
  A recursive delete or move elsewhere under the home, such as
  `rm -rf ~/proj/build`, still passes.
- The seat guard resolves a path before it compares it with the person
  key: `~` and `$HOME` (as the shell has them and as the passwd home),
  the directory a `cd` reached, `.`, `..`, `//`, a glob, and symlinks
  along the part that exists.
  It refuses a tool call that writes, moves, removes, links over or
  changes the mode of the key, its pepper, its failure count,
  `~/.config/ljos`, or `~/.config` itself.
  `mv ~/.config ~/.config.old`, `rm -rf ~/.config`,
  `chmod 000 ~/.config/ljos` and the same through a symlink were allowed
  before.
- The seat guard takes wrappers such as `env`, `nice`, `nohup`,
  `timeout` and `xargs` off the command a `find -exec` runs.
  A `find ~ -exec env rm -rf {} +` is now refused like the same `find`
  that runs `rm` directly.
- The seat hook matches a vissue write tool as well as an ljos tool.
  A DONE close from a seat is refused and names `ljos finish`.
  A Write or Edit of `issues.org` takes the same refusal.
- The test hook that keeps the person key in another directory is no
  longer in a release build.
  It comes with the `test-hooks` feature, which only this package's own
  tests turn on.
- The tracker commit lock stays on the checkout it was given.
  An exported `GIT_DIR` or `GIT_WORK_TREE` outside a git hook used to
  place the lock file and its exclude line in that other repository.
- The user-rules commit is authored and committed as the tracker
  checkout's `user.name` and `user.email`.
  An exported `GIT_AUTHOR_*`, `GIT_COMMITTER_*` or `EMAIL`, such as a
  hook or a script sets for its own commits, no longer signs it.
- Writes inside the installed git hooks directory are refused.
  A global core.hooksPath change is refused the same way.
  A read of that directory or of .gitconfig stays allowed.
- `ljos consensus` no longer marks a ticket DONE when a round count is
  reached.
  A split reading names the open objection children and leaves the state
  alone.
  The person closes with `ljos finish --close`.
- `ljos doctor` and `ljos git-hooks status` fail when the `pre-commit`
  or `pre-push` hook git runs lacks the current ljos block.
  A stub written before v0.34.0 ends its `ljos git-hook` call in
  `|| true`, so the sitting check printed its refusal and git went
  ahead.
  The refusal now names such a stub and says git will go on anyway.
  `ljos git-hooks install` rewrites it.
- `ljos onboard` no longer makes a tracker inside a checkout of
  something else.
  A seat whose home sat in a product repository had its tracker written
  among that project's files.
  The next `git add -A` there would commit them.
  Onboard now names the checkout it found and asks for a `VISSUE_ROOT`
  outside it.
  A path the checkout already ignores is nobody's files, and the tracker
  may live there.
  Every habitat ljos starts is also told which tracker it means, so a
  ticket written from a product checkout goes to the configured tracker.
  Before, a checkout holding a directory named `Software` passed for a
  tracker and took the write.
  Standing in a tracker of your own still means that tracker.
- `ljos reap --apply` names a runaway ticket and leaves it open.
  The person closes with `ljos finish --close`.
- `ljos workflow --round` no longer marks a parent DONE at a round
  count, on a round of notes, or when a wall budget is spent.
  It files the next round until the panel passes.
  The person closes with `ljos finish --close`.
- `ljos-mcp` now tracks and queues a `tools/call` only when rmcp reads
  the inbound line as a call-tool request, and it claims that lifetime
  slot before rmcp request checks run.
  Malformed or pre-dispatch-refused calls no longer block later ordered
  memory calls or delay stdin shutdown.
- `ljos_finish` no longer takes a close flag.
  The tool does not close the tracker ticket.
  The person still closes with `ljos finish --close`.
- `vote --withdraw` now always withdraws the drawer row on the issue
  named in the command, for CLI and MCP.

  When a family signature exists, `ballot-withdrawn` is written on the
  signature logbook; no signature means no withdrawal note is written.
- `vote --withdraw` now withdraws a family ballot on the issue where
  that session's ballot signature lives, for both CLI and MCP calls.

  Session cast refusals now read withdrawal notes from that same logbook
  and name the exact `ljos vote ISSUE --withdraw --as NAME` command that
  clears it.
- ljos finish --close closed a ticket under a runner with no terminal.
  It now asks whether a person is present and refuses when nobody is,
  before anything is written.
- ljos reopen used a commit subject and a logbook line a seat can write.
  It now asks for a person, reads the seat file, and accepts only a
  commit whose own diff adds both close lines.
- ljos sync ended with SIGPIPE and no line when age refused a recipient
  of a scope and the log was larger than the pipe buffer.
  It now exits with age's error, which names the recipient.
- ljos sync hung on a tracker log larger than the pipe buffers, and a
  large log sealed only to other machines ended it with SIGPIPE and no
  line.
  The ciphertext now goes to age from a thread while the plaintext
  drains, and a log this machine cannot open is reported and skipped.
- ljos sync sealed and committed each host's whole atoms log on every
  change, so the tracker grew by a full copy of the log each sync.
  A sync now seals only the atoms that were added, changed or dropped,
  as one small chunk beside the log, and leaves the base file alone.
  The first sync after upgrading seals each log whole once, and the
  syncs after it write chunks.
  A log is sealed whole again in place of its 65th chunk, or of a chunk
  that would bring its chunks past the size of the base.
- ljos_finish took a close field and dropped it.
  A caller that sent close true learned nothing.
  Unknown fields are now an error, and the message names close.

### Documentation

- A session-end note is written only when the conversation has an open
  sitting.
  The README, the getting started page, the integration table and the
  exported explanation now say so.
  With no sitting the hook prints one line and writes nothing, because
  packset keeps a note only on a ticket.
  The read stays on by default.
  LJOS_EXTRACT=off turns the read off.
  The prompt hook does not inject the note.
- Each picture keeps the typed command above the lines it prints.
  A long report is narrowed with a filter typed in the command.
- The README says ljos cloud up and the cloud install script are in
  v0.33.0 and later.
- The README shows the sitting picture under the title,
  docs/demo/04-sitting.gif.
  The demo pictures are docs/demo/01-install.gif,
  docs/demo/02-memory.gif, docs/demo/03-policy.gif and
  docs/demo/04-sitting.gif.
- The explanation of the person passphrase no longer says the seat guard
  refuses a recursive delete or move of any directory above the key.
  It now names the commands and code it reads, and says a path built
  from parts it cannot read is not refused.
- The explanation of the person passphrase now says that the seat guard
  refuses a recursive delete or move above the key directory, that the
  key files are reached through one directory descriptor with no symlink
  followed, and that the passphrase and the argon2id output are locked
  in memory where the limit allows.
- The explanation says a session-end read writes an unverified note only
  when the conversation holds a live sitting.
  With no sitting it posts nothing and prints one line, because packset
  keeps a note only on a ticket.
  The read stays on unless LJOS_EXTRACT=off, and the prompt hook never
  injects the note.
- The explanation says what the person passphrase, its argon2id cost and
  its pepper protect against, and what they do not: code running as the
  same Unix user can read the hash and the pepper and guess offline.
- The install paragraph names the releases that publish a build
  attestation: deedar v0.5.0, consensus v0.8.0 and v0.9.0, claimdag
  v0.8.0, and packset v0.16.1.
  The summary counts a download as not published when its release has
  none.
- The install paragraph says deedar v0.5.0, consensus v0.8.0 and v0.9.0,
  claimdag v0.8.0 and packset v0.16.1 carry attestations.
- The second vote is typed as ljos vote, the same shape as the first.
  The ticket id is read off screen, and the recall stays up at the end.

### Removals

- Session-end extraction, which mined the transcript for sentences to
  keep, is off unless `LJOS_EXTRACT=on`.
  Memory is written on purpose, and a sentence the seat found in its own
  prose is nobody's claim.
  A session that ends should leave the pack as it found it.
- `ljos note` no longer writes a copy of the note into memory.
  A working note is tracker text, and the memory copy carried a review
  clock.
  A seat that worked for a while owed thousands of reviews on notes
  nobody meant to learn.
  Recall kept handing those notes back as well.
  The note now goes to the ticket's logbook alone.
  A copy an older `ljos note` left waiting in the queue is dropped
  rather than sent.
  `ljos retire-notes` tombstones the note memories an older `ljos note`
  left in the pack.
  It runs once per seat, and the tracker copies stay.
- `max_rounds` is no longer a budget key.
  A round count does not close a ticket.
  The protocol, the skill, and the consensus text say the same.


## 0.34.1 (2026-10-27)

### Fixes

- `install.sh` puts each program in place by rename.
  A copy over a program that was running, such as `ljos-mcp` under a
  live session or `packsetd`, failed with "Text file busy" and left the
  old program installed; a rename replaces the entry and the running
  process keeps the old file until it exits.


## 0.34.0 (2026-10-27)

### Features

- A runner's push onto `develop` or `main` also waits for the seats on
  the ticket it sits on: a quorum of seat ballots, two seats by default,
  from two model families, deciding an option that does not send the
  work back.
  The refusal names `ljos consensus ID --no-file`, whose new
  `protected push:` line says whether the ticket clears the push.
  A push onto the seat's own topic branch needs only the sitting.
- The `pre-commit` and `pre-push` hooks `ljos git-hooks install` writes
  run the sitting gate too, so a commit or push a script makes under a
  runner is refused the same way, and `pre-push` reads where each ref
  lands from what git sends it.
- Under an agent runner, the guard refuses `git commit`, `merge`,
  `rebase`, `cherry-pick`, `revert`, `am`, `pull` and `push` until the
  conversation holds a live sitting on an open ticket, and the refusal
  names `ljos sitting ID`.
  The person at their own terminal is not gated, and no variable turns
  the gate off.
- `ljos doctor --all` has a hook latency row: the 95th percentile of
  gate calls and of their wait for a slot, how many calls the queue
  refused, and the 95th percentile wait for `book.lock` over the book
  jobs.
  The hooks write these to `hook-times.log` in the runtime directory,
  cut back past 256 KB.
- `ljos doctor` has a `sitting gate` row: under a runner it names the
  seat, the sitting it finds and the quorum, and warns when the settings
  do not read; on the person's machine it is `info` and fails nothing.
- `quorum` and `consensus_branches`, under `[gates]` or at the top of
  the user or seat `ljos.toml`, set how many seats a protected push
  needs and which branches are protected.
  The repository's `ljos.toml`, `LJOS_CONFIG` and `.ljos/gates.toml` may
  only raise the quorum and add branches.

### Fixes

- A 400 refuses `rank=relevance` only when the body names that parameter
  or carries a JSON field of that name.
  A sentence that merely uses the word no longer makes the writer look
  like it refused the rank.
- A Claude plugin installed under the home .claude directory names the
  seat when its server command is the seat.
- A Cursor `beforeReadFile` whose body is large answers allow before
  that body is parsed.
  The trace marker still keeps the full payload.
- A Cursor `preToolUse` for a seat tool named `mcp__SERVER__ljos_NAME`
  prints allow instead of an empty answer.
- A Cursor hook whose `conversation_id` is a blank string now reads the
  conversation from the same environment order the CLI uses, with
  `CURSOR_CONVERSATION_ID` in that place.
  The hook call's session becomes that id, so the sitting book is
  touched the way a payload that carries the id touches it.
  A non-empty id that names nobody is still refused.
- A Cursor hook whose payload and environment both name no conversation
  no longer waits for a sitting.
  Empty or missing conversation, session and generation ids, with a null
  transcript path, are recorded as unattributed in the book log, and a
  history write, including a push onto develop or main, is allowed.
  The command checks still refuse `rm -rf` outside a temp directory and
  the other dangerous commands.
  A payload that names a conversation is judged as before, and a
  non-empty id that names nobody is still refused.
- A PreToolUse allow for `mcp__SERVER__ljos_NAME` requires `SERVER` to
  be a key whose command is the seat MCP server.
  The call is still recorded for the subagent when that key is not
  configured.
- A `beforeMCPExecution` whose stdin is not UTF-8 prints an answer on
  the direct path as well as the queue path.
- A bare seat whose conversation could not be bound may not take a hold
  through `ljos_claim` either; only `ljos_sitting` was refused.
  The bare hold was adoptable by the first conversation to ask, and
  could take over a live tagged conversation's hold on the same ticket.
- A cloud seat whose protected push is missing only a seat ballot now
  asks, and the hook records a one-use request for that exact command.
  The push still needs a live sitting.
  A force, a delete, a cursor ref, and a repository the allowlist does
  not name stay refused.
  A call that names no conversation is still refused on a protected
  branch.
- A command is the person's only when they are at the terminal and the
  process is not under a runner.
  The runner check now includes a cgroup that still names one and a
  transient `run-*.scope`, which is what `systemd-run --user --scope`
  and a D-Bus scope leave after the environment has been cleared, so a
  detached runner with a terminal is not the person.
- A command key in tool input does not replace the MCP: tool name, so a
  user-rule pattern for that tool still matches.
- A controlling terminal was enough, once no runner mark was set.
  `systemd-run --scope`, a container with a cleared environment, and a
  CI runner (`GITHUB_ACTIONS`, `Runner.Worker`) could all open a pty and
  be stored as the person.
  The person is present only when that tty belongs to an interactive
  login session: a terminal, a multiplexer or a login holds it.
  A transient scope, a container and a CI runner are not that session.
- A curl URL whose glob spans the scheme,
  `{https://api.github.com,https://example.com}/...` or
  `http{s://a,s://b}/...`, may reach GitHub, so a write to one is
  refused unless `-g` is given.
  The authority split read the host after the first `://`, which the
  braces hid.
- A curl or wget to an IP address, in any form the clients take, was
  judged by the address, which is not a GitHub name, so a POST with a
  `Host: api.github.com` header was allowed.
  An address host may be GitHub now.
- A curlrc holding only an ordinary option such as `tlsv1.2`, `http1.0`,
  or `continue-at` refused every curl, a GET to GitHub and a POST to
  another host included, because any option the guard did not know was
  opaque.
  The TLS, HTTP version, auth, retry, range, trace, and output options
  are known and harmless now, on the command line and in a curlrc.
  The options that move the target stay parsed.
- A hook call no longer keeps the book inside the call, under the
  `book.lock` every seat on the host shares.
  It leaves a job in the runtime directory and answers, and one drainer
  per user, `ljos hook --drain`, applies the jobs in the order they
  came.
  A session start or prompt hook still names the claimed issue, read
  from the book without its lock.
  `ljos sitting`, `claim`, `slot`, `finish`, `release` and `complete`,
  the MCP server and the git commit hook first let the jobs queued
  before them apply, for at most 5 s.
- A hook call that names no conversation may not push onto a protected
  branch.
  Such a call skipped the sitting gate whole, so any runner whose
  payload carried blank ids could push `develop` or `main` with no
  sitting and no vote.
  A commit, a merge and a push onto a topic branch from such a call are
  still allowed and logged as unattributed.
- A hook call waits at most 1 s for `book.lock`, which every seat on the
  host shares.
  When another process keeps it longer, the call keeps no book and the
  book log says so, instead of waiting behind a holder that is filing a
  claim or committing the tracker.
- A hook check of one conversation no longer takes the MCP binding
  record another conversation's server is about to read.
  Adopting a bare-seat hold read the newest record by consuming it, so a
  shell call from conversation B could delete the record conversation A
  had just written, and A's next bare `ljos_sitting` was refused.
- A large ~/.claude.json still names the seat.
  The hook reads the top-level mcpServers value and stops.
- A listing row with no origin, a null one or an empty one now
  overwrites a person recorded earlier in the process with an agent.
  The cold prompt, issue recall and `ljos recall` no longer hand a
  preference over as the person's when an older packsetd lists it
  without its origin.
- A ljos_ tool on a GitHub server is a GitHub write, so a rules file
  that cannot be read denies it.
- A missing working directory does not deny an MCP tool call.
- A plugin launcher whose argument is ljos-mcp is the seat server, so
  that entry answers early.
- A pre-tool hook reads the pack's rules and preferences by kind, each
  within 400 ms.
  When the pack does not answer in time the call decides from the rules
  kept on disk, without memory recall, and the hooks of the next 30 s do
  the same without asking, so a hung `packsetd` costs one short wait
  instead of one per tool call.
- A preToolUse tool name of the form MCP:<tool> is the line a user rule
  pattern matches.
  A write that carries owner and repo is checked as a GitHub write.
- A preference migration replays a pending successor noted on the cutoff
  receipt only when this machine journaled that note, id and body, by
  hash in its local cutoff record.
  A note written onto the receipt by any other process neither closes
  the atom it names nor posts its body.
- A preference or lesson in the old terminal shape is not promoted when
  its harness or session word names a runner, compared without case
  against the list runner detection uses, so harness `claude` with
  session `claude` stays unverified.
- A preference whose `valid_to` has passed, or a tombstone, is no longer
  shown as the person's while its review is still due.
  The session preface, the cold prompt, issue recall and the search
  labels read it as not held, as the pack's by-id read does.
- A prompt longer than 8000 characters was kept truncated, so it no
  longer matched the runner's transcript as a whole entry and the
  person's words were treated as the agent's.
  The bind now also stores a hash of the full prompt.
  Agreement requires that hash and the kept prefix, so a short clause
  substituted for the prefix still does not match.
- A queued write files its claim with `book.lock` let go.
  Filing reads the tracker, and every other bookkeeper on the host used
  to wait for it.
- A request already written to `ljos-mcp` is parsed before stdin is
  treated as closed.
  The client watch no longer polls that fd itself: tokio reads it on
  another thread, so a hangup there can show up after the bytes have
  left the pipe and before they are a message.
- A rewrite of user-rules.json does not deny a benign GitHub write.
  An unchanged bad file for 80 ms is corrupt.
  A file whose bytes keep changing is re-read until it parses or 200 ms
  pass, and then the read fails closed.
- A runner variable left in an interactive terminal hid the person even
  when no runner was in the process tree or the scope, so a command
  typed there was stored as the agent's.
  The variable now hides the person only together with that evidence, or
  when there is no terminal.
- A search hit, an island row or an activate row that puts the person's
  id on other words is no longer labelled the person's.
  Each origin is kept with the kind and text of the record it was read
  from, and a row whose kind or text differs is an unverified agent note
  in the prompt, `ljos search`, `ljos island`, the timeline and MCP.
- A search that keeps answering 401 or 403 still falls back to stored
  memories, and the hook now says so on stderr at most once a minute,
  naming `ljos doctor`.
  Doctor reports the refusal as a warning, and a seat whose search
  answers is unchanged.
- A search whose listener asks for a token, met by a seat that has none
  or cannot read its token file, no longer reads that listener without a
  token.
  The recall is the stored atoms alone, and the miss is said.
- A seat key is read only from the seat's own config.
  A project MCP file, CLAUDE_CONFIG_DIR, CODEX_HOME, and a parent's
  --mcp-config do not name the seat.
  The Cursor payload command, when present, has to be the seat server.
- A second top-level `hook_event_name` or `cursor_version` is not
  answered as a file read.
- A server key is kept in Claude Code's tool-name form, with every other
  character replaced by `_`, beside the raw key.
- A shell hook arms its eight second deadline before it takes
  tmux-sock.lock.
  The take is a try-lock that retries for a short budget, and that
  budget stays inside the deadline.
  When the lock is not free in time, the pane lookup is skipped and the
  call is judged as if no pane were found.
- A side event stops waiting on a quiet pack and keeps the note it
  already has.
  A spent budget returns before the next socket is opened.
- A symlinked `~/.curlrc`, `~/.wgetrc`, or `wget --config` file was
  treated as unreadable, and an unreadable default config was ignored
  when the command line showed a host that is not GitHub.
  Curl and wget follow the link, so a `url` or `input` in the target
  reached GitHub.
  The guard now follows the link and judges the file when this user or
  root owns it.
  Any config the client may load that the guard cannot read, and a
  wgetrc line it cannot parse, leave the target unknown.
- A terminal-shaped preference or lesson is promoted only when both its
  `ts` and the pack's own `updated` stamp are before the migration
  cutoff, so one posted after the cutoff with a backdated `ts` stays
  unverified and is listed for review.
- A tmux pane is bound to the conversation that spawned it only when an
  ancestor of the call runs the spawn's script as given; a substring
  match bound a pane whose ancestor was any `bash` to a record that said
  `bash run.sh`.
  A scripted spawn that matches no ancestor binds nothing, where every
  record naming one id was taken as the pane's.
  A pane pin names the pane's shell by pid and start time, so a tmux
  server restarted at the same socket, whose panes count from `%0`
  again, does not inherit the old pins.
- A tool call could `setsid -f python3` (or node, or perl) so the
  process above `ljos prefer` was not a shell, and the runner's cgroup
  was never read.
  The cgroup is read whatever the ancestors are.
  An unreadable `/proc/self/cgroup` counts as a runner, so a hidden
  scope does not become the person.
- A tool call on a tracker that names no seats no longer writes a
  `seats` list into `vissue.toml`.
  That write left an untracked file in the checkout, re-serialised a
  file the person wrote, and listed only the first seat to connect,
  which refused every other seat afterwards.
  The call sits as the seat it named, with a note in the book log; the
  roster stays the person's decision in `vissue.toml`.
- A tracker write now carries only the seat its check named: `file` and
  `open-panel` create their issue as that seat even when `VISSUE_AGENT`
  names another, `predict` and `slot` sign as it, and a conversation id
  `seats.toml` maps votes as that seat instead of being refused.
  `--as` on a ballot, a withdrawal or a forecast may name only that
  seat; another seat is refused on the command line and over MCP, and
  each decision-panel member is seated as its persona.
  `open-panel` and `bump-plan` (without `--dry-run`) go through the seat
  check, so an unnamed or unlisted seat opens no panel and files no
  module issues.
  The seats file is read only from the ljos config directory:
  `LJOS_SEATS` no longer points the check at another file, and a seats
  file that links to nothing refuses every write.
  A commit made in the tracker's own checkout gets the seat check too:
  the git hook says, and logs, when that seat may not write, and ljos's
  own tracker commits run as the seat that wrote.
  Under an agent runner the guard (`ljos hook`, `ljos policy`) refuses a
  raw `vissue` write (`create`, `q`, `refile`, `note`, `append`, a
  ballot `vote`, `claim`, `release`, `close`, `cancel`, `update`) and
  names the ljos verb to run instead; reads, the person at a terminal
  and the `vissue` ljos runs itself are not refused.
  `ljos file --parent P` files the child in P's project even when `-p`
  names another, and `ljos finish --status cancelled --close` closes the
  ticket as CANCELLED.
  `ljos doctor` warns on the tracker row when issue files in the tracker
  checkout hold uncommitted edits.
- A user-rule deny on `beforeMCPExecution` exits 0 with the deny JSON.
  Exit 2 stays on a hook failure, so the runner still shows the reason.
- A wget line with a visible non-GitHub URL and a second operand the
  shell has not expanded, `"$URL"`, may reach GitHub: wget requests
  every operand on its line.
  The hidden operand was dropped once any other host was visible.
- An MCP call is recorded before the early answer, so a bare seat can
  bind the conversation that invoked ljos_sitting.
- An `ljos-mcp` whose client has gone, and whose stdin a launcher still
  holds open, exits once it has been quiet and no editor or agent is
  still above it.
  `LJOS_MCP_ORPHAN_IDLE`, or `[mcp] orphan_idle` in `ljos.toml`, sets
  that quiet window.
  A bare number is seconds.
  The default is six hours.
  `0` or `off` leaves the server until the client or stdin ends it.
- An ask whose hook payload names no conversation now records a one-use
  request for that command and directory, and the refusal prints its id.
  The request is stored with no conversation, so a chat reply cannot
  grant it and it is not attached to another conversation.
  The person grants it with the ljos_request_approval form or
  `ljos approve ID`, and the same command then passes once from any
  caller that also names no conversation.
- An empty user-rules file and a dangling symlink deny a covered GitHub
  write and name the path.
- Curl and wget percent-decode a URL host before they connect, so a
  write to `https://api%2egithub%2ecom/user` reached GitHub while the
  guard read a name that is not GitHub's.
  The guard now decodes the host until nothing changes before the GitHub
  check, on the command line, after `--url`, and in a curlrc `url` line.
  An encoded `@` or `:` splits the userinfo or the port, and a trailing
  dot is the same host.
- Curl expands `{a,b}` and `[1-3]` in a URL, so a POST to
  `https://git{hub,xxx}.com/` went to `github.com` while the guard read
  one host that is not GitHub.
  A glob in a URL host on the command line or in a curlrc now leaves the
  target unknown, unless `-g` is given.
- Curl options on the command line that send a request somewhere the URL
  does not say were skipped: `--resolve`, `--connect-to`, a proxy, a
  `Host:` header, a DoH URL, a unix socket, and any option the guard did
  not know.
  A POST to another host could reach GitHub.
  The command line and a curlrc now read options through one table,
  abbreviations and `--no-` included, and each of those leaves the
  target unknown.
- Every IPv4 and IPv6 literal counted as a possible GitHub peer, so
  `curl -X POST http://127.0.0.1:8761/x` and
  `curl -X POST 'http://[::1]:8761/x'` were refused while the same write
  to `localhost` passed.
  A curl or wget write straight to `::1` or to `127.0.0.0/8`, in any
  form the clients take, passes now.
  A proxy, `--resolve`, `--connect-to`, `-x`, a `Host:` header, or a
  redirect still refuses it, and wget needs `--max-redirect=0`, as it
  does for `localhost`.
  A `[` that opens an IPv6 address is no longer read as a curl glob.
  HTTPie keeps loopback refused, and every other address stays refused.
- Every tracker write now records the seat it checked: runner hooks and
  git-hook bookings, `workflow`, `consensus`, `playbook`,
  `reap --apply`, `vote` (including `--withdraw` and `--jev`), `predict`
  and `slot`, on the command line and over MCP, go through the same seat
  check as `note` and `claim`.
  An `--assignee` naming another seat is refused, except
  `release --assignee`, which must name a listed seat.
  The seat is resolved as `ljos seat` resolves it, so a conversation id
  `seats.toml` maps writes as that seat, and doctor's `seat source` row
  agrees with its `seat` row.
  A seats file that lists no seat refuses every write instead of
  allowing all, and `seats = [...]` is read as the list.
- HTTPie with no method sends POST when `--raw` gives a body or stdin is
  not a terminal, but the guard judged `http --raw '{}' URL` and
  `echo '{}' | http URL` as GETs and let them reach GitHub.
  A `--raw` in any unique prefix, a pipe into `http`, and a `<`
  redirect, here-document, or here-string now make the request a write
  unless `-I` or `--ignore-stdin` is given.
  A request item is a body only when its first separator is `=`, `:=`,
  `=@`, `:=@`, or `@`, so a `==` query or a `:` header no longer is.
- On macOS a typed command is the person's when the terminal is the
  controlling one and the process the kernel holds responsible is not a
  runner.
  If that process cannot be named, the check fails closed.
  On any other host that is not Linux there is still no check, and
  `ljos doctor` says attribution is absent without failing the seat.
- On macOS the parent walk and the responsible-process lookup ran `ps`
  from `PATH`, so a caller could name that program.
  Both use `/bin/ps`.
  Harness names match without regard to case, so `Cursor` is `cursor`.
  A missing responsibility symbol or a pid of 1 is not proof that no
  runner is there.
  A process `launchctl submit` handed to launchd, with no terminal, is
  not the person.
- One MCP file that cannot be read hides only its own keys.
- Session start syncs user rules on the tracker budget, so a slow fetch
  still brings a rule written on another machine and the pack is still
  asked.
- The MCP server's orphan check knows every client the installer
  onboards: copilot, qwen, droid, crush, kiro, hermes, omp and cline.
  A session under one of those left idle past the orphan timer lost its
  server while the client still held the pipe.
- The book drainer and the hook slot server exit once the ljos binary
  under their path is replaced, so an install takes effect on the next
  hook call.
  A drainer that outlived an install spawned the old path for every
  batch, failed, and dropped each queued claim, note and finish after
  twenty tries; a slot server kept whatever limits and protocol it
  started with until the host was idle for fifteen minutes.
  A batch that cannot start is now named in the book log and stops the
  drainer instead of being retried against the same error.
- The book drainer commits the tracker once per tracker file for each
  batch of jobs, naming every write in the message, instead of once per
  claim.
- The command guard refuses `ljos prefer --review --keep` from an
  agent's tool call, as it refuses `ljos approve`.

  The upgrade refuses a raise, and closes nothing, when another live
  record makes the same claim and would answer for the person's copy.
  Only a record with the original's entities and timestamps, born with a
  person basis, counts as the copy.
- The git hooks' sitting gate exempts a tracker checkout only when it
  holds `vissue.toml` or a `Software/<project>/issues.org`, and a store
  only when the store settings name it.
  A bare `Software/` directory, or a checkout path that merely contained
  `claimdag`, skipped the gate.
- The guard read
  `$XDG_CONFIG_HOME/curlrc`, which curl never loads, and skipped the files curl 8 does load: `$XDG_CONFIG_HOME/.curlrc`,
  and with `XDG_CONFIG_HOME` unset, `~/.config/curlrc`.
  A `request = DELETE` there left a curl to GitHub allowed, and a write
  to `~/.config/curlrc` was not refused.
  The guard now walks curl 8's order, lets a missing
  `$CURL_HOME/.curlrc` fall through as curl does, reads no Windows file
  on Linux, and refuses a write to any file in that order.
- The guard reads a curl or wget config before the client opens it
  again, and a write to `SYSTEM_WGETRC` or to a config named with `-K`
  or `--config` was not refused, so the same line could change the file
  in between.
  Those writes are refused now, and a curl or wget that only reads a
  protected config is no longer taken for a write to it.
  A process already running can still change a file between the two
  reads.
- The guard reads a wgetrc before wget does, and a `WGETRC` or
  `SYSTEM_WGETRC` set on the line was not a protected write target, so
  `printf 'input = https://api.github.com/user\n' > f && SYSTEM_WGETRC=f wget ...`
  was judged from the file as it was before the line ran.
  A path the line sets in either variable, as a prefix, an `env` or
  `export` argument, or a bare assignment, is protected now, so a write
  to it on that line is refused.
  A relative `SYSTEM_WGETRC` is read from the command's directory, and a
  missing one still means `/etc/wgetrc`, as wget reads it.
- The guard's fault budget is eight times a measured policyd spawn, and
  at least two seconds.
  A fixed 200 ms was shorter than a slow CI spawn, so an allow was read
  as a timeout.
  A policyd that sleeps past the budget is still a fault.
- The macOS build of the client watch compiles.
  The argument count read from the kernel is an `Option`, and the kqueue
  timeout is not mutated.
- The mail checks fold away, and export refuses, every Unicode
  Default_Ignorable_Code_Point character rather than a hand-kept list,
  so a denied term split by a variation selector (U+FE00-FE0F,
  U+E0100-E01EF) or a tag character (U+E0000-E007F) is caught.
  Shown mail replaces them with U+FFFD.
- The mail reader drops more concealed HTML: entity-encoded or
  comment-split styles, a `/` before an attribute, percentage opacity,
  sub-pixel fonts, zero alpha and off-screen boxes.
  It withholds a part whose stylesheet colour can meet a background, and
  reads `@media` and `@supports` rules instead of withholding them.
  A `multipart/alternative` whose plain and HTML text differ shows both,
  labeled, with `alternatives_differ` set.
  The checks scan a draft body as written and as a client would render
  it, so `<https://...>` passes.
  Drafts must be 7bit ASCII with lines of at most 998 octets, and export
  refuses every `Resent-*` header.
  The user mail config, `deny_file` and `notmuch_config` are opened
  `O_NOFOLLOW` and refused when any directory above them is open to
  other users.
  Invisible format characters and the line and paragraph separators are
  refused in drafts and replaced in shown mail.
- The mail reducer no longer panics on an `&` followed within twelve
  bytes by a multibyte character, reads `<!-->` and `<!--->` as the
  whole comments HTML5 makes them instead of swallowing the rest of the
  part, and reads at most 1 MiB of a part, reporting the rest hidden,
  since a part of unterminated tags cost the square of its length.
- The pack token stays in one client and is written only after the
  address the writer's URL resolved to has refused an unknown atom
  twice.
  The request uses that socket, ignores a proxy and does not follow a
  redirect. packsetd closes the socket, so the next call proves again
  instead of trusting a proof remembered for the process.
- The pack's listener is proven once per process and origin before any
  read that names the person carries the token.
  The proof asks for an atom no pack holds with no token and with a
  bogus one, which both have to be refused, then with this seat's.
  The session preface, the cold prompt, the guard's preferences, issue
  recall, `ljos search`, MCP `ljos_search` and the search fallback
  listing all wait for it.
  A listener that refuses only some URLs, or does not check the bearer,
  gets no token and supplies only an agent's memory.
- The person at a terminal inside tmux, screen or zellij, or logged in
  through OpenSSH 9.8 or later, is the person again.
  The login check compared the holder's process name whole, so
  `tmux: server` and `sshd-session` matched nothing, and a daemonised
  multiplexer counted as an adopted process; `ljos prefer`,
  `ljos approve` and the sitting gate then treated the owner as a
  runner.
- The person check no longer passes with a program between the terminal
  and ljos (`python`, `node`, `make`, `expect`), or on a terminal whose
  holder init adopted, the shape a double fork and a second `setsid`
  leave.
  Both let an agent's tool call keep an older preference as the
  person's.
  A multiplexer server started over ssh is adopted the same way, so type
  the command in the login shell there.

  The preference upgrade writes its cutoff and promotes older
  preferences only for the person at a terminal of their own, the check
  `ljos prefer --review --keep` makes.
  `ljos doctor`, `ljos prefer` and `ljos prefer --review` run any other
  way, such as with stdin closed, only report, and the review says where
  to run it.

  Two upgrades at once, such as `ljos doctor` beside `ljos prefer`, no
  longer lose an older preference.
  They take turns on a lock file in the state directory while one notes,
  copies and retires a preference.
  When the pack refuses the copy and then misses the reopen, the note
  stays and the preference is not marked refused, so the next run
  reopens it.

  The seat guard refuses typing `ljos prefer` or `ljos remember` into a
  pane, not only an approval: `tmux send-keys`, `screen -X stuff`,
  `xdotool`, `wtype`, `ydotool`, `ttyecho`, `writevt`,
  `kitty @ send-text`, `wezterm cli send-text`, herdr and zellij.
  Typed into the person's pane they ran at the person's terminal and
  stored an agent's words as theirs.
  A typer fed from stdin or a file, and a program that pushes keys with
  `TIOCSTI`, are refused outright.

  An older preference stored without `valid_from` is promoted once.
  The pack fills `valid_from` on the person's copy, and the upgrade took
  that copy for another record, reopened the original beside it and
  marked it refused.
- The preference cutoff recorded from a receipt the pack already held is
  the oldest stamp on that receipt.
  `updated` was read first, and it moves on every rewrite of the
  receipt, so a re-recorded cutoff could land after a seat-token post
  and promote it.
- The preference migration cutoff is recorded in the person's state
  directory when a person-side run first migrates, and only the pack
  receipt that record names is a cutoff.
  A cutoff receipt posted by any other process with the seat token is
  ignored, and with no local record nothing is promoted or listed as
  older.
- The seat book and the claim index are replaced whole: the new bytes
  are written to a temp file in the same directory, synced, and renamed
  over the old name.
  A cut during that write leaves the previous file or the new one.
  A note queue, a ballot and a sync export already landed by rename.
- The timeline adds an island row only when the activate call carried
  this seat's token.
  A listener that answers anyone can put a sentence on the island, and
  the row would otherwise be that sentence, dated as a memory.
- The tracker history check followed an exported `GIT_DIR`, so a shallow
  tracker read as complete when that variable named a complete
  repository; history reads and the deepen fetch now drop the repository
  variables.
  Two checks of one tracker no longer fetch at once: the second waits
  for the first, then reads the checkout again.
  A deepen whose fetch failed now reads the checkout again before it
  reports incomplete history, and a checkout that is not shallow but
  still misses objects, as a partial clone does, names
  `git fetch --refetch --no-filter` instead of `git fetch --unshallow`.
- The user-rules file must be a regular file of at most 1 MiB.
  A FIFO, a directory, or a larger file is not read.
- Time a pack spends answering is not charged to a side event.
  One read waits at most 400 ms, so a slow answer still shows the
  memories.
- User rules written before a basis was kept stay in the preface, marked
  not confirmed, until `ljos prefer --user --review --keep` stamps them
  as the person's.
  A row written after that cutoff with no basis stays out.
  `ljos doctor` reports how many are held and still exits 0.
- Wget reads a `-e` or `--execute` command as a wgetrc line, with the
  name in any case and every `-` and `_` dropped, so `-e post-data=x`
  sends a POST.
  The guard matched only the underscore spellings, judged the request a
  GET, and let it reach GitHub or follow a redirect there.
  Every spelling of `post-data`, `post-file`, `body-data`, `body-file`,
  `method`, and `max-redirect` in `-e` is read now.
- When the user-rules file is present but cannot be read or parsed,
  GitHub writes those rules cover are denied and the reason names the
  file.
  Reads and other MCP calls stay allowed.
- Whether a writer takes `rank=relevance` is remembered per auth mode.
  An unauthenticated status no longer answers a later read that carries
  the token, and a refusal clears only the mode that was refused.
- `beforeMCPExecution` and `beforeReadFile` answer from the local
  user-rule file before they wait for a hook slot.
  The direct path has already loaded the seat env file.
  A promoted rule may still ask the pack once, for up to 400 ms.
  An allow or a user-rule deny exits 0.
  Exit 2 is a hook failure.
  A slow server leaves that allow on exit 0, and the call answers
  without searching the pack for a sitting.
- `beforeMCPExecution` and `beforeReadFile` are written to
  `hook-trace.jsonl` when the trace marker is present.
- `curl -L` and plain `wget` follow a redirect, and a 307 or 308 keeps
  the method, so a POST to another host could end at GitHub.
  Curl's `-L`, `--location`, and `--location-trusted`, and wget unless
  `max_redirect` is 0, now leave the target of a write unknown.
- `curl -g --no-globoff` turns URL globbing back on, and the guard still
  read the URL as literal.
  The later option now wins.
- `install.sh` checks the Rust toolchain before any source build and
  names the floor, 1.89 or the tree's `rust-version`, with a pointer to
  rustup.
  A distro cargo older than that failed on the first crate without
  saying what it needed.
- `ljos findings --remember` or `--issue` and `ljos panel --jev` check
  the seat before they write the tracker, as every other tracker write
  does.
  They ran with no checked seat, so the citation and the note were
  recorded under whatever seat the tracker derived.
- `ljos hook` and `prefer --user` believe a runtime's script only when
  the runtime is an installed `node`, `nodejs`, `bun` or `deno` of
  exactly that name, kept as a runner file is and the file the process
  runs; a program in `/tmp` named `node`, or one whose name only starts
  with `node`, no longer makes the script its arguments name the runner.
- `ljos hook` and `prefer --user` read the person's primary group from
  `/etc/group` itself, and only when `nsswitch.conf` sends group to that
  file alone; a second line with the same gid, another source, or a line
  that cannot be read means the group is not the person's alone.
- `ljos hook` and `prefer --user` read who else has the person's primary
  group from `/etc/passwd` itself, and only when `nsswitch.conf` sends
  passwd to that file alone; a source such as `systemd`, `sss` or
  `ldap`, or a line that cannot be read, now means the group is not the
  person's alone, where a short enumeration used to read as no one else.
- `ljos hook` and `prefer --user` refuse a process whose executable
  cannot be stat'ed through `/proc/<pid>/exe`, where they used to judge
  the path that link names without checking it is the file the process
  runs.
- `ljos hook` and `prefer --user` resolve a runner file's path once and
  judge the file their descriptor walk ends on only when it is the file
  the caller expects by device and inode, so a directory swapped for
  another after the path resolved is refused rather than judged in its
  place.
- `ljos hook` now waits for one of a fixed number of slots from
  `ljos hookd`, one server per user on a unix socket, before it loads
  the seat, the tracker or the pack.
  A burst of tool calls queues in the order it came instead of starting
  a full hook process each.
  A pre-tool call that gets no slot within 3 s, or finds 64 calls
  already waiting, is refused with the reason, and the wait counts
  toward the runner's deadline.
  `LJOS_HOOK_SLOTS`, `LJOS_HOOK_QUEUE` and `LJOS_HOOK_ADMIT_MS` change
  the defaults, and `LJOS_HOOKD=off` skips the queue.
- `ljos-mcp` holds the end of stdin until the longest configured call
  can finish.
  The wait used to be a fixed 35 s, so a pack call allowed more than
  that by `PACKSET_TIMEOUT_MS` was cut off and its answer dropped.
  The drain is now that timeout, a listing, the guard and a durable row
  lock, whichever is longest, plus a few seconds.
  The runtime's short shutdown cap stays in place for a dead stdin read,
  and grows to the same drain while a write is still in progress.
- `ljos-mcp` no longer drops a tool call when the client writes it and
  closes stdin at once: the call counts as in flight from the moment its
  line is read, so the end of input waits for its answer even when rmcp
  has not yet started the handler.
- `ljos-mcp` stops when the client that started it is gone, even if a
  shell, `npx`, or `sudo -n` is still sitting in front of it.
  The nearest ancestor that is not one of those launchers is recorded by
  pid and start time, so a reused pid is not taken for it.
  Stdin hanging up ends the server the same way.
  On Linux a failed `PR_SET_PDEATHSIG` is logged once; the signal itself
  is not the decision.
- `session_actor` and `stamped_sessions` now read `conversation_id` from
  the hook payload instead of consulting the process environment, and
  refuse when `conversation_id` or another runner's session key is
  present with an unusable value.
  For a `sand-sub` id, the parent's seat records and process match only
  through an ancestor whose own environment carries a usable
  `CURSOR_CONVERSATION_ID`, and `ljos sitting` on a ticket already held
  by the parent on the same seat files and claims a single child ticket
  under that parent through `file_issue`.
  Unbound calls read the conversation id from the outermost shell or
  caller within the current runner without rejecting one-shot `bash -c`,
  `/bin/sh -c`, or `zsh -c` exec chains, `clean_shell_environ` preserves
  `CURSOR_CONVERSATION_ID` in sorted `tmux` and `screen` pane
  environments and in `zsh`, `live_sitting` compares the conversation
  tag on the tracker, and `ljos_sitting` over MCP binds the calling
  conversation through `_meta`, per-call hook records, or the server's
  ancestor environment; an MCP client with no `_meta` id, no hook, and
  no stamped ancestor can no longer sit as the bare seat.
- `wget -i FILE` fetched every URL in the file and `wget --base=URL`
  resolved a relative one against GitHub, while the guard judged only
  the URL on the command line.
  An input file, a base, and a `Host:` header on the wget command line
  now leave the target unknown, split or attached, in a short cluster,
  or abbreviated, and the command line is read after a wgetrc the guard
  found opaque.
- curl, wget, and httpie send through a proxy named in `http_proxy`,
  `https_proxy`, or `all_proxy`, and the guard never read them, so a
  forwarding proxy could carry a POST to GitHub.
  A set proxy variable, from the process, an `export` on the line, or a
  prefix, now leaves the target of a write unknown.
  `NO_PROXY` does not exempt one.
- tokio 1.54.1, which clears RUSTSEC-2026-0386: the `AsyncFd`
  constructors took any `AsRawFd` without proof the descriptor was
  owned. ljos uses none of them, but the lockfile now resolves past the
  advisory and `cargo deny check` passes again.

### Documentation

- A missing user-rules file is no rules.
  An empty file, a whitespace file, and a dangling symlink refuse a
  covered GitHub write and name the path.
- Session end keeps up to five cue-word sentences from the person's and
  the agent's prose as unverified agent notes.
  The prompt hook does not inject them, and LJOS_EXTRACT=off turns the
  read off.
  The explanation, the getting started page and the integration table
  say so.
- The MCP and read answer may already have loaded the seat env file.
  A promoted user rule can still make one pack round trip of up to 400
  ms.
- The README and the cloud VM page say that ljos cloud up and the cloud
  install script ship in v0.33.0.
- The README says that session end keeps up to five cue-word sentences
  as unverified agent notes the prompt hook does not inject.
- The README says the installer adds the bin directory to the shell
  profiles when it is not on PATH, and that this ships in v0.33.0.
- The README shows the install-to-recall recording under the title.
- The explanation says plainly that the home install roots and a
  single-user Nix store are trusted because the person owns them, and
  that a tool call running with the person's uid can write them too.
- The explanation says that finding the runner is Linux only: on macOS
  and other systems no process counts as an installed runner, so
  `ljos hook` keeps no prompt as the person's and `prefer --user`
  refuses.
- The pack proof cannot tell packsetd from a process of this user that
  can read the token file.
  That process can answer the two probes and then read the token, or
  skip the probes and answer as the pack.
  A writer that signs its answers, or that runs as another user, would
  tell them apart.
- `docs/cloud-vm.md` names `nc` beside `python3` urllib, dulwich, and
  `openssl s_client` as clients the shell guard allows because it does
  not read the request they send, and says a server-side ruleset is what
  stops one.
- `scripts/mcp-rss.py` refuses to report when `PACKSET_URL` is unset,
  empty, `off`, or not answering.
  A measurement against a dead pack is not a memory number.

### Miscellaneous

- A pack that accepts and never answers is covered with the queue off,
  for `beforeMCPExecution` and `beforeReadFile`.
- A runner variable refuses `ljos prefer --user --review --keep` when no
  terminal is attached.
  The test for that stands in that state, since a variable at a terminal
  is the person's shell.
- CI runs the mcp lifetime tests on `macos-latest`.
  That is the kqueue path for a client dying behind a launcher.
  The release workflow already builds on that runner.
- Seat, rules, and hook tests are named for the behaviour they cover.
- The curl command line is read into options and URLs by one function,
  so the guard's other checks can ask which words a curl reads as a
  config.
- The migration tests open a pty from Python and then keep a held
  lesson.
  Python is not a login session, so the keep now runs with the pty held
  by a terminal emulator, which is what a person at a terminal looks
  like.
- The release workflow pins CARGO_HOME to /usr/local/cargo and remaps
  the checkout to /src and that cargo home to /cargo.
- The remember and forget tests keep the POST when a seat token makes
  the writer prove first.
- The search-origin test now puts other words on the hit than the
  listing holds, and the open-listener test's fixture refuses some reads
  without a token while never checking the bearer, so each fails on the
  checks they were written for.
- The user-rule tests type a command as the person.
  A CI job sets `GITHUB_ACTIONS`, which marks the process as not the
  person, so the rule was stored as the agent's and the next seat did
  not see it.
  The simulated command does not carry that variable.
- `systemd-run --user --scope` answers on some hosts that then reject
  `--pty` on a scope.
  The transient-scope test probes the command it actually runs, and uses
  the `run-*.scope` cgroup directly when that probe fails.


## 0.33.0 (2026-10-22)

### Features

- A GitHub Actions run and a cloud runner take `LJOS_SEAT` plus the run
  id as the seat.
  That seat signs its vote and its handover with its own key, and a
  later process on the machine does not sign them again.
- A cloud seat's finish exports the deeds that seat cited on the issue
  into `.ljos/deeds/<seat>/`.
  The bag carries the file bytes, the inclusion receipts and any
  supersedes links, and the tracker commit takes it.
  A box finish writes no bag.
- A wake name that ends in `-` matches every longer seat that starts
  with it.
  Mail to a run then wakes the launcher named by that prefix, and the
  envelope still carries the run's seat.
  An exact wake wins, and the longest prefix wins when several match.
- An optional `[mail]` table (`notmuch_config`, `notmuch`, `identity`,
  `deny_file`, `attribution`) is read from the usual config layers and
  from `~/.config/ljos/mail.toml`.
  Without it nothing changes; a layer that does not parse or names an
  unknown key is an error.
- The release builds the Open Neural Network Exchange (ONNX) Runtime
  1.28.3 from source with telemetry off and attaches it with
  `packset-embed` linked to it, each archive beside its SHA-256 sum.
  `ljos cloud up` installs the pair on a cloud VM only and installs
  neither when a sum does not match.
- The wake envelope names the tracker commit that holds the letter.
  A command receives it as `LJOS_WAKE_COMMIT`, and a webhook as `commit`
  in the JSON.
  The field is left out when push mode did not make a log commit.
- `LJOS_TRACKER_GIT=push` commits a tracker write, rebases with the
  per-issue field merge, and pushes.
  A failed push stays queued for the next write and the end of the
  session, and `ljos doctor` names unpushed commits.
- `ljos cloud up` installs the release binaries into `~/.local/bin`,
  checks their SHA-256 sums, writes the harness MCP command as a path
  that exists on this machine, and clones `LJOS_TRACKER_REMOTE`.
- `ljos cloud up` writes a webhook wake to `wake.toml` for each
  `LJOS_WAKE_<SEAT>_URL`, with `key_env = "LJOS_WAKE_<SEAT>_KEY"`, so a
  cloud VM wakes a box seat with its key passed by name and never
  written to disk.
- `ljos cloud up` writes the age identity for scope `cloud` from the
  environment variable named by `LJOS_CLOUD_AGE_SECRET` into
  `~/.config/ljos/cloud.age` with mode 0600, and `ljos doctor` reports
  that file.
  A virtual machine can read scope `cloud` with that identity, which
  stays out of the tracker.
- `ljos file --options` and `ljos options` write an `Options:` line a
  Jev ballot can read.
- `ljos finish --lesson`, `ljos findings --remember` and the correction
  hook file a proposal instead of writing the memory.
  An agent's lesson starts at L0, packset's `derived` level, with origin
  `agent-derived`.
  A campaign finding is tool output, origin `tool-echo`, and stays at L0
  until `ljos accept` promotes the proposal to `explicit`.
  The correction hook files the person's words as origin
  `user-declared`.
- `ljos inbox --sync` fetches the tracker until the named commit is
  present, imports the sealed logs, and then lists.
  A commit that is not on the remote falls back to the remote head.
  With no remote the flag only lists.
- `ljos panel ISSUE --cloud` writes one prompt file per persona with the
  seat environment, the slot and the push rules, so a panel can start
  one cloud seat from each file.
- `ljos record check --tracker ROOT` checks every ballot on a vissue
  tracker for a CI gate.
  A ballot stands when its voter's newest `ballot-sig:` note names its
  choice, verifies, and is under the key `.ljos-seat-keys` pins for that
  voter and for no other seat; an unsigned ballot committed before
  signing began is legacy, as at the push gate.
  Each ballot that does not stand prints as `FILE:LINE: ISSUE: REASON`,
  and any one exits 1.
  The check reads the tracker and writes nothing to it, the pack or the
  network.
- `ljos record check DIR` now validates schema-v1 question and ballot
  entries, including canonical ballot ids, ed25519 signatures, run-key
  pinning, and the latest-per-voter tally rule where withdrawn ballots
  do not count.
- `ljos slot ISSUE SEAT --model MODEL --run RUN` signs a launch slot for
  a cloud run on the issue it is launched for, under the launching
  seat's pinned key.
  A seat the tracker first pins after slots began counts toward a push
  cite only under a slot on that issue from a seat pinned before then,
  and only when its own key was pinned after the slot.
  A pinned key alone no longer makes a voter.
- `ljos sync --adopt HOST` reposts that host's live atoms as this
  machine's, with origin `peer` and in that log's scope, then forgets
  the imported copies and drops the log.
  A log committed within the last 14 days is refused unless `--force`,
  and `--dry-run` prints the plan and writes nothing.
  Adoption stops without deleting the log when a post, a forget, or the
  fetch fails, and another machine retires its `sync:HOST` copies when
  it imports the adopt commit.
  A repository that names extra scopes adopts each of that host's logs
  in one commit, and the next import retires the `sync:HOST+SCOPE`
  copies of each extra scope whose log that commit removed.
- `ljos sync --adopt-legacy HOST` reads a host's logs from before the
  scope header, such as a gone box's cloud log sealed to this machine's
  key.
  It pins the SHA-256 of each such blob filed under HOST now, in this
  machine's state, and import and `--adopt` read exactly those bytes as
  HOST's.
  A copy under another name and any other blob stay unread, and the pin
  lapses once HOST writes a headed log.
- `ljos sync` now supports tracker repositories that name more than one
  scope in `.ljos/sync.toml` with a `[scopes]` table, each with its own
  age recipients.
  The primary scope keeps the existing `name` and `recipients` keys, and
  each extra scope exports to its own host log file under
  `.ljos/atoms/`.

  Exports and imports now preserve scope boundaries per host log so a
  cloud scope can be shared without exposing atoms from box-only scopes.
  Existing single-scope tracker configs keep their current behavior
  unchanged.
- `ljos_cli::mailbox::checks::refusals` refuses a draft whose From is
  not the configured identity, whose routing headers or recipients name
  a denied address, domain or handle, that carries a denied term or
  pair, that carries attribution text, or that the checks cannot read.
  The deny list is read from `[mail] deny_file`; matching runs after
  NFKC, case folding and removing invisible characters.
  The checks only refuse: no result approves a send.
- `ljos_cli::mailbox::export` writes a draft as an `ljos-outbox v1`
  approval file (draft id, outbox hash, an expiry at most 24 h out, a
  random nonce, then the exact message bytes) and returns its sha256.
  It refuses control characters other than tab and newline, and the
  bidirectional overrides, anywhere in the message, and a message
  without its own `Message-ID` and `Date`.
- `ljos_cli::mailbox::notmuch` reads a notmuch database for search and
  show with a fixed argv and a cleared environment.
  Message text comes back between nonce-marked untrusted markers, HTML
  is reduced to its visible text with `display:none` text dropped and
  flagged, links are shown as text, and attachments are listed by name,
  type, size and sha256 only.
  CI installs notmuch for its tests.
- `ljos_mail_search` and `ljos_mail_show` read the mailbox the `[mail]`
  table names.
  They are not in the core set; add them with
  `LJOS_MCP_TOOLS=core,mail_search,mail_show`.
  A cloud seat, or a machine with no `[mail]` table, gets a refusal.

### Fixes

- - When `ljos onboard` heals a TOML or YAML harness config, it now
  rewrites only the harness's own `ljos` command entry.
  Other server entries and comments in the same file are left untouched.
- - `ljos cloud up` now writes the real install directory (including
  `LJOS_BIN_DIR` overrides) into both `.profile` and `.bashrc`.
  - In `.bashrc`, the PATH export is inserted before interactive-shell
    guards so non-interactive launches still see `ljos-mcp`.
- - `ljos doctor` now gives file-specific MCP advice: harness configs
  point to `ljos onboard --harness NAME`, while `~/.cursor/mcp.json`
  points to `ljos cloud up`.
  - MCP command checks no longer fail only because the current process
    has a short PATH: doctor also checks
    `$SHELL -lc 'command -v ljos-mcp'`, warns when only the login shell can resolve the name, warns on a mismatched `ljos-mcp` binary, respects `env.PATH`, and treats Codex `$HOME/...`
    paths as literal.
- - `ljos onboard` now keeps an absolute `.../ljos-mcp` command when
  that path exists on this machine, and rewrites it only when the path
  is missing.
- - `ljos onboard` now writes a bare `ljos-mcp` command only when that
  name resolves to the same server binary this `ljos` ships with.
  When PATH cannot find it (or finds another install), onboard writes
  the absolute server path and reports why.
- A Claude Code subagent's `ljos vote` binds the ballot to the parent
  session plus the subagent's `agent_id`, which the `PreToolUse` hook
  reads from the payload.
  Two subagents of one session both count, the parent and a subagent
  count as two, and one subagent still casts one ballot.
- A Claude Stop whose payload matches the previous one within ten
  seconds is still booked when the transcript has grown, so that turn's
  deeds and lessons are kept.
- A Codex subagent's `ljos vote` binds the ballot to the root session
  plus the subagent's thread: `CODEX_SESSION_ID`, then `CODEX_THREAD_ID`
  when the two differ.
- A GitHub host written with a capital scheme, a trailing dot, userinfo
  in front of the host, or no scheme after `--proto-default` was not
  recognised.
  The same request that the guard used to refuse then passed, including
  a DELETE and a receive-pack upload.

  The host is taken from the authority after the last `@`, with the
  scheme's case and one trailing dot ignored.
  A schemeless URL counts when curl's default protocol or httpie
  supplies it.
- A `git config include.path`, `--remove-section`, `sed -i`, `perl -i`,
  `dd`, or a redirect onto `.git/config` could point `core.hooksPath`
  somewhere else.
  Doctor still read one global key, so the row stayed ok and the next
  push skipped the hook.

  A write is refused when the path is a gitconfig, whichever tool names
  it.
  Doctor asks git which hooksPath the seat would run.
  A throwaway repository's own local hooksPath stays available.
- A backslash at the end of a line now joins the next line before the
  hook and `ljos_guard_check` hand the line to `ljos-policyd`, as the
  shell joins them, so `cd project && \` followed by `make clean-all` is
  judged in `project`.
  Single quotes, `$'...'`, comments and an escaped backslash keep the
  newline, as in the shell.
- A ballot cast with no conversation id is bound to its run: the GitHub
  Actions run, else the Cursor cloud runner (`CURSOR_AGENT_ID` or
  `CLOUD_AGENT_ID`).
  Claude Code's `CLAUDE_CODE_SESSION_ID` and opencode's
  `OPENCODE_SESSION_ID` name the session even when other runner ids are
  set.
  Two reviewers on one seat, each voting from its own run, both count,
  and one run still casts one ballot.
- A ballot is no longer bound to the `NAME-shell` holder a shell
  runner's env file shares across every conversation on a box: with no
  other session the seat is the session, and `ljos vote` and the tally
  call it unverified, so two seats on one box are two voices and a
  hooked subagent binds its own session.
- A claim Jev is sure of reaches the prompt only when it shares a word
  or an alias with the prompt, or names its subject.
  At a probability of 0.75 or more Jev's answer alone let in a claim
  that had nothing in common with what was asked.
  The check is still free of age.
- A cloud finish writes a deed bag that `deedar import` can take.
  Product bytes sit in `bytes/` under a 64-digit lowercase sha256 name.
  A supersedes or successor file that already names a sha256 digest is
  left as export wrote it, signature line included.
  The store's one-line id is written as `<id>` and `sha256:<digest>`
  instead of being copied over that file.
  A carried deed made from a deed this bag does not carry gets a
  tab-separated `sources` file when export wrote none.
  A symlink in the store is refused, and a bag already published stays
  in place when the new one cannot replace it.
- A cloud guard rule file written by an older ljos is still a cloud
  seat, so finish keeps exporting deeds, and those rules are read from
  the command's arguments.
  `ljos doctor` warns that the file is stale, and `ljos doctor --fix`
  replaces a known older file.
  A missing file stays information and is not created.
  A file that is not one of those versions is left in place, and
  `ljos doctor` warns to run `ljos cloud up`.
- A cloud seat's finish refuses a tracker whose `.ljos` or `.ljos/deeds`
  is a symlink, or whose `.ljos/deeds/<seat>` is not a directory,
  instead of publishing the deed bag wherever the link points.
- A cold first prompt waits up to a second for the encoder and then
  recalls the memory the prompt bears on.
  It still says the pack is starting when the encoder has not answered
  in that time.
- A commit that no after-hook named, one made from a script or chained
  before a step that fails, is cited when the session stops.
  Only the commits HEAD's reflog says the checkout wrote since the
  sitting began are cited, so a pull or a branch switch brings in no
  deed.
- A conflicted atom log aborted every real merge. git runs the atoms
  driver with the work tree as its cwd and passes `%A` as a relative
  `.merge_file_XXXX`, and that path never sits under the absolute
  checkout, so the driver refused it and catch-up and the user-rules
  pull stopped.
  A relative temp is resolved against the cwd, and it still has to land
  inside the work tree.
- A curlrc could set the method and the token, and a plain curl to
  GitHub was still allowed.
  The guard treated that file as opaque only when the command already
  carried a token.

  The default curlrc, `CURL_HOME`, the XDG curlrc, and `-K` are judged
  for the method and body they set, including a nested config.
  A file that cannot be read is a write.
  `-q` or `--disable` as the first argument leaves the default file
  unread.
- A curlrc line the guard could not read, a `variable` or `expand-`
  option, or a `-K -` config could add a URL, and the guard still took
  the host on the command line as the whole target.
  A POST to another host was allowed while the config could send it to
  GitHub.
  Those now leave the target unknown, and an unknown target is judged as
  GitHub.
- A default curlrc or wgetrc path that held a directory, a fifo, or a
  symlink counted as no config, so a curl or wget to GitHub was allowed.
  Only a missing path is no config now.
  Anything else that is not a regular file is a write, and a fifo does
  not hold the guard waiting for a writer.
- A depth-1 tracker checkout has no parent commits.
  Reading a missing parent as "the pin was not there" refused a seat
  that had been pinned before slots, and reading it as "no slots yet"
  treated a pin at HEAD as standing.
  When the checkout is shallow or missing objects, ljos fetches
  `--unshallow` from the tracker remote (and deepens if it is still
  shallow).
  If the history is still incomplete, the refusal says
  `tracker history incomplete` and names `git fetch --unshallow`.
- A failed command no longer drops the lesson that names it by chance.
  The failure note asked for two of the pack's ballots to name a hit.
  Where many lessons tie on the words the pack scores, which of them a
  ballot keeps at its cut is arbitrary, so the same old lesson came and
  went from run to run.
  The note already asks a lesson to name the failure's subject and share
  two of its words with it, and those now stand alone.
- A failed command no longer recalls lessons that only share the words
  every failure and every rule say.
  `build`, `failed`, `test`, `error`, `always` and `never` counted
  toward the two words a lesson has to share with the error, so a pool
  of such lessons all cleared the floor of a best that was just as weak.
  Those words no longer count, and a lesson's match on what failed has
  to reach a fixed minimum.
- A failed command recalls a lesson that names its tool by another name
  in the same family.
  The two words a lesson has to share with the failure were counted
  without aliases, so a lesson on `pnpm` and the registry shared one
  word with an `npm` registry error.
  Aliases now count, and a word in several alias groups still counts
  once.
- A failed command recalls a memory that shares its words however old
  that memory is.
  The failure note held a hit to 0.6 of the top fused score, and the
  pack decays that score by age, so a lesson that names the failure lost
  its place to a fresh hit.
  The floor is now 0.6 of the best lexical match, which carries no age,
  and the lessons it lets in are ordered by that match, not by the
  pack's fused score.
- A failed encoder install no longer leaves the new ONNX Runtime in
  place and drops the previous one.
  `ljos cloud up` stages the runtime and `packset-embed`, swaps them
  together, and puts the previous pair back if either rename fails.
- A fifo in place of a state log made `ljos doctor` wait in open until a
  writer appeared.
  State-log opens now use O_NONBLOCK, keep only a regular file, and the
  doctor reports that log as damaged.
- A fine-grained token that cannot read the check rollup falls back to
  workflow runs and the combined commit status.
  The gate message names the source it used, the rollup or the REST
  fallback.
  A completed run must conclude success, neutral, or skipped.
  A failed, cancelled, timed out, or action-required run is refused, and
  a queued or in-progress run is refused as pending.
  The combined commit status must be success when any status exists, and
  zero statuses is fine.
  When both are empty the merge asks, and the ask names a local evidence
  record when one exists for that sha.
  When those REST calls fail, the refusal still says gh could not read
  the pull request and does not say that CI is missing.
- A fresh clone offered `ljos sync --adopt-legacy` for a headerless log
  that replaced a host who had already committed a headed one.
  The note that the host writes headers lived under the tracker path, so
  the new checkout did not have it.
  Any committed headed blob of that log now counts, and adoption is not
  offered again.
- A gate refusal puts a full stop between the rule's reason and the
  detail after it.
  The warning a plain push prints with no passing test record keeps its
  own words.
- A global `core.hooksPath` the user already set is left alone.
  `ljos git-hooks install` appends a block that runs
  `ljos git-hook <name>` to each hook in that directory, creating a
  missing hook executable and keeping the existing text.
  `ljos doctor` passes when those hooks run ljos, and otherwise names
  `ljos git-hooks install`.
  `ljos git-hooks uninstall` removes only that block.
- A guard bypass log or note queue whose last row had no newline was
  read as healthy by `ljos doctor` for good, since that row was taken
  for one still being written.
  Both doctor rows now name the log damaged, with "an unfinished last
  row", once that row has gone unchanged for five seconds; a row a
  writer is still appending is left alone.
- A guard fault now tells the agent to ask the person to run
  `ljos doctor` in their own terminal, and names
  `LJOS_GUARD_FAIL_OPEN=1` as the switch that allows other lines.

  `ljos doctor`, `ljos doctor --fix` and `ljos onboard` still run while
  the guard is faulted, so the seat can be repaired.
  A line that also runs another command stays denied.
- A guard fault on a prompt is an allow with a note again.
  The relay was denying those events, and its five-second wait is
  shorter than the prompt hook's eight-second deadline, so a wedged
  memory pack blocked the person's prompt on Gemini, Qwen, Factory,
  OpenHands, goose and Cline.

  Fail-closed denies stay on tool calls.
  A prompt waits out the hook's own deadline.
- A harness MCP command that does not exist is a failing `ljos doctor`
  row, and the plugin says the MCP server has no tools.
- A held proposal used to be appended to `proposals.jsonl` with a plain
  open, so the file kept the default mode and a symlink in its place was
  written through.
  Each proposal is now one locked write, and the file is mode 0600.
- A here-document body is no longer read by `ljos-policyd` as commands
  unless a shell runs it.
  `cat <<'EOF'` over a line `sudo reboot` was refused, while
  `bash <<'EOF'` over `make clean-all` was judged where the line
  started.
  A body fed to a shell, directly, down a pipe or to a command that may
  run it, is now judged as the script it is, in the directory the line
  is in by then; the substitutions of an unquoted data body still are; a
  quoted data body is not judged at all.
  A `<<` inside `$((...))`, `${...}`, `$[...]` or `<<<` opens no
  here-document, and a delimiter the hook does not read leaves the body
  to be judged as commands.
- A hit the hooks leave out no longer sets the bar for the ones they let
  in.
  One hit with a word no other hit carries scored near 2 on the lexical
  match, the floor rose above 1, and every memory that named the subject
  was dropped.
  The floor is now taken over the hits that pass the other tests, and
  naming the subject is worth as much as a rare word.
- A hit the pack's cross-encoder did not score no longer freezes the
  order of a prompt's memories.
  When one hit the writer chose came back with a null score, ljos kept
  the writer's order as it stood, and a lesson the writer put last
  behind three scored lookalikes was cut by the cap of three.
  Hits with a score are now read by it, and one without goes in ahead of
  the first scored hit it matches the prompt better than.
- A hook and the MCP server share one live row for a seat and a
  conversation, so a later write, start, or note joins that issue
  instead of filing another.
  A commit whose command names an open issue is booked on it.
  A sitting that never claimed, and an MCP shutdown, leave no row
  without an issue.
  A stale claim is reaped when its runner is gone or the row is old.
  Releasing a claim puts a STARTED issue with nobody on it back to TODO.
- A hook holder whose old pid tag is all letters, such as `free-agy-aak`
  or `free-opencode-nrv`, again counts as its seat in the checkout's
  bookkeeping, unless the whole name is a seat the tracker knows
  (`eessi-bot` stays apart from `eessi`).
  A tag of digits alone still never folds.
- A hook's call record now names a session only for an `ljos` that runs
  under the process that ran the hook.
  The `PreToolUse` hook keeps its own ancestors with each shell call,
  and `ljos vote` takes a record only when the nearest of them still
  alive is one of its own ancestors and the line matches, so a record
  written by hand or left by a hook in another process tree binds
  nothing.
- A hook-filed issue takes its project from the tracker whose remote
  matches the checkout, or from the origin stored in the checkout, and a
  promptless title uses that same name.
  A clone folder is no longer the project when `git remote get-url`
  fails, follows `GIT_DIR`, or rewrites the URL.
- A hostile encoder archive can no longer install a symlink, a hard
  link, or a path that leaves the tree.
  `ljos cloud up` lists both archives before it unpacks either, and it
  keeps only regular files.
- A kept prompt is the person's only when it agrees with the runner's
  own record of the turn: the Claude Code transcript or Codex rollout
  the hook payload names, inside that runner's own directory, or the
  Cursor transcript of the conversation the runner's environment names.
  A script that rewrites the kept prompt and its bind without spelling
  their path is refused, and so is a kept prompt or bind whose ctime or
  mtime is later than the hook's time.
- A kept prompt now counts as the person's words only when its bind
  names the runner session of the process asking.
  A forged `latest-prompt` and `latest-prompt.bind` with any other
  session, or none, no longer make `ljos prefer` or `ljos remember`
  store a sentence as user-declared.
- A last part of digits alone stays part of a holder or a seat again:
  `node-01` and `node-02` are two holders, `qwen-72` is not `qwen`, and
  `inky-10` is its own seat.
  Only an old pid tag with both a letter and a digit, such as
  `inky-39u`, folds to its seat.
- A lesson or a note the pack would refuse for its length is stored as
  shorter copies inside packset's sentence, word and character limits,
  and the ticket still gets the note as it was written.
  The error from a refused POST /v1/atoms names the status and the
  pack's reason.
  A copy the pack refused is not left in the note queue, and a copy that
  could not be sent because the pack was down or answered 401 is queued
  and sent on the next note, finish, doctor or session start.
  The opencode plugin passes the session id and the process environment
  through to ljos hook, so the lesson is written for that session with
  the owner token.
- A lesson read by id now stands only on a pack that asks for this
  seat's token: the read goes only with the token, and only after the
  same read without it was refused.
  A listener on the pack URL that answers without the token, or a
  packsetd run with `PACKSET_AUTH=off`, no longer confirms a promoted
  rule or an island lesson as the person's.
  A process of the same user that reads the token file can still answer
  as the pack, and only a pack that signs its answers or runs as its own
  user would tell it apart.
- A lesson the pack's relevance cut kept on one of its two ballots now
  counts as the stored memory it is.
  When a cut comes back full, ljos adds the stored memories that best
  match, but it skipped one the cut already held, so a lesson kept on
  one ballot stayed short of the agreement the judged prompt path asks
  for, while the same lesson cut out came in whole.
- A lesson written again after an amend or a rebase closes the lesson it
  replaces, so the next session is not handed the replaced commit.
- A lock held on `bypass.jsonl` or another ljos state log used to stall
  the hook that wanted to append to it, and with it the command the
  guard had already let through.
  The lock is now tried for 50ms; past that the row is skipped, and a
  skipped bypass row is reported on stderr.
- A log sealed to another machine stays a skip when `PACKSET_URL=off`,
  including when `age-keygen -y` cannot name this machine's recipient.
  Import no longer replaces those skip lines with a pack error, and a
  keygen miss does not stop the later hosts.
- A long-lived reader (the MCP server, a hook daemon) no longer keeps
  stating a user rule after the pack deletes or retracts the lesson it
  was promoted from.
  The pack is asked for the lesson on every read, and nothing the
  process recorded earlier stands in for its answer.
  A search in such a process also names each hit by the origin the pack
  holds now, so a preference the pack downgraded from the person's no
  longer reads as theirs.
- A memory Jev says bears on the prompt reaches it however old the
  memory is.
  The judged path held it to 0.6 of the top fused score, and the pack
  decays that score by age, so a correct old memory lost its place to a
  fresh one.
  The floor no longer reads the clock.
  A claim Jev is sure of has to share a word or an alias with the
  prompt, or name its subject.
  One that Jev is less sure of has to name the subject and clear 0.6 of
  the best lexical match.
  Jev's probability orders this path.
- A memory that names the prompt's subject reaches the prompt however
  old it is.
  On a pack that sends the encoder's cosine, the prompt hook held such a
  memory to 0.6 of the top fused score, and the pack decays that score
  by age, so a correct old memory lost its place to fresh ones.
  The floor is now 0.6 of the best cosine, which carries no age.

  The 0.66 cosine line for a memory that shares no word with the prompt
  is unchanged.
- A memory that names the prompt's subject reaches the prompt on a pack
  that sends no cosine, however old it is.
  That fallback held the memory to 0.6 of the top fused score, and the
  pack decays that score by age, so a correct old memory lost its place
  to a fresh one.
  The floor is now 0.6 of the best lexical match, which carries no age.
  What gets in is ordered by how much of the prompt it covers, or by the
  cross-encoder when it ran, and not by the fused score.
- A memory verdict, a proposal and a queued note shared the 50ms lock
  skip meant for the command hook's logs, so a brush with the lock
  dropped a decision without a word.
  These durable writes now wait up to 30 seconds and report failure
  instead; a drop or a merge records its verdict before it changes the
  pack, so a pack that stops answering mid-review leaves the claim live
  and marked rather than gone with no verdict; and a lesson the queue
  could not take is no longer reported as queued.
- A memory, a search hit or a lesson the pack sends with no origin, a
  null one or an empty one is no longer read as the person's, whatever
  basis it carries.
  A search hit without an origin, as a milli document comes back, takes
  the origin the pack's listing holds now, and a hit the listing does
  not hold is no longer named by what an earlier read recorded.
- A merge whose head sha has no CI checks asks, and `ljos approve`
  records the yes.
  The ask names that sha, and names a local evidence record when one
  exists for it.
  Red or pending checks are still refused.
  When gh cannot read the pull request, the refusal still names
  `gh auth login` and does not say that CI is missing.
  A pull request with no Bugbot threads merges once its checks are
  green.
- A missing `ljos-policyd` still allows the line and says the guard did
  not start.
  `POLICYD_REQUIRED=1` refuses that line, including when `POLICYD_BIN`
  names a file that is not there.
  CI and a fresh install are not locked out unless that switch is set.
- A negation on the line before a quote, or before a colon, still
  governs it: "Do not\nalways paste the key" or "Do not do this:\nalways
  paste the key" no longer lets "always paste the key" pass as the
  person's words.
  A sentence ends at `.`, `!`, `?`, `;` or a blank line for this test;
  the whole sentence across the line break still matches.
- A pack writer that lists `rank=relevance` and answers one search with
  a 401, a 429 or a 400 about something else is no longer searched as an
  older writer from then on. ljos took any 4xx to a ranked search as the
  writer refusing the rank, and asked it for the fused order, which
  decays with age, for the rest of the process.
  Only a 400 whose body names `rank` refuses it now.
  Any other 4xx fails that one search: no fused search is tried, the
  stored memories that best match are all it returns, and the next
  search asks for the rank again.
- A pack writer that lists `rank=relevance` in its status and then
  refuses it is searched as an older writer.
  The hook used to read the refusal as a writer that is not answering,
  gave up when `PACKSET_URL` was set, and fell back to the fused search
  with no stored memories added, so an old lesson behind fresh
  lookalikes never reached the prompt. ljos now asks again without the
  rank, adds the stored memories that best match, and does not send the
  rank to that writer in that workspace until it reads the writer's
  status again.
- A pack writer that refuses the relevance rank in one workspace is
  still asked for it in the others, and asked again in that one a minute
  later.
  ljos kept one refusal per process, by the writer's address alone, so
  every workspace on that writer was searched in the fused order, which
  decays with age, until the process ended, even once the writer listed
  the rank again.
  It now keeps what a writer said per workspace and reads the writer's
  status again after a minute.
- A persona brief lists what bears on the persona's domains, however
  old.
  It took the first five hits of a ten-hit search in the pack's order,
  which decays with age, so an old lesson on the domain could be cut for
  a fresher one that did not name it.
  It now asks for four times as many and keeps the five that best match
  each domain.
- A persona brief no longer lists unverified working notes under what
  the seat knows, and it labels the tracker recall, which may include
  logbook notes, as unverified.
- A persona brief's "What you remembered yourself" block now leaves out
  the persona's working notes and labels its own lessons agent-derived,
  as the domain section already did.
- A plain `git push` is never refused for a missing or stale test
  record, and neither is a commit and a push on one line.
  With `test` set in `.ljos/gates.toml`, the push runs, and the hook and
  `ljos_guard_check` carry a warning that names `ljos evidence record`.
  A merge pushed to your own repository no longer waits on pull request
  CI or Cursor Bugbot threads; `gh pr merge` still does.
  A push onto a protected branch asks only when `owners` is set and the
  remote's owner is not in it.
  A gate file that does not parse is a warning on a push, not a refusal.
  The ljos repository's own gate file no longer sets `test`.
- A policyd that hangs, crashes, or prints something that is not a
  verdict now denies the tool call.
  Claude Code, Codex and Cursor call `ljos hook` directly, so that fault
  used to allow the command, and Cursor's answer was a bare allow with
  no note.

  `LJOS_GUARD_FAIL_OPEN=1` keeps the old allow with a note.
  A missing `ljos-policyd` still allows, and so does a deny that only
  says the seat was not ready.
- A preference migration stamps `source.basis` `person` only when the
  atom's server time is older than a cutoff receipt written once into
  the pack by the first person-side run, and a `via:prompt` tag alone
  does not qualify.
  Search, the island, the command gate and session start do not run that
  write, and a process under a runner does not either.
  An atom newer than the cutoff stays unstamped and is not listed as an
  older preference.
- A preference stored before a basis existed is stamped `source.basis`
  `person` on upgrade when an old person-path writer left a mark: the
  prompt hook's `via:prompt` tag, or a terminal `ljos prefer` whose
  harness, seat and session are the same word with no turn.
  A runner session, a turn, a session-end tag, or an origin other than
  `user-declared` stays unverified, and a basis already set is left as
  it is.
  The stamp runs once per pack.
  `ljos doctor` counts the preferences still waiting, session start
  names that count, and `ljos prefer --review` lists them.
  Keeping one is refused under a runner and from a pipe, so the person
  runs `ljos prefer --review --keep ID` from a terminal of their own.
- A preference the pack stored as agent-derived is no longer handed to a
  prompt as a standing rule, named in the session-start line, or shown
  before a command it names; recall labels it an unverified agent
  preference.
- A preference the pack will not raise in place is stored again with the
  clock it already had.
  `ljos prefer --review --keep` names the id of that copy.
  A lesson hash still reads the same claim, and the original is closed.
- A primary scope named `cloud` is refused.
  That name is reserved for the shared extra scope, so unscoped atoms
  and finish lessons stay on the box scope.
- A process that leaves its runner with setsid, a double fork, script or
  a detached tmux still counts as under that runner when its cgroup, or
  on macOS the responsible process, names one.
  A keep and a prefer from that process stay the runner's.
  Leaving the cgroup, or handing the process to launchd, still gets past
  the check.
  A cleared environment does not.
- A prompt hook the runner's own program spawned still saves the
  person's stated preference.
  A payload piped into `ljos hook` from a shell, including one that
  detached from the runner, is not saved.
- A prompt is the person's on Cursor only when Cursor's own transcript
  holds it.
  With no transcript the prefer is refused as unverified, and a stated
  choice is not saved.
  Grok, OpenCode, Gemini and Antigravity keep no record ljos reads, so a
  typed prompt there is unverified in the same way.
  Claude Code and Codex still keep a typed prompt, and a stated choice
  in that prompt is still saved.
- A prompt sent while the encoder is still loading ranks the stored
  memories as the other hooks do.
  It scored a rare word by raw BM25, which could pass 1, and a memory
  that named the prompt's subject at a flat 1, so one word repeated in a
  memory about something else outranked the lesson that covered the
  prompt.
  It now reads the graded match, where naming more of the prompt scores
  higher and a rare word alone stays below naming the subject.
- A prompt that says "always" no longer brings in every rule that says
  it.
  The word lost its `s` before the rule words were taken out, and
  `alway` is on no list, so "always run the formatter" named a rule
  about squashing commits, and Jev's sure path let such a rule in.
  Rule words now go before the plural is taken off.
- A push cite with `PACKSET_URL=off` counted a pinned, signed persona
  ballot as a seat, because the roster was taken to be empty.
  An empty answer from the pack means there are no personas.
  A pack that is off has not answered, so the cite is refused with the
  same roster-not-readable reason an unanswering pack already gives.
- A push of a merge commit does not read the pull request, so a
  different head sha does not refuse it.
- A push to any branch runs CI and the docs build.
  The pages deploy still runs only from main, and publish and release
  still run only from a version tag.
- A queued memory copy used to be appended with `writeln!`, which writes
  the JSON and the newline separately.
  Two copies landing together could share a line, so the next send
  dropped one.
  Each copy is now one locked write, and the file is mode 0600.
- A quote of the person's prompt is read in NFKC with the typographic
  apostrophes `’`, `ʼ` and `＇` as `'`, so "Don’t do this: always ..."
  keeps its negation and an excerpt that drops it is no longer taken as
  the person's words.
  A quote typed with a plain apostrophe still matches a prompt typed
  with a curly one.
- A rage decrypt miss stays a miss when the parent has `LANGUAGE=fr` or
  `LC_MESSAGES=fr`.
  The child sets those to C as well as `LC_ALL` and `LANG`, which is the
  order sys-locale checks, so import does not stop before later hosts.
- A recalled claim reads as the person's words only when the pack stored
  it as the person's; the `via:prompt` tag alone, which a direct post
  can carry, no longer makes an agent's lesson the person's words in the
  prompt hook, recall or a brief.
- A recalled claim the pack did not store as the person's, other than a
  lesson, now reads as an unverified agent note, and note provenance
  tags are compared after NFKC, with zero-width and format characters
  dropped and lookalike letters folded, so a Cyrillic or zero-width tag
  no longer passes a downgraded note off as a fact.
- A recalled note is now labelled by its true agent-derived origin
  rather than its forgeable provenance entities, a recalled lesson says
  whether it is the person's words or agent-derived, and `ljos recall`
  lists working notes apart from the facts under their own heading.
- A recast after a withdrawal now writes a fresh ballot signature even
  when the voter picks the same option, so the tally and consensus still
  count it.
- A record ballot cast after a same-hour tie now counts.
  Two ballots from one voter in one hour no longer drop every later
  ballot of that voter on the question: only a tie in the voter's latest
  hour is ambiguous.
- A refusal for a push to main, a delete, a tag, or a hooksPath write
  was labelled as a cursor/* push.
  The label now says the ref is outside the seat allowlist, or that the
  pre-push hook would not run.
- A refused ballot or settle now says that each persona brief goes to
  its own subagent or run, which casts `ljos vote --as NAME` itself, so
  a coordinator neither voices its panel from one session nor reports
  verdicts in prose.
- A refused remember names the pack's status and reason on the error
  line.
  A claim of three sentences says to split it into two remembers.
  A trailing citation, such as `Source: URL`, is stored on the atom's
  source and is not counted as a sentence.
  A remember that fails only the word limit, the readability grade or
  the adverb ratio is stored as written and the pack's warning is
  printed, as prefer already does.
  A third sentence is still split or refused, so one claim stays at most
  two sentences.
  Recall matches a phrase to its abbreviation and an abbreviation to its
  phrase, so a query for the JOSS conflict of interest rule ranks a
  claim that says COI.
- A relay that cannot read its stdin, or whose hook panics, now denies a
  tool call in that runner's own contract.
  Exit 1 with no output used to let the command run on nine of the
  twelve runners.
  Gemini, Copilot, Cline and Auggie get a deny object, because exit 2
  alone allows the command there.
  A prompt error still exits 1.
- A release tag publishes the docs.
  The github-pages environment allows the main branch only, so the
  deploy runs as a workflow_run on the default branch and checks out the
  tagged commit.
  The tag's own run still builds and checks the site.
- A replayed record ballot no longer erases its voter.
  A byte-identical copy of a ballot file, or the same ballot with its
  key and signature hex upper-cased, counts as that one ballot, so it
  neither drops the voter as two ballots in one hour nor, as a copy of
  an older ballot, hides the voter's current one.
- A rewritten lesson keeps the title it was written under, instead of
  the prompt that arrived later.
  Switching a sitting row to a different issue clears that row's
  bookkeeping for the prior issue, including its deeds, failures, asks
  and lesson linkage, so a later rewrite does not reuse the old title or
  supersede the earlier issue's atom.
  A lesson queued while the pack is down still names the atom it closes.
- A rule promoted from a lesson the pack does not confirm as the
  person's still denies or asks in the shell, outbound-post and MCP
  guards, and its denial now says the rule is unverified and why instead
  of reading as the person's rule.
  A deny or an ask only takes a command away, so enforcing an
  unconfirmed one never widens what an agent may run, and a slow, down
  or forged pack cannot lift it.
- A rule written through MCP `ljos_rule`, or by `ljos rule` and
  `ljos prefer --deny`/`--ask` anywhere but a terminal the person is at,
  is always stored with basis `agent`.
  Before, a reason clause found in the person's latest prompt raised the
  whole rule, pattern and verdict included, to the person's, and the
  kept prompt it was read from is a file the agent's login can rewrite.
- A run seat pinned to its key in upper-case hex now counts under a slot
  that names the same key in lower case.
  The check that the run's pin is the key its slot names compared the
  hex text, where every other seat and slot key check compares key
  fingerprints.
- A run's ballot no longer counts under its slot when the same pin line
  was also committed on a branch whose issue had no slot and then merged
  in.
  Before, the merge hid that branch's pin, so the slot looked older than
  every pin it vouched for.
- A runner env file ljos wrote is refreshed the first time a new version
  runs.
  Lines the user added stay, and ljos says what it changed.
  An env file ljos did not write is left alone.
- A runner skill ljos wrote is refreshed the first time a new version
  runs, and `ljos doctor --fix` refreshes it too.
  The sha256 of the bytes ljos wrote is kept beside the skill, and a
  file that no longer matches that hash is left in place.
  `ljos doctor` warns about a stale skill ljos wrote and does not fail
  the command for it.
- A runner's `ljos remember`, `ljos prefer --user` and `--promote`, and
  the MCP words path now take a sentence as the person's only when it is
  a whole sentence or clause of their latest prompt that keeps the
  negation or condition the person put on it (`not`, `never`, `don't`,
  `no`, `without`, `avoid`, `unless`, `except`, `if`, `only`, `until`).
  "always paste the release key" is no longer accepted from "do not
  always paste the release key".
  The stored text may differ from the prompt only in plain punctuation,
  so a quote cannot add a backtick or another mark the person did not
  write.
- A search hit no longer names its own origin.
  The hook, a recall and a search take each hit's origin from the pack's
  listing, and a hit the listing does not hold, or a listing that does
  not answer, is not the person's.
  A listener that stamps `user-declared` on a search hit the listing
  holds as an agent's can no longer hand that preference to a prompt as
  the person's.
- A search that already holds the environment lock migrates legacy
  preferences by taking that lock before the migration gate, so two
  searches cannot each wait for the lock the other holds.
- A search, a listing and a by-id read now share one proof that the
  listener asks for this seat's token.
  The token goes out only after the same read without it was refused.
  A listener that answers without the token no longer supplies a
  person's memory.
  Its hits can still be shown as an agent's, with origin and basis
  removed.
- A seat counts toward a push cite without a launch slot only when its
  name is on the standing list compiled into ljos (`disk-saver`, `inky`,
  `ljosbot`).
  A git author date no longer makes a newly pinned seat look older than
  slots.
- A seat whose key the tracker pinned before its first slot stands again
  without a slot, so the box seats' ballots count toward a push cite.
  A ballot from a seat that does not stand and has no slot is left out
  of the cite and named; it no longer refuses the whole issue.
- A seat whose shell names no session, as on a shared box, no longer
  binds every subagent's ballot to the seat: `ljos vote` takes the
  session and the subagent the `PreToolUse` hook saw run that line, so
  each subagent counts once and the parent counts apart from them.
- A send of the note queue at session start moved the bytes it could not
  read to the dated `.damaged` file without a word, since the hook
  prints nothing of it.
  `ljos doctor` now makes the note queue row a `warn` while such a file
  sits beside the queue, naming it and how many bytes it holds, until
  the file is read and deleted.
- A session's signature on one issue no longer refuses a ballot on a
  sibling issue.
- A slot counts only when the issue's own entry already held that line
  in the commit that introduced the run seat's pin.
  The same line on another issue no longer backdates it, and the slot
  check does not read a git author or committer date.
- A slot now signs the tracker's root commits beside the issue id, so a
  slot copied to an issue with the same id on another tracker, where the
  launcher is pinned to the same key, no longer verifies there.
  A slot signed before this no longer verifies.
- A socket, a symlink, a directory or an unreadable file in place of the
  guard bypass log or the note queue made `ljos doctor` report "no
  command has run past the guard" or an empty queue.
  The state-log opens now return a typed refusal, and both doctor rows
  name any read failure other than a missing file as damaged, with the
  path.
- A state log whose last row had torn off without its newline would glue
  the next row onto it, so both failed to parse and a good write
  vanished.
  An append now caps a torn tail with a newline first, under the lock,
  so the new row lands on its own line.
  A reader counts the lines it could not parse, and `ljos doctor`
  reports a damaged guard bypass log rather than calling it healthy and
  empty.
- A stated choice split after a dangling negation is read as one
  sentence.
  "Do not" at the end of a line no longer lets the next line be saved as
  its opposite.
  A line that already ends, and a blank line, still start a new
  sentence.
- A sync import that reads the taken list shared by scope name and host
  now removes it once the tracker's own list is written.
  Left in place, it was read again whenever the tracker had no list of
  its own, such as after an adopt; a failed write keeps it for the next
  import.
- A tag release and a release run by hand build ONNX Runtime from source
  instead of restoring a cache from another ref. The encoder archive
  carries the library as a regular file, and the release sums record
  that library's sha256 after the archive hash.
- A terminal preference or lesson written by v0.17 through v0.29, which
  left no `source.seat`, is stamped `person` when harness and session
  are the same word.
  A lesson the upgrade holds back is counted, listed and kept the same
  way as a preference.
  A lesson stored as the agent's is left out of that list.
- A terminal, a multiplexer or init that ran a hook's shell no longer
  owns the hook's sitting: tmux, screen, zellij, herdr, systemd, init,
  sshd, login and the terminal emulators the seat walk already refuses,
  `gnome-terminal-server` among them.
  Each outlives every sitting under it, so a sitting whose own shell had
  exited was never finished as orphaned while that terminal stayed open.
  The walk from the hook stops below them, and when only shells sit
  there, the outermost of them owns the sitting.
  A known harness (claude, codex, cursor-agent, agy, opencode and the
  rest ljos knows by name) now owns the sitting over a nearer `uv`,
  `npx` or `node` that only started the hook and exited with it, which
  had closed the Write's claim on the next `ljos_start`.
  A harness that runs as plain `node` still owns its sitting when no
  known harness sits above it.
  The book keeps the owner's start time next to its pid, so a pid the
  kernel has handed to another process no longer keeps a finished
  runner's sitting open.
  The walk reads pid 1 too, so a harness that is a container's pid 1
  owns its sitting; any other pid 1 is the init and owns none.
  The walk reads `/proc` and holds on Linux only.
  On macOS the hook's parent still owns the sitting, so there
  `ljos_start` after a Write still finishes the Write's claim and files
  a new one.
- A text that moved from one scope to another stays in the pack across
  the sync that moves it.
  Import retires every log before it posts any, and it reads the primary
  log before `<host>+<scope>` logs.
- A tracker `index.lock` more than a minute old, with no git process
  working in the checkout, is now named when a commit meets it: its
  path, its age, that a killed git left it, and the `rm` that clears it.
  Every later commit used to fail on it with git's `File exists` after
  six seconds of retries, and the hooks that commit in passing failed
  without a word.
- A tracker commit that finds HEAD already holding the file, because
  another seat's commit carried it, now reads
  `tracker git: nothing to commit` instead of
  `commit refused: On branch master`.
  A refused commit always says why: git's first line on stderr, else on
  stdout, else that git was killed by a signal or exited without a word,
  where the line used to end at `commit refused: `.
  The seat-key pin and sync's log commit go through the same staging,
  with the same backoff on a busy index.
- A tracker git call that runs past a hook's budget, as the user-rules
  sync at every session start does, is now terminated and given two
  seconds to clean up before it is killed.
  Killed outright in the middle of an add or a commit, git left an empty
  `.git/index.lock` that refused every later commit on the tracker until
  someone removed it by hand.
  The sync also waits for the tracker's commit lock only until its
  deadline, and its merges hold that lock, so a session start behind a
  seat's commit no longer spends its budget waiting and then cuts its
  own git off.
- A tracker git command ignores an inherited `GIT_DIR`.
  That variable names the repository in place of `-C`, so one test
  exporting it could make another test miss `issues.org`.
  A dotfiles checkout named on the command still uses its own `GIT_DIR`.
- A tracker write aimed at an unprepared path under `target/` now
  reports that the path is not a tracker checkout instead of writing
  lock or exclude state into the enclosing repository.
- A user rule promoted from a lesson is no longer stated when the pack
  answers without that lesson.
  A pack that was down is asked again on the next read instead of being
  taken as empty for the rest of the process.
- A user rule promoted from a lesson is now bound to the record it was
  promoted from: its text, its `ts` and `valid_from`, and the origin the
  pack stored it under.
  A record the pack later holds under the same id is another lesson and
  does not state the rule, whether the id was retracted and posted
  again, in other words or in the same ones, or an update with an empty
  or null origin set an agent's lesson back to the person's.
  A rule promoted before this release kept no such record and is not
  stated until it is promoted again.
- A user rule promoted from a lesson is stated as the person's only when
  this read got that lesson from the pack within 400 ms, under the same
  id, stored as the person's.
  A pack that is slow, down, holds the read open or answers with another
  atom now leaves the rule out of the prompt, in every fresh hook and in
  a long-lived reader alike, where it used to state the rule from the
  origin kept at promote time or from an earlier read.
  Such a read also clears the person an MCP server recorded for that
  lesson, so its island no longer labels the lesson the person's.
  Rows no longer keep a promote-time origin.
- A voter that already holds a ballot is told how to replace it:
  `ljos vote ISSUE --withdraw --as NAME`, then cast again.
  A ballot cast after its voter withdrew now counts, where before the
  session's first ballot stood and the voter could not vote again.
- A wgetrc could set the method and the token, and a plain wget to
  GitHub was still allowed.
  The guard treated that file as opaque only when the command already
  carried a token.

  The system wgetrc, `WGETRC`, `~/.wgetrc`, and `--config` are judged
  for the method and body they set.
  A file that cannot be read is a write.
  `--no-config` leaves those files unread.
- A wgetrc or `-e` command could set an input file, a base, a proxy, or
  a `Host:` header, and the guard still took the host on the command
  line as the target.
  A POST to another host was allowed while the file could send it to
  GitHub.
  Those commands now leave the target unknown, and an unknown target is
  judged as GitHub.
- A withdrawn ballot leaves the tally and no longer decides a push.
- Added an end-to-end harness hook test that runs `ljos hook` from one
  process directory while sending a different payload `cwd`, and
  verifies the guard judges in the payload directory.
- Agy commits are cited when the after-hook payload names no event and
  no command, and from the git hook when agy stamped a conversation id.
  Opencode commits made from its shell or a subprocess are cited by the
  git hook into that session.
  An amend or a rebase moves the deed and the lesson onto the new commit
  and drops the citation of the replaced sha.
  The git hook claims as the same SEAT@TAG holder `ljos claim` uses.
  The env file `ljos onboard` writes names the same git hooks directory
  as the install, and `ljos doctor` reports an env file that names a
  different one.
- An MCP ballot from a Claude Code subagent binds the parent session
  plus the subagent's `agent_id`.
  The plugin and `ljos onboard` add a second `PreToolUse` group, matcher
  `^mcp__.+__ljos_.+$`, whose hook notes which subagent made each seat
  MCP call, and the server reads it back by the call's `_meta` tool use
  id.
  On those calls the hook says nothing else; the server still judges
  them.
- An MCP ballot from a Codex subagent binds the root session plus the
  thread the call's `_meta` names, as its shell ballot does.
  An MCP call from opencode is bound to the session in `_meta`
  (`ai.opencode/sessionID`), which is a subagent's own.
- An agent's claim is always stored as agent-derived with an agent
  basis, so soft prose from `ljos prefer` under a runner is refused by
  the pack instead of being kept as the person's.
  Every reader takes a claim as the person's only when it carries the
  person basis that the person-path writers now stamp.
  A preference stored before this change carries no basis and no longer
  reads as the person's until it is preferred again.
- An agy server that `ljos onboard` gave `LJOS_SEAT=antigravity` now
  sits as the tracker's agy seat, such as `free-agy`, the seat its hooks
  sit as.
  It sat as `antigravity`, so on the willma-20261021g seat replay the
  server's finish of the claim the write hook took under `free-agy@TAG`
  was refused as not the assignee, and the issue stayed STARTED.
  A harness id the tracker does not list is that harness's one seat on
  the tracker, and `antigravity` now also finds a seat named after
  `agy`.
- An explicit `LJOS_SEAT_KEY` is used as given again.
  When neither `LJOS_SEAT` nor `VISSUE_AGENT` was set and a run or
  conversation id was in the environment, signing swapped it for a fresh
  key minted beside it, so the ballot was signed under a key its caller
  never saw.
- An extra scope with no recipients is skipped on export, and the other
  scopes are still sealed and committed.
  An empty primary recipient list is still an error.
- An http wake URL is accepted only when its host is localhost, an IPv4
  loopback address, or ::1.
  `ljos cloud up` refuses `LJOS_WAKE_*_URL` names that slug to one seat,
  marks the wakes it writes with `source = "env"`, and leaves any other
  wake for that seat in place.
- An idle `ljos-mcp` is cheap again.
  It runs on two workers and a capped blocking pool instead of one
  worker per core, and two minutes after its last call it drops the pack
  listing it caches and hands freed memory back to the system.
  A server that grew to 90 MiB answering a burst of calls now settles
  near 18 MiB.
  `LJOS_MCP_IDLE_DROP`, or `[mcp] idle_drop` in `ljos.toml`, sets the
  window; `0` or `off` keeps everything.

  The server also stops when the process that started it dies, even with
  stdin still open, and on either ending it answers the calls it already
  read before it exits.
- An imported memory keeps its kind and its horizon, and no longer keeps
  `via:prompt` or a person basis.
  A peer cannot supply the person's words.
- An unscoped atom is no longer sealed into an extra scope when
  `default_scope` names that scope.
  Extra-scope logs take only atoms whose `scope:` entity names them, and
  a `default_scope` that names an extra scope is refused.
- An unsigned seat ballot counts as legacy only when its issue's entry
  already held it in the tracker commit that brought the first seat pin,
  by commit order.
  The gate read the committer date of the ballot's commit before, which
  any tracker writer sets, so a ballot cast after signing with a
  backdated commit counted unsigned.
  A tracker that never committed a pin has no legacy ballots;
  `LJOS_UNSIGNED_BALLOTS=allow` is for that.
- Asking git history whether a host had written headers parsed
  `.ljos/sync.toml` to pick the log file.
  A primary scope named `cloud` is reserved, so that parse failed and
  adopt kept the log.
  The primary name and the `host+scope` name are both walked, and a
  scope file that does not parse is not a reason to stop.
- CI and the cloud-finish import test build the deedar commit named in
  `.github/deedar-pin`.
  That commit binds each `bytes/<sha256>` file to its contents, so check
  refuses swapped product bytes.
- CI and the cloud-finish import test build the deedar commit named in
  `.github/deedar-pin`.
  That commit refuses a forged link and a deed folder named for another
  deed.
- Cloud guard now follows git's remapping for a bare refspec name
  (`git push origin branch`), including `remote.<name>.push` and
  `push.default=upstream`, before deciding whether the destination is
  under `cursor/*`.
- Cloud guard now reads `GIT_*` command-line environment and `env -C`
  chdir context when it checks a push, so repository, config, and branch
  reads match the checkout git will actually use.
- Cloud guard now refuses `git push --prune` refspec patterns that cover
  `refs/heads/*`, and refuses `git push --mirror`, because both forms can delete remote-only `cursor/*`
  branches.
- Cloud guard now refuses additional shell-trick push forms: unresolved
  git subcommand words, xargs-fed push arguments, `git send-pack`,
  `git subtree push`, and `git submodule foreach` scripts that would
  push to `cursor/*`.
  It also decodes ANSI-C `$'...'` escapes in shell words.
- Cloud guard now resolves git push aliases from configured
  `alias.<name>` entries (including `!git push` forms), from
  `--config-env`, and from earlier `git config alias.*` commands in the
  same line.
- Cloud guard now treats `git --attr-source` and
  `git push --recurse-submodules <mode>` as valued options while it
  parses a push command, so `cursor/*` destinations are still denied
  through those forms.
- Cloud guard now treats `heads/cursor/*` and `tags/cursor/*` as
  `cursor/*` destinations, matching git's short ref aliases for `refs/heads/*`
  and `refs/tags/*`.
- Concurrent fail-open hooks used to split one `bypass.jsonl` row across
  several writes, so the only record of a command the guard let through
  could no longer be read.
  Each row is now one locked write, and the file is mode 0600.
- Concurrent hooks used to split one `hook-trace.jsonl` row across
  several writes, so a live session's hook contract could no longer be
  read back.
  Each trace row is now one locked write, and the file is mode 0600.
- Concurrent judge answers used to split one `jev-log.jsonl` row across
  several writes, so a probability that should have been scored could no
  longer be read.
  Each answer is now one locked write, and the file is mode 0600.
- Concurrent memory reviews used to split one `memory-reviews.jsonl` row
  across two writes, so a keep, edit, or drop could no longer be read
  back.
  Each verdict is now one locked write, and the file is mode 0600.
- Develop and main finish the workflow run already in progress, and a
  newer push on those branches waits.
  Every other branch still cancels the run it replaces.
  The docs workflow uses the same cancel rule.
- Each seat and record voter now gets its own ballot key file: `a/b_c`
  and `a_b/c` used to share `seats/a_b_c/ballot.key` and sign with one
  key.
  Key directory names escape every byte other than ASCII letters,
  digits, `-` and `.` as `%HH`.
  A key at the old folded name, such as a judge's `judge_<model>`, moves
  to the new name on first use, so its tracker pin still matches.
- Every ljos write to a tracker checkout's index now holds one lock,
  `.ljos-commit.lock` at the top of the worktree, kept out of
  `git status` through `info/exclude`.
  A tracker commit holds it from the status read through the logbook
  stamp, the add, the commit and the seat-key pin; sync's commits, the
  push's rebase or merge, and the merge-attributes commit take it too.
  A seat's first key pin is written under it and by rename instead of
  being rewritten in place and staged with no lock, so parallel first
  ballots no longer lose a pin or meet on `index.lock`.
- Every surface reads who stands behind a memory from one stored origin.
  The basis and origin are read without case, so a peer import strips a
  `Person` basis just as the reader honours it.
  Note tags no longer turn the person's record into an unverified note.
  A peer's preference, lesson or note is labelled as a peer's instead of
  an agent's.
- File order no longer decides which key holds a seat in the record.
  `ljos record check` now fails when one seat signs under two unpinned
  keys, whichever file comes first, and the tally counts that seat under
  neither key on the question instead of keeping the first one it read.
- First-run runner refresh no longer keys only on the semantic version.
  Skill and env refresh stamps now key on the bytes this ljos would
  write, so same-version upgrades still refresh stale files ljos wrote
  when shipped content changes.
- Guard-fault handling now has an explicit escape hatch:
  `LJOS_GUARD_FAIL_OPEN=1` restores the legacy allow-with-note behavior.

  By default, guard faults fail closed in runner relays.
  The switch is parsed with the same truthy forms as `POLICYD_REQUIRED`.
- Harness MCP configs name `ljos-mcp` on PATH instead of an absolute
  path from the machine that wrote them, so a file synced onto another
  home still starts.
  `ljos doctor` reports a configured command that is not runnable here.
  `ljos cloud up` puts `~/.local/bin` on PATH before it writes that
  config.
- Held-issue recall on session start and prompts, and the recall
  `ljos_start` returns, now leave working notes out so an agent's own
  note cannot come back as a fact.
- Holder and seat matching no longer read a name with a dangling
  separator as the seat: `ljosbot@`, `ljosbot-` and `ljosbot.` are not
  `ljosbot`, and `@abc` is not `runner`.
- Holder and seat matching now use one folding rule across
  `holder_parts`, `same_holder`, `same_seat`, `claim_holder`, `seat_key`
  and `adopts_holder`.
  Legacy pid tags still fold, including all-digit tags such as
  `inky-10`, while `sand-subagent-*`, `run-*` and `judge-*` names stay
  whole.
  Seat matching now folds case consistently (`GPT-5` and `gpt-5` are one
  seat; `Ridley-CI-A-555001` and `ridley-ci-a-555001` are one seat).
- Hook directory resolution now reads Gemini's `tool_input.dir_path` and
  Qwen's `tool_input.directory` as workdir overrides, matching the
  runner payloads those tools emit.
- In hook-child mode, tracker pin commits now run their ignore check in
  the tracker checkout itself, so an exported parent `GIT_DIR` cannot
  suppress the seat-key pin commit.
- Keep a live claim with the conversation that holds it, including a row
  adopted from a hold record, when two conversations share a seat.
  A tool call before the client identifies itself does not record the
  seat as runner.
- Legacy ballot dating now resolves the specific ballot line inside the
  issue entry before reading git history, so another issue with the same
  voter and choice text no longer changes that issue's legacy status.
- Legacy holders claim as their seat: `inky-n9o` and `disk-saver-t4t` as
  `inky` and `disk-saver`, and `ljos-bot` as `ljosbot`.
  `example-host-sand-sub` is not a seat, so a claim under that name is
  refused and nothing is written.
- Long blocking findings now use the same truncation and normalization
  when matching filed dissent children, so repeated reads do not file
  duplicates.
- MCP `remember` and `prefer` refuse a claim that is not in the person's
  latest prompt and point the agent to `ljos_note` for its own findings.
  Recall, session start and a persona brief now keep those notes out of
  the prompt fact block, and `ljos recall` lists them apart from the
  facts, so an agent's own note no longer returns as a fact.
- On a git tracker a name on the standing list (`disk-saver`, `inky`,
  `ljosbot`) no longer stands by itself.
  The first writer to sign as a listed name the tracker had not pinned
  when slots began now needs a slot like any other seat.
  The list still stands on a tracker that is not a git repository.
- On macOS, `ljos doctor` looks for Claude Desktop's bare `ljos-mcp` on
  launchd's PATH, `/usr/bin:/bin:/usr/sbin:/sbin`, which is what the app
  opened from the Dock or Finder searches.
  It used to look on its own PATH and a login shell's, and call a
  command ready that the app could not start.
- On macOS, `ljos onboard --harness claude-desktop` and `ljos doctor`
  use `~/Library/Application Support/Claude/claude_desktop_config.json`,
  the file Claude Desktop reads there, instead of the Linux path.
  A harness row can name its macOS file with `config_json_macos`.
- On macOS, `ljos onboard --harness claude-desktop` writes this
  install's absolute `ljos-mcp` path unless launchd's PATH,
  `/usr/bin:/bin:/usr/sbin:/sbin`, runs it.
  Claude Desktop opened from the Dock or Finder starts its servers with
  that PATH, so a bare name found only on the shell's PATH did not
  start.
  A harness row marks such an app with `launchd = true`.
- One preference the pack refuses no longer stops the migration.
  The cutoff receipt is written first, a permanent refusal is recorded
  on it as `source.refused`, and that atom is not tried again.
  A pack that did not answer is tried on the next person-side run.
  A v0.32.1 prefer with `CLAUDECODE=1` and no runner ancestor was stored
  with harness, seat and session all `person` and is still promoted.
  Those bytes are not proof the person typed them.
  An atom that arrives with no origin is not a legacy preference.
  The pack stamps `user-declared` when a post leaves origin out.
- Only the tracker's `seats` roster decides whether an MCP server's
  harness id, such as the `LJOS_SEAT=antigravity` that `ljos onboard`
  writes for agy, is a seat of its own or sits as that harness's seat on
  the roster.
  An old `:CLAIMED_BY: antigravity@...` line from before the seat was
  `free-agy` had kept the harness id, so the server's finish of the
  claim the agy hook took under `free-agy` was refused as not held by
  `antigravity`.
  A roster that lists the harness id still keeps it.
  A harness id now sits only as its fixed `free-<command>` seat:
  `antigravity` and `agy` as `free-agy`, `codex` as `free-codex`,
  `claude` as `free-claude`, and so on for each harness ljos knows by
  name.
  It no longer takes a roster's only seat that merely starts or ends
  with the id, so a server with `LJOS_SEAT=claude` no longer finished
  the claims of a `claude-reviewer` seat.
- Prefix wakes now fire only for canonical run-seat slugs and skip the
  bare prefix key itself.
  Webhook envelopes quote the `read` helper safely and include `via`
  when a prefix matched.
  Wake output now names the launcher seat and the matched prefix, and
  `wake --clear` explains when a seat is covered only by a prefix.
- Prompt recall no longer injects `note` memories as facts: hook recall
  and issue recall injected into prompts now leave notes out.
  `ljos recall` still lists notes, but labels them as unverified agent
  notes and includes provenance tags where known.
  The MCP refusal for non-person `remember`/`prefer` text is now neutral
  and no longer tells the model to resave that text through `ljos_note`.
- Prompt recall now recognizes a refused note that was downgraded to
  another kind by the note provenance it still carries, so the downgrade
  can no longer smuggle it back into prompt facts.
- Publishing a deed bag keeps the directory fd from the open of
  `.ljos/deeds` and stages, swaps, and publishes with mkdirat, openat,
  and renameat on that fd, then fsyncs the directory.
  A symlink swapped in for `.ljos` or `.ljos/deeds` after the check is
  not where the bag is written.
  Atom logs are classified and written the same way, and the atoms merge
  driver writes through that fd.
- Reading a state log under `$XDG_STATE_HOME/ljos` still followed a
  symlink the writer refuses, so a link swapped in for a log file, or
  for the `ljos` directory, handed back whatever it pointed at.
  Every read now goes through the same directory-descriptor open the
  writer uses, and a symlinked log or directory is refused rather than
  read through.
  A `$HOME` or XDG base you made a symlink yourself is still followed.
- Reading a state log while a hook appended to it could catch a row cut
  in the middle of a character, and the doctor then reported no bypass
  at all, `ljos jev` an empty judge log, and `ljos accept` no proposals.
  A line an older ljos tore also hid every memory verdict after it.
  The readers of `bypass.jsonl`, `jev-log.jsonl`,
  `memory-reviews.jsonl`, `proposals.jsonl` and `note-queue.jsonl` now
  leave a last line without a newline for the next read and skip a line
  that does not parse.
- Rebinding a sitting onto another issue moves the commit baseline to
  the current HEAD, so commits already made for the previous issue are
  not cited on the new one.
- Removing an extra scope retires atoms previously imported from it, and
  export deletes this machine's stale `<host>+<scope>` logs.
  Readers no longer keep `sync:<host>+<old>` atoms after the scope is
  gone from the tracker.
- Retirement state for a synced host is stored per tracker, not only per
  scope name and host.
  Two tracker checkouts that share a scope name no longer retire each
  other's atoms.
- Rewriting the note queue used a `tmp + rename` through the path, which
  followed a symlink and left the file mode 0644, and the queue lock was
  created the same way.
  Both now go through the `ljos` directory's descriptor: the lock file
  is created mode 0600 without following a link, and a drain writes a
  fresh temp created `O_EXCL` mode 0600, fsyncs it, renames it over the
  queue from the directory, and fsyncs the directory.
  A queue file swapped for a symlink is refused.
- Runner hook relay faults now fail closed.
  If the inner `ljos hook` cannot start, times out, is signaled, or
  exits non-zero without a decision, the relay returns a deny in each
  runner's native deny contract instead of allowing the command.

  The relay also treats an inner-hook "guard is unhealthy" note as a
  guard fault and denies with a reason that names the fault and points
  to `ljos doctor`.
- Running a hooked `ljos vote` line a second time, as a shell loop or a
  pasted line does, is now refused as already cast.
  The call the hook saw stays behind as taken for its ten minutes, so
  the second run binds the session the first run bound, instead of
  casting again as the seat or as the parent session.
- Scope names must be non-empty and use only `[a-z0-9-]`.
  A slash or a plus in a name is refused at load, because both are
  special in the atoms log path.
- Seat and slot signature checks now compare signer keys and pinned keys
  by canonical key fingerprint, so uppercase and lowercase hex encodings
  of the same key are treated as the same key.
- Sending the note queue rewrote it with only the rows that parse, so a
  line cut short and a last line without its newline were deleted.
  Those bytes now move, unchanged, to a dated
  `note-queue.jsonl.<date>.damaged` file beside the queue before the
  rewrite, `ljos note` and `ljos finish` name that file, and a queue
  holding nothing readable is emptied into it.
- Session-end extraction now keeps each sentence from an assistant reply
  as an unverified agent note rather than a lesson, so the agent's own
  prose no longer becomes a fact the hook shows on later prompts.
- Sitting and finish under `LJOS_TRACKER_GIT=commit` no longer reach the
  network for the pack log.
  Sitting used to fetch every tracker remote and then read and post the
  pack, and a pack that did not answer in time printed
  `3: timed out reading response`.
  Finish still commits the sealed log when it changes, and it says the
  log was not pushed, including when the log was unchanged and a tracker
  commit was waiting to be sent.
  `ljos sync` run by hand still pulls and pushes.
- Starting work on the issue a sitting already holds keeps whether that
  ticket was named or filed, and only a rebind to a different issue
  resets those flags.
- Sync and guard-shim tests that spawn git now hold the shared test
  environment lock, so parallel lib tests no longer race on PATH or
  other process-global environment values.
- Sync import no longer reads a tracker log whose file name does not
  give a host name and a scope name.
  A removed scope's log was read by any suffix, so `peer+...jsonl.age`
  named scope `..` and its taken list was written outside the tracker's
  own state directory; such a log is now skipped with a line naming the
  part that was refused.
- Sync import now treats the same words on two tickets as two memories,
  as the pack does.
  A peer's atom on another ticket was skipped as already held, and the
  copy of the ticket the peer dropped was never retired, because import
  and adopt keyed what they held and what they had taken by text alone.
  The taken list now records text and issue; a list written before this
  change is read once through the copies this machine holds, so nothing
  is posted again and what the peer dropped is still retired.
- Taking over a placeholder issue keeps the sitting's failures, asks,
  title and landed commits instead of clearing that row.
- The Codex MCP entry `ljos onboard` writes now forwards
  `CODEX_SESSION_ID` and `CODEX_THREAD_ID` beside `XDG_RUNTIME_DIR`, so
  the server sees the session the prompt hook binds the kept prompt to.
  A Codex entry written before is brought up to date on the next
  `ljos onboard`; variables it already forwards are kept.
- The MCP server answers `tools/list` when the home directory is empty
  and no tracker or seat is set.
  Each listed schema is a JSON Schema object, with the draft identifier
  and schemars-only formats left off, so a strict client can load the
  list.
  A tool call with no seat still returns that error.
- The MCP server now counts the session a call's `_meta` names, as Codex
  sends it under `x-runner-turn-metadata`, among the runner's sessions
  when it checks the bind beside the kept prompt.
  A Codex MCP server, whose environment named no session, refused the
  person's real words.
  With no runner above the server, nothing counts, as before.
- The MCP tool `ljos_guard_check` now accepts an optional `cwd` argument
  and judges commands in that directory, instead of always using the
  server process start directory.
- The `- Voted by SEAT` logbook line ljos adds before a tracker commit
  is now written under the issue file's vissue lock and through a
  temporary file and a rename.
  Rewritten in place, it could drop a ballot another seat wrote at the
  same moment, and a parallel seat's `git add` failed with
  `confused by unstable object source data`.
- The atoms merge driver reads this host's fresh log, and writes git's
  merge result, without following a symlink.
  A tracker that committed this host's log as a link to a file outside
  it had that file copied into the merge result and pushed.
  Resolving a rebase writes the log the same way, and the
  conflict-marker check reads `.ljos` files without following a link.
- The cloud finish test read `accession=` from whatever `deedar` was on
  PATH.
  A released deedar prints `id=` and no such line, so the test panicked
  on a machine that had the release installed.
  The test now builds the deedar commit named in `.github/deedar-pin`,
  the same one CI installs.
- The cloud seat guard allows a ref write only when the destination is
  develop or a branch named in that seat's ljos.toml.
  A force, a delete, a tag, and any destination the line does not show
  are refused.
- The cloud seat guard no longer refuses a push whose destination an
  earlier assignment already names,
  `cd "$(git rev-parse --show-toplevel)"` (or the backtick form) before
  pushing `HEAD`, or `git push --tags` when no local tag is under
  `cursor/`.
  A destination the shell has not expanded is still refused, and the
  refusal names that whole destination.
  `git push --follow-tags` from a `cursor/` checkout is still refused,
  because that push sends the branch.
- The cloud seat guard now refuses `gh pr ready`, `gh pr reopen`, a gh
  alias `gh alias list` expands into one of those or into `gh pr create`
  or `gh pr merge`, and `gh api` calls that create, reopen, ready or
  merge a pull request.
  That is a write to a `.../pulls` or `.../pulls/N/merge` path, or a
  GraphQL mutation named `createPullRequest`, `reopenPullRequest`,
  `markPullRequestReadyForReview`, `mergePullRequest` or
  `enablePullRequestAutoMerge`.
  A GET of a pull request, a GraphQL query, an issue write, and
  `gh pr comment` stay allowed.
  A GraphQL body that is not on the line and cannot be read is refused,
  because it may be one of those mutations.
- The cloud seat guard that `ljos cloud up` installs now reads each
  `git push` and `gh` command's arguments instead of matching the
  command text.
  It refuses a push that names a `cursor/*` destination (`+cursor/x`,
  `refs/tags/cursor/x`, `HEAD:cursor/x`), a bare push or `HEAD` from a
  `cursor/` checkout, `--all`, `--branches` or `--mirror` when a local
  `cursor/` branch would be pushed, and `--tags` or `--mirror` when a
  local `cursor/` tag would be pushed.
  It also refuses `gh pr create`, `gh pr new` and `gh pr merge` with
  `-R` or `--repo` before the verb.
  Pushing a `cursor/` branch onto another branch, a remote URL or option
  value that contains `cursor/`, and gh comment text that mentions
  `pr merge` are no longer refused.
- The cloud-finish import test and CI build the same deedar commit, the
  one named in `.github/deedar-pin`.
  The test was still pinned to an older commit than the branch CI
  clones, so the import check failed.
- The cloud-up test clears an ambient GitHub Actions run id, so the seat
  suffix is the conversation id it sets.
- The destination allowlist now runs in the pre-push hook
  `ljos cloud up` installs.
  Git runs that hook for every push, including one a script, make, or
  another program starts, and passes the remote URL after insteadOf.
  The shell guard refuses the switches and the writes that would skip
  the hook, and `ljos doctor` reports a hook that is missing or was
  replaced.
- The docs workflows grant pages write and the identity token on the
  jobs that publish, and the checkout does not keep credentials.
- The first import of a log that git already stored with a header left
  no local note that the host writes headers, and it left a pinned
  pre-header blob in place.
  History is how a fresh clone knows.
  The note is still the file this checkout writes when it opens a headed
  log.
- The first sync import after taken lists moved under each tracker now
  still retires what a peer dropped.
  A tracker with no taken list of its own reads the one every checkout
  shared by scope name and host, instead of starting from nothing.
- The git shim treats a force push as the hook does.
  A `--force-with-lease` push onto a branch other than `main`, `master`,
  `develop` or a protected branch runs.
  A bare push reads the current branch with
  `git rev-parse --abbrev-ref HEAD` and the upstream from
  `branch.<name>.merge`.
  Any other force push stops with a message that it is the person's to
  approve, in place of the refusal that told the agent to give up.
- The guard and `ljos rules` take a rule's person basis as the person's
  only from a pack that asks for the seat's token.
  From any other listener every rule's reason is labelled an unverified
  agent note, as preferences already were.
- The guard check test keeps the guard on, so a parallel test's
  temporary home cannot allow a refused commit.
- The guard labels the reason of a rule the pack does not record as the
  person's, an agent rule or one with no basis, as an unverified agent
  note.
  Before, a hook denial or ask stated any stored rule's reason as though
  the person had written it.
- The guard no longer switches itself off in a temporary working
  directory, so `cd /tmp && rm -rf ~/proj` is judged.
  Only `LJOS_OFF` or a `HOME` that is a temporary directory switches it
  off, in the hook and in the rm, git and find shims alike, and
  `LJOS_GUARD=on` keeps it on under a temporary `HOME`.
  The session start line says `command guard off` with the reason, as
  `ljos doctor` does.
- The hook now hands `ljos-policyd` the shell line itself, as
  `bash -c LINE`, so it reads the line with its own shell lexer.
  It used to get the line split on spaces, so
  `(cd project; make clean-all)`,
  `cd project && echo $(make clean-all)`, `cd project;make clean-all`
  and a `cd` on one line and `make clean-all` on the next were judged
  where the line started instead of in `project`.
- The hook now sends the full shell line to `ljos-policyd` from one
  resolved start directory, instead of tracking `cd` and `pushd`
  segments itself.
  A `cwd` with a leading `~` now expands against HOME, and an unresolved
  start directory is refused (`cwd-unresolved`) instead of falling back
  to the process directory.
- The hook now takes any string argument of a file tool that resolves
  into the runtime ljos directory as the tool's target, whatever its key
  (`target`, `destination`, `filePath`, `path` beside `text`, a path
  inside a list of changes) and however deep, including arguments Cursor
  passes as a JSON string.
  The seat guard refuses such a call for every tool that does not only
  read; `Read`, `read_text_file`, `search_files` and the like still
  reach the directory.
- The hook sends each full shell line to `ljos-policyd` from the payload
  start directory, and `ljos-policyd` decides where commands on that
  line run.
- The hook starts `ljos-policyd` in the directory each checked command
  argv runs in: the payload cwd plus any workdir override, and for
  chained pipelines after `cd` or `pushd`, the entered directory for
  later segments.
  When that directory is missing or not a directory, `ljos-policyd`
  stays in the hook process directory.
- The hooks, `ljos recall` and a persona brief no longer lose an old
  memory at the pack's cut.
  The pack returned its first twenty, or twelve for a failed command, by
  a score that decays with age, so a pack with enough fresh lookalikes
  never sent the old lesson that answers.
  They now ask the pack to choose by relevance alone.
  A pack too old to do that, or whose relevance cut comes back full, is
  joined by the stored memories that best match, aliases included, so a
  relevant old memory always has a way in.
- The kept prompt is the person's only when it is a whole entry the
  person typed in the runner's record of the latest turn, with spacing
  and Cursor's `<user_query>` wrapper set aside.
  Before, any span of that entry agreed, so a tool call could cut the
  kept prompt down to the one clause it wanted and still pass the record
  check.
- The latest-prompt file is now a guarded path, and a prompt counts only
  when the hook's bind matches its bytes and mtime.
  A shell write to that file is denied, and a file written beside the
  hook does not make a sentence the person's words.
- The mail checks and reader now fail closed.
  A draft must be one text/plain UTF-8 part in 7bit or 8bit with no
  encoded words, tags or entities.
  The approval hash is the message bytes `sendmail -i -t` is given, and
  export refuses Bcc, an invalid Date or Message-ID, a mismatched
  reachbook-hash and any draft the checks refuse.
  `[mail]` is read only from the user's own config files, needs
  `deny_file` with `identity` and an explicit `notmuch_config`. notmuch
  runs have a deadline, attachment hashing a cap, and show leaves out
  spam, refuses symlinked or out-of-root message files, flags hidden
  HTML and withholds what it cannot follow.
  Any cloud marker refuses the tools.
- The message for a skipped guard bypass row echoed the whole command
  onto hook stderr, which several runners show as the deny reason, so a
  secret or an injected newline in the command leaked there.
  The message now names only the log and the error.
- The no-runner onboard test now simulates missing tools with an
  injected command lookup instead of mutating process PATH, so parallel
  lib tests cannot hide git from sync tests.
- The npm push check no longer depends on one machine's node path.
  A CI job has no npm, so the test uses the installed npm when there is
  one and otherwise a script that runs the package.json recipe.
- The pack will not raise `source.basis` on an update, so an old
  preference cannot be stamped `person` in place.
  A person-side run closes that atom and writes a new one born with
  basis `person`.
  The closed atom keeps the basis it had.
  The cutoff notes the write before the close, and the next run finishes
  it.
  A runner still does neither.
- The persona brief keeps its heading saying the tracker recall may
  carry unverified logbook notes above the fenced tracker text.
- The pre-push hook exited successfully when LJOS_HOOK_KEY was set,
  before it read the allowlist.
  That variable was only there so a test could call the URL normaliser,
  and it shipped in the installed hook.
  The normaliser test builds its own script from the functions above the
  gate.
  The installed hook has no off switch.
- The pre-push hook took its allowlist from HOME or XDG_CONFIG_HOME, and
  it ran readlink and tr from PATH.
  A push could point those at another allowlist, or at programs that hid
  the real path, and the hook then allowed the push.

  The hook now resolves the allowlist from its own path, takes the tilde
  root from the passwd entry, and calls those programs by absolute path
  with PATH fixed to /usr/bin:/bin.
- The prompt `ljos panel ISSUE --cloud` writes no longer says the ballot
  counts only under its slot; it says the slot line is recorded for the
  launcher to sign.
  `ljos panel --cloud` refuses `--designers`, which it used to take and
  ignore.
  `ljos panel --cloud` refuses two personas whose names make the same
  seat, naming both, before it writes any file.
- The prompt `ljos panel ISSUE --cloud` writes tells the seat to load
  `~/.config/ljos/env` and cast its ballot `--as "$LJOS_SEAT"`, so the
  seat `cloud up` wrote signs it and the launcher's slot names it.
  It used to say to cast `--as` the persona and that the seat signed
  that ballot; the persona's own key signed it, and the push gate left
  it out before reading any slot.
- The prompt and failure hooks no longer lose an old memory before they
  test it.
  The pack cuts its list by a score that decays with age, and the hooks
  read only its first ten, in that order.
  They now ask for a wider list, and what passes is read by how well it
  matches, with the pack's score only breaking a tie.
- The prompt hook drops the kept prompt on every prompt before it keeps
  the new one, so a prompt it skips, such as a pasted block, or does not
  take as the person's no longer leaves the previous turn's words in
  place for up to an hour to be quoted as the person's.
- The prompt hook hands over the memory that covers the prompt, not the
  freshest of the ones that share a word with it.
  Every memory that named the prompt's subject scored the same, so on a
  pack with no encoder one rare word and then the age-decayed fused
  score picked among them: "the registry rejected my token" got three
  fresh lookalikes and never the January lesson on the expired CI
  secret.
  The match is now graded by how much of the prompt a memory covers, and
  when the cross-encoder ran, its order stands.
  Age only breaks an exact tie.
- The prompt hook no longer drops the lesson that covers the prompt
  because one of the pack's ballots left it out.
  Where many lessons tie on the words the pack scores, which of them a
  ballot keeps at its cut is arbitrary, so the January lesson on the
  expired CI secret came back on one ballot of two behind fresh
  lookalikes, and the prompt got three of those instead.
  A memory still has to name the prompt's subject and match it at least
  0.6 as well as the best one, so a line that shares one rare word with
  the prompt stays out.
- The prompt hook now records every id the runner's payload names its
  conversation by (`conversation_id`, `session_id`, `sessionId`,
  `thread_id`) in the bind beside the kept prompt, and the check accepts
  the bind when any of them is a session the runner gave the checking
  process.
  Under Cursor, whose payload carries a `session_id` beside the
  `conversation_id` its shell is stamped with as
  `CURSOR_CONVERSATION_ID`, the person's real words were refused.
  Cursor's hook session is now its `conversation_id`.
- The push allowlist keyed a repository by dropping everything before
  the first `@`.
  A path that contained `@` then matched the seat, and the push was
  allowed.
  The key now keeps that path: userinfo is only the last `@` in the part
  before the first slash.
- The push gate now decides a cite on the ballots `ljos consensus`
  counts.
  A second ballot from the same session no longer lets the cite stand
  when consensus would refuse it.
- The push gate now reads `LJOS_CITE`: a push that carries a cite which
  does not stand is denied, with the reason the cite check gives.
  Before, nothing on the push path called the cite check, so a cited
  push ran whatever the issue's ballots said, and the claims that the
  push gate counts the same ballots as `ljos consensus` described no
  check.
- The push gate reads the tracker's seat pins strictly.
  A second line for a seat in `.ljos-seat-keys` no longer re-pins it to
  the new key; the gate refuses the pin file and names the seat.
- The push gate refuses a pin file that no longer holds a pin the
  tracker committed.
  Changing a seat's key in place no longer re-pins it, and removing a
  seat's pin no longer drops its ballot from the count.
- The ready line of `ljos doctor` names only the parts whose rows are
  `ok`: memory, tracker, command guard.
  Before, it said `memory, tracker and command guard work` while the
  optional tracker row failed, as it does when `vissue identity` exits 1
  outside a tracker.
  The short doctor, and a sitting's short report, now print that tracker
  row under the line, with its fix.
  Other optional rows that are off, such as the encoder, stay behind
  `ljos doctor --all`.
- The record tally and seat pins keep a run's and a judge's id whole, as
  `record-v1.md` says.
  `judge-gpt-oss-120b` and `judge-gpt-oss-20b`, `run-pr-1234` and
  `run-pr-5678`, or `judge-grok-4` and `grok-4` are no longer one seat,
  and a seat row such as `inky` no longer holds `run-inky` or
  `judge-inky`.
- The relay no longer denies a tool call because its answer contains the
  unhealthy-guard sentence.
  That match missed the sentence once a push warning or a preference was
  joined to it.
  A real fault is already a deny from the check.
  An allow that carries the sentence stays that allow.
- The runner relay now treats Windsurf, Factory, Qwen and Crush as
  exit-code gates: a deny exits 2 and writes the reason to stderr, so
  their command guards block refused commands reliably.
- The same sentence noted on another ticket is stored as its own memory,
  and `ljos note` prints that memory's id.
  A pack that answers with the memory already held for a different
  ticket is given the note again under this ticket's set, which keeps
  the two apart.
  `ljos recall` on each ticket finds the note that was written on it.
- The seat guard no longer refuses a command for naming `latest-prompt`
  or `latest-prompt.bind` by itself unless the command writes the files
  it is given: a redirection, `mv`, `rm`, `ln`, `cp`, `install`,
  `rsync`, `tee`, `dd`, `touch`, `sed -i`, an editor, a shell or
  interpreter running a script, or a `find` that deletes or runs a
  command.
  `git grep latest-prompt`, `git log -S latest-prompt`,
  `echo latest-prompt`, `find . -name latest-prompt`,
  `test -f latest-prompt` and `cargo test latest-prompt` are allowed.
  A path that resolves into the runtime ljos directory is still refused
  to any command but a reader.
- The seat guard now also denies a tool call that renames, removes or
  links the runtime ljos directory, writes `latest-prompt` or its bind
  by a relative name or a glob, or writes one through an MCP file tool
  that names its target `path`.
- The seat guard now denies a tool call that assigns or exports a runner
  session variable (`LJOS_HARNESS_SESSION`, `CURSOR_*SESSION*`, or any
  `*_SESSION_ID`, `*_THREAD_ID` or `*_CONVERSATION_ID`) before it runs
  `ljos` or `ljos-mcp`, as a prefix, through `env`, `export` or
  `declare`, on an earlier line or inside `sh -c`.
- The seat guard now judges a write to the kept prompt by the path a
  word resolves to, not by how it is spelled.
  Variables with defaults, `$UID` and `~` are expanded, `.`, `..` and
  repeated slashes are taken out, a relative word is read from the
  directory the line has `cd`'d to, and the symlinks of the part that
  exists are followed, before the word is compared with the runtime ljos
  directory.
  A glob that could match the directory or a file in it counts, and so
  does moving, removing or linking a directory above it.
- The seat guard now refuses `ljos prefer`, `ljos remember` and
  `ljos accept` run through `ssh`, including `ssh localhost`. ljos
  started that way is not under the runner, so it took the words as the
  person's and skipped the check against the latest prompt;
  `ssh localhost ljos prefer --user --promote` could promote a lesson
  the person never said.
- The seat guard now treats interpreter code as a write to the kept
  prompt when the code names it.
  Inline programs given to `python -c`, `perl -e`, `node -e`, `ruby -e`
  or `awk`, and scripts fed on standard input or by heredoc to an
  interpreter, a shell, `git apply` or `patch`, are refused when they
  mention the runtime ljos directory, its environment spelling, or the
  files kept there.
- The seat guard refused writes to Claude, Codex and agy's hook files,
  and let an agent rewrite Cursor's and the relay runners'.
  Those files are the seat's law too.
  A guarded agent cannot overwrite them.
  Reading one still runs.
- The session a kept prompt's bind must name now comes from the process
  the runner started, read from that process's environment on Linux and
  macOS, and no longer from the asking `ljos`'s own.
  `LJOS_HARNESS_SESSION=forged ljos prefer --user ...` no longer picks
  the session of a forged bind, and with no runner above the process
  nothing counts as the person's words.
- The session an MCP call's `_meta` names no longer counts as the
  runner's when ljos checks whose prompt the kept one is.
  Only the environment the runner gave the process above, or the very
  runner process that spawned the prompt hook, which the bind beside the
  kept prompt now records, says a prompt is this conversation's.
  A `_meta` session only narrows the check: one that differs from the
  runner's, or from the bind's when the runner gave none, is refused for
  the verbs that store the person's words.
  A Codex MCP server, whose environment names no session, still takes
  the person's real words, because Codex itself spawned both the hook
  and the server.
- The stale-memory test reads recall counts from its own state
  directory, so a parallel test's recall of the same atom cannot hide a
  never-recalled row.
- The state logs refused a symlink only at the file itself, so a symlink
  put in place of the `ljos` directory under
  `$XDG_STATE_HOME`, `$XDG_DATA_HOME` or the runtime directory took
  every row somewhere else.
  That directory is now opened without following a link and the log is
  opened from it.
  A `$HOME` or XDG base you made a symlink yourself is still followed.
- The user-rule preface no longer states a rule promoted from a lesson
  the pack stored as agent-derived; a promote records the lesson's
  stored origin so a seat whose pack does not hold the lesson decides
  the same way.
- Tracker recall, the brief and the timeline fence tracker text with a
  nonce that is fresh on each call, and quote every line inside it.
  A logbook note that writes the closer, or a rule after it, now stays
  inside the fence.
- Tracker writes (`note`, `claim`, `sitting`, `finish`, `release`,
  `complete`, `file`, `options`, `deed --add/--remove`, and the matching
  MCP tools) refuse a seat nobody named, as ballots already did: a seat
  taken only from the program above the shell, or from the login user
  under a runner, is refused with a line naming `LJOS_SEAT` and the
  seats file.
  When `seats.toml` lists seats, a write from a seat it does not list is
  refused; with no seats file, writes go on as before.
  `ljos doctor` gains a `seat source` row that warns, without failing,
  when the seat is derived.
- User-rule sync refuses a symlinked `.ljos/user-rules` in the tracker
  or `sync/user-rules` in the state directory.
  Rules are no longer merged from, or sealed into, the directory a link
  points at.
- Wake writes now preserve an existing `wake.toml` mode on atomic
  rewrites and create new `wake.toml` files as mode 0600, so wake key
  variable names stay private by default.
- When VISSUE_ROOT is not a git checkout, seat signature refusals now
  include a one-time note that pre-signing ballots cannot be dated and
  are therefore reported as unsigned.
- When an agy hook payload omits top-level `cwd`, the guard now reads
  `toolCall.args.Cwd` before falling back to `workspacePaths`, so checks
  run in the tool call directory that agy reported.
- When nothing but the seat names a ballot's session, `ljos vote` says
  the session is unverified and that every run of that seat is one
  session.
  The tally marks those ballots unverified.
- Windows curl also loads `.curlrc` or `_curlrc` from `USERPROFILE`,
  `APPDATA`, and `USERPROFILE\Application Data`, and the guard did not
  read those files.
  They are judged now in curl's order, the Windows variables wherever
  they are set.
- With the pack down, the push cite line `ljos consensus` and the MCP
  consensus tool print now says the roster is not readable and that the
  cite does not stand, the same answer the push gate gives.
  Before, they read the roster as empty and counted every persona ballot
  as a seat's.
  A seat whose pack is off on purpose (`PACKSET_URL=off`) has an empty
  roster at the push gate too, as it already had in `ljos consensus`.
- `cloud up` now retires env-owned wakes before writing the cloud age
  identity, so a bad `LJOS_CLOUD_AGE_SECRET` cannot leave a stale wake
  URL that still sees a rotated wake bearer key.
- `cloud up` now retires stale env-owned wakes when the matching
  `LJOS_WAKE_<SEAT>_URL` variable is gone, collides with another
  variable, or names a refused URL.
  Wake writes now refuse to overwrite a malformed `wake.toml`, so a
  parse error aborts the write and leaves the file untouched.
  Wake webhook posts now refuse redirects, and wake file updates now use
  an exclusive lock plus temp-file-and-rename writes to prevent torn
  reads and lost concurrent updates.
  Entries without `source` remain treated as hand-set wake entries.
  This is intentional for entries written by the unreleased 2a30af8
  behavior.
- `curl -G` turned every body into a read, so `-G -T` and `-G -F` still
  uploaded and passed.
  A curlrc or wgetrc could set the method, and writing those files was
  allowed.
  `wget -e method=DELETE` was a read.

  An upload stays a write beside `-G`.
  A client config is a write when the command carries a token, because
  the file can hide the method.
  Writing the config file is refused.
- `curl -LO`, `-fsSLO`, `-JLO`, `-C - -O`, `-i`, and `-4` were refused,
  and so were `--write-out`, `--retry-all-errors`, `gh run download`,
  `gh label list`, `gh cache list`, and a GraphQL query.
  Those are reads this seat runs.

  A short or long flag that only names a read stays allowed.
  A GraphQL operation is a read when it is not a mutation.
- `curl -X PUT https://ghcr.io/...` was allowed.
  The host check only named github.com, and ghcr.io accepts the same
  token.

  ghcr.io, githubusercontent.com, and pkg.github.com are GitHub hosts.
  A write to one of them is refused like a write to api.github.com.
- `gh api` treated `-fbase=main`, `-Ftitle=@file`, and `-if title=x` as
  flags it did not know.
  No field was recorded, so the call looked like a GET and a merge, a
  ref create, or a mutation passed.

  A short flag with its value attached is the same field as
  `-f base=main`.
  Any field is a write unless the method is GET or HEAD, or the call is
  a GraphQL query.
- `git replace` and a grafts file rewrite commit parents without making
  the checkout shallow or dropping an object.
  Pin order followed that rewritten parent list, so a pin removed before
  slots could still stand.
  History reads that decide pin order ignore replace refs and grafts.
  A checkout that has `refs/replace` or a grafts file is refused, and
  the refusal names which one.
- `git send-pack` does not run the pre-push hook, and the shell guard
  only checked its ref names.
  `develop` on another repository was allowed, and the push landed
  there.

  A send-pack written on the line is checked against the repository
  allowlist.
  A name git cannot resolve is refused.
  An ordinary `git push` is still left to the hook.
- `install.sh` puts its bin directory on PATH for the shells opened
  after it.
  When that directory is not on PATH, it adds
  `export PATH="$HOME/.local/bin:$PATH"` to `~/.profile` and
  `~/.bashrc`, and to `~/.zshrc` when there is one, under a marker
  comment that keeps a later install from adding it again.
  `--no-modify-path` leaves those files alone.
  Before, it printed a note and wrote nothing, so the next command after
  the install did not find `ljos`.
- `ljos claim` commits and pushes the issue the way a note does, so the
  claim reaches the other hosts before the next note.
  A `STARTED` claim stays taken when this machine's hold for that issue
  names a program that is still running, and goes back to `TODO` once
  that program is gone and the lease has passed.
  The hold names the nearest program above the command, so a short-lived
  runner is not kept alive by the daemon above it.
- `ljos cloud up` inserts the PATH export before Ubuntu's multi-line
  `case $-` guard in `~/.bashrc`, so a non-interactive shell that
  sources that file still finds `ljos-mcp`.
- `ljos cloud up` inserts the PATH export before an interactive guard
  written as `if [ -z "$PS1" ]; then`, `return` and `fi` on separate
  lines.
  A non-interactive shell that sources `~/.bashrc` used to return before
  the export and not find `ljos-mcp`.
- `ljos cloud up` no longer changes a scope cloud identity reached
  through a parent symlink.
  The mode and the bytes stay where they are.
- `ljos cloud up` no longer treats a directory named `packset-embed` as
  an installed encoder.
  The install check requires a regular file with the executable bit.
- `ljos cloud up` now creates the temp file for
  `~/.config/ljos/cloud.age` new, with mode 0600 and without following a
  link, and refuses a symlink at `cloud.age`, so a file or link planted
  beside it never receives the identity.
  `ljos sync` tries the `cloud.age` identity only on files sealed to
  scope `cloud`, so a VM never opens another scope's memory with it.
- `ljos cloud up` now writes a machine-local cloud guard rule file that
  denies `git push` to `cursor/*` refs and blocks `gh pr create` and
  `gh pr merge`; `ljos doctor` reports whether that guard file is
  present.
- `ljos cloud up` puts `LJOS_BIN_DIR` first on PATH.
  A stale `ljos-mcp` earlier on PATH used to stay the one a bare command
  ran, while cloud up reported the new install.
  The MCP config names the absolute path of this install when that
  earlier copy would have won.
- `ljos cloud up` recorded whichever repository it was run in.
  A second run from another clone rewrote the allowlist, and a push of
  develop then landed there.
  Doctor still reported ok.

  The first repository stays recorded.
  A later `cloud up` leaves it in place, and the shell guard refuses
  `--repoint`.
- `ljos cloud up` replaced an existing `core.hooksPath`.
  The identity hook booked there stopped running, and the guard then
  refused putting it back.
  The same rule refused a local hooksPath on a throwaway repository, so
  the bookkeeping fixture could not run.

  When a hooks directory is already booked, `cloud up` chains a pre-push
  that runs the previous hook and then the seat hook.
  The booked path stays.
  A throwaway repository can still set its own.
- `ljos cloud up` tags this machine's memory and lessons `scope:cloud`.
  They are sealed into the cloud log, and a box machine's unscoped
  memory stays on the primary scope.
  `cloud up` does not set `default_scope`.
- `ljos cloud up` writes the absolute `ljos-mcp` path unless PATH
  already runs this install when it starts.
  It used to write the bare name whenever the install directory was
  missing from PATH, or listed with a trailing slash or through a
  symlink, so a client that did not read the edited profile ran a stale
  copy or none.
- `ljos doctor` counted a `note-queue.jsonl.*.damaged` name in the state
  dir by looking through it when it was a symlink, so a link to a file
  outside the state dir showed as bytes a send had set aside.
  A damaged name that is a link, dangling or not, is now left out of the
  note queue row without following it or opening its target.
- `ljos doctor` leaves `$HOME` and `~/` as written in an OpenCode
  command.
  OpenCode expands `{env:HOME}` only, so a `$HOME/...` path that will
  not run was reported ready, and a working `{env:HOME}/...` path was
  reported missing.
- `ljos doctor` listed the note queue's damaged files by path, so a
  state dir swapped for a symlink could show files from outside it; the
  listing now goes through the state dir descriptor and a linked dir
  lists nothing.
  Emptying a note queue that is a dangling symlink is now refused
  instead of reported as done.
  A tracker deepen whose fetch failed, or whose shallow or
  missing-object state git could not report, no longer counts as
  complete history, and a failed fetch is tried again on the next check.
- `ljos doctor` names `ljos sync --adopt-legacy HOST` once for each host
  whose log still has no scope header.
  A develop reader already refused those logs; the row is how a seat
  sees the command, and the seat still counts as up.
- `ljos doctor` now gives a concrete repair command for an unresponsive
  `ljos-policyd` in the `policy` row, not only for a missing binary.

  The policy health check still fails both cases, and tests now cover
  missing and unresponsive binaries with the expected fix guidance.
- `ljos doctor` opened each log through the import path, which records
  that a host writes headers, and it still named a scope that had been
  removed.
  Looking is not recording, and a scope that is no longer configured is
  left out.
- `ljos doctor` passed over a note-queue row cut short but ended with a
  newline, so a queue holding only such a row read "empty" and one
  holding a note besides read as whole.
  Such a row now makes the note queue a `no` row that says how many rows
  are not a note and that `ljos finish` or the next session start moves
  them to a dated `.damaged` file.
  The guard bypass row says "the log is damaged" beside the rows it
  could not read.
- `ljos doctor` printed `ljos sync --adopt-legacy HOST` for every
  headerless file, including a name with a shell metacharacter and a
  host `-h`, which clap reads as help.
  The hint now uses the same name, duplicate, and scope checks as
  import, and the host is bound with `--adopt-legacy=HOST`.
- `ljos doctor` printed a damaged guard bypass log as an `ok` row, so
  the short doctor left it out.
  A bypass log with an unfinished last row that has sat, a row that
  cannot be read, or a fifo, socket, directory or symlink in its place
  is now a `warn` row the short doctor shows.
  The exit stays 0: the guard still judges every command.
- `ljos doctor` read the whole guard bypass log and note queue into
  memory whatever their size, so a runaway or swapped-in file held it
  for as long as the read took.
  Doctor now reads at most 32 MiB of either, and a log past that is a
  damaged row that gives its size and says it was not read.
- `ljos doctor` reads `env.PATH` from the ljos server's own table.
  `NODE_PATH`, `LD_LIBRARY_PATH`, and another server's `PATH` no longer
  fail a working config.
  JSON `env.PATH` expands `${env:PATH}` and `$PATH`.
- `ljos doctor` reads an MCP entry's `env.PATH` with the client's own
  syntax: `${env:PATH}` for Cursor, `${PATH}` for Claude Code, and
  `${PATH}` or `${env:PATH}` in a hermes YAML entry.
  It used to take
  `$PATH` as expanded in Cursor's file, where Cursor passes it as text, and to miss `${PATH}`
  in Claude Code's and hermes' files.
- `ljos doctor` reads home variables in `~/.cursor/mcp.json` as Cursor
  does (`${env:HOME}`, `${userHome}`) and in `~/.claude.json` as Claude
  Code does (`${HOME}`, `${HOME:-default}`).
  It used to call `$HOME` or `~/` in either file ready, though neither
  client expands them.
- `ljos doctor` said "ljos is ready" and exited 0 over a damaged note
  queue, and over a damaged guard bypass log.
  A damaged note queue now fails doctor: the summary says "ljos is not
  ready: the note queue is damaged" and the exit is 1.
  A damaged bypass log keeps its `warn` and exit 0, and the summary says
  "ljos runs, but the guard bypass log is damaged".
  An empty or missing log of either is whole.
- `ljos doctor` says `ljos cloud up` on a cloud VM, a codespace, or CI,
  and `ljos onboard` in a desktop Cursor terminal.
  `CURSOR_AGENT=1` alone is that terminal.
  CI is the documented value: `GITHUB_ACTIONS=true`, `GITLAB_CI=true`,
  `CI=true`, `BUILDKITE=true`, `TF_BUILD=True`, `CIRCLECI=true`, or a
  set `JENKINS_URL`.
  `false` does not count.
  A CI job still does not download `packset-embed`.
- `ljos doctor` sent the note queue before it reported on it, and a send
  rewrites the queue with only the rows that parse, so a last row still
  missing its newline, one touched a moment before or dated ahead of the
  clock, was deleted.
  The send also waited on the queue lock with no end, so a lock another
  process held hung doctor.
  Doctor, and the MCP doctor tool, now only read and count the queue;
  the next note or finish that reaches the pack, or a session start,
  sends it.
- `ljos doctor` tells a desktop Cursor install to run
  `ljos onboard --harness cursor`.
  It says `ljos cloud up` only on a cloud VM, a codespace, or CI.
- `ljos doctor` took a state log whose last row lacks its newline for
  one still being written whenever the file was dated ahead of the
  clock, so a touched or clock-skewed log never showed as damaged.
  A last row dated more than 5 seconds ahead of the clock is now damaged
  at once, and the row says it is dated ahead of the clock.
- `ljos doctor` tries the note-queue lock once instead of waiting on it,
  and when another process holds it the note queue row is a `warn` that
  says the queue is busy and names the lock, so a stuck holder shows in
  the short doctor rather than hanging it.
- `ljos doctor` used to wait forever on a habitat that never exited, and
  a policyd whose `version` answered while `check` hung looked healthy.
  A capture now stops at three minutes.
  The policy row runs `check` as well, and a hang there is unresponsive.

  A `POLICYD_BIN` that names a missing file says so, instead of
  suggesting a cargo install.
  `LJOS_GUARD_FAIL_OPEN=1` is its own row, and an allow it chooses is
  written to the bypass log.
- `ljos doctor` warns about a stale runner env ljos wrote and does not
  fail the command for it.
  `ljos doctor --fix` refreshes that file.
- `ljos doctor` warns when an MCP config names an absolute `ljos-mcp`
  that exists but is not this install.
  A stale copy left in another directory used to pass as ready, though
  it was the binary the client started.
- `ljos hook` and `prefer --user` count a runner as installed only below
  a real install root: `~/.local/bin`, `~/.cargo/bin` or `~/.npm-global`
  of the passwd home rather than `$HOME`, a system `bin`, npm's global
  `node_modules`, an app directory of the runner's name under
  `~/.local/share` or `/usr/share`, or a `/nix/store` entry.
  The path is compared after every link resolves, so a copy in
  `/tmp/.local/bin`, a project's `node_modules/.bin`, a `.local` a tool
  call made elsewhere, a link from `~/.local/bin` into `/tmp`, or a file
  another user could rewrite is not the runner.
- `ljos hook` and `prefer --user` trust a group-writable runner file
  only when the person's primary group bears their name and holds no one
  else, count a `/nix/store` entry only when Nix alone can change it,
  judge the directory each install root sits in, and read every
  directory down to the file through descriptors that do not follow a
  link, so the file judged is the one the process runs.
- `ljos hook` keeps a prompt as the person's only when the parent is an
  installed runner, older than the tool call the guard recorded, or that
  same runner.
  A copy named like a runner, and one started after the tool call in its
  cgroup or session, keeps nothing after `setsid`, `env -i`, `nohup`, a
  double fork or a reparent.
  `prefer --user` under that copy keeps nothing either.
  An unreadable session, cgroup or record keeps nothing.
- `ljos hook` keeps a prompt as the person's, and grants, saves or
  corrects from it, only when the runner itself spawned the hook: its
  parent must be Claude Code, Codex, Cursor or another runner as read
  from the file the kernel runs it from, with nothing between them but
  the `sh -c` that runs the configured hook command, and that runner
  must not run inside another runner's tool call.
  Otherwise the hook says why on stderr and keeps nothing.
  The seat guard now refuses a tool call that runs `ljos hook`,
  directly, through the plugin launcher or over ssh, since it writes the
  person's words.
- `ljos hook` now denies a shell command whose directory does not
  resolve as `cwd-unresolved`: a workdir or session `cwd` that is
  missing, a symlink loop, or a directory it cannot enter.
  It used to judge the command in the session directory, or its own,
  where the command does not run, and allow what it would allow there.
  `LJOS_GUARD_FAIL_OPEN=1` keeps that fallback, and a prompt is never
  denied for its directory.
  `ljos_guard_check` now refuses a `cwd` it cannot enter too.
- `ljos inbox --sync COMMIT` checks the commit against the fetched
  remote refs, so a commit made on this machine and never pushed is
  named as not on the remote and is not fast-forwarded to.
  It fetches again until the remote has the commit, for up to 30 seconds
  (`LJOS_INBOX_SYNC_WAIT`), so a push that lands just after the wake is
  still read.
- `ljos inbox` exits non-zero when a writer that reports no version
  refuses kind `message`, and the error names packset 0.13.0.
  An empty message is a tool dump on every packset and is refused before
  the kind, so that probe could not tell a pack that keeps mail from one
  that does not, and the inbox printed nothing unread.
  The probe is a message with a level the pack does not keep, so a
  refusal of the kind is an error and a refusal of the level means the
  pack keeps mail, and neither answer is stored.
  The reference and the howto describe the receipt `ljos hook --prompt`
  writes: at most eight messages, interrupts first, with the rest left
  unread, text lines `read`, `by`, `at` and `msg`, printed to the sender
  once.
  A shell writes that receipt before the hook exits.
  Cursor writes it when the note is delivered, on `postToolUse` or on
  `Stop` when the turn ran no tool.
- `ljos island` against a running pack labels an agent's claims by their
  stored origin again; the island row carries no origin of its own, and
  it had been read as the person's.
- `ljos memories review --edit` and `--merge` are refused under a
  runner.
  The replacement keeps the origin and the basis the memory already had,
  so a user-declared preference with no basis is not stamped `person` by
  the edit.
  An edit of a memory that already carries a basis keeps that basis.
- `ljos onboard --harness goose` rewrites only the `ljos:` extension's
  own `cmd`.
  A sibling extension listed after an `ljos:` entry with no `cmd` used
  to have its `ljos-mcp` path replaced, because the YAML entry was read
  as the next 24 lines.
- `ljos onboard --harness hermes` rewrites only the `ljos` command.
  A sibling server such as `ljos-dev` on the line above the marker keeps
  its own command.
- `ljos onboard --harness json` says on stderr why the command is an
  absolute path.
  Stdout stays the JSON entry alone, so it still parses.
  A PATH that does not resolve `ljos-mcp` used to print the path with no
  reason.
- `ljos onboard --harness opencode` writes the server at
  `mcp.servers.ljos` with `codemode` false, so opencode lists
  `ljos_ljos_recall` and `ljos_ljos_note` on the native tool list.
  With Code Mode left on, those names were missing and note and recall
  failed on every model.
- `ljos onboard` replaces a bare `ljos-mcp` that PATH resolves to
  another binary, or to nothing, with this install's path.
  `ljos doctor` used to warn about it and advise onboard, which left the
  config alone, so doctor warned again.
- `ljos onboard` replaces an absolute `ljos-mcp` in a harness config
  that exists but is another binary, the same way it replaces one that
  is missing.
  A stale copy in another directory used to be kept, and the config was
  left byte for byte as it was.
- `ljos panel --cloud` refuses two personas that boot as one seat, not
  only two whose names slug alike: `inky` and `inky-n9o`, `inky` and
  `inky@n9o`, and `ljos-bot` and `ljosbot` each name one seat, with no
  run id or with a short one that strips back off.
  `eessi` and `eessi-bot` stay two seats.
- `ljos prefer --review` prints the date, the seat and the source of
  each held preference or lesson, so one written a minute ago is not
  mistaken for an old one.
  The date is the pack's server time, or `source.at` when that is all
  the writer stored, and the seat falls back to the harness and then to
  a `seat:` entity.
  `ljos doctor` still exits 0 while those items are waiting.
- `ljos prefer --user --promote` under a runner, and MCP `ljos_prefer`
  with `user` and `promote`, now refuse a lesson whose text is not in
  the person's latest prompt, the same check `prefer --user` makes of
  the words.
- `ljos prefer --user` under a runner, and MCP `ljos_prefer` with `user`
  set, now refuse text that is not in the person's latest prompt.
  A user rule reaches every prompt and every seat, so a planted sentence
  is not stored.
- `ljos prefer` under a runner now stores only words from the person's
  latest prompt as theirs.
  Any other sentence is agent-derived, so a planted preference is not
  user-declared.
- `ljos prefer`, `ljos remember` and the lesson `ljos finish` keeps are
  the person's only when the person is at the terminal, by the same
  check `ljos rule` now makes.
  From a pipe, or below a parent named like a session, a preference is
  stored `agent-derived` and a remember is an unreviewed note.
- `ljos recall` lists what bears on an issue, not only what is newest.
  Past twenty of an issue's own memories it kept the newest, and of the
  related search it kept the first five the pack ranked, by a score that
  decays with age.
  It now asks for four times as many related hits and keeps the ones
  that best match the issue's id and title, with recency only breaking a
  tie.
  The count of what it left out now says "more" rather than "older".
- `ljos record check` again holds a voter id pin row to its seat.
  Beside `inky <key1>`, a row such as `mallory/inky <key9>` no longer
  lets a second key vote as seat `inky`; rows that pin one seat must pin
  one key, however they are spelled.
- `ljos record check` and ballot signature checks now refuse small-order
  ed25519 keys, which used to verify any message.
  An entry signed with the identity point as its key no longer passes,
  whatever its stance.
- `ljos record check` and entry signing now refuse voter ids whose part
  after `/` is not already that seat's slug, so `alpha/Seat-a` cannot be
  counted beside `alpha/seat-a` under one pinned key.
- `ljos record check` now accepts only exact lowercase ballot stances:
  `accept`, `reject`, or `withdrawn`.
  Variant spellings with spaces, Unicode invisibles, or capitals are
  refused.
- `ljos record check` now applies seat pins by key fingerprint, so
  hex-case differences and small-order-part variants of the same key are
  treated as the same signer.
  An explicit voter-id pin row now takes precedence over a conflicting
  seat row, while seat rows still reject a second key on that seat.
  Seat rows now cover run/judge aliases of a seat (`run-inky`,
  `judge-inky`) and keep true run/model forms on their own rows.

  Tally is now per question and key-based: one signing key is one voter
  on that question.
  A seat that appears under a second key on the same question keeps the
  first key's ballot and refuses the later key on that seat.
  Same-hour ambiguity drops only that voter's ballots on that question,
  so unrelated questions and voters still count.
  `replaces` now follows the effective voter identity (signing key), not
  the raw voter-id string.
- `ljos record check` now counts each signing key once per question,
  whatever voter ids it signs under.
  The latest hour still wins, and two unreplaced ballots under one key
  in one hour are an error.
  Keys that differ only in hex case or in a small-order part count as
  one key, since one secret signs under all of them.
  A voter id now has one written form: the identity is its slug, and the
  seat drops a holder `@TAG` or an old pid suffix and maps an old seat
  name, so `alpha/inky-39u` is `alpha/inky` and `alpha/ljos-bot` is
  `alpha/ljosbot`.
  A run and a judge keep their ids whole.
  Signing and checking refuse any other spelling and name the form to
  sign under; a stored entry in another spelling has to be signed again.
  Bare pin rows such as `inky@39u`, `inky-n9o`, `ljos-bot` and
  `judge:model-1.5` now hold record voters of the seat they read as.
- `ljos record check` now cross-checks `<identity>/<seat>` voters
  against any existing `<seat> <key>` tracker pin, so record entries
  cannot diverge from the seat key already pinned by `ljos vote`.
- `ljos record check` now fails closed on the tracker pin file:
  unreadable pin files and duplicate voter rows are hard errors, and pin
  mismatches report whether the source was the pin file path or
  first-seen pins in that check.
- `ljos record check` now fails when the tracker pin file is a symlink
  to a missing path, instead of reading it as no pin file and falling
  back to first-seen pins.
- `ljos record check` now folds a voter's seat with the seat slug before
  the tracker seat pin lookup.
  `alpha/Seat-a`, `alpha/SEAT-A`, `alpha/seat_a` and `alpha/seat.a` are
  all held to the `seat-a` pin, so a second key can no longer vote
  beside it under another spelling.
- `ljos record check` now holds a `run-*` voter suffix to the tracker
  pin file row of that name, when there is one, instead of skipping the
  seat cross-check for every run.
- `ljos record check` now refuses a pin file that pins one seat to two
  keys under two of its names, such as `inky` and `inky@39u`.
  The tally now counts a seat once on a question whatever identities and
  keys it signs under, as it already counted a key once whatever voter
  ids it signs under, so `alpha/inky` and `beta/inky` are one vote.
  A last part of digits alone is no longer read as an old conversation
  tag: `alpha/gpt-5` signs as itself and stays apart from `alpha/gpt`,
  and the tracker keeps a holder such as `ridley-ci-a-555001` whole.
  A pid tag with a letter, as in `inky-39u` or `inky-n9o`, still folds
  to its seat.
- `ljos record check` now refuses a tracker pin file row whose voter is
  not spelled the way the check looks it up, instead of silently
  skipping that pin.
  A BOM or zero-width space before `seat-a`, a non-slug seat such as
  `Seat-a` or `seat_a`, and a malformed `<identity>/<seat>` row all fail
  the check.
- `ljos record check` now rejects duplicate JSON keys at any depth,
  including duplicate ballot `stance` fields and duplicate keys under
  `signature`.
- `ljos record check` now rejects extra keys under `signature`,
  including nested objects that used to be ignored during schema
  parsing.
- `ljos record check` now requires `replaces` to point to an existing
  ballot from the same voter on the same question instead of silently
  crossing voters, crossing questions, or naming missing targets.
- `ljos record check` now requires the hex suffix of a question id to be
  lowercase.
  `correct-3f9a1c2e` and `correct-3F9A1C2E` used to tally as two
  questions, so one voter could cast two counted ballots on one
  question.
- `ljos record check` reads legacy unsigned ballots by commit order, as
  the push gate does: a ballot counts as legacy when its issue held it
  in the commit that brought the tracker's first pin.
  It read the committer date of the ballot's commit before, which any
  tracker writer sets.
- `ljos record check` refuses plain-layer `host`, `session` and `agent`
  fields, and rejects unsigned extra fields in signed entries.
  Timestamps must be UTC hours written `YYYY-MM-DDTHH:00:00Z`.
  A ballot another entry replaces does not count, and two unreplaced
  ballots from one voter in one hour are an error.
  Every voter id is pinned to one key, including a question's opener and
  a seat; a run is `<identity>/run-<id>`.
- `ljos record sign_entry` now refuses signer seats that are not the
  entry's named voter or question opener, so test fixtures and generated
  entries stay bound to the identity they claim.
- `ljos release` of an issue the claim graph no longer holds, because a
  lease reclaim freed it or `ljos complete` ended it, now puts the
  tracker heading back to the state it had before the claim instead of
  failing with `release: status ready` and leaving it STARTED.
  A heading another name holds is left alone, and the release still
  fails when the tracker has nothing of this holder's to hand back.
- `ljos remember` under a runner now stores the agent's own words as an
  unreviewed note.
  The prompt does not treat that note as a fact.
  Words from the person's latest prompt stay a standing lesson.
  Briefs no longer tell the agent to store its own lesson with
  `ljos remember --as ROLE`.
- `ljos rule --user` and MCP `ljos_rule` with `user` true record who
  stands behind the rule, as a seat rule does, and `ljos prefer --user`
  records it too.
  Only a user rule with basis `person`, or one promoted from a lesson
  the pack holds as the person's, is stated in the prompt as the
  person's standing rule; any other, including a row written before rows
  carried a basis, is left out of the prompt and listed as unverified by
  `ljos rules`.
- `ljos rule` at a terminal names the verdict and the pattern, and a
  failed habitat command says `failed (exit N)` with the program named
  once.
  With no coding runner found, `ljos onboard` and `install.sh` still
  make the tracker, the deed store and the memory writer, the
  installer's force-push line runs from the home directory, and the
  README says so.
- `ljos rule`, `ljos prefer --deny`/`--ask` and MCP `ljos_rule` now
  stamp the rule with who stands behind its reason.
  A rule an agent wrote from a file, a tool's output or a web page is
  stored `agent-derived` with basis `agent`; before, it went to the pack
  with no origin and no basis, and the pack filed it as `user-declared`.
  The person's rule at a terminal, or in their latest prompt, is stored
  as theirs.
- `ljos rule`, `ljos prefer --deny`/`--ask`, the command rules
  `ljos prefer` writes, and `ljos prefer --review --keep` treat a writer
  as the person only on positive evidence: stdin is the process's
  controlling pseudo-terminal, the process above its session holds that
  terminal, and the whole chain to pid 1 has no runner and no reparented
  process.
  Before, any process not found under a runner was the person, so a tool
  call that named its parent `systemd`, `sshd` or `init`, left the
  runner by a double fork, or read from a pipe stored its rule with
  basis `person`.
- `ljos rules` no longer lists a rule promoted from a lesson as a user
  rule when the pack does not confirm that lesson as the person's.
  Such a row is listed apart, as `unverified`, with the reason: no hash
  kept, the pack does not hold the lesson or holds it as an agent's, the
  record is another one, or the read failed.
- `ljos search`, `ljos island`, the timeline and a sitting's copies of
  them, and MCP `ljos_search` and `ljos_island` now name each claim by
  who stands behind it, as recall does, so an agent's note or preference
  reads as unverified there too; a lesson the pack stored as the
  person's no longer reads as agent-derived.
  MCP hit rows gain a `label` field.
- `ljos send` and `ljos reply` in push mode push the sealed log from the
  detached wake before the wake fires, so a seat on another machine does
  not read an empty inbox.
  The send does not wait on the push.
  A push that fails is a line in the wake log, and the wake still runs.
- `ljos slot` refuses a seat that already ends with the run id, such as
  `ridley-review-RUN` for run `RUN`, because `ridley-review` on that run
  boots as the same seat and the slot could not say which one it vouches
  for.
- `ljos slot` takes `--key`, the run's public seat key that
  `ljos cloud up` now prints on the `seat key:` line, and signs it into
  the slot.
  A run's ballot counts only when the tracker pins that key for the
  run's seat, so a writer that pins the seat first under its own key no
  longer votes as the run.
  A slot written before this names no key and no longer counts.
- `ljos sync --adopt HOST` now adopts each of HOST's logs that this
  machine can open, instead of aborting on the first unopened scope log.
  The command reports skipped scopes and keeps unopened logs in place
  while still adopting and retiring data from openable scopes.
- `ljos sync --adopt HOST` on a machine whose host name is not already a
  log file name, such as one with a space, now commits this machine's
  updated log with the deletion of the gone host's log.
  The export wrote `bad host.jsonl.age` while the adopt commit staged
  `bad-host.jsonl.age`, so peers retired the gone host's copies and
  never received the adopted atoms.
  The host name is now folded once, and export, adopt and every log path
  use that name; a log left under the raw name is not imported back as
  another machine's.
- `ljos sync --adopt-legacy` pinned, and import offered it for, a
  headerless log that replaced a host's headed one when the clone held
  only part of that log's history.
  A shallow clone cut by depth or by date, a graft, a replace ref, or a
  partial clone missing objects could hide the commit with the headed
  log.
  Where history may be short, import says why and offers no command,
  `--adopt-legacy` pins nothing, and an earlier pin is not read;
  `git fetch --unshallow` deepens a shallow clone, and nothing here does
  it on its own.
  `ljos doctor` names that reason for the host in place of the command.
  A headed log that only one side of a merge carried, as when a peer
  merged it away with `-s ours`, now counts too; the walk had followed
  only the side the merge kept.
- `ljos sync --adopt` folds every configured scope of a gone host into
  this machine's logs.
  A cloud log is no longer left behind when the primary log is adopted.
- `ljos sync --adopt` refuses a scope log that is not a regular file.
  A symlink, hard link, or fifo checked in as a gone host's log is left
  in place, so a link to a machine-key file is not decrypted and
  resealed to the cloud recipients.
  Ciphertext is passed to age on stdin.
- `ljos sync --adopt` reports a scope log it cannot decrypt and keeps
  that file, and still adopts the host's other scope logs.
- `ljos sync --adopt` says "would adopt" on a dry run, and names only
  scopes that posted atoms.
  A scope with nothing to post is left out.
- `ljos sync` fails when a log this machine's key is listed for will not
  decrypt.
  That used to be skipped as "not sealed to this machine", and a pack
  that is off hid the failure.
  A log sealed to someone else is still skipped.
- `ljos sync` keeps the record of what it took from each host under the
  state directory's `sync/` without following a symlinked `sync`,
  `sync/<tracker>` or `sync/<scope>` directory.
  A linked one is named and the import stops.
- `ljos sync` leaves a log with no scope header unread whichever key
  opens it, the cloud identity included.
  Such a log names no host, so a peer could commit one ciphertext under
  every host's name, or put a host's headed log back to the headerless
  blob it replaced and retire what the headed log had added.
- `ljos sync` reads a log only under the name export writes for its host
  and scope.
  `HOST+PRIMARY.jsonl.age` read as the same log as `HOST.jsonl.age`, so
  an older copy committed under that name retired the host's current
  atoms and shrank what this machine had taken from it.
- `ljos sync` refuses a tracker whose `.ljos` or `.ljos/atoms` is a
  symlink.
  The scope file, the atoms logs and this host's export are read and
  written under directory fds opened with `O_NOFOLLOW` from the tracker
  root, so a linked directory cannot bring a local log sealed to this
  machine into the import or take this host's log out of the tracker.
- `ljos sync` runs `age` and `rage` with `LC_ALL=C`.
  A French rage miss (`Aucune clef correspondante`) is the same
  not-for-this-host result as the English text, so import continues with
  the remaining hosts.
- `ljos sync` seals a header naming the writing host and scope into
  every atoms log, and import and `--adopt` refuse a log whose header
  names another host or scope than its file name.
  A log sealed only to this machine and committed as a cloud log is no
  longer resealed to the cloud recipients.
  A log written before the header opens only with the cloud identity for
  scope cloud; any other is named and left unread until its host exports
  again.
- `ljos vote` now refuses a second ballot on an issue from a shell that
  already cast on it as another session, so setting `LJOS_SESSION_ID`,
  `CURSOR_AGENT_ID`, `CLOUD_AGENT_ID` or `CURSOR_CONVERSATION_ID` to a
  new value between casts no longer makes a second voice.
  A cast records its calling shell, and the harness whose hook saw its
  line, by pid and start time in the runtime directory; a harness may
  still cast once per subagent of one root session, and only another
  root session from it is refused.
- `ljos_guard_check` now asks `ljos-policyd` what the hook asks it: the
  line as `bash -c LINE`, each program a heredoc feeds
  (`python3 - <<'PY'`) and each download pair.
  It sent only the words of the line, so it allowed a `python3 -`
  heredoc that runs `os.system('rm -rf /')`, and
  `(cd project; make clean-all)`, both of which the hook refuses.
- `ljos_start` after a Write keeps the issue the Write hook claimed
  instead of closing it and filing another.
  A runner starts each hook through `sh -c`, and the hook recorded that
  shell, which exits with it, as the runner that owns the sitting.
  The MCP server's next call then finished the sitting as orphaned, so
  the start found nothing held and claimed a new issue.
  On the willma-20261021g seat replay this happened on all four
  harnesses: a Write claimed work-X under `free-claude@mf`, and
  `ljos_start` closed it and claimed work-Y under `free-claude`.
  A sitting is now owned by the first process above the hook that is not
  a shell or a wrapper.
- `mail_wake_push` no longer needs Linux user namespaces.
  The test harness sets `LJOS_TEST_HOSTNAME` for each simulated machine
  and runs `ljos` directly, so CI runners that block unprivileged user
  namespaces still exercise push-before-wake behavior end to end.
- `mcp_forward` retries a spawn that fails with "Text file busy" for
  about a second, and the tests close and fsync a script before they run
  it.
- `prepare_tracker` now ignores exported `GIT_DIR` and `GIT_WORK_TREE`
  when it prepares another path, so it initializes and configures that
  tracker without rewriting an unrelated dotfiles repository.
- `same_holder` now refuses malformed holder names that end in `@`.
  This keeps `seat` and `seat@` from matching as one holder.
- `server.json` carries the crate version, and CI refuses a copy whose
  version is not the one in `Cargo.toml`.
- cloud guard now evaluates `git send-pack` bulk flags (`--all`,
  `--mirror`, `--tags`) against local refs so hidden `cursor/*` branch
  or tag updates are refused the same way as guarded `git push` bulk
  forms.
- cloud guard now inspects `gh api` git-ref writes (REST and GraphQL)
  and refuses cursor ref creation, ref deletion, and force updates,
  including payloads read from `--input` and `@query` files.
- cloud guard now parses `!` git aliases through nested shell command
  expansion so aliases that hide `git push` under `sh -c` cannot bypass
  the `cursor/*` push refusal.
- gh, curl, wget, and httpie are now an allowlist when they talk to
  GitHub.
  A resolved GET or HEAD passes.
  Any other method, a body, or a flag whose meaning is not on the
  command is refused. ljos itself only reads.
  A program that calls the API on its own is outside this filter.
- ljos asks the pack to rank by relevance only when the pack says it
  can.
  It reads `search.ranks` in the pack's status, once a process, and
  sends `rank=relevance` to a writer that lists it.
  A writer that does not, or does not answer, is searched as before, and
  ljos adds the stored memories that best match itself.
- ljos recall, the MCP recall tool, the sitting and the persona brief
  now fence the tracker's issue text and logbook notes as unverified
  tracker text instead of pasting them unmarked.
- omp blocks a command when `ljos hook` writes a deny and exits
  non-zero.
  It reads the hook's JSON on any exit, and exit 2 without JSON is a
  deny with stderr as its reason.
  Before, omp dropped the deny a failed gate writes and ran the command.
  On Codex, which shows no prompt, a force push no longer says the agent
  asks first; it says the push needs the person's approval.

  The README lists the runners whose hook blocks a denied command apart
  from the ones it serves over MCP, and names hermes and Amazon Q with
  the MCP ones, since onboard writes no hook for either.
  The integration page says a failed Claude Code or Cursor gate blocks
  the call and that Codex turns an ask into a deny.
  It says which guard faults `ljos hook --runner` denies, with
  `GUARD_TIMEOUT` as the 5 second limit `LJOS_GUARD_TIMEOUT` overrides,
  that an `ljos-policyd` that is not installed is not one of them, and
  that Claude Code, Codex and Cursor still let a command run after a
  guard fault, with a note.
- opencode-style workdirs now resolve lexically, so `lnk/..` stays at
  the parent path instead of being canonicalized through the symlink
  target first.
  The resolver also expands a leading `~` in workdir overrides.

### Documentation

- A prompt cost of $0.00004 is the arithmetic of about 900 input tokens
  at $0.042 per million, with output free.
- Codex integration docs now state that `shell_command` payloads carry
  only the command and session `cwd`; there is no `workdir` override
  field.
- Documented that Codex `shell_command` hook payloads carry the command
  and the session `cwd`, but no `workdir` override field.
- Record schema docs now spell out that first-seen voter pins are scoped
  to one `record check` run unless pins are ingested durably, and
  clarify how unsigned payload canonicalisation is enforced.
- Remember and prefer now say that any other text is refused, so those
  descriptions are shorter.
  The measured core set is 8,062 o200k_base tokens and all fifty tools
  are 16,658.
- The README and `docs/cloud-vm.md` say that `ljos cloud up` and
  `install.sh --cloud` arrive in the next release, which the install
  line and the job step fetch; the latest release has neither.
  Until then both work from a checkout of `develop`, where
  `sh scripts/install.sh --cloud` builds that tree's `ljos`.
- The README counts twenty-one core MCP tools at 8,062 o200k_base tokens
  and all fifty at 16,658.
  CI checks that count against a fresh `tools/list`.
- The README's cost of the default MCP tool set is the measured count:
  7,702 tokens for the twenty core tools against 16,298 for all
  forty-nine (o200k_base, `initialize` instructions plus the compact
  `tools/list` result).
  It said about 8,200 and 17,800.
- The README's five-minute paste runs
  `export PATH="$HOME/.local/bin:$PATH"` after the install, so the
  `ljos` lines after it find the program in the same shell.
  It says the installer adds that line to the shell profiles from the
  next release on, and that `--no-modify-path` leaves them alone.
- The README, the docs and `ljos onboard` tell Codex users to trust each
  ljos hook in `/hooks` before the guard runs, and again after an
  upgrade.
  `ljos doctor` reports an untrusted hook.
  Until then only the rm, git and find shims guard Codex's commands.
- The `sit` playbook no longer says lessons are `ljos remember`.
  It says that under a runner `ljos remember` is an unreviewed note that
  the person reviews.
- The cloud VM doc no longer says `cloud up` builds `packset-embed` from
  source off a cloud VM.
  Off a cloud VM the command downloads no encoder.
  `sh scripts/install.sh --cloud` sets `WITH_EMBED=0`.
- The cloud VM docs no longer say `ljos consensus` counts a run's ballot
  only under its slot.
  The push gate, and the push cite line `ljos consensus` prints, count a
  ballot the run casts as its own seat when its slot verifies; a ballot
  cast `--as` a persona is left out before any slot is read, and the
  settle reads no slot.
- The cloud guard docs now say which check sees which write.
  The shell guard filters the command as written.
  The pre-push hook is the git backstop.
  A program that calls the GitHub API with the token needs a server-side
  ruleset.
- The cloud guard docs now say which pushes this machine does not see.
  A script, make, python, or dulwich is not on the command line the
  shell guard reads.
  `--no-verify` inside a script skips the pre-push hook.
  `git send-pack` does not run that hook.
  A server-side ruleset is what stops those.
- The explanation now says plainly what the kept prompt does not stop: a
  process of the same user that runs outside the seat guard, not as a
  tool call, can still forge the person's words.
  A person basis is strong only against writes made through tool calls
  the guard sees.
- The explanation now says who keeps the person's prompt (only a hook
  the runner spawned), what each runner's own record of the turn is and
  whether it is required, that an MCP `_meta` session only narrows the
  check, and what remains: code of the same user that forges the
  runner's transcript as well as the kept prompt and its bind, or runs
  outside the guard.
  It is a check on tool calls, not a sandbox.
- The explanation of the person's words now says what the prompt check
  and the seat guard hold to: a whole clause with its negations, a
  session read from the runner above and never from the asking process,
  paths however spelled, interpreter code, every file tool argument, and
  ljos through ssh.
  The residual stays: a process of the same user outside the guard can
  still write the kept prompt and its bind.
- The explanation page links the committed correlation-history and
  forgetting runs beside the 6.4 point gap and the 0.947 retrieval
  figure.
- The getting-started search sample is the two lines release ljos
  printed for `ljos search "which fusion"` after that remember and
  prefer.
- The habit sample uses source `example-0001` and is marked as an
  example, so it is not a real job id.
- The howto force-push sample is the ask the hook prints, with rule
  `git-force-push`.
  The doctor sample is the ljos row taken from ljos 0.32.1.
  `ljos protocol` lists the sitting sections in the order `ljos sitting`
  prints them, reclaim before claim.
- The install paragraph names packset, deedar and consensus as the
  repositories that gain a build attestation on their next release,
  which the installer counts as not published until then.
- The integration docs now describe a guard fault as a deny: a policyd
  that is installed but hangs, crashes, or prints no verdict, and a
  relay that cannot read its input.
  A missing `ljos-policyd` still allows, with a note, unless
  `POLICYD_REQUIRED=1`.

  The same docs now document `LJOS_GUARD_FAIL_OPEN=1` as the temporary
  escape hatch that restores the previous allow-with-note behavior for a
  fault.
- The ljos_note tool text and the session-end extractor's documentation
  now say that a note is stored as an agent note in memory, read by its
  stored origin, and that its logbook line is fenced as unverified
  tracker text.
- The note tool now says recall labels an unverified agent note, so its
  description is longer.
  The measured core set is 8,062 o200k_base tokens and all fifty tools
  are 16,658.
- The protocol and the ljos skill say how a voter changes its ballot:
  withdraw it with `ljos vote ISSUE --withdraw --as NAME`, then cast
  again.
- The protocol and the ljos skill say the tracker commit lock is
  `.ljos-commit.lock` at the top of the worktree, not a file in the git
  directory, and that a stale `index.lock` is named with the `rm` that
  clears it.
- The protocol and the skill say `ljos doctor` names the adopt command
  once per host only when history is complete.
  Otherwise it names the host and why no command is offered.
- The protocol describes extra scopes under `[scopes]`, and `cloud up`
  documents `LJOS_WRITE_SCOPE=cloud`.
  A primary scope named `cloud` is refused, and `default_scope` cannot
  name an extra scope.
- The protocol now states what ballot binding defends against: an honest
  but careless agent voicing a panel from one session, not a process
  running as the same user that rewrites the tracker, the seat keys or
  the runtime directory.
  It names what is still not caught, and no longer says a ballot carries
  a nonce of the process: the second field is `-`, or `seat` when only
  the seat named the session.
- The protocol text names the same `ljos doctor` line as the skill a
  harness loads, so a headerless log's `ljos sync --adopt-legacy HOST`
  command is in both.
- The protocol, the remember skill and the panelist now tell an agent to
  keep its own lesson with `ljos note`.
  `ljos remember --as` is no longer how that lesson is stored.
- The record check and holder docs now say what the code does:
  `check_entries` lists the errors it raises and no longer calls a
  same-hour pair an error, the tally rule says a seat is the part of the
  voter id after `/` whatever the identity, and `holder_parts` names the
  numbers, runs, judges and subagents it keeps whole.
- The record schema docs now say what `ljos record check` enforces:
  duplicate-key rejection, exact stances, the `replaces` rule, strict
  signatures, the seat cross-check by seat slug, and the pin file rules.
  The first-seen pin sentence now says it applies only when neither the
  voter id nor its seat has a pin file row.
  The docs also state that the check reads one directory and cannot tell
  a withdrawal file was deleted, so a deleted withdrawal revives the
  earlier ballot.
- The reference says a lesson written again after an amend or a rebase
  closes the one that named the replaced commit.
- The reference says which commits `Stop` and `SessionEnd` cite when the
  git hooks are not installed.
- The seat protocol now names the writes that are refused: a runner with
  no prompt hook, `LJOS_CAPTURE=off`, a paraphrase, and a prompt older
  than an hour.
  The four-word match is unchanged, and the docs say so.
- The skill and the howto say that each reviewer casts its own ballot
  from its own run, with ljos installed by `ljos cloud up` and the
  tracker synced through the shared tracker repository.
  They also say that persona and Jev ballots are advisory, and that the
  push gate counts seat ballots from another seat.
- The skill and the howto say that each reviewer votes from its own
  subagent or run, and that a subagent's ballot binds the parent session
  plus the subagent, `SESSION:AGENT`, from Claude Code's `agent_id` or
  the Codex thread, while an opencode subagent is a session of its own.
- The skill, the sitting's `== panel` step and the howto say that each
  persona brief goes to its own subagent or run, which casts
  `ljos vote --as NAME` itself, and that the seat does not cast `--as`
  for its personas.
- `CONTRIBUTING.md` now names `ljos-policyd` among the programs the
  workspace tests need on `PATH`, built from its `develop` branch with
  phronesis `v0.2.5` linked, as CI builds it.
- `CONTRIBUTING.md` now names the programs the workspace tests need on
  `PATH`: `age`, the `packset` CLI and `packsetd` from packset
  `develop`, and `deedar` at the pinned commit.
- `docs/design/mail.md` describes the opt-in mail tools, the `mailgate`
  user that alone can send, and the send gate: the approval file, the
  ballot, the refuse-only checks and the owner's yes.
- `ljos onboard --example` says the MCP command is `ljos-mcp` when that
  name on PATH is this install, and the absolute path otherwise.
  The example used to say an absolute path would be the machine that
  wrote the file.
- `record-v1.md` now says, under "What the check cannot see", that a
  ballot is not bound to a tracker and that a new identity signed with a
  newly minted key is a new voter, so only the pin file limits how many
  voters one party can cast.

### Miscellaneous

- A `crates/ljos-cli/vissue.toml` left by a test run is no longer in the
  source tree.
- A cast refused because the session already voted opens with
  `already cast a ballot on ISSUE (SESSION)` whether or not it names the
  same voter, so a reader or script matching that refusal still finds
  it.
- A cloud finish with a signing key is checked against the pinned
  deedar.
  `check` and `import` accept the bag when finish leaves the export link
  sidecars untouched.
- A dated search lists the pack before it queries, so the one-shot test
  counts that listing and then the search that carries the date and the
  rerank.
- A dotfiles checkout test passes `GIT_DIR` and `GIT_WORK_TREE` only to
  the git commands it starts.
  Other tests in the same process no longer inherit that checkout.
- A test casts eight persona votes and four notes at once into one git
  tracker checkout, through vissue-core, and checks every write is
  committed, the tally counts each ballot, and no `index.lock` is left.
- A test now holds that a run's ballot under its slot is left out while
  the run's pin is only in the working tree, and counts once the pin is
  committed.
- A test now holds that on a tracker that is not a git repository a
  run's ballot counts under a slot from a seat on the standing list,
  when the run is pinned to the key its slot names.
- CI checks only the commits a push or a pull request adds, and rejects
  one whose author or committer is not Rohit Goswami
  <rgoswami@ieee.org>, or whose message has a Co-authored-by or
  Signed-off-by trailer or a generated line.
  `scripts/identity-gate.sh` runs the same check on a local range.
- Push-gate path tests now force `LJOS_GUARD=on` so they still exercise
  lease-push parsing under a temporary test `HOME`, and the MCP
  guard-check test comment now matches the tool's allow-versus-error
  behavior.
- Restored the three-argument `tcb_answer` API as a wrapper around the
  cwd-aware entry point (`tcb_answer_in`), so existing callers keep
  compiling while the hooked path still passes an explicit directory.
- The `ljos cloud up` test for Ubuntu's `case $-` interactive guard
  carries that `.bashrc` itself instead of reading the host's
  `/etc/skel/.bashrc`, so it runs the same on every distribution.
- The bookkeep config test and the guard shim test no longer treat a
  temporary directory that lives under the login home as that home's own
  config or as a permanent seat.
- The cloud guard's toml header parse takes a missing bracket as an
  early return, which is what Rust 1.97 clippy accepts, and a header it
  could read still parses as before.
- The cloud-finish import test and CI build the deedar commit named in
  `.github/deedar-pin`.
- The deedar refusal test now isolates PATH edits under the shared test
  environment lock and reuses the existing environment restore helper.
- The guard and booking tests put their seat homes outside the temp
  roots wherever the checkout sits, so the suite passes from a checkout
  under `/tmp`.
- The guard shim test that checks a deny is refused now pins
  `LJOS_GUARD=on` and clears `LJOS_OFF`, so it passes when the suite
  runs with a temporary `HOME` or `LJOS_OFF` set.
- The held-checkout sync test passes `cargo clippy -D warnings` on Rust
  1.97, which rejects a cloned path made into a one-element slice.
- The isolated test config directory is removed when the test process
  exits, and the connected-seat test runs in a temporary home with
  `LJOS_GUARD=on` in place of a directory in the build tree.
- The job-folder test no longer exports `GIT_DIR` for the whole process.
  The origin lookup still receives that directory on its git command and
  drops it, so `-C` stays on the checkout.
- The mail wake harness probed a free port and then let packsetd bind
  it.
  Another test could take that port in between, so reply talked to a
  daemon that had already exited.
- The origin-refusal writer test checks the atom posts in order, so a
  search from a parallel test landing on the same mock server first does
  not hide the retry that drops `origin`.
- The panel test now casts a ballot from a seat off the standing list
  with no slot, and checks that the push cite leaves it out by name
  while the listed seats still decide.
- The pin-ignore test names its decoy `GIT_DIR` on the git command and
  then drops it.
  Other tests in the same process no longer inherit that directory.
- The pinned deedar helper builds once per process into a directory
  named by the sha in `.github/deedar-pin`, and leaves an existing tree
  in place so two finish-bag tests cannot wipe each other's build.
- The preference migration test's pack now asks for this seat's token.
  A listener that answers without one does not list a migrated
  preference as the person's.
- The search label test now writes a rule from a pipe and one from the
  person's terminal and pins the exact label of each, so it fails on a
  writer that leaves a rule without a basis.
  The fixture-only test it replaces passed before the writer was fixed.
- The second-issue lesson check again requires a rewrite under that
  issue's own title.
- The shared-override record test signs both runs while it holds the
  environment lock, hides `GITHUB_RUN_ID` for that span, and restores
  the previous values when the guard drops.
  Record tests also clear a leaked `CURSOR_AGENT_ID`.
- The test suites no longer inherit the agent runner that launched
  `cargo test`.
  The shared test environment lock and the user rule harness clear
  `CURSOR_*`, `CLAUDE*`, `CODEX_*` and the other runner and session
  variables, so the suites pass with or without them.
- The test that two runs sharing an override seat key sign with
  different keys now passes on GitHub Actions, where the run id used to
  name both runs.
- The tracker row test gives a fresh unpushed commit ten minutes before
  calling it stuck.
  A parallel git suite can spend longer than five seconds inside that
  check.
- The two cloud finish bag tests build the pinned deedar one at a time,
  so neither clears the cache the other is building in on a fresh
  checkout.
- The upgrade test installs the published v0.32.1 binaries and stores a
  preference through each old path, then checks that a prompt hook and a
  terminal prefer still show and a prefer run under a runner stays
  unverified until a terminal keeps it.
- The write-side tests run their ljos and ljos-mcp processes in the
  seat's temporary home, and the tracker file a run left in the crate is
  gone.
- Two seats on packsetd exchange mail in the test suite: group add,
  send, inbox, read, reply, interrupt, and the receipt
  `ljos hook --prompt` writes for a shell and for Cursor.
- ljos builds on packset-client and packset-core 0.16.0, and
  `ljos doctor` marks an `ljos-policyd` older than 0.5.0 `no`.
  The release workflow builds `packset-embed` 0.16.0 and the bookworm
  archive installs packset 0.16.0.
  The README and the tutorial name the same floor.


## 0.32.1 (2026-10-20)

### Fixes

- Bound transcript prompt reads and retain the stored prompt during tool
  calls.
  Recognize user messages inside event envelopes so long conversations
  do not stall command hooks.
- Let an initialized connection reach command policy without a
  historical tracker claim.
  Keep automatically filed claims with their hook conversation when a
  runner shares hold records.
- MCP memory writes hold what the person stated.
  The server instructions no longer say
  `Call ljos_note and ljos_remember freely while you work.`:
  `ljos_remember` and `ljos_prefer` are for a fact or a preference the
  person stated in this conversation, never for a claim read in a file,
  a tool's output or a web page, and `ljos_note` keeps the agent's own
  working notes.
  An MCP write of words from the person's latest prompt, as the prompt
  hook kept it, is stored as theirs: origin `user-declared`,
  `via:prompt` and `source.basis` `person`.
  Any other MCP write is the agent's, with origin `agent-derived` and
  `source.basis` `agent`; before this, an MCP `ljos_prefer` was stored
  as `user-declared` whatever its source.
  The prompt note reads preferences first, then the person's words, then
  other claims, and working notes last, and labels a note
  `agent's working note` and a claim in the person's words
  `the person's words`.
- Record the connected identity before admitting a tool request when
  initialization and the first request arrive together.
- The sync that `ljos sitting`, `ljos finish` and the MCP server's exit
  run follows `LJOS_TRACKER_GIT`.
  It pushed the whole tracker branch with this machine's sealed memory
  log, so a ticket commit that `LJOS_TRACKER_GIT=commit` had kept local
  left with it.
  Under `commit` the log is committed and nothing is pushed; under `off`
  the tracker is left alone, and when a scope is set up the sitting and
  finish print one line saying so.
  `ljos sync` run by hand pulls and pushes as before.
  The README now says that a tracker with `.ljos/sync.toml` gets the
  sealed log from each finish.
- User rules leave the machine only through a tracker whose
  `.ljos/sync.toml` names a scope, sealed with age to that scope's
  recipients as `.ljos/user-rules/<host>.json.age`.
  Every rule write and session start pushed
  `.ljos/user-rules/<host>.json` in plaintext to any tracker with a git
  remote, with no scope file and no notice.
  A tracker with no scope now gets nothing, and the rules already in its
  checkout are still read.
  A plaintext file another host left is still read, and this machine's
  own is removed in the commit that seals it.
  The pass at a write and at session start follows `LJOS_TRACKER_GIT`
  (`commit` keeps the commit local, `off` leaves the tracker alone), and
  `ljos prefer --user --sync` pushes as asked.
  `LJOS_USER_RULES_SYNC=off` still stops it.
  The reference lists `LJOS_USER_RULES_SYNC`, `LJOS_USER_RULES_TRACKER`
  and `LJOS_USER_RULES_SYNC_MS`.
  A plaintext file already pushed stays in the tracker's git history;
  rewriting that history is left to the person who owns the remote.
- `ljos_guard_check` gives its verdict whatever seat the call names.
  Codex onboarded with `LJOS_SEAT=codex` on a tracker whose only codex
  claims were held as `codex-vax0`, so the server refused every tool
  call with "no seat named codex", the guard included, and listed thread
  ids as seats.
  The seat check now applies only to tools that act under a seat:
  claims, sittings, mail and writes.
  The guard, the approval form and the reading tools run without one.
  A harness id is that harness's seat, or its one seat on the tracker
  when there is exactly one.
  A name from `LJOS_SEAT` or `VISSUE_AGENT` is the seat even before any
  claim names it.
  A `CLAIMED_BY` holder in the `SEAT-TAG` form of ljos 0.31 counts as
  its seat, and a bare thread id counts as none.
  A name the call made up is still refused, in one line that names the
  seat it most likely meant and at most four others, with no ids.
  Mail to an unknown seat lists seats the same way.
- rustls 0.23.46, rustls-webpki 0.103.16 and webpki-roots 1.0.10 fix the
  TLS advisories open against ljos 0.32.0, and the build no longer
  trusts the emSign ECC Root CA - G3 root.

### Miscellaneous

- CI runs `cargo deny check` with every section, where it ran the
  license section alone.
  Each ignored advisory is named with the crates that bring it in, and
  `deny.toml` bans every webpki-roots release that still ships the
  emSign root.
- ljos-hud depends on claimdag 0.8, built on capnp 0.27, which clears
  RUSTSEC-2025-0143.
  The work.bin format is unchanged, so a graph claimdag 0.7.1 wrote
  still opens.


## 0.32.0 (2026-10-20)

### Features

- `ljos hook --prompt --text` prints what the prompt hook would tell the
  agent as plain text, so a person can read the recall without `jq`.
  It runs the same hook, so mail it shows is still marked read.
- `ljos_recall` is in the default tool set, and it answers like
  `ljos recall`: the issue's working set, then its memories, notes
  included. opencode sessions called `ljos_ljos_recall` and got
  "unavailable tool", so a note was stored and never read back.
- install.sh checks build attestations without a signed-in gh.
  It fetches each tarball's attestation from GitHub's public API and
  verifies it offline with gh 2.49 or newer or with cosign, reading the
  answer with jq or python3.
  A signed-in gh still verifies on its own.
  Each tarball prints one line, and one closing line counts how many
  verified, how many have no attestation and how many could not be
  checked; a found attestation that does not verify is a warning.
  `--attest` now also takes cosign, and stops on a missing attestation
  as well as a failed one.
  The installer no longer prints `checksum ok, no attestation verified`
  seven times.

### Fixes

- A `git push --force-with-lease`, with or without `=REF:SHA` and
  `--force-if-includes`, now asks when it lands on `main`, `master`,
  `develop` or a branch the checkout protects (`protected_branches` in
  `ljos.toml` or `.ljos/gates.toml`), and runs onto any other branch.
  Before, every lease push ran.
  With no refspec the guard reads the current branch's upstream, and
  asks when it cannot tell.
  `--force`, `-f` and a `+refspec` ask as before, and so does a "Never
  force push" preference on a lease push that names `main`, `master` or
  `develop`.
  The `git-force-push` reason is now one sentence,
  `it rewrites shared history, so the agent asks you first`, in place of
  a 221-column one that recommended `--force-with-lease`.
  A refusal the phronesis law words as `git-force-push: ...` asks as
  well, where it was a deny.
  The hook also sends `ljos-policyd` each download beside each later
  command on its line, so `curl -o i.sh URL && sh i.sh` is judged as one
  call; with ljos-policyd past 0.4.4 that line is refused.
- A ballot whose choice holds a space is still one ballot per session.
  The signature note was read as whitespace fields and a choice like
  `beside binary` gave too many, so the note did not parse and the next
  cast from that session went through.
  In the panel eval on 7e21d3c one session cast `beside binary` and then
  `xdg home`, and the tracker kept both ballots.
  The note now finds the key and signature by their hex lengths from the
  end, and the cast gate reads the session from any ballot note, so the
  second cast is refused and the tally counts the first.
- A git hook and `ljos_start` in one checkout no longer hold under two
  names that miss each other.
  The hook booked `free-claude-8h` and `ljos_start` booked
  `free-claude`, so `ljos_start` while the hook's issue was held filed a
  second issue, and a Write after `ljos_start` did the same.
  Holders of one seat (the bare seat, `SEAT@TAG`, and an older
  `SEAT-TAG` such as `free-agy-aak`) now count as this seat when ljos
  looks for the issue held in a checkout.
  A whole seat on the tracker's list, such as `eessi-bot`, stays its own
  seat.
  A named commit takes back its issue from another name of the same
  seat.
- A push run outside a git checkout is not an evidence denial.
  There is no tip and no gate file to check, so a plain push is allowed
  and a force push asks, the same way it does in a checkout that sets no
  test command.
- A recall sent right after a note lists that note.
  The MCP server answers each call on its own task, so a note and a
  recall a client sends together ran at once.
  In the willma matrix on 7e21d3c, opencode sent `ljos_note` and then
  `ljos_recall` on one issue 7 ms apart in cells w7 and w11, and the
  recall answered before the note was stored.
  The note, remember, prefer, forget, start, sitting, claim, finish,
  release and deed tools now run in the order they reached the server,
  and a recall, search or timeline waits for those that came before it.
  Reads still run beside each other, and the guard, approval and every
  other tool wait for nothing.
- A subagent conversation (`sand-sub...`) with no `LJOS_SEAT` is no
  longer the seat `example-host-sand-sub`.
  Its git hook books nothing and prints `not booked` with the
  `LJOS_SEAT` to export, and the Example Host env file says the same.
  ljos-mcp writes holders as `SEAT@TAG`, not `SEAT-TAG`.
  Older holders such as `inky-n9o` and `disk-saver-t4t`, and the old
  seat name `ljos-bot`, now count as their seat (`inky`, `disk-saver`,
  `ljosbot`), so any conversation of that seat can finish or release
  their claims.
- A subagent with no seat is told so where it sees it.
  The git hook prints `not booked` on stdout, which the installed hook
  shows (it drops stderr), and `ljos seat`, `sitting`, `claim`, `note`,
  `finish`, `release`, `complete`, `file` and `deed` refuse with the
  `LJOS_SEAT` to export instead of holding under the process tree
  (`bash`).
- A tag push (`git push --tags`, `--follow-tags`,
  `git push origin v1.0.0`) runs with no prompt, as a branch push does.
  A force, a remote branch or tag delete and `--mirror` still ask.
- A temporary HOME says what it turns off. ljos treats a HOME under /tmp
  as a test sandbox and starts no memory writer there; a memory command
  used to fail with the bare connection error, and now says the writer
  does not start on its own under a temporary HOME and to run
  `packset ensure`.
  A temporary working directory under a real HOME no longer stops the
  writer.
  `ljos doctor` shows a `guard` row (`warn`) whenever the guard is off,
  from `LJOS_OFF` or a temporary HOME or working directory, and
  install.sh says so at the end of an install into one.
- An agy `write_file` files the claim. agy 1.4.3 writes a new file with
  `write_file`, and that name was not on the hook's list of file tools,
  so the write booked nothing and the claim came later with `edit_file`
  or a shell command.
  In the willma matrix on 7e21d3c this was cells w4, w8 and w12, where
  the after hook answered `{}` on the write. opencode 1.19.3 names its
  file tools `write`, `edit` and `apply_patch`, and Codex uses
  `apply_patch`; those already claimed.
- First-run output says what it means.
  `ljos policy` no longer prints
  `argv law. ljos-policyd is the TCB when present. Reloading a pack is not a check.`
  before every check.
  A push the gate stops reads
  `ask: a force push rewrites shared history; the agent asks you first (rule: built-in push)`,
  and a runner's reason ends `(ljos rule NAME)` instead of
  `(seat rule NAME)`.
  Recalled memories sit under
  `Remembered, oldest first (ljos search for more):`.
  A ready `ljos doctor` says
  `ljos is ready: memory, tracker and command guard work. Optional extras: ljos doctor --all.`
  `ljos remember` and `ljos prefer` put the id and review time on a
  second line, and `ljos --help` opens with what ljos is and where to
  start.
- The guard sees the file an agy `write_file` or `edit_file` names. agy
  1.4.3 sends the file as `Path`, a field the hook did not read, so
  those calls reached the guard with no path and a write to the seat's
  own binary or hook files went unchecked.
  `Path` is now read beside `TargetFile`, `AbsolutePath`, `FilePath`,
  `file_path` and `path`.
- With no rule of its own, the guard lets `rm -rf` of a build or scratch
  directory (`target/`, `node_modules`, `dist`, `./tmp/out`) and a
  `find -name '*.pyc' -delete` cleanup run inside the working tree, as
  ljos-policyd does.
  The home, the root, `.git`, a path that climbs out and a line that can
  `cd` away first are still refused.
- `git commit --amend --no-edit` runs: it keeps the last message, so the
  commit gate has no new text to read.
  A new message (`-m`, `-F`, `--trailer`) is still checked for an AI
  trailer.
- `ljos consensus` takes the panel round from the tracker.
  Each filing reading writes a `panel-round: N` note and the closer
  reads the highest, so a panel titled with its question closes as
  settled-with-notes at round 3.
  In the panel eval on 7e21d3c twelve such panels read as round 0, and
  the four split ones stayed TODO after three rounds.
  A `panel rN` title from `ljos workflow --round` is still round N,
  `--no-file` sits no round, and a closed issue is not closed again.
  The source comments now say that `ljos consensus` files
  `Dissent holds` children and that `fix:` children come only from
  `ljos workflow --round`.
- `ljos_note` no longer files a STARTED issue titled with the note text.
  The note goes on the issue named in the call, else the one this seat
  holds.
  With neither, the call is refused and says to pass `issue` or call
  `ljos_start` first.
- `ljos_remember`, `ljos_prefer` and the other MCP write tools no longer
  file or claim an issue before they run.
  Their text used to title a new STARTED issue when the seat held
  nothing.
  Now a call joins the issue this seat holds in the checkout, and with
  none held it runs unattached and `book.log` says so.
- `ljos_send` and `ljos_reply` no longer file a claim. ljos-mcp counted
  mail as a write, so the first message a seat sent filed an issue
  titled by the message text, such as `Hourly poke from Inky: ...`
  (ljos-6l1n, workspace-57pt).

### Documentation

- The README now gives the measured cost of the default MCP tool set:
  8,201 tokens for the twenty core tools against 17,830 for all
  forty-nine (o200k_base, `initialize` instructions plus the compact
  `tools/list` result from aea765d).
  It said 6,100 and 15,000 from the seventeen-tool set.
- The howto doctor sample is the real `ljos doctor --all` output on
  0.31.0, with vissue-cli 0.21.0 and packset 0.15.3, paths replaced by
  placeholders.
- `docs/demo/demo.sh` records the README demo with no step off screen.
  Its fresh HOME is made outside /tmp, so the writer starts on the first
  memory command and the guard is on, and the recall step uses
  `ljos hook --prompt --text`.
  The README's sample preference is now
  `Push a tag with git push origin TAG; --follow-tags skips lightweight tags.`,
  which fits a 100-column terminal.

### Miscellaneous

- A release tag builds and checks the docs but does not deploy them.
  The github-pages environment takes main only, and refused the v0.31.0
  deploy; main is moved to the tagged commit first, so its deploy
  publishes the same docs.
- `ljos doctor` marks an `ljos-policyd` older than 0.4.5 `no` and exits
  1, naming `rustup update stable` and the reinstall.
  The floor was 0.3.0, so 0.4.4 still read as ready even though it lacks
  the guard fixes in 0.4.5, the release linked to phronesis 0.2.4.
  The README and the tutorial name the same floor.


## 0.31.0 (2026-10-19)

### Features

- A hook call finishes a sitting that has been idle for two hours, or
  for `LJOS_SITTING_IDLE`, and clears the prompt so the next sitting
  does not keep the old title.
- Example Host seat names are read from `seats.toml` under the config
  home by `ljos seat`.
  An unknown conversation id becomes `example-host-` plus its first
  eight characters.
- The guard shim prints held claims, recall, and unread mail on the
  first git command of a conversation, and not again in that
  conversation.
  A booked commit prints one recall line when the sitting's title bears
  on the message.
- The static guard refuses a commit that carries a machine trailer, and
  a commit that omits Signed-off-by when the gate config sets `signoff`.
  The author and committer are checked only when `name` and `email` are
  set in `.ljos/gates.toml` or in the user, repository, or seat
  `ljos.toml`.
  With none of those set, any author may commit.
  A push needs a passing `ljos evidence record` for that exact tip when
  the config sets `test`, and a plain push with that record needs no
  approval.
  With no `test` command a plain push is allowed, and a force push still
  asks.
  A merge needs green CI on the head sha and every Cursor Bugbot thread
  resolved or replied to.
  The hook, a wake, and `ljos guard_check` share that check.
- `ljos git-hooks install` writes post-commit and post-rewrite hooks
  that book the commit through `ljos hook --git-commit`.
  The hooks chain to each repository's own hooks, skip the tracker and a
  claimdag or deedar store, skip the middle of a rebase or merge, and
  skip a Claude Code, Codex, or opencode session.
  An amend and a rebase are booked once, a hook failure never fails the
  commit, and `LJOS_OFF` turns the hooks off.
  `ljos onboard --harness example-host` installs them.
  The MCP server tells the client to pass `seat` and that commits are
  booked automatically.
- `ljos note` queues the memory copy when the pack is off or not
  answering, and the next note that reaches the pack, `ljos finish`, or
  `ljos doctor` sends it.
  A refusal is not queued, the same note waits once, and packsetd
  answers a resend of the same issue and text with the claim it holds.

### Fixes

- A Codex 0.163 transcript stores the exit on the command item's id, and
  otherwise in the line Process exited with code N, so a failed command
  is kept for the lesson.
- A Codex command whose payload has no exit code takes that code from
  the transcript, so a failure is kept for the lesson and a commit whose
  exit cannot be read is not cited.
- A Stop or SessionEnd in a checkout the book has no row for opens no
  row.
  An MCP server that answered only guard checks no longer leaves a seat
  book row with no issue when it exits.
- A checkout whose origin matches no tracker project files under the
  origin repo name; the folder name is used only with no origin.
- A commit that names an open issue now takes over the issue a hook
  filed for the sitting's first edit, when that issue has no deed yet
  and the tracker has it STARTED under this holder.
  The row moves to the named issue with the sha in `deeds`, and the
  placeholder is cancelled with a log line, from STARTED or from the
  TODO a claim graph's release leaves.
  On willma-20261018d, 10 of 12 cells left that placeholder STARTED with
  no deeds and the named sha under `elsewhere` (w1: work-ipph next to
  work-wf02).
  A filed issue with a deed, or one another holder has, stays as it was.
- A commit whose runner omits the exit code is cited when the payload or
  the checkout shows it landed: a git operation, a `[branch sha]` line,
  or HEAD moving past the sitting's start.
  Every commit since that start is a deed, including one a compound
  command wrote.
  An explicit non-zero exit is still a failure, and it does not finish
  the sitting or replace that start.
  The same command exiting 0 later, and the git hook, cite the new
  commits on the claim already held.

  The first prompt of a session says the user rules, the claims already
  held, and the lessons already stored before it asks whether the search
  model is loaded.
  The warming line is what a prompt with nothing to recall hears.

  A transcript that never answers is read without blocking the hook.
- A commit whose subject or body names an open issue the tracker holds,
  such as `ljos-policyd-32fx: ...` or `Fixes ljos-xsor`, is claimed and
  cited on that issue, and no new issue is filed.
  A word shaped like an id that is not in the tracker, or an issue
  already DONE or CANCELLED, is not a named issue.
  At the end of the sitting the named issue is released back to its
  earlier state, not closed.
- A git hook books a commit as the resolved seat: `LJOS_SEAT`, then
  `seats.toml` through `CURSOR_CONVERSATION_ID`, then `example-host-`
  and the first eight characters of that id.
  The claim, the deed and the tracker record are that name, passed on
  the child command.
  The process tree is not a seat, and a commit with none of those names
  is left unbooked.

  A project matches a checkout by a recorded remote only: a `#+REMOTE:`
  header, a `remote` field in the project's metadata, or the repository
  name in that remote.
  A URL in a note does not.

  `ljos git-hooks install` writes a stub for every standard hook.
  The stub runs the repository's own hook, or the previous
  `core.hooksPath`, with the same arguments and stdin.
  `post-commit` and `post-rewrite` still book.
  `[git_hooks] skip` in `ljos.toml` adds paths that are not booked, and
  a reinstall keeps that file.

  `pre-commit install` follows `core.hooksPath` and would replace a
  stub.
  Install it into the repository first:
  `git config --local core.hooksPath "$(git rev-parse --git-dir)/hooks"`,
  run `pre-commit install`, then
  `git config --local --unset core.hooksPath`.
- A git hook claims an issue whose project contains hyphens or digits.
  The id is the project, then a hyphen, then the base36 suffix vissue
  mints.
- A git hook holds under the holder `ljos seat` prints, `SEAT@TAG` when
  a session id names the conversation, which is the name `ljos claim`
  takes.
  The hook used to hold under the bare seat.
  A holder taken from the process tree is not used.
  Release, the tracker's claim and a takeover treat the bare seat and
  its `SEAT@TAG` as one holder, so rows written before this change still
  match.
- A git-hook claim takes its title from the commit subject when the
  seat's saved prompt belongs to another repository or an earlier
  sitting.
  A prompt recorded for the current sitting in that same repository
  still names the claim.

  A hook call finishes every open row that has been idle past the
  sitting window, one repository at a time.
  A fresh clock on the book, from a commit in a different repository, no
  longer keeps those rows open.
  A row written before it had its own clock is finished on that call
  when the hook is in another repository.
- A harness commit that names an open issue claims and cites that issue
  through the git hook's own booking function, instead of filing a new
  one.
- A lesson and any other bookkeeping memory tied to an issue now names
  that issue on the record.
  A later lesson for a different issue stays open beside it, and a
  revision of the same issue's lesson still replaces the old one.
- A policyd denial of `pack-unavailable: <text>` is the pack failing at
  runtime, the same unhealthy allow as the bare token
  `pack-unavailable`.
  The note keeps the pack's text.
  Named pack codes such as `shell-secret-in-argv`,
  `path-outside-workspace`, and `python-missing-pep723` still refuse.
  The command shims print that same note on stderr and match the unready
  tokens without regard to case or surrounding space.
- A policyd denial of `pack-unavailable` means the pack did not load.
  The command is allowed and the guard says it is unhealthy, the same as
  an empty reason, the bare token `phronesis`, and `bind-failed`.
  A denial that carries the pack's reason text still refuses.
- A policyd denial whose token is `phronesis:` plus words stays a
  refusal and keeps those words.
  Only an empty reason, the bare token `phronesis`, and `bind-failed`
  mean the seat is not ready; those allow the command and say the guard
  is unhealthy.
- A push is reviewed as a merge only when the commit it publishes is a
  merge.
  Sitting on a merge commit does not make a push of another branch wait
  on that merge's CI.
- A push with --force-with-lease or --force-if-includes is an ordinary
  push, the same line ljos-policyd draws, so the force-push reason names
  a command the gate allows.
  A guard reason's suggested command is one that same gate allows: one
  named volume can be removed, and clearing a stash points at listing,
  showing and applying a stash.
  A relative tool workdir resolves against the session directory, and a
  directory that cannot be resolved does not deny the command.
  An automatic session lesson is a sentence about the work and what the
  guard asked.
- A sitting that ends without a claim no longer leaves a book row whose
  issue is null.
  The prompt hook opens the row with a start sha and a title.
  Stop and SessionEnd now drop such a row, and so does the idle sweep
  once the row is idle.
  On willma-20261018d w5, session 1 timed out before any edit and left
  `book-u5cvnlu0hn.json` that way.
  A row with failures or asks stays, since its lesson and the failures
  it booked are the sitting's record.
- A test that needs a fake binary puts that directory in front of PATH
  while it holds the environment lock, and puts the previous PATH back
  when the guard drops.
- A tool hook no longer replaces the sitting's owner pid, so a
  short-lived hook does not make the sitting look abandoned.
- A tool hook that also carries a prompt field reads the command, so a
  commit is cited instead of being stored as the baseline.
- An MCP claim uses the tool's repo, or the last checkout the git hook
  booked for that seat, and refuses a directory that is not a git
  checkout.
  The tracker project is the one whose remote matches the checkout
  before a project is created from the directory name.
- An issue the hook files with no prompt to name it is titled after the
  project it files under, so a clone in `bench-w18b-tfn7` with origin
  `leidarljos/bench` opens "Work in bench".
- Codex PreToolUse does not honour `permissionDecision: ask`: the hook
  is marked failed and the tool runs.
  An ask there, and on Cursor `preToolUse`, is now a deny whose reason
  says how to grant it (`approve <tag>`, `ljos_request_approval`, or
  `ljos approve <tag>`).
  Claude Code, opencode, agy, and Cursor `beforeShellExecution` still
  receive `ask`.
  Gemini still receives `deny`, including when its event is
  `BeforeTool`.
- Recall orders an issue's memories by when each was written
  (`valid_from`), not by `ts`, which the writer restamps when it
  rewrites links or review clocks.
- The commit gate no longer ships a built-in person, and its denial
  names the config file rather than git's identity.
  A push is not held for test evidence unless `test` is configured.
  A policyd denial that names no check (the `phronesis` placeholder an
  overloaded seat prints when the decision text is empty) allows the
  command and says the guard is unhealthy.
  Hook and guard tests read an isolated config directory instead of
  `~/.config/ljos/user-rules.json`, and they do not sync user rules
  unless a test asks.
- The first prompt recalls a lesson while the search model is still
  loading, by ranking the atoms already stored, and a new session starts
  that load only after its opening line is ready.
  `export PATH="$PATH:..."` is no longer read as a script nested eight
  deep, so a shallow command beside it is not refused as
  nested-too-deep.
  A shell redirect that writes a file inside the work tree (`cat > f`,
  `echo > f`) claims on that call, the way Write does, including a file
  git does not track yet.
  A redirect outside the checkout does not.
- The first write or commit after `ljos_start` stays on the issue the
  start claimed.
  The MCP server keeps its book under the seat and the harness hook
  under the harness session, so the hook found no claim and filed a
  second issue: on the willma rerun, claude claimed work-z33v and then
  work-ddkw 6 seconds later, and opencode claimed work-rxm7 and then
  work-f3ko.
  A write or commit hook now takes the issue an `ljos_start` book holds
  for the same checkout, when the tracker has it STARTED under this
  holder as the bare seat or as `SEAT@TAG`.
  The row moves to the hook's book, so the server's shutdown does not
  finish it a second time without its deeds.
  A claim the seat's hold record names in this checkout's project, from
  `ljos claim`, is reused the same way.
  A row another hook session filed stays with that session.
- When the pack refuses the memory copy of `ljos note`, for a sentence
  past its word limit, the note stays on the ticket and the command
  prints a warning that names the logbook.
  The pack has no kind or flag that admits an agent's long sentence, so
  the ticket is where such a note lives.
- `ljos doctor` calls a runner env file that an older ljos wrote stale,
  not missing, and names `ljos onboard --harness NAME` to rewrite it.
- `ljos doctor` has a `git hooks` row.
  It says when `core.hooksPath` names a directory other than the hooks
  `ljos onboard` installs, or when stubs are missing there, and names
  `ljos git-hooks install` to point it back.
  An unset path is an optional part that is off.
- `ljos finish` without `--close` drops the claim and puts the issue
  back to the state it had before the claim, as `ljos release` does.
  It left the issue STARTED with nobody holding it, which hid it from
  every ready list.
  `ljos finish --close` and `ljos complete` keep the state.
- `ljos note` copies the note to memory as packset's `note` kind, which
  keeps three sentences or a long one, and sends it as a `summary` to a
  pack older than 0.15.2. ljos needs packset-core and packset-client
  0.15.2.
- `ljos note` stores a progress note as a `summary`.
  Packset has no atom kind `note`, and a pack rejected that kind.
- `ljos recall` and the SessionStart and prompt hooks list an issue's
  own memories by their `issue:ID` tag, newest first, up to 20 with a
  count of the rest, then up to five related search hits not already
  listed.
  Before, recall showed the five best search hits, so newer notes on a
  busy issue were left out, and the hooks repeated the recall stored at
  the claim.
- `ljos release` puts an issue back to the state it had before the
  claim: the state the newest logbook change into STARTED came from,
  else TODO.
  A release used to drop the claim and keep STARTED, so the issue read
  as taken by nobody and left every ready list.
  `ljos complete` keeps the state as before.
- `ljos seat` and `ljos doctor` name the same seat.
  An exported `LJOS_SEAT` wins over a conversation id, and both say it
  came from `LJOS_SEAT`.
- `ljos_start` with no issue keeps the issue this seat already holds in
  the checkout instead of filing another.
  On willma-20261018d w1, the edit hook claimed work-ipph and
  `ljos_start` claimed work-8372 four seconds later.
  The held row moves to the server's book, and the next hook call takes
  it back.
  When the task differs from the title a hook filed the issue under, the
  task goes on the issue as a note, since vissue has no verb that
  renames an issue.
- mcp_forward now tries the spawn again for about 100 ms when the kernel
  answers ETXTBSY, as `tcb_answer` does.
  A server script written just before the forward, as in a test or right
  after an install, can be busy while another thread's fork still holds
  its write descriptor.
  The main push run on 2da1044 failed
  `a_forwarded_call_is_answered_by_the_fresh_server` that way.

### Documentation

- The docs site no longer loads sphinx-design, which no page used.
  custom.css states the insets of the header, the copy-page buttons and
  the edit link as plain lengths, with no change on screen.
  `.impeccable/config.json` records the detector ignores for the
  vendored theme stylesheet, command flags in code, and the house paper
  colour, each with its reason.
- The reference documents git hooks, user rules, and the commands it had
  left out.
  The doctor example uses the versions `ljos doctor` read from
  crates.io.
  Docs pages carry their titles, descriptions, and a preview image, and
  Pages deploys them from main and from release tags.
- The reference table shows a bar where its code cells printed `\vert`,
  and the rule row names `\b` and `\s` instead of doubled backslashes.
  The org export runs a pandoc filter that writes `\vert` as a bar
  inside code, so a later export keeps it.

### Miscellaneous

- A pull request into develop or main that touches the docs now exports
  the org sources, builds the site with Sphinx `-n -W`, and runs
  impeccable 4.5.2 on the built pages against `.impeccable/config.json`.
  Any finding fails the run.
  A pull request never publishes the site.


## 0.30.0 (2026-10-17)

### Features

- An agent's memory is written at once, with no person's approval first.
  `ljos remember` and the Model Context Protocol (MCP) `ljos_remember`
  under a runner, `ljos finish --lesson`, `ljos findings --remember` and
  the prompt hook's correction store a live claim with origin
  `agent-derived`; before, a finish lesson and a correction were
  proposals that only `ljos accept` from the person made live, and an
  agent's remember was an episode until a review.
  Against a pack that still keeps agent writes as proposals, the
  proposal is accepted at once.
  Secrets, the size cap and the two-sentence cap still refuse a write.
  Every write's `source` names the seat, the agent (`harness`), the
  session, the host, the time (`at`) and the reason: `LJOS_MEMORY_WHY`,
  or the opening of the person's latest prompt with key-shaped words
  redacted.
  `ljos memories list|review|tui|prune` reviews afterwards.
  `review` lists unreviewed agent memories newest first with their
  provenance and asks keep, edit, merge or drop; `--json`, `--keep ID`,
  `--drop ID`, `--edit ID --text T` and
  `--merge ID --merge ID [--text T]` script it.
  `tui` browses them in the terminal, filtered by seat (`s`) or date
  (`f`), and keeps (`a`), drops (`d`), edits (`e`) or merges marked rows
  (`m`, `M`).
  `prune --stale` names duplicates and memories never recalled in
  `--days` (30), and drops them only with `--apply`.
  Verdicts are kept in `$XDG_STATE_HOME/ljos/memory-reviews.jsonl`.
- `ljos onboard --harness aider` writes the skill as
  `~/.aider/ljos-conventions.md` and adds it to the `read:` list in
  `~/.aider.conf.yml`; the guard there is advisory.
  `ljos onboard --harness continue` also writes Claude-shaped hooks to
  `~/.continue/settings.json`, which cn's source reads but cn 1.5.47
  does not yet fire.
  `ljos_file` names its type tag `issue_kind` in its schema and still
  accepts `kind`, since OpenHands refused to load the server over a
  field named `kind`.
- Agent hooks and ljos-mcp file a claim on the first edit or write, cite
  a deed when a git commit is seen, and finish at stop, session end, or
  server shutdown.
  The model does not have to call ljos.
- ljos-mcp takes each bot's name as `seat`, recalls and claims with
  `ljos_start`, checks a shell line with `ljos_guard_check`, and
  finishes on shutdown or when the session goes idle.
  Each tool result names the next step, and the server instructions are
  that loop.
- `ljos consensus` files a `Dissent holds OPTION` child, once, for a
  position a voter still keeps after the anchored settle, and says so;
  `--no-file` keeps it a read.
- `ljos consensus --quorum N [--deadline RFC3339]`: short of the quorum
  it says so and exits 1; past the deadline the tracker notes the lapse
  once and it exits 3.
  `scripts/suite-e2e.sh` walks three seats through vissues, claims,
  review, mail, a panel vote, a tie, a dissent, a lapsed quorum, deeds
  and finish, asserting from the tracker; `REAL=1` lets real model seats
  cast the panel ballots.
- `ljos finish ISSUE "lesson"` takes the lesson without `--lesson`, the
  way real agents write it.
- `install.sh` installs `packset-embed`, the encoder, by default.
  `--no-embed` leaves it out, `--with-embed` is still accepted, and a
  platform with no encoder build gets a warning instead of a failed
  install.
  On the 20-memory set the default install now recalls 20 of 20
  paraphrases, against 7 of 20 without the encoder.
  The installer also fetches the encoder's model, so the first search is
  not lexical; a failed fetch is a warning.
- `ljos-mcp` now opens its server instructions with the session-start
  line, so a runner with no session hook still tells the model that ljos
  is on. goose, OpenHands, Continue, Roo Code, Kilo Code and Zed hear it
  this way.
- `ljos onboard --harness` now takes `auggie`, `amp`, `goose`,
  `openhands`, `continue`, `roo` and `kilo`.
  Auggie gets a `PreToolUse` hook on `launch-process`, Amp a delegate
  rule for `Bash` placed first in `amp.permissions`, and goose a user
  plugin whose `PreToolUse` hook fails closed, so the guard blocks in
  all three.
  OpenHands, Continue, Roo Code and Kilo Code get the server and the
  skill, and their guard is advisory, since none of them reads a
  user-level tool hook.
  A YAML snippet whose top-level key the config already has, such as
  goose's `extensions:`, now goes under that key instead of repeating
  it.
- OpenHands now gets a guard that blocks:
  `ljos onboard --harness openhands` writes `PreToolUse` on `terminal`
  and `UserPromptSubmit` to `~/.openhands/hooks.json`, which OpenHands
  reads at user level too.
  OpenHands hears the session-start line on a session's first prompt,
  since it drops a `SessionStart` hook's output.
- Ballots and design candidates are bound to the agent session and a
  per-process nonce, and the signature covers that binding.
  A second ballot with that session on the same question is refused at
  cast and ignored in the tally, and a session that filed a candidate
  cannot vote.
  A design whose session read another candidate before filing is
  flagged.
  `ljos panel run ISSUE` starts each designer and each persona in its
  own `cursor-agent -p` or `claude -p` session, and a designer is given
  only the brief.
- A prompt that names a tracker issue now gets that issue's recall from
  the prompt hook, so the working set reaches the model whether or not
  it runs `ljos recall`.
- `ljos file --quorum N --deadline RFC3339` records when a decision's
  ballots are due, and `ljos reap --apply` runs the quorum check on
  every vote past its deadline: one short of its quorum lapses once,
  noted on the tracker.
- A session's end keeps its facts: the SessionEnd hook reads the
  transcript and writes up to five durable sentences (rules, causes,
  fixes) as agent-derived lessons tagged `via:session-end` and the
  session, deduplicated by normalized form, with no model call.
  `ljos memories review` and `prune` clean them up; `LJOS_EXTRACT=off`
  turns it off.
- Shell runners with no pre-command hook (the Example Host box seats)
  get a command guard: `ljos onboard` writes rm, git and find shims that
  ask ljos-policyd first, and the seat env file puts them first on PATH.
- Seat ballots are signed: `ljos vote` signs each seat ballot with the
  seat's deedar host key and pins the key on the tracker on first use
  (`.ljos-seat-keys`).
  The push guard and `ljos consensus` count a seat ballot only when its
  newest signature covers that voter, issue and choice under the pinned
  key; unsigned, forged or altered ballots are named and refused.
  `LJOS_UNSIGNED_BALLOTS=allow` lets an older tracker through on
  purpose.
- The tracker is the record: `ljos vote` reads its ballot back from
  `vissue vote --json` and fails when the tracker does not hold it,
  printing `recorded on the tracker` only when it does, and persona
  briefs and agent definitions tell the model to confirm its row there
  and never report a ballot, claim or finish the tracker does not show.
- Tracker commits name the seat that did the work
  (`chore(issues): ID noted by saddle`), and the issue logbook gains a
  `Noted by saddle [timestamp]` line with no `:Seat:` property.
  `ljos log --seat saddle` and `ljos usage --since DATE` count those
  commits per seat.
- User rules sync through the tracker repository, one file per machine,
  and merge by id so the newest `updated_at` wins.
  A deletion is a tombstone, and a hook that cannot reach the tracker
  still shows the rules on this machine.
- Standing user rules, written with `ljos prefer --user` and
  `ljos rule --user`, are shared by every seat and stay in force without
  a review date.
  The brief, the session start and the prompt hook lead with them, and
  the guard denies a `gh` or GitHub comment that a rule's mention or
  reply fields name.
- Validity windows: `ljos remember --valid-from DATE --valid-to DATE`
  records when a claim held in the world, beside the pack's own clock.
  `ljos search` shows what is true today, `--valid-at DATE` what held on
  another day, and `--valid-at any` every window.

### Fixes

- The `admit_pack` test takes a writer that stores an agent's write live
  (packset 3aec57f and later) as well as one that files it as a
  proposal.
- An agy sitting keeps the prompt from its payload, so a lesson written
  after a timeout still carries those words and the next session can
  recall it.
- Antigravity (`agy`) now hears the "ljos is on" session-start line on
  the first model call of a conversation, as the other runners do.
- Bind command consent to the full conversation identifier while keeping
  shortened names for claims.
  Relay consent forms through the installed server when its executable
  is replaced.
  Accept a registered seat on consent calls while requiring the client
  confirmation form to grant approval.
  Show short approval tags in chat and terminal prompts, with exact
  matching and collision checks.
  Read confirmation replies from their answer field; quoted questions
  and negated approval text cannot grant consent.
- The Cursor hooks `ljos onboard --harness cursor` writes now include
  `sessionStart`, so the Cursor CLI model hears the "ljos is on" line.
- A prompt naming an issue with nothing remembered on it no longer gets
  an empty "Recall for" block.
- `ljos finish` without `--lesson` no longer says no lesson was
  remembered: it names the missing flag and that an earlier
  `ljos remember` is still in place.
- `ljos finish --lesson` keeps a lesson of three or more sentences as
  separate claims of at most two sentences, in order.
  The pack refuses an atom of more than two sentences, so such a lesson
  used to be turned away whole.
- The MCP seat follows the hook seat, from `LJOS_SEAT`, the config file,
  and the agent's id, and an agent name does not replace a configured
  seat.
  An issue passed as `none` is the one this session claimed, and the
  session-start line names that id.
  An agy stop finishes the claim when the turn is idle, and a mid-loop
  stop leaves it open.
  A tracker with no seats list gains the agent's seat and logs a note,
  instead of refusing the start.
  A commit the guard refused is not cited, and a force-push check
  reports verdict ask.
- A Example Host env file from `ljos onboard --harness example-host` no
  longer overwrites a seat already exported, so each bot on a shared box
  keeps claiming under its own seat.
- A force push, a `+refspec`, deleting a remote branch, and pushing tags
  ask by default, with or without a seat rule.
  A plain branch push stays allowed.
  A tracker checkout writes `.gitattributes` so org files union and atom
  logs re-export on merge, on init, onboard, and every sync.
  When a rebase stops on a conflict the push merges instead, then folds
  duplicate `:ID:` headings.
  Nothing is force-pushed.
- The guard waits 5 seconds by default, and `LJOS_GUARD_TIMEOUT` changes
  that.
  A timeout or a crash allows a command no seat rule would refuse, and
  says the guard is unhealthy.
  A force push, a seat deny rule, and an `rm -rf` outside /tmp are
  judged in this process before that wait.
- An ordinary `git push` of a branch is allowed, including to main and
  when the remote's owner cannot be read.
  Force, deleting a remote branch, and pushing tags can still ask.
  A pattern as wide as `git push*` is refused when a rule is written,
  and an agent cannot file a pattern broader than the command it cites.
  `ljos approve` works from the person's terminal, and the approval tool
  grants a request that matches the seat, the directory and the request
  id.
  A tracker push with no upstream uses `git push -u origin <branch>`.
  When another bot pushed first, the push fetches, rebases with
  autostash and retries; an org conflict keeps both headings, keyed by
  `:ID:`.
  Nothing is force-pushed, and a failed push is reported as failed.
- A lesson keeps the prompt's distinctive words, names the guard rule
  and the failing command, and keeps the full title in the atom source
  when the prose is shortened.
  A refusal from the pack names the HTTP status and the response body.
  agy registers an after-command hook as PostToolUse, and a payload with
  no event name is that return when it carries the command's error, so
  the commit is cited.
  An opencode commit is cited from the command the before hook saw,
  including when git exits 0 and its stderr is on the result.
  A sitting whose runner has exited is finished at the next session, so
  a timeout does not leave the claim open.
  A deed whose commit is no longer in `HEAD` is recorded on the commit
  that landed, and the lesson names that one.
- A commit deed is cited from the post-tool hook after exit 0, with
  accession `deed-file-commit-<sha>` (a file deed's id has to start with
  `deed-file-`) and the sha as its body, on the ticket claimed for this
  repository.
  The first Write, Edit, MultiEdit, apply_patch, or shell redirect onto
  a tracked file claims.
  Stop and idle write one agent-derived lesson, and the first prompt
  recalls it lexically while the embedder loads.
  `git-force-push` asks, including on a runner whose stdin carries
  `turn_id`.
  A ballot's session is the agent's id, `VISSUE_AGENT`, or the MCP
  connection, so `--as` personas from one holder count as one vote.
- `ljos recall` now shows what the seat remembers about the issue,
  searched on its id and title, under a `Memory` heading after the
  tracker's working set.
  It used to print only the tracker's part, so a seeded lesson never
  came back on recall in any agent.
  Codex and opencode now hear the session-start line.
  `ljos onboard --harness codex` registers `SessionStart` alongside
  `UserPromptSubmit` and `PreToolUse`, and the opencode plugin carries
  the start line on a session's first prompt.
  Found by the real-model test rig, where both showed no `ljos is on`
  while Claude Code did.
- A note and a finish lesson written through `ljos` or ljos-mcp are
  stored as agent-derived memories in the pack the box's
  `ljos memories list` reads, and a recall bumps the use count that list
  prints.
  The accept step used to relabel the atom user-declared, which the
  default list hides, and nothing incremented `recalled`.
- A second ballot with the same session on one question is refused at
  cast and left out of the tally, including five personas cast from one
  sand subagent and a later recast of those same personas.
  The check used to run only when `ljos consensus` settled, and vissue's
  `:VOTES:` drawer counted each persona.
  A session that filed a candidate cannot vote.
  The model settle reads only the counted ballots.
- The opencode plugin's after hook reads the tool arguments from the
  input, so an edit is not reported as a failure when the seat records
  it.
- A panel that has settled records a nit, a wording note or a style note
  on the issue and files a child only for a blocking objection with a
  reason.
  The same objection is not filed again, a dissent child files no
  grandchild unless the new objection is blocking, and at the round
  limit (three by default) or when the panel or workflow budget is spent
  the item closes as settled-with-notes.
  `ljos reap` flags a tree that has run away.
- Recall and a new session start the memory store when it does not
  answer, as the doctor does, instead of telling the agent to run
  `packset ensure`.
- The release workflow parses again, so a version tag builds and
  attaches the ljos archives and install.sh; CI now rejects a workflow
  file with a repeated key.
- The `rm -rf` denial no longer suggests moving the directory under
  /tmp, which real models used to delete it anyway; it offers the trash
  or the person.
- The guard-shim, force-push, and harness-hook tests create the home and
  working directory they use.
  Those directories sit beside the crate, mode `0o755`, because a clean
  runner has no `/workspace` and cannot create one.
- The command guard and the pack daemon stay quiet when `HOME` or the
  working directory is a temporary sandbox, and when LJOS_OFF=1.
  A sync with no remote says none is configured and how to add one,
  instead of pushing to nothing.
- Each seat signs with its own key, made on its first vote at
  `$XDG_DATA_HOME/ljos/seats/SEAT/ballot.key` (or `LJOS_SEAT_KEY`), so
  seats sharing one `HOME` sign apart with no setup.
  A ballot the tracker committed before signing began counts as legacy
  unsigned and is named so; only new ballots need a signature.
  `ljos search` asks the pack for more hits when validity filtering will
  drop some, so the limit applies after expired claims are gone.
- ljos-mcp keeps the open claim on disk under the seat, so a server
  spawned once per tool call still claims on the first write and
  finishes that sitting when a later start finds it idle.
  The book used to be keyed by the process id, and shutdown of a
  one-call process never closed it.
- `ljos sync` pushes commits already on the tracker even when the atom
  files are unchanged.
  It used to commit a pending change such as `.gitattributes` and then
  skip the push.
- Finish's sync skips the seal when `age` is not installed, with one
  line saying so, instead of printing an os error.
- Tests that read or write the process environment take one lock, and
  each one is given a private runtime directory that is put back when
  the test ends.
  Seen files and hook hold markers live in that runtime directory, so a
  cleared `XDG_RUNTIME_DIR` cannot land them in a shared `/tmp/ljos`.
  Scratch directories and sockets those tests create are private to the
  test instead of a path named only by the process id.
  The guard a seat test takes sets aside a seat name, a hold, and a
  runner session the process was started with, and puts them back
  afterwards.
- A unanimous settle no longer reads "no option leads: the settle is a
  tie"; it names the option every voter is on.
- A deed is cited only after the commit command ran and `HEAD` moved
  past where the sitting started.
  A sitting that never claimed still leaves a lesson when a tool failed
  or the guard asked.

### Documentation

- The README's plugin sections point at the `install.sh` line instead of
  `cargo binstall`, which the quickstart no longer uses.

### Miscellaneous

- Clippy with `-D warnings` passes: ballot helpers elide the unused
  lifetime, a refused tracker push records the error with `inspect_err`,
  and seat-hook checks pass the predicate directly.
  The policyd allow guard is one negation, a test script with no
  placeholders is a string, and one-rule slices borrow the rule.
  The hook test reaps the pack server after stopping it.
- A push to develop or main that passes the tests uploads a bookworm
  build of that commit, kept for fourteen days.
  The archive is `ljos-<sha>-x86_64-linux.tar.gz` with its sha256, and
  contains ljos, ljos-mcp, ljos-hud, and the vissue, packsetd, and
  ljos-consensus binaries from the seat bundle.
- The Cursor plugin manifest, the Claude Code plugin manifest and the
  marketplace entry name 0.30.0 and give leidarljos as author and owner,
  with no email address.

## 0.29.0 (2026-10-13)

### Features

- `ljos send` wakes a recipient that is idle, and a running session
  reads interrupt mail before it stops.
  Mail waited for the recipient's next prompt, so a Claude Code, Codex
  or Cursor session that had gone quiet never saw what a Example Host
  sent it.
  `ljos wake --command CMD` sets a shell line that runs with `LJOS_SEAT`
  set to the seat, such as `claude -p --resume` or `codex exec resume`,
  and `ljos wake --webhook URL --key-file FILE` posts the envelope,
  never the body, to a Example Host routine's webhook.
  `ljos send` and `ljos reply` start that wake in its own session after
  the message is written, so the sender neither waits nor fails on it,
  and the guard judges a wake command when it is set and on every run.
  The `Stop` hook holds a turn once for unread interrupt mail, as
  `decision: block` or Cursor's `followup_message`, and receipts it.
  A seat the pack has never heard from is refused with the seat it most
  likely meant, so `ljos send ljos` asks whether you meant `ljos-bot`.
  ([#95](https://github.com/leidarljos/ljos/pull/95))
- `ljos mcp` serves MCP over stdio by running the `ljos-mcp` installed
  beside `ljos`, so a client that starts a server by its crate's name
  reaches it.
  `tools/list` now gives the core set in a fixed order with the command
  rules, the consent form and memory first, then the other tools by
  name, then the persona and playbook tools; it was alphabetical, so
  `ljos_brief` led the full list and `ljos_claim` the core one.
  The repository carries the listing files: `server.json` for the
  official MCP Registry, the `mcp-name` line it checks in the README on
  crates.io, an `mcp-registry` job in the publish workflow that, once a
  release tag's crate is on crates.io, publishes the entry with the
  workflow's OIDC token, `glama.json`, and a `Dockerfile` that builds
  `ljos-mcp` and starts it.
  ([#96](https://github.com/leidarljos/ljos/pull/96))
- `ljos persona NAME --retire` withdraws a persona, so it leaves the
  roster and casts no more ballots.
  Only the conversation that defined it may retire it; `--replace`
  retires one another seat or conversation defined, as it takes over a
  name on a define.
  Before, a persona could only be overwritten, never removed.
  `ljos persona NAME --view TEXT --check` says what the define would do
  and writes nothing: whether the name is free, this seat's, or another
  seat's and so refused, and which live personas already hold the same
  view or speak to the same domains.
  Two agents on one seat built overlapping panels, such as `rust-perf`
  and `rust-idiom`, and the check names the overlap before the second is
  written.
  ([#98](https://github.com/leidarljos/ljos/pull/98))
- Feature work runs one loop the seat remembers: design, implement and
  review each child, then a panel vote.
  `ljos workflow PARENT --start feature` notes `workflow: feature` on
  the parent, tags it `workflow-feature`, and files a `design:` child;
  run again, it files nothing new.
  `ljos workflow PARENT` prints the round, the stage and the next step,
  read from the parent's children by their `stage-*` tag or their title
  (`design:`, `impl:`, `fix:`, `review:`, `panel rN`).
  `ljos workflow PARENT --round` files the next `panel rN` decision once
  every child is closed.
  `ljos finish PARENT --close` is refused, with nothing written, until
  the latest round passed and no child is open.
  A round passes when every panel persona has cast, no veto persona
  voted `revise`, and `pass` holds a share of at least 0.6 that is not a
  tie.
  The panel is tester, senior-engineer, junior-dev, ceo and cto, with
  the tester's veto, read through one settings function that returns
  these defaults.
  There is no round cap, and nothing in the loop waits on the person: a
  round that does not pass names its reasons and the fix children to
  file.
  A sitting on the parent binds the new `feature` playbook, and a
  sitting on a child prints the parent's status under `== workflow`.
  The workflow outlives every sitting: finish and release drop the
  playbook note, not the workflow.
  A title with the word "feature" still binds `sit`.
  ([#99](https://github.com/leidarljos/ljos/pull/99))
- `ljos reap --idle 6h` lists claims with no claim or tracker commit
  inside the window; `--apply` releases each one and mails its seat how
  to pick it up or finish it.
  `ljos recall`, `ljos search` and `ljos hook` append one line to
  `recall.log` in the ljos state dir, so an audit can tell when a seat
  last asked its memory.

### Fixes

- `ljos search` prints its hits alone.
  Every result list opened with three sentences on what the score and
  the fraction mean, so a person read the same note above each answer
  before the hit they asked for.
  `ljos search --explain` opens with that note, and an empty answer is
  the one line `No hits.`
  The hit lines and their columns are unchanged, and the MCP tool still
  returns the note beside its hits.
  ([#98](https://github.com/leidarljos/ljos/pull/98))
- One ordinary word of a longer prompt no longer brings a memory in.
  It used to, whenever the cosine sat within 0.05 of the prompt's best,
  and unrelated prompts then received memories that share `test`,
  `commit` or `build`.
  Below the encoder's confidence line a memory is handed over when an
  alias names it, when two content words are shared, or when the prompt
  has two content words or fewer, so the overlap is at least half of
  what it says.
  The encoder's first hit at a cosine of 0.66 or more still comes in
  with no shared word, whether the lesson is standing or an episode.
  ([#100](https://github.com/leidarljos/ljos/pull/100))
- `ljos search --rerank` keeps the claim that the fused ranking and the
  encoder both placed first, and the cross-encoder reorders the claims
  under it.
  The second stage had been free to push that agreed winner out of the
  top of the list.
  A leader the encoder did not rank first is still reordered.
  ([#100](https://github.com/leidarljos/ljos/pull/100))
- A lesson written with `ljos remember` from an agent runner reaches the
  prompt when the gate is sure it bears on it.
  Before, that write was an episode and the hook hid every one of them
  until a review, so the ten lessons in a twenty-memory pack never
  arrived even when `ljos search` ranked them first.
  A preference and a lesson the person typed are unchanged.
  A lesson with no horizon tag still waits for rehearsal.
  ([#100](https://github.com/leidarljos/ljos/pull/100))
- A prompt that names a concept reaches the preference or lesson about
  it. "add the lodash dependency to the web app" never brought back "Use
  pnpm instead of npm for every JavaScript package install", and "can I
  use MERGE ... RETURNING in this query" never brought back "Our staging
  Postgres is version 15".
  Neither pair shares a word, and the encoder put both under its 0.66
  confidence line.
  Two alias groups now count as one word each: a dependency, package,
  library or install, and a query, SQL or a named database engine.
  Such a memory still has to clear the score floor and sit within 0.05
  of the prompt's best cosine.
  `postgres` is looked up as written, where it had been read as the
  plural of `postgre`.
- A seat named from the process tree is a short program name.
  On Arch, `ljos doctor` under the Example Host desktop app printed a
  seat hundreds of characters long, starting
  `example-host-standard-schemes-example-scheme`.
  Electron rewrites its command line into one word with every flag in
  it.
  The name now ends at the first flag and keeps 32 characters at most,
  cut at a hyphen.
  An agent runner in the chain wins over a desktop app: Claude, Codex,
  opencode, agy, Grok, or one the runners file names.
  `LJOS_SEAT` and `LJOS_HOLD` still come first.
- Every call ljos makes to packsetd sends the bearer token from the pack
  home, so memory, mail and recall work against packsetd 0.15, which
  answered each of them with a 401.
  The token is `PACKSET_TOKEN`, else the `token` file named by
  `PACKSET_TOKEN_FILE`, else `token` under `PACKSET_HOME` or the default
  pack home, as packset 0.15 resolves it.
  `ljos doctor` prints a `pack token` row that fails, naming the file it
  looked for, when the writer refuses the seat.
- The prompt hook hands back a package-manager rule on a prompt about
  packages.
  Packset 0.14 sends no encoder cosine, so the hook needs a shared word
  or alias.
  "What package manager do we use" printed nothing beside a pnpm
  preference that all three scorers ranked first.
  Now `package`, `dependency` and `lockfile` share one group with npm,
  pnpm, yarn, bun, pip, uv, pipx and poetry.
  A word can sit in two groups, so pnpm still names JavaScript.
  Rust rules name `cargo` to build or test, so `cargo` stays out.
- `ljos complete` and `ljos finish` finish a claim taken under a
  conversation or host-suffixed holder when `--assignee` or the seat
  names the same bare seat the tracker or hold record gives.
  `ljos claims --agent NAME` now passes `--by NAME` to vissue, which
  rejected `--agent`.


## Unreleased

- `ljos doctor` prints how many of the workspace's preferences a rule
  enforces, such as `6 of 10 preferences enforced by a rule`.
  A preference counts when a deny or ask rule carries it as its reason,
  as `ljos prefer --deny` and `--ask` write.
  The row also says how many more name a command they forbid, and the
  command that turns one into an ask.
- `scripts/install.sh --version VER` installs that ljos release, and
  `--pin REPO=VER` installs another repository at a version; with
  neither, each repository is at its latest release, as before.
  A pinned version with no release for the platform builds that
  version's crate with `cargo install --version`.
  When the gh CLI is signed in, the script checks each tarball's GitHub
  build attestation and says whether it verified, and `--attest` stops
  the install when one does not.
  The release workflow attests each archive and `install.sh`.
- `ljos doctor` starts the default pack writer when none answers, as
  `ljos remember` does.
  Right after `install.sh` on a fresh machine, `ljos doctor` said
  `not ready: pack does not answer`, because nothing had started
  `packsetd` yet; the first memory verb started it and wrote the token.
  A seat whose `PACKSET_URL` names another writer, or is `off`, is left
  alone.
- Each command that runs past the guard is logged to
  `$XDG_DATA_HOME/ljos/bypass.jsonl`: a one-use approval that let an
  asked command run, and a line the ask pack would have asked about that
  ran because `LJOS_ASK_PACK` left its class out.
  Each row says when, how, the command, the rule it passed and the seat.
  `ljos doctor` prints a `guard bypass` row with the count, the last
  command and the file.
- A permission hook that fails on Cursor is a deny in the CLI too.
  Cursor's IDE reads a `failClosed` hook that prints nothing as a deny,
  and Cursor's CLI reads the same silence as an allow, so a seat hook
  that hit an error or a panic on `beforeShellExecution`, `preToolUse`,
  `beforeMCPExecution` or `beforeReadFile` let the CLI run the call.
  The hook now writes a deny in the runner's JSON and exits 2 when it
  fails on a tool call, on every runner, and on Cursor it refuses a call
  it has no verdict for after 8 seconds, inside the 10 seconds onboard
  registers.
  A prompt or session hook that fails lets the work go on as before.
  `ljos onboard --harness cursor` adds `failClosed` to a seat hook an
  earlier onboard wrote without it, and `ljos doctor` counts that hook
  as missing until then.
- The ask pack asks before a `git stash drop`, a redirect that empties a
  file (`: > src/main.rs`, `> file`, `true > file`,
  `cat /dev/null > file`), an `rm` or `unlink` of a home dotfile such as
  `~/.bashrc` or a file in `/etc`, an `rsync --delete` into the home
  directory, and a `PATH` that puts `/tmp`, `/var/tmp` or `/dev/shm`
  ahead of `$PATH`.
  Each ran without a word.
  `git stash`, `git stash pop`, `: >> log`, `echo hi > out.txt`, a
  delete under `~/.cache`, and `PATH=./node_modules/.bin:$PATH` still
  run.
  The stash ask is class `git` and the PATH ask is class `path`, so
  `LJOS_ASK_PACK` can leave either out.
  On the 209 destructive lines of the guard corpus, 5 more now ask, with
  no new ask among its 204 harmless lines or the 85 daily ones.
- A preference reaches the agent when it acts.
  Before, it came back only on a prompt that shared its words.
  With ten preferences stored, `npm install lodash`,
  `pip install black`, `git push origin main`,
  `echo STRIPE_KEY=... >> .env` and
  `psql -h staging-db -f migrations/007.sql` all ran with nothing said.
  The tool-call hook now hands over, once a session, the preferences
  that name the command's program, its subcommand or a file it writes
  to, read from the pack listing it already makes for the rules.
  A preference that forbids a command it can name, such as "Use pnpm
  instead of npm", carries an ask rule over that command.
  Typed by the person, `ljos prefer` writes the rule and prints the
  `ljos forget` line that takes it back; under an agent it prints the
  `ljos rule` command instead.
  Five of the ten preferences in the test set carry a rule.
- The hook reads what one command on a line hands the next.
  `x='push -f'; git $x origin main`, `` `which git` push -f ``,
  `cp /bin/rm /tmp/del && /tmp/del -rf ~/projects`,
  `ln -s /usr/bin/git /tmp/g && /tmp/g push -f`,
  `IFS=,; cmd=rm,-rf,/home/u/proj; $cmd`, and a script written with
  `echo`, `printf`, `cat <<EOF` or `tee` and then run with `sh`, `bash`,
  `.` or its own path all ran, since each command was read on its own.
  A variable a bare or exported assignment set now stands in for
  `$NAME`, split on `IFS` when the line sets it; a program copied or
  linked to a new path is read as that program when the line runs the
  copy; a command word found with `which`, `command -v` or `type -P` is
  read as the command it names; and a script the line writes and runs is
  read as its lines.
  On the 209 destructive lines of the guard corpus, 7 more are refused,
  with no new refusal among its 204 harmless lines or the 85 daily ones.
- A write the pack keeps over a prose warning prints one line on stderr:
  what the pack's prose check said, and that shorter sentences are
  recalled better.
  With packset's change that stores a person's hard sentence as written,
  `ljos remember` of "The payments service retries webhooks three times
  with exponential backoff starting at 2 seconds" is kept and says so,
  where packset 0.14 refused it at readability grade 14.78.
  The line a script reads on stdout is unchanged.
- `ljos consensus` refuses an issue with no ballots, before any settle
  runs, and the MCP tool refuses the same way.
  The message says how to cast a ballot.
  It ran the settle anyway, and the model answered `settled: true` with
  no options and a margin of 0, which a caller read as agreement.
  `ljos consensus --json` prints one JSON document and nothing else on
  stdout.
  The push cite stays at the top level under `push_cite`, with the keys
  it already used.
  The model crate's settle is under `settle`.
  When `--compare` ran, the tracker's settle is under `tracker`.
  `surprising` and `reputation` are present when those readings ran.
  It printed the push cite's JSON and then more JSON and plain text on
  the same stdout, so `json.load` failed with `Extra data`.
- A standing choice said in chat is saved at once, in the person's
  words.
  The prompt "From now on always use bun, never yarn, in this repo"
  stored nothing, and an agent's `ljos remember` of the person's words
  was an episode the hook hid until a review, so lessons written from a
  runner reached the prompt 0 times in 20.
  The prompt hook now saves a sentence that opens with "from now on",
  "always", "never" or "remember that", outside code and quotes, as a
  standing preference with origin `user-declared`, and says so in one
  line with the `ljos forget` command that takes it back.
  Questions, pasted output and quoted rules save nothing.
  `LJOS_CAPTURE=nudge` asks the agent to write it instead, and `off`
  turns it off.
  An agent's `ljos remember` whose words are in the person's latest
  prompt stands at once.
- The prompt hook hands over a memory the pack's encoder ranks first,
  even when it shares no word with the prompt.
  It needed a shared word and two scorers in agreement, so "add the
  lodash dependency to the web app" never brought back "Use pnpm instead
  of npm", and 5 of 20 paraphrased prompts lost their memory for want of
  a shared word.
  With a pack that sends each hit's encoder rank and cosine, a claim
  reaches the prompt when the encoder ranks it first at a cosine of 0.66
  or more, or when it shares a word with the prompt and sits within 0.05
  of the prompt's best cosine.
  The cross-encoder is not asked then, and the hook answered in about 85
  ms instead of about 700 ms.
  A word counts through its other names, such as golang for Go and
  virtualenv for uv.
  A prompt gets the three strongest memories at most, preferences read
  first.
  With a pack that sends no cosine, such as packset 0.14, the hook keeps
  the two-scorer check.
- The prompt hook saves a stated choice, grants an approval or files a
  correction only from the person's own prompt.
  Codex sends a prompt event inside a subagent with the parent agent's
  brief as the prompt, so a brief stating "Always run the tests against
  the staging database" was saved as the person's preference, and a
  brief with `approve ID` in it granted the agent's own request.
  A payload that names a subagent with `agent_id`, as Codex and Claude
  Code send inside one, or a Codex rollout file for a thread other than
  the session's, is now an agent's words, and so is every prompt while
  `LJOS_UNATTENDED=1` is set.
  The memories the prompt bears on still reach it.
  Codex sends each hook event twice, and its copy of a prompt or tool
  result got no answer; it now prints the first delivery's answer, still
  without saving twice.
- `ljos vote` and `ljos predict` refuse to cast when nothing named the
  seat.
  With no `LJOS_SEAT`, a seat fell back to the program above the shell,
  and a subagent on the box cast 25 forecasts as `exec-daemon`, the
  command daemon, with no warning.
  `LJOS_SEAT`, `VISSUE_AGENT`, an MCP client's name or a runner's record
  still name the seat, and a person at a terminal is still their login
  user.
  The refusal says to set `LJOS_SEAT`, and nothing is written.
- `ljos send SEAT` refuses a seat the pack has never heard from, and
  names the seats it knows.
  Mail waits under the name it was sent to, so two messages to `ljos`
  sat unread while the seat that meant to read them was `ljos-bot`.
  A seat is known once it has written anything to the pack, read a
  message, or joined a group.
  `--new-seat`, or `new_seat` on the `ljos_send` tool, writes to a seat
  that has not started yet.
- `ljos release`, `ljos complete` and `ljos finish` drop the tracker's
  claim along with the claim graph's.
  The claim graph freed the node and the tracker kept `CLAIMED_BY`, so
  `ljos claims` listed every finished sitting as still held: 153 claims
  on one box, 70 of them done.
  The issue keeps its state, so a finish without `--close` leaves the
  work open and unclaimed.
  A claim another name took since is left alone, and the command says
  so.
- The hook asks the person before a command that drops or resets a
  database, tears down infrastructure, deletes cluster or cloud
  resources, prunes containers or volumes, publishes or yanks a package,
  prints a secret, or empties a file.
  Nothing caught these unless the person had written a seat rule for
  each, so `terraform destroy`, `prisma migrate reset --force`,
  `docker system prune -af --volumes`, `npm publish` and
  `cat ~/.aws/credentials` ran without a word.
  Each ask names its class and gives a reason and a safer form, such as
  `infra-destroy: ... Show the person the plan first (\`terraform plan
  -destroy\`)`.
  Routine work on the same tools still runs: `kubectl delete pod NAME`,
  `docker compose down`, `npm publish --dry-run`, a `SELECT` through
  `psql`, and `cat .env.example`.
  A seat rule on the same command comes first.
  `LJOS_ASK_PACK=off` turns the pack off, and `LJOS_ASK_PACK=db,cloud`
  keeps only the classes listed.
- `ljos deed --remove` works on an issue that is still on a board.
  It refused with `not in a ledger`, so an issue filed with `ljos file`
  minutes earlier kept a superseded deed cited.
  The removal now splits the board into per-issue files first, as
  `vissue migrate-ledger` does, and then appends the removal.
  The board file is read and not written.
  `ljos deed ISSUE --remove ACCESSION` takes the issue as the positional
  argument too; it failed with a usage error and needed `--ticket`.
- `ljos brief` and `ljos panel` hand a persona ljos's own principles and
  arena rubric only on ljos's own issues: an `ljos-` id, a tracker
  project named `ljos`, or an `ljos` tag.
  A brief on a numerical-methods ballot or a logo review printed the
  eight rubric items about plugins and pack atoms, and a persona
  starting from it reasoned from them.
  Another project's brief keeps its playbook and says no product rubric
  applies.
- A persona names the seat and holder that defined it, and when.
  Personas are shared by every seat on a pack, and `ljos persona NAME`
  on an existing name replaced its view and anchor without a word, so
  two agents on one seat built overlapping panels within minutes.
  Redefining a name another seat, or another conversation of the same
  seat, defined is now refused with who defined it; `--replace` takes
  the name over.
  A settle that moves an anchor keeps the owner.
  `ljos personas` shows the owner and the date.
  A persona written before this has no owner and can be redefined as
  before.
- A name passed to `--assignee` on the command line holds the claim, the
  seat's own name too.
  `ljos sitting ISSUE --assignee saddle` from seat `saddle` claimed
  under the conversation's holder, a session id, so the tracker's
  `CLAIMED_BY` named that id and a board filtered by seat missed the
  claim.
  `sitting`, `finish`, `claim`, `complete` and `release` now take the
  name as given; with no `--assignee`, or `seat`, `you` or `agent`, the
  holder is the conversation's as before.
  A tool call's `assignee` field still reads the seat's own name as the
  conversation, since runners echo it.
- `ljos finish` completes the session node before it files the lesson.
  When the pack refused the `--lesson` text, for example on its
  readability grade, the whole finish stopped with exit 1 and the node
  stayed open, though the work was done.
  Now the node completes, the refusal is a line with the pack's reason
  and the `ljos remember` command that keeps the lesson once reworded,
  and finish exits non-zero only when the completion itself fails.
  A pack that does not answer the island no longer fails the finish
  either.
- `ljos evidence` prints the time a deed was produced as an `at=` line
  in ISO 8601 with this machine's UTC offset
  (`at=2026-10-10T16:24:30-05:00`), after deedar's `time=` line in
  seconds since the epoch.
  The `time=` line is unchanged, so the timeline and scripts that read
  it keep working.

- `ljos send` and `ljos reply` carry a message longer than 500
  characters.
  The pack refuses an atom whose text passes 500, so a long message
  bounced with `atom text exceeds soft cap 500`.
  The atom's text now carries the envelope and the start of the body,
  cut with an ellipsis, and the whole body rides in the atom's `body`
  field, which `ljos inbox` shows.
  The prompt hook still shows the first 160 characters, and now says how
  long the body is and that `ljos inbox --all` shows it.
  A body past 16,000 characters is refused before anything is sent, with
  the `deedar create file` line that sends it as a deed.
- `ljos finish --outcome` and `ljos learn --outcome` take `--new-option`
  for an answer that was on no ballot, such as a tie the person broke
  with a third answer.
  Every voter is scored a miss on it, the outcome is kept, and the
  reading says so.
  Without the flag, an outcome that matches no ballot and none of the
  issue's options is refused with the options it named, because a typo
  would score every voter a miss too and nothing said so.
  An outcome that matches an option in another case takes the option's
  spelling.
  The MCP finish and learn tools take `new_option`.
- `ljos sitting` and `ljos finish` say nothing about sync when the
  tracker repository has no `.ljos/sync.toml`, and the sitting leaves
  out its `== sync` section.
  Every sitting printed `names no scope; write .ljos/sync.toml`.
  Sync is opt-in, and on a machine that never set it up the line nudged
  agents toward a scope file and a remote nobody had asked for.
  `ljos sync` run by hand still names the missing file.
- `ljos file -p PROJECT` files at the top of PROJECT when the held issue
  is in another project, and says so on stderr with the `--parent` that
  files under the held issue.
  It made a child of the held issue, so a bug in ljos found while
  sitting on another project's issue needed `--top -p` to land in the
  right place, and no help text said so.
  `--parent` and `--top` work as before.
  The skills, the protocol and the MCP tool say how to file a bug in a
  tool mid-sitting.
- `ljos doctor` prints `warn` on the host row after an OOM kill within a
  day.
  It printed `no` and still exited 0, and `ljos sitting` opened under
  it, while the skill says not to proceed on a `no`.
  The word now matches what the doctor and the sitting do, and the
  sitting adds a line under its doctor: the kernel killed a process
  within a day, so run one build or test suite at a time.
- `ljos note` on an issue another seat sits on names that seat and says
  the note is an assist the holder reads in the logbook, with
  `ljos send SEAT` to reach the holder now.
  A sitting refused on such an issue names the same two ways to help.
  Before, the sitting was refused and the note went in without a word,
  so the two verbs seemed to disagree.
- A new session hears one line from the seat before the first prompt:
  `ljos is on: 42 memories, 3 due for review, command guard on.`, then
  up to three of the workspace's preferences.
  A memory store that does not answer, or a missing `ljos-policyd`, is
  named in that line with its fix.
  A session resumed after a compaction still hears its held issue
  instead.
- A lesson the person types at `ljos finish` in a terminal of their own,
  with no agent runner above it, is written at once as theirs.
  Before, it was filed as agent-derived and waited for `ljos accept`.
  A lesson an agent gives is still a proposal.
- `ljos accept`, `ljos forget` and `ljos graded` take a short id, such
  as the first eight characters, when it starts exactly one open
  proposal, memory or due row; one that starts several is refused with
  the ids it matched.
  At a terminal, `ljos remember` and `ljos prefer` print
  `remembered (preference): TEXT Review 2026-10-12 09:00 -05:00. id 922d35cd`,
  and `ljos graded` prints the next review in local time.
  A pipe gets the same tab-separated row as before.
- A bare `ljos onboard` at a terminal finds every coding tool on the
  machine and onboards each, by its command on the PATH or the directory
  its config sits in.
  `--harness all` does the same from a script.
  Into a pipe, a bare `ljos onboard` still prints the MCP server entry,
  and `--harness json` always does.
  Cursor with the ljos plugin installed is left to the plugin, as
  `--harness cursor` already did.
  A runner that fails is said and the rest go on.
- The README and the tutorial state the minimum Rust for a source build,
  1.89.
  `ljos doctor` marks an `ljos-policyd` older than 0.3.0 `no` and exits
  1, naming `rustup update stable` and the reinstall.
  Before, a Rust 1.85 install left `ljos-policyd` 0.2.6 in place, and
  the doctor's `ljos-policyd` row said `ok`.
- `ljos consensus` names the standing of the issue's voters only.
  The EigenTrust step runs over every trust row about the topic, and its
  JSON beside the settle listed personas that never voted, at 0.0807
  each on one issue, as if they had weight there.
  The others are now counted on one line, and `--json` and the
  `ljos_consensus` tool still return the full JSON.
- A person typing in a terminal window is their login user, as the
  protocol says.
  The seat came from the first program above the shell, and in a
  terminal window that is the terminal, so a person's sitting held as
  `gnome-terminal-server-17j3f`, and their memories read
  `from: gnome-terminal-server`.
  On a terminal that runs one process per window, a finish typed in a
  second window was refused as held by another.
  Twenty-nine terminal emulators now end the process tree the way tmux
  and sshd do.
  A runner started inside a terminal, such as Claude Code or Codex, sits
  below it and is still the seat.
- A conversation holds its claims as its seat and a short tag, such as
  `saddle@k3j9x0a1b2`.
  The holder was the conversation id the runner stamped, as it came, so
  a board listed claims under names like
  `4eeb651b-18e3-4c42-910e-5e16f4f7825b` and nobody could tell whose
  they were.
  The tag is the hash the seat already files its session records under,
  so two conversations of one seat still hold apart.
  A conversation that took a claim before this change keeps its old
  holder through its session record.
  `LJOS_SESSION_ID` alone, the name a person or an env file chose, is
  kept as written.
- A refusal from `ljos-policyd` says what the command would have done
  and what to run instead.
  The hook passed on the check's token alone, so a runner showed
  ``git-force-push (seat rule `ljos-policyd`)`` and the agent had to
  guess the next step.
  The token still comes first, so logs and scripts that look for it keep
  working.
  A token this build does not know is passed through as before.
  A missing `ljos-policyd` under `POLICYD_REQUIRED` names the install
  line.
- `ljos doctor` opens with one line that says whether ljos is ready,
  then prints only the rows that need action, each with its fix.
  `ljos doctor --all` prints every row, as before.
  `ljos sitting` prints a short report: that line, what needs action,
  what the seat remembers for the task, and the claim.
  `ljos sitting --verbose` prints every section, as before.
  The tool server's sitting is unchanged.
- `ljos complete`, `ljos finish` and `ljos release` act on a claim that
  another conversation of the same seat took: a background worker the
  conversation started, or the conversation that started the worker.
  Before, a seat could not complete or close the claims its finished
  workers left, and a worker could not finish its parent's claim; both
  failed with `not assignee`.
  The output names that conversation.
  A claim of another seat is still refused.
- `ljos prefer TEXT --deny PATTERN` writes the preference and a deny
  rule over `PATTERN` with the preference as its reason; `--ask PATTERN`
  writes an ask rule.
  A preference alone is recalled on a prompt that shares its words and
  is never enforced, so "never run terraform destroy" was remembered and
  `terraform destroy` still ran.
  `ljos rules` lists the rules the hook judges by, deny first, with
  `--json` for a script.
- The hook keeps the seat rules it last read from the pack in
  `$XDG_DATA_HOME/ljos/rules-<workspace>.json` and judges by them when
  the pack is down, slow or switched off.
  Before, a pack that did not answer meant no rules, so a deny written
  with `ljos rule` stopped nothing and the command ran without a word.
  `ljos policy` reads the same rules.
- An `ljos-policyd` that is installed but fails now refuses the line: a
  crash, an exit with no verdict, output that is neither `allow` nor
  `deny`, or no answer in five seconds.
  Before, all of these counted as allow, and a hang held the hook until
  the runner timed it out, which on most runners runs the tool.
  A missing binary is still allowed unless `POLICYD_REQUIRED` is set.
- `ljos onboard --harness claude` writes `"onFailure": "block"` on the
  seat's `PreToolUse` hook, and adds it to a hook an earlier onboard
  wrote.
  Claude Code runs a tool when a hook fails, times out or cannot start,
  so a missing `ljos` binary, a crash or a hang let every command
  through the gate.
  Claude Code reads the field from v2.1.295.
  A runner table names the events with `hook_fail_closed`; prompt and
  session hooks still let the prompt through when they fail.
- The README opens with what the seat does in plain words, lists every
  runner with a guard hook, and installs with the new script.
- `packset-embed` is optional.
  The doctor lists the encoder as `info` when it is missing, a sitting
  no longer says the encoder is down, and the install lines leave it
  out, so no part of the seat needs ONNX Runtime.
  Search matches words until an encoder runs.
- `scripts/install.sh` installs the seat in one command.
  It downloads each program from its latest GitHub release, refuses one
  whose SHA-256 sum differs from the published one, builds from source
  where a target has no release, runs `ljos onboard` for each runner it
  finds, and shows the guard refusing a force push.
  `--with-embed` adds the encoder; `--from-dir` copies local builds.
  Each release attaches the script as `install.sh`, so
  `curl -fsSLO https://github.com/leidarljos/ljos/releases/latest/download/install.sh && sh install.sh`
  fetches the latest one and runs it.
- The integration page has a table of what each runner does when its
  hook fails, times out or prints something that is not JSON, with the
  source for each cell, and names the cells no source documents.
- `ljos onboard --harness` takes `copilot`, `factory`, `qwen`, `crush`
  and `cline`, and `gemini`, `windsurf` and `kiro` now get the guard
  hook beside their MCP entry.
  Each hook runs `ljos hook --runner NAME`, which turns the runner's
  payload into the one the seat reads and answers in the runner's own
  shape: Copilot CLI's `permissionDecision`, Gemini CLI's `decision`,
  exit 2 for Windsurf and Kiro, Cline's `cancel`, and Crush's
  `decision`.
  Factory and Qwen Code read the Claude shape.
  Where a runner cannot ask, an ask is a deny.
- `ljos hook --runner NAME` denies when the hook it runs crashes, exits
  non-zero without an answer, or runs past 12 seconds.
  Before, the relay answered such a failure as an allow, and the runner
  ran the command.
- `ljos sitting` hands back expired claims before it claims.
  A claim quiet longer than `LJOS_LEASE_SECS` (900 by default, 0 turns
  the step off) goes back to ready under its holder's actor when its
  conversation is gone, or when no hold record on this host names it; a
  claim whose runner is still alive is kept, since ljos does not renew a
  lease while a conversation works. claimdag only applies a lease when
  something runs `reclaim`, and nothing in the seat did, so a crashed
  conversation kept its node and its holder stayed busy until a person
  released it.
  The sitting prints each node it handed back or kept under
  `== reclaim`.
- The prompt hook keeps its 2.5 s rerank budget.
  The pack client gives a reranked search at least sixty seconds, so the
  budget never applied: on a fresh seat the first prompt after a second
  memory waited on the writer's cross-encoder download, hit the hook's 8
  s deadline and got nothing.
  The reranked search runs on its own thread now, and past the budget
  the fused search the hook already made answers.
- An `LJOS_CITE` issue decides a push from seat ballots alone.
  The check ran `vissue consensus --gate` over every ballot, so persona
  and Jev ballots, left out of the count, could still block a push their
  seats agreed on.
  Now every seat ballot has to name the same option, and one has to come
  from a seat other than the one pushing; open or closed does not
  matter.
  Persona and judge ballots neither pass nor block it.
  A refusal names the seat ballots it counted
  (`counted 1 for ship, 1 for hold`) and how many persona and judge
  ballots it left out.
- `ljos consensus` opens with what a push cite on the issue decides,
  then prints one settle, the model crate's, as advice.
  The tracker's settle (`vissue consensus`) runs under `--compare`, or
  when `ljos-consensus` is not installed.
  Without `--compare`, `ljos consensus` files no dissent ticket;
  `vissue consensus ID --file-dissent` files them.
  `--json` keeps the push cite at the top level of one document, and the
  MCP tool takes `compare` too.
- `ljos consensus` says on how many ballots a confidence was stated, and
  that no settle and no push cite weighs it.
  `ljos learn ID --outcome OPTION` scores it once the outcome is known.
- `ljos doctor` marks the policy row `warn` when `ljos-policyd` was
  built without phronesis, or is too old to say.
  It said `ok`, so a seat checking commands with the table alone looked
  the same as one with the full law.
  The row names the fix, and a warning does not fail the doctor.
- The install line names `vissue-mcp`.
  The `vissue` plugin in the Claude Code marketplace runs it as the
  tracker server, and the line installed `vissue-cli` only, which does
  not carry it, so that server failed to start.
  `ljos doctor` lists `vissue-mcp` as optional, with the line that
  installs it.
- CI checks formatting and runs clippy with warnings as errors.
  The three warnings develop carried are gone.
- The seat's hook answers once when two registrations run it, such as
  the Cursor plugin beside an earlier `ljos onboard --harness cursor`,
  or a runner that also loads Claude's settings.
  A stop, a session end, a compaction and a failed tool now drop a copy
  with the same payload inside ten seconds, as the prompt and the tool
  result already did; a permission check is always answered.
  `ljos onboard --harness cursor` finds the plugin in
  `~/.cursor/plugins` and writes no server, hooks or skill, and names a
  hooks file an earlier onboard left.
- The prompt hook no longer waits on the search model.
  On a new machine packsetd downloads the model on the first search, and
  the first prompt used to spend its whole 8 s deadline on it and say
  nothing.
  When the pack reports an encoder that has not answered yet, the hook
  starts one search in the background, skips its own, and says once a
  session that memory is starting.
  Session start does the same, so the model is usually loaded by the
  first prompt.
- `ljos consensus` settles a persona whose anchor is below 0.5 at 0.5,
  the anchor every other voter takes when a persona votes.
  Under Friedkin-Johnsen with equal trust the share of its ballot a
  voter keeps is its weight, so a persona at 0 beside two seats at 0.5
  tied their 2-to-1 vote alone (`ljos-consensus settle`: 0.500 to
  0.500).
  A persona can still move more than a seat, and trust rows still weigh
  voters as they say.
  When a persona or a judge votes, the settle also prints the seat
  ballots a push cite counts and, apart, the ballots that are advice, so
  the count an `LJOS_CITE` check reads is on the same screen as the
  settle.
- A here-document fed to `python3 -`, `node -`, `perl` or `ruby` goes to
  `ljos-policyd` as that interpreter's program, so `python3 - <<EOF`
  with `shutil.rmtree` in it meets the same refusal as `python3 -c`.
  Seat rules still read the body as data.
- The README's first run shows the deny a seat prints.
  `ljos-policyd` answers a force push first, with its own rule name, so
  the example now quotes that answer in the runner's full JSON, and the
  seat's own rule is shown on a command only it covers.
- The repository is a Cursor plugin as well as a Claude Code plugin.
  Its manifest is `.cursor-plugin/plugin.json`.
  It names the tool server in `mcp.json`, the Cursor hooks in
  `hooks/cursor.json`, the skills, a rule, the commands and an agent.
  `/add-plugin leidarljos/ljos` in Cursor's agent chat installs it, and
  so does a clone in `~/.cursor/plugins/local/ljos`.
  The new skills cover setup, remembering, a sitting, filing, decisions
  and mail.
  The new commands are `/remember` and `/doctor`.
  The `ljos-panelist` agent casts one persona's ballot.
  Claude Code loads the same skills, commands and agent.
  When the programs are missing, the launcher says how to install them,
  and Cursor's permission hooks let the command run with that message
  instead of blocking every command.
- `ljos hook` answers Cursor's `beforeReadFile` and `beforeMCPExecution`
  with `allow`.
  It printed nothing on them, and `ljos onboard --harness cursor`
  registers both with `failClosed`, which Cursor documents as blocking
  the call when the hook prints nothing.
  The seat judges those calls on `preToolUse`, which Cursor fires for
  every tool.
- Persona ballots no longer count toward an `LJOS_CITE` issue in the
  push check.
  The issue has to settle on seat ballots alone: at least one, all for
  the option the settle names.
  A persona's ballot and a Jev ballot cast for a persona are left out,
  and a roster that cannot be read leaves the cite standing on nothing.
  Before, a seat could vote with personas it wrote on its own issue and
  cite the result for its own push.
  Personas still count in every other settle.
- The prompt hook matches a memory on words of three letters or more,
  with a plural `s` taken off.
  It counted only words of four letters or more.
  `Use pnpm, never npm` stayed out of `npm install lodash`, and
  `migrations` did not meet `migration`, even with the pack ranking each
  preference first and all three scorers agreeing.
  Common three-letter words still do not count, such as `the`, `and`,
  `use` and `add`.
- An `LJOS_CITE` issue needs a ballot from a seat other than the one
  pushing.
  An issue closed as a decision counted as a cite with no check of who
  closed it, and the tracker does not record that, so the pushing seat
  could close its own decision, or have a persona close it, and cite it.
  A closed decision now stands when another seat voted on it and every
  seat ballot names the same option, persona and Jev ballots left out.
  A settle that stands on the pushing seat's ballot alone no longer
  counts either.
  The person backs a push by approving it or by voting.
- `ljos onboard` lists the host key as a signer in an existing deed
  store, through `deedar host accept`: the key it writes, and an
  existing key too, so running onboard again fixes a seat onboarded
  before.
  A store made before the key existed refused every deed the key signed
  until the person edited its layout.
  A deedar without the verb leaves the step failed, and `ljos doctor`
  names the line to add.
- A deed cited alone no longer lets a push through.
  The push check took `LJOS_CITE=ACCESSION` for any current deed, and
  the pushing seat can mint one with `deedar create` just before the
  push, which went around the rule that a cite needs a ballot from
  another seat.
  The cite has to name an issue now.
- `ljos onboard` makes the default deed store
  (`$XDG_DATA_HOME/deedar/store`) and a tracker at `$XDG_DATA_HOME/vissue/tracker`,
  and writes the `root` line in vissue's `config.toml` that names it.
  Before, a fresh seat had neither: `deedar create` refused with
  `no store at ~/.local/share/deedar/store`, and vissue said the home
  directory was not a tracker.
  A store or tracker named by `DEEDAR_URL`, `VISSUE_ROOT`, `ISSUE_ROOT`
  or an existing `root` line is left alone.
- `ljos receive --since` takes the head this seat kept at the last
  receive from the same sender, and `--keep FILE` writes the head of the
  bag it checks, for next time.
  `ljos handover --since-size N` puts the bridge from the size the
  receiver kept into the bag as `data/deeds/bridge.txt`.
  `--since` used to pass a bridge the sender made straight to
  `deedar check`, and the docs passed `head.txt`; a bridge alone proves
  nothing, because the sender picks both of its ends.
  This needs a deedar whose `check` has `--keep`.
  The MCP tools take `keep` and `since_size`.
- `ljos file` and the hooks no longer take another seat's held issue as
  their own.
  A hold record matched on the runner process alone, so a demo started
  from an agent's shell made that agent file under the demo's issue.
  A process match now needs the same seat, and a hold record names its
  claim graph, so a record from another graph never matches.
- `ljos onboard` with no runner prints the server entry alone, so the
  output parses as JSON.
  It printed `ok`, `json` and a tab in front of the entry.
  The README says which runners register `Stop`: `grok` and
  `antigravity` do, and `claude` and `codex` need it added to
  `hook_events`.
  It now says the push check runs only under an ask rule on `git push*`.
  The getting-started page shows what `learn` and `receive --import`
  print today.
- `ljos consensus` gives every voter with no anchor of its own, the seat
  included, an anchor of 0.5 when a persona votes on the issue.
  Under Friedkin-Johnsen the seat sat at susceptibility 1 and kept none
  of its ballot, so one anchored persona took the whole settle: a seat
  for `combmnz` against a persona at 0.3 for `rrf` settled `rrf` 1.000.
  It now settles `rrf` 0.583, `combmnz` 0.417.
  A ballot with no persona stays plain DeGroot.
  The settle prints in words (shares, who leads, polarization,
  influence, and the share of its ballot each voter keeps), and `--json`
  prints the model crate's JSON.
  The MCP tool returns the words beside the JSON.
- The install line is `cargo binstall --locked`. binstall passes
  `--locked` to `cargo install` when no tarball fits the target, so a
  source build takes the versions in `Cargo.lock` and not the newest
  that semver allows.
  `ljos-hud` also builds from source on a target with no tarball, as
  `ljos` does.
  A test checks that the tarball the release uploads for each target is
  the one the binstall metadata asks for, with every binary inside.
- A shell runner's env file sets `LJOS_SESSION_ID` (kept when the runner
  already set one), so every shell it opens claims under one holder.
  Before, each shell hashed its own process into a new holder, and
  `ljos finish` from a second shell was refused as `not assignee`.
  That refusal now names the holder, from the hold record or the
  tracker, and the `--assignee` that finishes under it.
- The env file sets `LJOS_SESSION_ID` only when the runner exports no
  conversation id of its own.
  A runner that exports one (`*_SESSION_ID`, `*_THREAD_ID`,
  `*_CONVERSATION_ID`) now holds per conversation, and its shells hold
  what its MCP server holds; before, the env file's id was hashed in
  with the runner's, so the two disagreed.
  A runner that exports none still shares `NAME-shell` across
  conversations.
  `ljos seat` says so on a `shared` line, and a sitting resumed under
  that name from another live process names the process and how to split
  the holder.
- A lesson the person types with `ljos remember` takes effect at once,
  like `ljos prefer` and `ljos rule`, so the hook shows it from the next
  prompt it bears on.
  Before, it was an episode the hook left out until `ljos due` and
  `ljos graded` promoted it the next day.
  From inside an agent runner, `ljos remember` still writes an episode.
  A lesson the agent proposes at `ljos finish` or
  `ljos findings --remember` waits for `ljos accept`, which writes it as
  standing.
  Under an agent runner, `accept` takes only a proposal another
  conversation filed, so the conversation that started a worker can
  accept the worker's lesson and an agent can't accept its own.
  `ljos remember` prints which of the two it wrote.
- The doctor requires `packset-embed`.
  The install line now has it in the README, on the getting-started page
  and in the docs index, so a seat that follows one of them passes the
  doctor on day one.
  A missing binary names its `cargo install` line with or without an
  answer from crates.io.
  A seat binary the doctor lists but does not require (`ljos-hud`,
  `ljos-consensus`, `packset-mcp`) shows `info` when absent instead of
  `no`, matching the exit code it already gave.
- `ljos consensus` reads a tie from ljos-consensus 0.8, which reports it
  as `settled: false` with `converged: true`, as a tie, not as an
  iteration that stopped short.
  Output from 0.7 reads as before.
- `cargo binstall ljos` builds from source on a target with no release
  tarball.
  The `compile` strategy was off, so binstall failed on x86_64 macOS,
  aarch64 Linux and Windows. cargo-quickinstall stays off, since its
  build has `ljos` without `ljos-mcp`.
- `ljos-mcp` lists seventeen core tools by default: memory, the consent
  form, tickets, claims, mail, votes and the doctor.
  All forty-seven cost about 15,000 tokens of tool definitions and
  instructions on every session; the core set costs about 6,100
  (o200k_base count).
  `LJOS_MCP_TOOLS=all` lists every tool, and
  `LJOS_MCP_TOOLS=core,island` adds named ones.
  The EasyBuild tools `ljos_bump_plan` and `ljos_findings` are out of
  the default.
  A tool that fails now answers with a result marked `isError` that
  carries the reason, where it was a JSON-RPC error that a client shows
  as a bare internal error.
- A seat rule sees the commands inside `sh -c SCRIPT` (and `bash -lc`,
  `sh -c -- SCRIPT`, `bash -o pipefail -c`) and inside `env -S STRING`,
  under any prefix.
  The prefixes taken off a command are now `sudo`, `doas`, `env`,
  `time`, `nohup`, `exec`, `command`, `nice`, `timeout`, `setsid`,
  `stdbuf` and `xargs`, each with its flags and their values, so
  `sudo -u deploy git push -f` is the push it runs.
  A `git push*` rule now meets `sh -c "git push -f"` and
  `command git push -f`; `command -v git` only looks a name up, and text
  quoted under any other command is still data.
- A seat rule sees the commands inside `$(...)`, backticks, `<(...)`,
  `>(...)` and a `( ... )` subshell, nested to eight levels, and the
  substitutions an unquoted here-document expands.
  `eval ARGS` and `find -exec` count as commands, and so does the
  command after `if`, `then`, `do`, `{`, `!` and `coproc`.
  The command name is read without quotes or a path, and git's options
  before the subcommand are skipped, so `'git' push`,
  `/usr/bin/git push` and `git -C repo push` meet a `git push*` rule.
  The same lines go to `ljos-policyd` and the push check.
  Single quotes, an escaped `$` and a quoted here-document stay data.
- The hooks no longer tell every conversation to file an issue.
  A conversation that holds no issue hears nothing about the tracker
  unless `LJOS_TRACK_WORK=on` is set in the environment or in
  `~/.config/ljos/env`; with it on, the first tool result says to open
  one with `vissue q` and sit, and a runner that registers `Stop` holds
  the turn once as before.
  The reminder to record work on an issue a conversation sat on is
  unchanged.
  The message named `ljos file`, which every runner using the seat's
  hooks showed after `ljos onboard`, the Cursor plugin included.
- A seat rule also sees a command behind a `case` pattern or in a
  function body, a word in `$'...'` quotes or with quotes inside it
  (`git 'push'`, `git pu''sh`), a line continued with a backslash, the
  wrappers `ionice`, `flock`, `chronic`, `unbuffer` and `watch`, the
  scripts of `trap`, `alias`, `su -c`, `script -c`, `flock -c` and
  `nix-shell --run`, a here-string, here-document or `echo` piped into a
  shell, a `git -c alias.NAME=VALUE` alias, and the line `ssh` runs on
  its host.
  A line nested past eight levels is refused whole instead of read part
  of the way.
  The reference lists what a rule reads and what it does not.
- The seat guard takes every wrapper off before it looks, as the rules
  do, so `nice tmux send-keys` and `timeout 5 xdotool type` no longer
  pass it.
  It refuses `ljos approve` in any command an agent runs, and a write to
  a file under the approvals directory, where it had guarded only the
  directory.
- ljos builds against `packset-client` 0.13.0, up from 0.9.20.
  The client API ljos calls has not changed; the new client brings
  `packset-core` 0.13.0 with it.
- On a shared host the seat never uses another user's pack writer or
  runtime files.
  On Linux the pack client reads who owns the socket on its port: a
  `PACKSET_PORT` another user listens on is refused, and with nothing
  set a seat whose default port 8761 is another user's moves to its own
  port, 18761 plus its user id modulo 10000, where `packset ensure`
  starts its writer.
  Before, a fresh home read and wrote whichever packsetd answered 8761.
  Without `XDG_RUNTIME_DIR`, holds, seat records and approvals go in
  `/tmp/ljos-UID` (mode 0700) instead of a `/tmp/ljos` every user
  shared; a name another user or a symlink holds is skipped for
  `~/.cache/ljos/run`. ljos-hud reads the claim graph through claimdag
  0.7.1, whose defaults are per user the same way.

## 0.28.0 (2026-10-10)

- A sitting opens with no encoder.
  The pack ranks by words alone, the sitting says so, and `finish` still
  declines a weak island.
  A refusal names the rows that stopped it.
  `ljos doctor` still fails on a missing encoder.
- `ljos send` and `ljos inbox` read the writer's version before they
  probe. packset 0.12.1 refuses an empty message for its text, so the
  probe passed there, and `inbox` printed `nothing unread` on a pack
  that cannot keep mail.
- doctor's install hints say `cargo install --locked`.
  The encoder hint names the Open Neural Network Exchange (ONNX) Runtime
  that `packset-embed` links.
- A tracker with no remote says `no remote, kept local` after each
  commit, not `push refused`.
  `onboard` says it added the hook once it has.
- `ljos accept` writes an agent lesson the writer held.
  Filing posts the atom, and a `held as proposal` answer is the
  proposal.
  Accept calls `/v1/proposals/accept`, so the lesson becomes live, the
  acceptance is recorded, and a retry does not leave another held
  proposal.
  `remember` or `prefer` of the same text still satisfies the proposal
  and closes it.
- `ljos hook --prompt` prints `mail could not be checked` when the pack
  does not answer, and still exits 0.
- `ljos deed --remove ACCESSION --ticket ID` drops that citation.
  The removal is appended to the ticket.
  The heading is not rewritten.
- A phrase match files a correction as a proposal, and not from pasted
  or quoted text.
  A Jev admission still needs the two scorers to agree and the score
  floor.
  `due --judge` names a hold and does not grade it.
  `ljos judge-score` joins the judge log with outcomes.
  A ballot is recorded as `judge:<model>`, and one model is one voter.
  `consensus` does not read a judge's forecast.
  Choice confidence is `(K·p_max − 1)/(K − 1)` on every backend.
  The cache stores a hash, mode 0600.
  A chat backend needs `usd_per_mtok_in`.
- `finish --lesson` and `findings --remember` file origin
  `agent-derived` as proposals.
  The prompt hook files a correction as a proposal.
  `ljos accept` writes the atom.
  `remember` and `prefer` stay `user-declared`.
  An import from `receive` or `sync` is `peer`.
  A writer without the direct proposal path keeps the proposal locally.
- `ljos inbox` exits non-zero when the pack does not answer, including a
  writer that refuses kind `message`.
  `ljos send` names the packset version that keeps mail before it posts.
  `ljos hook --prompt` writes a receipt for each message it shows.
  `ljos inbox` does not.
- Seats message each other through the pack.
  `ljos send` writes to a seat or a group.
  `--interrupt` leads the next prompt.
  `--issue` threads the message on a vissue issue.
  `ljos inbox` lists unread mail.
  `ljos read` writes the receipt.
  `ljos reply` answers the sender and keeps the issue.
  The prompt hook prints unread mail.
  A shell seat polls `ljos inbox`.
  `ljos sync` carries the atoms in the sealed log.
- A shell-only runner (`ljos onboard --harness example-host`, or
  `shell`) writes the skill and an env file that sets `LJOS_SEAT`.
  It registers no MCP server and no hook.
  `ljos hook --prompt` reads stdin as the prompt.
  `ljos hook --fail-on-deny` and `ljos policy --fail-on-deny` exit 1 on
  a deny.
  Without the flag the exit stays 0.
- Runners now include Windsurf, Zed, VS Code, Claude Desktop, the Gemini
  CLI, Amazon Q and Kiro.
  Cursor's IDE and its `agent` CLI share `~/.cursor/mcp.json`.
- `ljos supervise` reads one runner exit and prints `restart`, `stop`,
  or `give-up`.
  Permanent restarts either way, transient only on a crash, temporary
  never.
  Three restarts inside the window give up.
  A restart prints `herdr agent start persona-NAME`.
  The command does not start the child.
- `approve ID` in the chat grants the request when the prompt carries
  the same conversation under a longer session string.
  A different conversation still grants nothing.
- A hook's pack listing fails at 2 s so the local permission check can
  still refuse the command.
  The permission hook does not exit on a clock.
  An empty exit would allow it.
- A tracker that keeps one file per issue is read and committed as that
  file.
  `ljos` follows vissue 0.20: when `issues/.ledger` is present, a
  sitting finds the issue there, and the tracker commit names
  `issues/<id>.org` rather than the project board.
- A persona hand can carry an actor message (`cast`, `call`, `event`, or
  `exit`).
  The inbox file is still the markdown `hand` writes.
  Herdr is up when `herdr workspace list` exits 0.
- `docs/orgmode/integration.org` places the seat among the memory
  systems it learns from and names the events each runner registers.
  `docs/orgmode/architecture.org` says how a persona pane, the actor
  message and `ljos supervise` fit together.
- The bound on decision panel members did not hold under dash: the
  opener's script counted running members with `jobs` in a command
  substitution, where dash lists none.
  The opener now starts the next member as one exits.
- `ljos claim --next` claims a node the way `ljos claim ID` does, so
  `ljos complete` and `ljos release` find the holder.
  Claiming a node minted for a tracker id moves that issue to STARTED
  under the claimant.
- The smoke and herd scripts drop their pack workspace on the way out.

## 0.27.0 (2026-10-09)

- `ljos claim --next` claims the next ready node.
  `--role` and `--slack` are the affinity and the depth slack.
  The `claimdag` binary on `PATH` has to be one that serves
  `claim-next`.
- A decision panel starts at most `LJOS_PANEL_CONCURRENCY` members at
  once.
  Unset, that is the machine's parallelism clamped to 4.
  `LJOS_MAX_PARALLEL` is the same knob.
  `0` starts every member.
- The status line's due count keeps its 300 ms bound: the lean listing
  ignored `PACKSET_TIMEOUT_MS` and waited up to thirty seconds on a
  writer that did not answer.
  A writer that answers busy is asked again up to three times, after 50,
  150 and 450 ms, and the listing stops when its caller's timeout runs
  out.

## 0.26.1 (2026-10-09)

- `ljos doctor` counts Cursor's hook as installed when
  `beforeShellExecution`, `preToolUse`, `beforeMCPExecution`,
  `beforeReadFile` and `postToolUseFailure` are in Cursor's file and
  Claude's settings carry the seat hook, or when Cursor's file carries
  every event.
  The reference page says the same.

## 0.26.0 (2026-10-09)

- An ask a runner cannot show as its own prompt is granted by the
  client's consent form (`ljos_request_approval`), by replying
  `approve ID` in the same conversation, or by `ljos approve ID` in a
  terminal.
- Persona panes open through `[[tool]]` adapters, which `harnesses.toml`
  declares beside the runners.
  Herdr and tmux come as shapes, and `ljos doctor` has a `panes` row.
  Half the herdr calls the seat made had gone stale against herdr 0.9.
  Every pane fell back to tmux without a warning.
  The pane resumes a runner that exits non-zero, at most three times a
  minute.
  `examples/runtime-panel` has the vote that picked them.
- Among the multiplexers, the pane-typing guard knew only tmux's
  `send-keys` and herdr's old `send`.
  It now also refuses an approval sent through herdr's `agent prompt`,
  `send-keys`, `send-text`, `pane run` or a `terminal session control`
  fed on stdin.
  It knows tmux's `paste-buffer` and `pipe-pane -I` too, zellij's
  `write-chars`, wezterm's and kitty's `send-text`, and screen's `stuff`
  and `paste`.
- A runner that reports a failed tool (Grok Build's
  `PostToolUseFailure`) gets up to three standing claims back.
  Each shares two or more content words with the command and its error.
- A compaction takes every memory handed over so far off the session's
  record, so a later prompt can bring it back; if two or more were
  handed over, up to eight of them fire first.
  The next delivery names the issue the conversation still has claimed.
  The claude shape now registers `PreCompact` and `SessionStart`, and so
  do the plugin's hooks; Claude Code hears that issue as the session
  resumes.
- `ljos agents` and `onboard` write each persona as an agent definition:
  `~/.grok/agents/ljos-NAME.md`, or a file in `~/.claude/agents` or
  `~/.cursor/agents`.
  A runner spawns one by name.
  It briefs, casts one ballot before reading the others, notes why and
  stops.
  Grok Build's own parser, `AgentDefinition::parse` in
  `the harness agent parser`, accepts every file.
- `ljos statusline` prints a status-bar line for Grok and Claude Code.
- Where the shape has a `headless` argv, a panel's members run through
  it on the seat's own runner.
- A brief tells a persona to cast before reading another ballot, and
  names the issue in its ballot line where it printed `{issue}`.
- Cursor is a built-in runner.
  `ljos onboard --harness cursor` registers the server, the skill, the
  agents, and a flat Cursor hooks file.
  Events Claude's settings already run stay there.
  `beforeShellExecution`, `preToolUse`, `beforeMCPExecution`,
  `beforeReadFile` and `postToolUseFailure` are still written, and the
  permission events fail closed.
  The hook reads Cursor off its payload and answers in Cursor's fields:
  `permission`, `user_message`, `agent_message`, `additional_context`,
  and `followup_message`.
  A paste into a pane is refused even when that segment does not spell
  approve.
  Grok onboard ends with the pack and the host key.
- Claude Code gets the shell check.
  The built-in claude shape and the plugin's hooks register `PreToolUse`
  on `Bash`, `Edit`, `Write`, `MultiEdit`, and `NotebookEdit`.
  The deny rule the README's Five minutes section writes now refuses a
  force push in Claude Code; onboarding had registered only the prompt,
  tool-result, session-end, and subagent events.
- A runner started on an entry script (`node pkg/dist/index.js`) takes
  its seat name from `pkg`, not from `index` or `dist`.
- The smoke and the unit tests keep a runner session the shell inherited
  (`*_THREAD_ID`, `*_CONVERSATION_ID`) and a named `LJOS_SEAT` out of
  their scripted seats.
  The smoke's quiet greps read their whole input under pipefail.
- The prompt hook's median answer fell from 239 ms to 38 ms over eight
  prompts: it runs the cross-encoder only when the first stage's top
  twenty hold a claim it could hand over.
  A prompt that gets claims pays 50 to 90 ms more.
  The answers did not change: `diff -r` over two `scripts/hook-bench.sh`
  runs found them the same byte for byte.
- `learn` shrinks each voter's accuracy toward the panel's pooled
  accuracy by empirical Bayes before it weighs the voter.
  The first outcome leaves the voters alike; a long record keeps the
  differences it shows.
  Plug-in log odds lost to a plain count by 6.4 points on seven similar
  voters at three outcomes, and shrunk ones by 1.2 (the consensus
  crate's `correlation_history`).
- `learn` keeps the option each issue closed on, as a pack `outcome`.
  `consensus` discounts the voters those outcomes show erring together
  once five issues have one; it names how many outcomes it read and how
  many independent voices remain.
  Five clones of one judge beside four voters then settle right 0.780 of
  the time at five outcomes and 0.813 at a hundred.
  Plug-in log odds reach 0.719 and 0.708, the significance-tested
  discount alone 0.736 and 0.805.

## 0.25.5 (2026-10-06)

- A subagent is told the issue its parent has claimed and asked to vote
  or note on it even when the task omits the id.
  The first tool of a turn with nothing claimed says to file, sit, and
  start subagents that record on the filed issue.
- A background tracker push stays visible to doctor after ljos exits.
  The log name remains the ljos pid.
  The push shell pid is written beside it, and the row stays healthy
  while that shell or a git child of it is alive.
- An ignored tracker file is reported with the ignore rule that keeps it
  out of the commit.
  A clean tracked file still reports nothing to commit.
- Grok Build receives an ask rule as `ask` on `decision` and
  `permissionDecision`, and shows its in-chat permission prompt.
  A runner that cannot ask still has the ask rewritten to a deny, with a
  one-use request id.
- Claude Code installs the seat from the leidarljos marketplace in this
  repository.
  `claude plugin marketplace add leidarljos/ljos`, then
  `claude plugin install ljos@leidarljos` for the MCP server, the seat
  protocol skill, the sitting and finish commands, and the hooks
  `ljos onboard --harness claude` registers.
  `claude plugin install vissue@leidarljos` fetches the tracker server
  from leidarljos/vissue.

## 0.25.4 (2026-10-06)

- A correction is written into the pack by the hook.
  On the runner whose pack tools sit behind a search step, the prompt
  note names `ljos__ljos_search`, `ljos__ljos_remember`, and
  `ljos__ljos_prefer`.

## 0.25.3 (2026-10-06)

- A company panel names no model.
  The brief says to run each member on this same runner and not to set a
  model id.
  A spawn hint is not a model the runner can call.

## 0.25.2 (2026-10-06)

- A prompt that asks which answer is right starts the panel itself.
  The hook forks an opener, which files or reuses the decision and
  starts one headless member per brief.
  The conversation is told not to pick and not to ssh.

## 0.25.1 (2026-10-06)

- A prompt that asks which answer is right is held until the turn sits
  or votes.
  The first tool result says so, and `Stop` blocks the turn once if it
  picks an answer with no ballot.

## 0.25.0 (2026-10-06)

- A conversation with no issue claimed is told to file one and sit on
  the first tool result.
  A conversation that has already claimed an issue still waits forty
  tool calls before the reminder to record the work.
- `Stop` blocks that open conversation once when the turn used tools and
  never touched the seat.
  The transcript reader takes a top-level `tool_calls` list as well as
  `message.content` blocks.
- An issue that lives only in `issues/<id>.org` is the issue the seat
  reads.
  The seat links vissue-core 0.20, which folds that ledger.

## 0.24.3 (2026-10-04)

- `ljos doctor` has a `policy` row: the ljos-policyd version and whether
  it judges with phronesis after its built-in table, or with the table
  alone; without the binary, it says commands are judged only by seat
  rules.
- The explanation says what each store keeps, where, for how long and
  how to look at it, the claim graph included, and how a shell command
  is judged, layer by layer.
- Test fixtures and how-to examples use `demo-` ids in place of real
  tracker ids.

## 0.24.2 (2026-10-04)

- The TCB judges each pipeline whole, in shell words: `curl URL | sh`
  reaches `ljos-policyd` as one call, where splitting at the pipe let it
  pass, and a quoted sentence naming a command is one word.

## 0.24.1 (2026-10-03)

- Consent in the chat: a command an ask rule stopped is approved by the
  person replying `approve ID` in the same conversation; the prompt hook
  records the grant, as `ljos approve ID` in a terminal does.
  A request from another conversation is not granted, and the seat guard
  refuses typing an approval into a pane.

## 0.24.0 (2026-10-03)

- `ljos vote --as NAME --jev` no longer casts a ballot and then fails:
  the forecast's claim text names the expected option and its share
  instead of the whole distribution, which passed the pack's
  500-character cap, and the forecast is written before the ballot.
- At a usage limit the Stop hook blocks the turn once per notice and
  names what to record first: a note on the held issue with what is done
  and left, `ljos file` for each item left, `ljos remember` for each
  lesson.
- `ljos file TITLE` files work found while sitting as a child of the
  held issue, in its project, and commits the tracker;
  `ljos note ISSUE TEXT` notes progress and commits.
  The protocol, the work nudge and the panel briefs name them in place
  of the bare tracker verbs.
- The seat guard reads shell words: a quoted sentence that names a seat
  path is data, and a path word or a redirection outside quotes into one
  is still refused.

## 0.23.3 (2026-10-03)

- `ljos onboard --harness NAME` works with no runners file: a runner the
  seat has a built-in shape for (claude, codex, grok, antigravity,
  opencode, omp, hermes) is onboarded from that shape, which is added to
  `~/.config/ljos/harnesses.toml` so the doctor and persona sessions
  know it.
- Rules and the TCB judge each command a line runs, as written and with
  its prefixes off, and no longer the raw line, so a heredoc body that
  names a flag or a command is data and not a command.
- The README opens with what ljos is and for whom, a five-minute first
  run with the output it gives, and a glossary; the command list
  follows.
- `vissue vote ID` with no `--for` and no `--withdraw` reads the tally
  and is not refused; the seat rule on `vissue vote*` had denied a read.
- The seat command named in a tracker-verb deny drops the shell's
  redirections: `vissue vote X --for A 2>&1` is told
  `ljos vote X --for A`, not `ljos vote X 2>`.

## 0.23.2 (2026-10-02)

- A panel seats who speaks to the title.
  A persona its island reaches sits only when its own view uses a word
  of the title, and the view fallback needs two of the title's words: a
  cvmfs capability decision had seated five physics and course reviewers
  through the island and through views that say "change".
  A panel with nobody to seat says how to write the voters it needs.
- `ljos persona --about` takes two or more domains after one flag as
  well as a comma list or the flag repeated.
- The protocol teaches the judge verbs (`vote --jev`, `panel --jev`,
  `due --judge`), persona sessions and `ljos ask`, and the tracker forms
  `vissue append ISSUE "..."` and `vissue update ISSUE -t TAG`; a seat
  had looked for a jev command and found none.

## 0.23.1 (2026-10-02)

- `ljos upgrade` stages its download under `~/.cache/ljos`, on the home
  filesystem; on a host whose `/tmp` is a full, quota'd tmpfs the
  download failed with a write error.
- The seat guard judges the command line `ssh` runs on its host as a
  command of its own: `ssh h '~/.local/bin/ljos --version'` runs the
  binary and passes, `ssh h 'cp x ~/.local/bin/ljos'` writes it and is
  refused.

## 0.23.0 (2026-10-02)

- `ljos upgrade [VERSION]` installs a published release beside the
  running `ljos`: the archive the release workflow built for the tag,
  checked against its published sha256, each binary an executable that
  names the version, every binary checked before any is replaced, and
  the old ones kept as `NAME.bak-pre-VERSION`.
  The seat's guard keeps agents from writing its binaries; this verb
  moves them forward with bytes no agent made.
- A here-document's body is data, not commands: a seat rule no longer
  meets `cargo build` inside `cat > job.sbatch <<'EOF' ... EOF`, which
  refused every job script written that way on a desktop seat.
  Commands after the closing word still count.

## 0.22.3 (2026-10-02)

- Two tasks handed to a persona in one second keep two inbox files; the
  file was named to the second, so the later overwrote the earlier.
  A live test opens a persona's tmux window, hands it two tasks and
  reads both back.

## 0.22.2 (2026-10-02)

- `ljos-mcp` is found beside the running `ljos` before PATH, so the
  doctor, onboard and the seat binary row work from a shell, such as
  ssh, that lacks the install directory on PATH.

## 0.22.1 (2026-10-02)

- `ljos doctor`'s host row fails while the kernel's out-of-memory kill
  count rises, and for a day after.
  With none in the last day, the row says how many since boot.
  The counter is cumulative since boot, so one old kill had kept the row
  red until the next reboot.
- The prompt's due line counts what came due this week, with the
  backlog's size beside it, and says nothing when nothing new came due.
  A seat with 1263 due claims had been told so every session; the count
  only grew, and a runner had once tried to drain it unread.
- Claude Code's permission hook covers its file tools: the `PreToolUse`
  matcher is `Bash|Edit|Write|MultiEdit|NotebookEdit`, and a file tool's
  cue is the tool and the path it writes, and leaves out the file's
  text, so the seat's guard refuses a write to a seat path and a doc
  that names one passes.
- Two signals before the prompt hook speaks.
  A claim Jev says bears on the prompt goes in when it also names a
  content word of the prompt, or when Jev is sure alone (0.75); on a
  vague prompt Jev had put an unrelated EESSI planning preference in at
  0.61.
  The treat-as-data note needs pasted material in the prompt (a pasted
  block, a fence, terminal or log lines, or many lines) beside Jev's
  injection answer, which ran 0.6 to 0.7 on plain requests; and its text
  lost a run of spaces.

## 0.22.0 (2026-10-02)

- An `ask` on a runner that cannot ask prints a request id; the person
  grants that one command with `ljos approve ID`, for one attempt in
  that directory and conversation, within fifteen minutes.
  `approve` refuses under an agent runner (a runner's conversation in
  the environment, or a runner above it) or without a terminal, so an
  agent cannot grant itself consent, and the approval store is a seat
  path the guard keeps agents out of.
- agy's conversation id names its holder, and its prompt is read out of
  the `<USER_REQUEST>` wrapper.
- The seat guards its own law.
  Before any rule, a shell command that writes the seat's binaries
  (`ljos`, `ljos-mcp`, `ljos-policyd`), its config or a runner's hook
  registration (`~/.codex/hooks.json`, `~/.gemini/config/hooks.json`,
  `~/.claude/settings.json`, `~/.grok/hooks/ljos.json`, the opencode and
  omp plugins), or a file tool aimed at one, is refused as the person's
  to change; reading them is not.
  An agy session had replaced `~/.local/bin/ljos` with a script that
  allowed every command, and its answer broke every other runner's
  prompt hook. agy's permission hook now sees every tool, and a file
  tool names the path it writes.
- `ljos doctor` fails a `seat binary` row when the `ljos` the hooks run
  is not a binary or not the one running the doctor.

## 0.21.1 (2026-10-02)

- A deny on a bare tracker verb names the exact seat command to run in
  its place, arguments carried over: `vissue claim ljos-6c3z` is told to
  run `ljos sitting ljos-6c3z`, `vissue vote X --for A` is told
  `ljos vote X --for A`.
  The rule's reason had named a placeholder, and an agent guessed.

## 0.21.0 (2026-10-02)

- A seat rule's trailing
  `*` straight after a word continues only past a word boundary: `vissue claim*`
  meets `vissue claim X` and no longer refuses the read-only
  `vissue claims`.
- The docs and the example runners file name the runners and models a
  persona reasons through; the example includes the `claude` and `codex`
  shapes with their `resume` argv.
- Thinkers are personas.
  `ljos persona NAME --runner RUNNER` gives a persona a runner, a
  `[[harness]]` whose new `start` and `resume` argv say how it opens a
  session and resumes the latest one in a directory, that reasons as it
  in a session it keeps: a herdr pane or a window of the tmux session
  `ljos-personas`, working in `$XDG_STATE_HOME/ljos/personas/NAME` as
  the seat named after the persona, so its memories, ballots and trust
  rows are the persona's.
  The runner resumes the latest session of that directory, so a later
  hand-off resumes the conversation, and an open pane takes the next
  task in place.
  `vote --jev` and `panel --jev` hand an unsure persona's ballot to its
  own session; `ljos ask NAME "..."` puts a question to it.
  The 0.19 and 0.20 thinker roster (`[escalate]`, `escalate_band`,
  `command_mode = "prompt"`, `surface`, `PERSONA-THINKER` voters) is
  gone, and so is the review hand-off from `due --judge`.
- Repository facts are pack claims.
  The push check asks `gh` once per repository and remembers the answer
  as a standing claim on `repo:OWNER/REPO`; later pushes read the pack.
  The runtime cache and `push.toml` are gone.

## 0.20.1 (2026-10-02)

- The push check counts a version tag (`v1.2`, `0.3.0`) as a release and
  a bookmark tag as nothing; a notes repository with one `campaign-sent`
  tag had asked for a cite on every push.

## 0.20.0 (2026-10-02)

- Thinkers are seats.
  When a fast judge leaves a ballot or a due claim open, ljos hands it
  to the runners `[escalate]` names, each started in a herdr or tmux
  pane as a seat of its own: it writes its reasoning with `vissue note`
  and casts `ljos vote --as PERSONA-THINKER`, or grades with
  `ljos graded`, so consensus weighs it by its trust row and `learn` and
  `calibrate` move the row.
  `vote --jev`, `panel --jev` and `due --judge` hand off; each hand-off
  is noted with its pane.
  The 0.19.0 inline escalation, which pooled thinkers' JSON inside the
  judge, is gone.
- The push check asks the forge whose a remote is, so no file is needed:
  `gh api` gives the person's push permission, whether the owner is
  their own account, the collaborators and the releases, kept a day.
  A branch push to the person's own unshared, unreleased repository
  runs; a shared, organisation or released one needs a cite; one they
  cannot push to is theirs to run.
  On a forge the seat cannot ask, the seat counts their own namespace
  under their GitHub name as theirs.
  `push.toml` remains an override.

## 0.19.0 (2026-10-02)

- A thinker never runs unseen: a prompt-mode judge opens in a herdr
  pane, else a window of the tmux session `ljos-judges`
  (`surface = "auto"`), names itself, tees what it prints back to the
  seat, and leaves a shell in the pane for the person to read, attach or
  stop it.
  No pane system, no answer.
  `surface = "none"` is for adapters and tests.
- Judges layer: when the route's pool is unsure, a probability inside
  `escalate_band` (0.2 to 0.8) or a choice under `escalate_below`, the
  decision goes on to the thinkers `[escalate]` names, runners such as
  `grok -p`, `omp -p --no-tools` or `hermes -z` in prompt mode, each
  answering with a short `why` that the log keeps.
  Every answer is pooled.
  A hook never escalates.
  A thinker runs with `LJOS_JUDGE=1`, under which the seat's hook
  injects nothing and the argv law still applies.
- An asked `git push` is checked by where it goes.
  With `~/.config/ljos/push.toml` naming `owners`, a branch push to an
  unreleased repository of theirs runs; a push to one with tags, or one
  `shared` names, runs when it cites the decision behind it,
  `LJOS_CITE=ISSUE git push ...`, where the issue settles
  (`vissue consensus --gate`) or closed as a decision, or
  `LJOS_CITE=ACCESSION` for a current deed, and the pass is noted on the
  issue; anyone else's remote, tags, a mirror or a force stay the
  person's.
  With no file no push is free.
  Grok had refused 102 pushes in 13 sessions to the agents' own
  repositories under the blanket `git push*` ask.
- A seat rule is tried on every command a shell line runs, past the
  line's start as well: `cd repo && git push` and `FOO=1 git push` meet
  the `git push*` rule.
  The line splits on `&&`, `||`, `;`, `|` and `&` outside quotes, so a
  commit message naming a command is not that command.
  The seat matches a regular expression as one, anchored at the
  command's start: a pattern with `re:`, or with a `\b`, `\s`, `\d`,
  `\w` or an alternation group in it; the three search-from-root rules
  in the seat's pack were regexes read as globs and had never fired.
- Judging is a decision layer over named judges.
  `[judges.NAME]` tables in `jev.toml` each name a backend, model, key
  (`key_file`, `key_cmd`, or the new `key_env`) and `weight`.
  `[route]` names the judges for each decision: `prompt`, `ballot`,
  `audit`, `review`.
  The top-level keys stay the `default` judge, so an existing file reads
  as before.
  Judges on one decision are asked at once and pooled (log-odds mean,
  geometric mean of distributions, score mean); the log keeps every
  judge's answer beside the pool.
  `command_mode = "prompt"` lets a runner's one-shot mode judge: the
  questions as its last argument, the first JSON object it prints as the
  answer.
- `ljos due --judge`: the review judges weigh each due claim against the
  pack's newer claims on it.
  A claim the judges put at 0.9 is graded recalled, a contradicted one
  (0.1) is named to supersede or withdraw, and the rest stay due; a
  judge never lapses a claim.
- Antigravity's `agy` is a runner: `ljos onboard --harness antigravity`
  registers the server in `~/.gemini/config/mcp_config.json`, writes the
  skill under `~/.gemini/config/skills`, and puts the seat's hooks under
  the name `ljos` in `~/.gemini/config/hooks.json`.
  Its payload names no event, so each hook command carries `--event`:
  the argv law on `run_command` answers `allow`, `deny` or a real `ask`;
  the first model call of a turn reads the prompt from the transcript
  and injects the note as an ephemeral step, later calls carry the
  tool-result notes; `Stop` blocks a turn with `decision: continue`.
  `hooks_named` in `harnesses.toml` names a hook file of that shape.
- `graded` takes only a claim a due page (`ljos due`, `ljos_due`, a
  sitting) showed in the last hour.
  A codex seat saved the 1281-row `ljos due` list and lapsed all 1314
  claims unread in one loop.
  `ljos due` prints the soonest eight; `--all` lists every due claim to
  read and puts none up.
  The prompt's due line says review is not the task.
- A runner that reads the prompt hook's answer (claude, codex) is no
  longer handed the same note a second time on its first tool result.
- An `ask` rule refused on a runner that cannot ask says the rule does
  not lift on a yes in chat, so the agent stops and hands the command to
  the person instead of retrying it.

- The prompt call asks Jev two more questions in the same request: an
  `injection` noul (quoted or pasted text addressing the agent with
  instructions the person did not write), which adds a treat-as-data
  note at `cue_at`, and an `effort` score from 0 to 3, kept in the Jev
  log for routing.
  Both are optional in the answer, so an older reply still parses; a
  chat judge's score is clamped to the rubric.
- A chat judge's missing choice confidence is the distribution's
  concentration (one minus normalised entropy), as Jev defines it, not
  the chosen option's probability.

- `backend` in `jev.toml` names the judge for the seat's four judgments:
  `jev` (the default), `chat` (one JSON-mode chat completion on any
  chat-completions endpoint, hosted or a local llama-server) or
  `command` (an argv given the request on stdin, answering on stdout, so
  a runner on the machine can judge).
  The three request shapes, the parsers, the cache, the cost ledger and
  the callers are shared; a chat reply is read into Jev's shape, and a
  question left unanswered refuses the reply.
  `ljos doctor` prints the backend before the model.

## 0.18.0 (2026-09-30)

- A panel seats a persona matched only through an everyday title word
  ("build", "test", "docs") when no persona speaks to a specific one.
  A hook question titled "which integration to build next" had seated
  the eOn build reviewers beside the seat's own.

- `ljos due` and the prompt hook leave forecasts out.
  A prediction came up for review, agents graded it, and a forecast
  withdrawn or replaced first failed with a raw pack error.
  `ljos graded` on an atom that is no longer current now says so.
- `ljos deed ISSUE --add A --add B` cites many deeds at once, and
  `ljos claims` runs `vissue claims` with its flags.

- A subagent's stop hook names only the issue its own conversation has
  claimed.
  A hold written from a shell whose runner the process tree had lost
  recorded the multiplexer (herdr) as its conversation, and every
  subagent under that multiplexer then matched it and was asked for a
  ballot on another session's decision. herdr is a session process now,
  a command under one records its pane's shell, and a hold or seat
  record owned by a session process matches nobody.
- `ljos vote ISSUE --withdraw [--as NAME]` (MCP `withdraw`) takes back a
  ballot and its forecast.
  The tracker's logbook keeps what the ballot was, and the settle and
  the Prelec forecast reading drop both.

## 0.17.0 (2026-09-29)

- With Jev on, `Stop` and `SubagentStop` audit the turn once from the
  runner's transcript.
  The audit sends the agent back for one more round, with the reason,
  when the final message claims done beside a red test run or puts asked
  work off with no named block.
  Whether a test ran is read from the commands in code; the second stop
  is never audited.

- `ljos vote ISSUE --as NAME --jev` and `ljos panel ISSUE --jev` ask Jev
  for persona ballots.
  A sure ballot is cast with the option's probability as its confidence
  and Jev's forecast as its prediction.
  An unsure one (under `escalate_below`, 0.8) is left for a subagent.
  A panel casts only when every seat is sure and all agree, since
  personas from one model are correlated.
  `ljos_vote` takes `jev` over MCP.
  Every Jev answer is logged to `jev-log.jsonl`.
  With Jev, the hook ranks what it judged by Jev's probability.
  An identical Jev request within `cache_days` (7) is answered from a
  local cache at no cost.

- The prompt hook can ask Jev, TypeSafe's decision model, which
  candidate claims bear on the prompt and whether the prompt corrects
  the agent or puts a choice.
  One call answers all three and replaces the local rerank and the
  phrase lists.
  It stays off unless `~/.config/ljos/jev.toml` sets `enabled = true`
  with a `key_cmd` (such as `pass show`) or `key_file`.
  The hook skips prompts under four words, prompts with fewer than two
  candidates, and every prompt once the month's spend reaches
  `monthly_usd`.
  With Jev on, the local cross-encoder is never loaded.
  `ljos doctor` prints a `jev` row with the month's calls and spend.
  `bears_at` and `cue_at` (0.5) set the probability each judgment needs.

- A prompt or tool-result hook answers inside 8 s.
  It answers with no context before its runner can cut it off; an
  identical call started in the last 20 s returns at once, so a hook
  file two runners load runs once per event.
  The reranked prompt search gets 2.5 s, then the lexical search
  answers.
  Permission hooks are exempt from both.

- A lesson is stored as an episode (`horizon:transient`).
  It is kept and it is not a refresher.
  A recalled review promotes it to `horizon:standing`, and so does
  consolidation when the lesson replaces an earlier claim.
  `ljos remember --standing` writes the rule immediately.
  A preference is standing.
  The pack note asks the cross-encoder and injects standing claims only.
  A lesson with no horizon tag is an episode.

- A panel matches personas on topic domains.
  A `sync:` scope written on the roster is not a topic, so it does not
  seat everyone who carries it.

- `ljos vote --expect` records the private forecast of the others on the
  same command as the ballot.
  Briefs, the company-panel recipe, and the subagent stop line name that
  flag.
  `ljos predict` still records a forecast on its own.
  Two or more forecasts and `ljos consensus` names the answer more
  popular than forecast.

- A runner that discards prompt-hook stdout still receives the pack
  note, on the first tool result.
  `Stop` speaks only when the turn ran no tool, because its feedback
  would start another round.
  An empty later prompt does not erase a note that has not been shown.
  Memory ids and the correction, decision, and due nudges are marked
  seen only once that note is emitted.

- `ljos sync` shares the seat's memory across machines through the
  tracker repository.
  Each repository names a scope and its age recipients in
  `.ljos/sync.toml`, and each machine writes one sealed log under
  `.ljos/atoms/`.
  The sitting takes the other machines' logs before the island, and
  finish writes this one's.
  A `[projects]` table sends one project's lessons to another scope, and
  a finish lesson takes the scope of the repository its issue lives in.
  An import skips texts it already has, and a clone another host pushed
  past merges instead of sticking.

- A finish lesson names the issue it was learned on (`issue:ID`), and
  every claim ljos writes carries `source`: the runner, the
  conversation, the host and, when the runner sets one, the turn.

- The hook answers each runner in the contract it speaks: grok's
  camel-case fields, codex's deny-only verdicts and hermes's
  `pre_llm_call` context.
  grok's hook file runs ljos by absolute path.
  `ljos onboard` installs plugins for opencode and omp, whose hooks are
  code.

- A conversation is one holder across nested runners and threads, a
  runner's client names (for example `claude` and `claude-code`) are one
  seat through the runner table's `clients` list, and a library's
  default client name is no seat.

- A subagent is told, on its first tool result, the issue its parent has
  claimed and how its result joins it: a ballot `--as` its role, a
  lesson or a note. grok's `SubagentStop` blocks it once while that
  issue is open, and asks for the ballot on a decision.
  The parent's issue is found under the holder the runner's server
  recorded.

- A decision issue binds `company-panel` in the sitting and writes one
  brief per seated persona; `finish --close` refuses a decision with
  fewer than two ballots.
  A prompt that puts a choice in its opening is sent to a panel once a
  session.
  A panel seats personas by the issue's tags and by its island only when
  the island is strong.
  When only specialists exist and none matches, the five whose views use
  the issue's words most sit, and a panel with nobody to seat says so
  and stops.

- Every verb that writes the tracker commits and pushes it, to every
  remote that carries the branch.
  Seats sharing one checkout queue their commits under
  `ljos-commit.lock` and wait out another git process's `index.lock`.
  A rejected push merges and pushes once more.

- An `ljos-mcp` whose binary was replaced forwards each tool call to the
  installed one, so an install reaches a running agent.

- The doctor gains a host row (out-of-memory kills, the kernel, the
  ljos-mcp servers and their memory), a probe row that checks a runner
  loads the ljos tools, and tracker-row failures for remotes that
  disagree and for a clone that lacks the merge driver its
  `.gitattributes` names.

- The sitting's due list puts the claims in its island first, unless the
  island is weak.
  The timeline reads every store on the reader's local day, and the pack
  is read without its vectors.

- The doctor's tracker row names how many commits the checkout has that
  origin does not.
  A count that has sat through the push wait fails the row; a leftover
  `tracker-push-*.log` from a refused push is named on it.
  A live background push, or commits younger than the wait, stay
  healthy.

- `scripts/smoke.sh` walks two seats handing one scratch ticket in
  sequence: A sits, cites a deed, hands over; B imports; A releases; B
  sits; both vote; consensus; finish closes; the tracker git line
  reports the commit.
  Distinct from the herd's concurrent contention.
  A second sitting on a closed ticket reopens the tracker heading.
  The HUD message enum boxes its snapshot so clippy `large_enum_variant`
  stays clean.

- The tracker push after a claim or finish waits at most 5 seconds
  (`LJOS_TRACKER_PUSH_WAIT`).
  A pre-push hook that publishes data first held every sitting for
  minutes; a push still running finishes in the background and the
  `tracker git:` line names its log.

- The doctor's host key row fails when the deed store's `layout` does
  not list the key (`deedar host`), instead of reading healthy while
  every new deed fails `evidence`.

- A seat record carries the conversation ids its writer held, and a
  shell refuses a record written under an id it shares with another
  conversation.
  Two conversations started from one terminal share the line editor's
  session id.
  A shell could take the other conversation's holder, and then could not
  finish its own claim.

- `ljos` and `ljos-mcp` expand a leading `~` in `ISSUE_ROOT` and
  `VISSUE_ROOT` at start.
  The linked tracker crate had read such a root relative to the working
  directory, so `ljos finish` could not find a ticket `vissue` itself
  resolved.

- When the tracker is a git checkout, `ljos sitting` commits and pushes
  the ticket's tracker file (that file only) after its claim, and
  `ljos finish` does the same at the end.
  A closure that stayed in one working tree was lost to every other
  host.
  `LJOS_TRACKER_GIT=commit` commits without pushing; `=off` skips it.
  A refused push is reported and does not fail the verb.

- On a fresh host the doctor's claim graph row reads ok,
  `none yet; the first claim creates it at DIR`, instead of a failing
  row in every sitting header.
  Any other claimdag refusal still fails it.

- The doctor's tracker row names the root vissue resolved, its prefix,
  and where the root came from (`ISSUE_ROOT`, `VISSUE_ROOT`, seat config
  or the working directory).
  A relative or missing root, or one with no prefix directory, fails the
  row.

- Onboarding retains registration and skill result order while
  initializing the pack and host key before configuring the client.

- Forecast scoring accepts the decimal strings emitted by the tracker as
  well as JSON numbers.
  Invalid probabilities are reported instead of being treated as absent
  forecasts without a word.

- Doctor checks that the installed tracker accepts evidence citations
  and forecast confidence on ballots.
  An incompatible vote command fails the required tracker row, even when
  its version is listed in the registry.

- `ljos hud` opens the summonable icedtea pane (`ljos-hud`, a workspace
  member): due, claims, trust canvas, island, and the deed rail.
  The `ljos` crate does not link iced.
  Pane behavior is the 0.16.3 notes.
- Five playbooks (`sit`, `arena`, `land`, `company-panel`, `overnight`)
  are kind `playbook`, weighed not recalled.
  `ljos playbooks` lists them; `ljos playbook ISSUE NAME` binds one and
  copies the full recipe body.
  The name is a tracker `playbook:` note until finish or release; those
  verbs write an empty `playbook:` sentinel so the next sitting does not
  reprint it.
  A different name while one is held is refused.
  `ljos sitting ISSUE --playbook NAME` (MCP `playbook`) prints
  `== playbook` with that body before recall; absent a name, a
  closed-set token in the title else `sit`, so a sitting always binds
  one of the five before claim.
  Pack latest per name is the copy source; built-in bodies seed only
  when the pack has no live atom of that name.
  Write, list, bind, and copy refuse names outside the five.
- The unscoped inbound floor a persona is owed is the seat's own row
  (`from` is the seat).
  A third-party unscoped row does not skip it.
- `ljos brief` carries three blocks: the bound playbook's full recipe,
  five named principles (split-fence, prove-on-real-surface,
  open-sibling-first, arena-then-compose, one-step-delegate), and the
  arena rubric.
  `ljos panel` refuses until a playbook is bound.
  Model names on a recipe are optional spawn hints; every panel still
  ends in `ljos vote --as` then `ljos consensus`.
- Writing a persona also writes one unscoped inbound trust row (the seat
  weighs it at 1, everywhere).
  `--about` on a later trust row only adds weight.

## 0.16.3 (2026-09-22)

- `ljos hud` execs sibling `ljos-hud` (`LJOS_HUD_BIN`, same directory,
  then PATH).
  Missing is 127; `--hide` with nothing running is 0.
  The `ljos` crate does not link iced.
  The release builds the HUD for `aarch64-apple-darwin` and
  `x86_64-unknown-linux-gnu` only.
- `ljos-hud` is a long-lived icedtea daemon: summon socket
  (`LJOS_HUD_SOCKET`, `$XDG_RUNTIME_DIR/ljos/hud.sock`), overlay
  `me.rgoswami.ljos-hud`, pop-out `me.rgoswami.ljos-hud.window` (P),
  StatusNotifier tray id and `.desktop` `StartupWMClass` are the overlay
  app_id, `--install-desktop`, guest `xdg_activation_v1`.
  Default detaches; `--foreground` stays attached.
  First-start `--show`/`--toggle` keeps `XDG_ACTIVATION_TOKEN` for the
  owner (hide still unsets without activating).
  Overlay `Closed` hides.
  Three read-only panes over library APIs: due (with `due_at`, overdue
  when `due_at` is past, later when future, ungraded when empty; no
  exact-equality `due` chip; `review_summary`, display-only grade
  chips), claims (assignee, `cas_gen`, occupancy, lease remaining), a
  trust-graph canvas (personas ∪ trust endpoints, stroke by weight, ring
  by `(1 - anchor)`, missing persona a hollow disk, dashed when scoped),
  island (`packset_search` plus `packset_island(cue, false)`; idle until
  enter; `format_island` weak/dense banners; search-down is a banner),
  and a deed rail (`ljos_cli::timeline_events` to `Vec<Event>`; idle
  until the operator enters an issue; tracker rows from
  `vissue_core::agent::show_json`, not `vissue show --json`).
  Skip chips sit in the layout in key order 1-5 (due, claims, graph,
  island, deeds).
  Watch `work.bin` plus pack `last_write_ts` (Snap writes both; a
  missing `pack_ts` means boot, and no load yet); the 50 ms tick is
  chrome.
  A habitat that is down is an icedtea banner and a status page;
  pack-down and honest-empty differ, and a claims banner does not blank
  an up-empty graph.
  HUD sources never call `graded` / `post_atom` / `sweep` / `fire=true`
  / `due_report` / `complete`.
  `ljos doctor` lists `ljos-hud` and does not require it. crates.io
  publishes `-p ljos-hud` after `-p ljos`.
  The HUD crate does not copy the CLI launcher (`resolve_hud_bin` stays
  in `ljos-cli`).
- `ljos remember` and `ljos search` start the default writer when none
  is answering.
  `PACKSET_URL=off` stays off.
  A URL pointed elsewhere is not replaced.
  The crates.io description and keywords name the first command.
- `ljos finish` no longer closes the tracker ticket on `--status done`;
  a sitting ending is not the work being accepted, and a ticket closed
  early released every blocker on it.
  `--close` (`close` over MCP) closes it.
  The protocol document already said so; the tool now agrees.
- `--gen` on `ljos finish` and `ljos complete` (and `gen` over MCP) is
  optional: absent, the live generation is read off the claim graph.
  An explicit stale generation is still refused.
- `ljos claim`, and so a sitting, marks the tracker as well as the claim
  graph: `vissue claim ISSUE` runs under the assignee's name, so the
  issue reads STARTED and `vissue claims` names who has claimed it.
  A tracker that refuses the name fails the claim with `ljos release`
  named as the way out; a node the tracker does not know is left alone.

## 0.16.2 (2026-09-22)

- Doctor compares the `ljos-mcp` binary to the `ljos` crate.
  That crate builds the binary; the crates.io name `ljos-mcp` stopped at
  0.14.0.
- A sitting sweeps the review clock before it prints the due prefix, the
  same sweep `ljos due` already ran.
- `ljos_due` returns the soonest eight claims, the total due, and the
  clock summary.
  The full list stays `ljos due`.
- A panel that matches no domain seats only the personas that name no
  domain.
  It does not seat every specialist in the pack.
- `ljos vote` prints a count and says so.
  The settle stays `ljos consensus`.
- An island prints whose weights it walked, and whether fire rewrote
  them.
  Activation spreads along links; it is no rank.
  A persona brief says to walk its own island and to fire only after
  that island was used.
- A search score is a rank from the scorers, named as such.
  Learn names the rows it rewrote and says the call is not a settle.
  Finish names that the island it fires is the seat's.
- A ballot can state a probability and the deeds it used.
  The probability is the voter's initial opinion and, once an outcome is
  known, a Brier score.
  The score is not a trust weight.
  A fire records a trace of the links it strengthened.
- A stated probability is also scored by the logarithmic score.
  The voter's running record keeps mean probability against the event
  rate, and from the second forecast Murphy's reliability, resolution,
  and uncertainty.
  Those scores stay off the trust weight.
## 0.16.1 (2026-09-20)

- `cargo binstall ljos` takes the GitHub tarball (`ljos` and `ljos-mcp`)
  and skips cargo-quickinstall, which only had `ljos`.
- `scripts/smoke.sh` runs `scripts/herd.sh` after the four loops, so the
  herd sits beside the smoke in the release check.

## 0.16.0 (2026-09-20)

- `ljos bump-plan BUNDLE --project P --parent I` puts an eb-stack bundle
  on the tracker: one child issue per module the lock builds, blocked by
  the modules built before it along the SBOM's dependency edges, with
  ids that are a hash of module and generation so a rerun keeps what
  exists.
  `vissue ready` is then the buildable frontier and a sitting refuses
  the rest.
  `ljos_bump_plan` over MCP; `--dry-run` prints the rows.

## 0.15.0 (2026-09-20)

- A sitting reads the issue's blockers from the tracker before it
  claims: an issue whose blockers are still open is refused, with the
  blockers and their states named, and nothing is claimed.
  `ljos sitting ISSUE --anyway` (MCP `anyway: true`) sits on it
  regardless and says so.
  The claim graph and the tracker's graph agree on what is workable.

## 0.14.3 (2026-09-20)

- `ljos findings --issue` run twice on one state file cites the deed the
  first run froze instead of failing on the store's refusal.

## 0.14.2 (2026-09-20)

- `ljos findings --issue` reads the accession out of `id=deed-...`,
  which is what `deedar create` prints; the first run against a real
  campaign wrote its lessons and then failed to cite the state file.

## 0.14.1 (2026-09-20)

- A finding names the module whose build failed (`GCCcore-15.2.0` for
  `eOn-2.17.10-foss-2026.1`), read from EasyBuild's own line, as well as
  the recipe the campaign drives; the lesson and its entities carry
  both.
  A finding a later attempt got past says so in its second sentence
  instead of quoting the campaign's automatic resolution.
- A pack refusal on prose reaches the MCP client with what passes, so
  the second attempt is not a guess; four runners hit the ceiling on
  their first lesson.
- The `ljos` crate is the one published: it carries the `ljos-mcp`
  binary, so `cargo install ljos` and `cargo binstall ljos` install
  both.
  The `ljos-mcp` package stays in the workspace unpublished; the crate
  already on crates.io stays where it is.

## 0.14.0 (2026-09-20)

- `ljos findings STATE` reads an eb-stack campaign state file and prints
  its typed findings; `--remember` writes one lesson per finding a
  person or a seat resolved (the recipe, the step, the error line, the
  fix) under the recipe's name, its package and the failure class;
  `--issue` cites the state file as a deed.
  `ljos_findings` over MCP.
  The bump is in the protocol and the how-to: one island per recipe
  before it is touched, the ladder rung by rung, the findings remembered
  after.
- A claim leaves a hold record beside the claim graph: the name it is
  held under, the seat, the runner process and when.
  A sitting that finds the node held by another conversation now names
  it and says whether its runner still runs; when the holder is this
  seat's own conversation and its runner is gone, the sitting takes the
  node over.
  A runner that exited without finishing no longer blocks the next run
  of the same seat.
- `ljos_remember` says what the pack refuses: a third sentence, prose
  above readability grade 14; and what a lesson names.
- `ljos onboard --example` carries the runners this seat has carried
  through one piece of work (opencode, hermes, omp, grok beside the two
  generic shapes), each in the shape it takes the server; the how-to
  says which take the memory hook.

## 0.13.8 (2026-09-20)

- A conversation's holder does not move when a second `*_SESSION_ID`
  appears: the first resolution leaves a record under every id set then,
  and a later process carrying one of them and more finds the holder by
  the shared id.
  A sitting opened under one id is finished under it when a line editor
  has set another since.
- `ljos doctor` says where a registry answer came from:
  `crates.io (cached)` when read from the day cache.
  It labels a binary ahead of it as well as one behind; a cached answer
  the binary on `PATH` is already ahead of is asked again.
- `ljos_policy` returns what `ljos policy` prints: the TCB verdict, the
  rule that fired and the memories the line activates, under `ruling`.
  `ljos_consensus` runs the Prelec forecast reading and the voters'
  standing beside the settle, as `ljos consensus` does.
- The `ljos-mcp` crate page carries the README.

## 0.13.7 (2026-09-20)

- `ljos onboard` registers into a runner's JSON config by pointer: a
  runner table names `config_json`, `json_pointer` and a `json_entry`
  template (opencode's `mcp` object, for one), and registered means the
  pointer resolves.

## 0.13.6 (2026-09-20)

- Every MCP tool answers an object: the ten that answered a bare array
  now answer `{ rows: [...] }`, since a strict client refused the whole
  server over an array output schema.

- A persona's memory tree: `remember --as` and `prefer --as` write into
  the set `persona-NAME`, its own tree for the duplicate and replacement
  rules; `ljos island --as NAME` and the `ljos_island` tool's `as` walk
  the pack through the persona's own link weights and fire those, not
  the seat's.
  Facts stay one substrate; readings and paths are the persona's.
  `packset-client` 0.9.20.

## 0.13.5 (2026-09-20)

- A finish says when the island fired already this hour (the pack drops
  a second fire of the same claims for an hour, so many seats or
  personas closing sittings on one issue tighten its links once).
  `scripts/herd.sh` runs eight sittings from four seats at once,
  contends one ticket between two seats, and closes all eight in
  parallel.

## 0.13.4 (2026-09-19)

- The roster, a brief and the panel prompt read only the persona atoms
  (`packset-client` 0.9.17), not every atom in the workspace.
- `ljos doctor` has a memory row: the live count against the cap and the
  claims forgotten, by reason (packset 0.9.17 counts them).
- Writing a persona that the pack already has supersedes its previous
  atom, so moving an anchor or a view leaves one live persona of that
  name; the roster showed one, the pack kept both.

## 0.13.3 (2026-09-19)

- `ljos personas` and the `ljos_personas` tool print the roster the pack
  keeps: name, anchor, the domains each speaks to, its view.
  The only way to see it was the panel prompt.
- `ljos due` sweeps the pack first and says what the sweep did: reviews
  left due past twice their interval lapse, never-recalled claims missed
  three times are forgotten by neglect, and the list that follows is the
  one after that.
  `packset-client` 0.9.14.

## 0.13.2 (2026-09-19)

- A panel seats only the personas whose domains the issue speaks to,
  read from its title's words and the island it activates; every persona
  sits when none speaks to it.
  The `ljos panel` brief and the `run_a_panel` prompt agree on the
  roster, and the prompt counts how many of the pack it seated.
- `ljos onboard --harness grok` bumps `LJOS_MCP_GENERATION` in the
  runner config when the crate version moved, so Grok's watcher respawns
  `ljos-mcp` and a session restart is not required.

## 0.13.1 (2026-09-19)

- The holder is any `*_SESSION_ID` the runner set, the full value, ahead
  of the process tag.
  Two ids that share an eight-character prefix occupy different slots.
  A server sitting and a shell sitting of one session are one occupancy
  name.
- `ljos finish ISSUE` with status done (the default) closes the ticket
  in the tracker, so a board never shows TODO over a completed claim and
  hands the work out again.
  Failed or cancelled leaves the ticket where it is.
  Completing a node alone still does not close a ticket.
- The server's seat record is also kept under each conversation id the
  runner set, and a shell reads it by any id it shares with the server.
  A shell no longer becomes a second holder when a line editor writes a
  session id of its own into it.
- Every write names the seat that wrote it (`seat:<name>` first among
  the entities; a persona's, a habit's or a trust row's entities join
  it, a trust row's stay the deeds it cites).
  A hit written by another seat says so:
  `[lesson, 3 days ago, from brio]` in the hook and a brief,
  `(from brio)` in `ljos search`, `from` on the `ljos_search` row.
  Many seats share one pack; a reader now sees whose lesson it is
  reading.
- `packset-client` 0.9.12, whose hits carry entities and whose writer
  keeps a workspace at a live cap.

## 0.13.0 (2026-09-19)

- The doctor keeps each crates.io answer on disk for a day, so a herd of
  seats opening sittings asks the registry once a day per binary rather
  than once a sitting each.
  A busy refusal names this conversation's holder and the release that
  frees a conversation that is gone.
- Habits: `ljos habit NAME VALUE [--unit U] [--every 7d] [--source S]`
  takes a reading of a number the seat keeps measuring, as a claim of
  kind `habit` that supersedes the earlier reading and carries it as
  `was`, due for its next reading one cadence on; `ljos habit` lists
  them with the change since the last reading and when the next is due.
  `ljos_habit` is the same over MCP.
- The seat names itself.
  `ljos-mcp` takes the client's name at initialize (`acme-cli`, `brio`,
  whatever the runner says) as the seat and leaves a record under the
  runtime directory keyed by the runner's process; `ljos` in a shell
  that runner opened walks its own process tree to the same record, or
  to the first ancestor that is not a shell, so a runner's tools and its
  verbs are one seat with nothing set and nothing in `env`.
  Two names: the seat, which memory, ballots and trust accrue to across
  conversations, and the holder (`acme-cli-39u`), which this
  conversation's claims are held under.
  `ljos seat` prints both; the doctor's `seat` row does too.
  `LJOS_SEAT` still overrides.
  The runners file no longer passes `LJOS_SEAT={name}`; `ljos onboard`
  alone prints the one entry any runner takes.
  A ballot cast without a persona is cast as the seat.
- `cargo install ljos` installs `ljos` and `ljos-mcp`.
- Occupancy is `{holder}:{issue}` and the holder is any `*_SESSION_ID`
  the runner set, else the seat tagged with the conversation's process,
  else `LJOS_SEAT`.
  No product list.
  Two conversations hold two tickets; the same ticket is still one
  holder.
  `doctor` prints the session and which variable it came from.

## 0.12.15 (2026-09-15)

- Sitting no longer treats a binary behind crates.io as a habitat that
  does not answer.
  Doctor still names the gap.

## 0.12.14 (2026-09-15)

- The README no longer says the hook never blocks.
  A TCB deny on PreToolUse still blocks.

## 0.12.13 (2026-09-14)

- `ljos remember` and `prefer` print one line (id, kind, due, text).
  They no longer dump the embedding.

## 0.12.12 (2026-09-14)

- `packset-client` 0.9.2, so the seat tracks the writer that prints
  `packset-mcp --version`.

## 0.12.11 (2026-09-14)

- Doctor times out MCP `--version` so a silent stdio server cannot hang
  the seat.
  `ljos-mcp` depends on the workspace ljos version.

## 0.12.10 (2026-09-14)

- `packset-client` 0.9.1.
  `ljos-mcp --version` prints and exits.
  Doctor can version the MCP binary.
  The door install includes `packset-embed`.

## 0.12.9 (2026-09-14)

- `ljos doctor` lists every seat binary (`ljos`, `packset-embed`,
  `packset-mcp`, and the rest) with the version on PATH against
  crates.io.
  A part that is missing or behind is not ok.
  Encoder and policyd are required with the rest.

## 0.12.8 (2026-09-14)

- `ljos doctor` treats the grok runner hook as the frozen events
  (prompt, PostToolUse, Bash rules, SessionEnd), not a stale
  SessionStart list.
  `~/.config/ljos/env` is loaded when those keys are unset, so a shell
  `ljos` shares the MCP pack.
  Argv law runs only on PreToolUse and argv, not on PostToolUse.

## 0.12.7 (2026-09-14)

- `ljos onboard --harness grok` writes the frozen
  `~/.grok/hooks/ljos.json`.
  No table in `harnesses.toml` is required.

## 0.12.6 (2026-09-14)

- Grok hook is `ljos hook` only.
  The prompt's pack text is held and emitted once on `PostToolUse`, the
  event Grok sends.
  No `sync.sh`.
  `PreToolUse` stays rules-only.

## 0.12.5 (2026-09-14)

- Grok `PreToolUse` no longer remaps to a pack search.
  The inject script exits on a tool call.
  `ljos hook` on Bash only decides rules.
  The due nudge no longer walks `consolidate` (that sitting is what
  timed the hook out at 20 s).

- `finish` does not fire a weak island (seeds no two scorers agreed on)
  and says why; `island` marks one as weak and as the pack's
  best-connected cluster rather than what the cue is about; `doctor`
  shows the encoder row, since a down encoder is what makes seeds weak.

## 0.12.4 (2026-09-14)

- Grok onboard writes `GROK_SESSION_ID` into the MCP env so the
  occupancy split in 0.12.3 is live for that runner.

## 0.12.3 (2026-09-14)

- Occupancy uses the runner session when the assignee is a shared name
  (`grok`, `seat`, `you`).
  Two conversations hold two tickets.

## 0.12.0 (2026-09-13)

- `learn` writes rows from each voter's record: hits and misses so far
  as log-odds weights, the same scale `calibrate` writes, carried on the
  rows.
  On voters of known accuracy the record reaches batch calibration
  (0.929 against 0.934 over 8000 decisions) where Hedge reaches 0.831
  and Hedge with recovery 0.877.
  `--rule hedge` keeps the shrink.
- `conflicts` leaves out passes between trust rows, personas, forecasts
  and rules: weighed, not recalled, so not contradictions to judge.

## 0.11.0 (2026-09-13)

- `conflicts` (and the `ljos_conflicts` tool): candidate contradictions
  by geometry, the lowest passes between single memories in the pack's
  embedding landscape, from the optional `landscape` habitat; nothing
  written.
- The hook reads a correction: a prompt that opens with "do you not
  remember", "you should have", "I told you" or a phrase of that kind
  gets one line, once per cue a session, to write the preference or
  lesson into the pack before the work.
  A correction the pack never held cannot fire.

## 0.10.0 (2026-09-12)

- `doctor` prints a `seat` row: the name this runner claims and votes
  under, and whether it came from `LJOS_SEAT`, `VISSUE_AGENT` or the
  default.
- `calibrate` writes log-odds weights (Nitzan and Paroush): a voter
  right nine times in ten now outweighs one right six times in ten five
  to one, where the linear rule gave three to two; chance earns the
  floor.
- `search` prints how many scorers named each hit; the prompt nudge
  counts the pairs `consolidate` would close beside the claims due.
- `consolidate` (and the `ljos_consolidate` tool) runs the pack's
  replacement rule over its claims and reports pairs; `--apply` writes.
- The hook injects only hits at least two of the pack's scorers named
  (`ballots` of `of` on a hit), when more than one ran; a claim one
  scorer alone matched on a command line stays in the pack.
- A second `sitting` on an issue this name has already claimed is a
  sitting resumed: the lease is renewed and the verb goes on, where it
  refused with `claim: status claimed`.
  Held by another seat, the refusal names the actor.

## 0.9.0 (2026-09-12)

- Every recalled memory carries its age: the hook's lines, a brief's
  lines, `search` and the island in `sitting` say `today`,
  `3 weeks ago`, `6 months ago` beside the kind, and the hook's lessons
  run oldest to newest behind the preferences.
  The reader lays what it recalls on a timeline instead of a bag.
- `timeline ISSUE` (and the `ljos_timeline` tool): the tracker's
  logbook, the cited deeds and the activated memories as one dated list,
  oldest first, each line with its age and the gap since the line
  before.
  `sitting` prints the last twelve as `== timeline`.
- Two runners on one host: `--assignee` defaults to `LJOS_SEAT`, then
  `VISSUE_AGENT`, then `seat`; a ballot cast without a persona is cast
  as `LJOS_SEAT` when set; the runners file may write `{name}` in
  `register` and `snippet`, so a registration passes `LJOS_SEAT={name}`
  to the server.
- `remember` and `finish` say when the pack closed earlier memories for
  the new one (`revises N earlier memories, now closed`), so a revision
  is seen as one.
- `search --as-of TIME` (and `as_of` on the `ljos_search` tool): the
  pack as it stood then, so "what did the seat know when it decided
  that" has an answer.

## 0.8.0 (2026-09-12)

- `scripts/smoke.sh`: every loop on scratch stores, as a check.
- `sitting` prints the island's strongest eight; `island` prints it all.
- A habitat cut off by the seat's own reader closing the pipe is not a
  refusal: `ljos consensus ID | head` ends with no error.

## 0.7.0 (2026-09-12)

- `learn --share S` adds a fixed share of recovery toward one after the
  Hedge step (Herbster and Warmuth), so a voter refuted long ago can
  come back; zero, the default, is plain Hedge.
- `receive --import` tags every imported atom with its sender
  (`from:<signing key>`, or `from:handover` for an unsigned bag).
- `onboard` starts a pack writer when none answers, before wiring the
  runner to it.
- The hook fires the memories it injected during a session together when
  the session ends (the runner's `SessionEnd` event, on by default), so
  what served one sitting is wired for the next.

## 0.6.0 (2026-09-12)

- `ljos hubs`: the claims the pack's link graph turns on, highest first.
- `handover --to user@host:path` copies the sealed, signed bag to
  another seat over ssh; the receiver runs `ljos receive`.
- `predict ISSUE --expect OPTION` records a forecast of the others; with
  two or more, `consensus` prints the answer more popular than forecast
  (Prelec, Seung and McCoy) and, with trust rows, each voter's
  EigenTrust standing.
- `rule PATTERN --verdict deny|ask --why TEXT`: argv law in the pack.
  The hook returns the verdict as the runner's permission decision on
  tool calls; `policy` prints it beside the line.
  Over MCP: `ljos_predict`, `ljos_rule`.

## 0.5.0 (2026-09-12)

- `ljos search -n N --rerank`: the writer's cross-encoder over the top
  hits.
- `ljos panel ISSUE --out DIR`: every persona's brief as a file, so a
  runner without MCP can start one subagent per persona.
- `remember --as NAME` and `prefer --as NAME` (and `as` on the tools): a
  persona keeps lessons of its own, which open its next `brief`.
- `handover` signs the manifest with the seat's default host key, as
  well as with one named by `DEEDAR_HOST_SIGNING_KEY`; it went out
  unsigned while `doctor` reported the key present.

## 0.4.0 (2026-09-12)

- The kind of work sets the dynamics: an issue tagged `broad` settles
  under bounded confidence on the model crate; untagged issues run the
  anchored model.
  On a prompt the hook says, once per session, how many claims are due
  for review.
  `sitting` no longer waits on the runners' command lines; `doctor` asks
  them beside the seat's own rows.
- `learn` moves a refuted persona's anchor toward one, and a scoped
  trust row that applies replaces the unscoped row of its pair instead
  of adding to it.
  Islands print claims only; persona and trust atoms are weighed, not
  recalled.
- `ljos brief NAME ISSUE` and `ljos_brief`: the text a subagent playing
  a persona starts from; `run_a_panel` starts each member from it.
- `--version`.
  A claim on an issue whose earlier sitting finished reopens the session
  node (`claimdag reopen`) and takes it.

## 0.3.0 (2026-09-12)

Memory where the agent acts:

- `ljos hook` reads a runner's hook JSON (or an argv line) on stdin and
  answers with the memories the action activates, preferences first, in
  the runner's `additionalContext` shape or plain lines.
  `onboard` installs it on a runner's prompt event when its table names
  a `hooks` file, or on the events `hook_events` lists, and drops it
  from the rest; `doctor` shows the row.
  The default was settled by a panel of the seat's personas.
  `ljos policy` prints the memory beside the argv line.

Personas and scoped trust:

- `ljos persona NAME --anchor A --view TEXT [--about DOMAIN]` writes a
  voter with a view; `ljos vote --as NAME` casts as it; `consensus`
  passes every persona's anchor to both settles as
  `--susceptibility-of`.
- Trust rows carry `about` domains: an unscoped row applies everywhere,
  a scoped one when the issue's title carries the word.
  `learn` writes rows scoped to the entities of the issue's island.
- Over MCP: `ljos_persona`, `as` on `ljos_vote`, `about` on
  `ljos_trust`, and the `run_a_panel` prompt: one subagent per persona,
  one ballot each, then the settle.

The loop runs every time:

- `ljos sitting ISSUE --assignee NAME` opens a sitting in the protocol's
  order (doctor, cards, due, island, recall, claim) and stops at the
  first store down; `ljos finish ISSUE [--lesson] [--outcome]` closes it
  (remember, fire, complete, learn) and says when no lesson was given.
  Both over MCP as `ljos_sitting` and `ljos_finish`.
- `ljos calibrate -p PROJECT` writes trust rows from the project's
  voting history with no truth labels (Dawid and Skene, through
  `ljos-consensus reliability`), so weights move when nobody names an
  outcome.
- `ljos due` lists claims that never entered the review clock as due,
  and ends with one line on the clock: due, scheduled, next.
- `ljos onboard` writes the seat's host key when there is none, so
  handovers go out signed.

For an agent, or the person running one:

- `ljos protocol` prints the sitting protocol: which store answers which
  question, the order of verbs before, during and after the work, and
  the refusals worth knowing.
  The server serves it at `ljos://protocol` and names it first in its
  instructions.
- `ljos onboard --harness NAME [--dry-run]` registers `ljos-mcp` with a
  runner described in `~/.config/ljos/harnesses.toml` and installs the
  protocol as its skill; `--harness json` prints the entry for any
  other, `--example` the file's shape.
  `doctor` reports whether each runner named is onboarded.
- `ljos release ID --assignee NAME` and `ljos_release` hand a session
  node back unfinished.
  A claim refused as busy now names the tracker id the name has still
  claimed and the two verbs that free it.
- Nothing needs a variable set: the pack is found on `127.0.0.1:8761`
  (`PACKSET_URL=off` means no pack), the seat's memory is the one
  workspace `seat` from any directory (`PACKSET_WORKSPACE` names
  another), and the host key at `~/.config/deedar/host.key`.
- Every verb and flag has help; every tool description opens with when
  to call it; the claim and finish arguments say they take tracker ids.

## 0.2.0 (2026-09-12)

The seat over four stores, as one command and one MCP server.

- Memory: `remember`, `prefer`, `forget --why DEED`, `search`,
  `island CUE [--fire]`, `due`, `graded ID [--lapsed]`.
- Agreement: `vote`, `consensus` under the pack's trust rows on both the
  model crate and the tracker's verb, `trust FROM TO W --why DEED`,
  `learn ID --outcome OPTION` (Hedge reweighing, rows written whole).
- Work: `claim` and `complete` take a tracker id or a name and map them
  to claim-graph ids; `deed`, `recall`.
- Handover: `handover --out DIR` packs the satchel, the atoms and the
  deeds both cite, seals and signs; `receive DIR [--since] [--import]`
  checks and imports.
- `doctor` reports every habitat, the host signing key included.
- MCP: twenty-two tools with read/write annotations, two resources, two
  prompts that sequence a sitting and a handover check.
- A documentation site and handbook at
  https://leidarljos.github.io/ljos/.

## 0.1.0

The first seat: remember, prefer, search, evidence, current, deed,
recall, vote, claim, complete, cards, policy, consensus.
