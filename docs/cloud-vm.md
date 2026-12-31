# A fresh machine

<!-- [[[cog import ljos_version as v; v.lines("These notes describe ljos {version}.")]]] -->
These notes describe ljos 1.4.0.
<!-- [[[end]]] -->

`ljos cloud up` installs the release binaries into `~/.local/bin`, and
on a cloud VM the encoder `packset-embed`.
It checks the SHA-256 sums, puts that directory first on PATH for this
process and in `~/.profile` and `~/.bashrc`, then writes
`~/.cursor/mcp.json`.
The command is always the absolute path of `ljos-mcp`.
A client that spawns servers with its own PATH never reads the edited
profile, and it still starts this install.
It clones `LJOS_TRACKER_REMOTE`.
Run it again and it refreshes the clone and the MCP command, rewrites
env-owned wake entries from `LJOS_WAKE_<SEAT>_URL`, and refreshes the
scope `cloud` age identity from the named secret.

`sh scripts/install.sh --cloud` is the same bootstrap.
When the binaries are already installed and `ljos cloud up` answers,
that command is all that runs.
`--force` downloads again.
From this repository, if the installed `ljos` has no `cloud up`, the
script builds this tree's `ljos` and `ljos-mcp` and leaves them in
place.

This tree's `ljos` answers `cloud up`, and `scripts/install.sh --cloud`
runs that command.

## Environment

`LJOS_TRACKER_REMOTE` is the https git URL of the shared tracker.
Unset, `cloud up` installs the binaries and does not turn push mode on.

`LJOS_TRACKER_GIT=push` commits each tracker write, fetches, rebases
with the per-issue field merge, and pushes.
It retries a few times and never forces.
A failed push stays committed.
The next write and the end of the session try again.
A plain note within `LJOS_TRACKER_BATCH_SECS` (60 by default) of the
last tracker commit waits for the next one: the first note after the
window, any other tracker write, a push, the exit of the process that
held it or the end of the session commits it.
A claim, a ballot or a finish never waits.
A board of `LJOS_TRACKER_SPLIT_BYTES` (1048576 by default) or more is
split into `issues/ID.org` on its next write, in one commit with the
board and every issue file, and later writes commit only that issue's
file.
That split also migrates every unsplit sibling board under the same
prefix, in the same commit.
A split whose commit does not land is rolled back, and the board stays
one file.
When another write lands in `issues/` before the rollback, the failed
split is kept instead, and that write and this one wait for the commit
that lands it.
`commit` commits and does not fetch or push.
`off` skips the commit.

`ljos send` and `ljos reply` in push mode push the sealed log from the
detached wake before the wake fires, so the woken seat does not read an
empty inbox.
The send does not wait on that push.
A failed push is a line in the wake log, and the wake still runs.

The wake envelope names the tracker commit that carries the log.
A command sees it as `LJOS_WAKE_COMMIT`, and a webhook as `commit` in
the JSON.
The field is absent when no log commit was made.

The woken seat runs `ljos inbox --sync COMMIT`.
That fetches until the remote has the commit, for up to 30 seconds
(`LJOS_INBOX_SYNC_WAIT`), or else takes the remote head, imports the
sealed logs, and lists.
With no remote the flag only lists.

`LJOS_SEAT` is the seat name.
`ljos cloud up` appends the run id when one is present, at most 16
characters.
On GitHub Actions that id is `GITHUB_RUN_ID`.
Otherwise it is `CURSOR_AGENT_ID`, `CLOUD_AGENT_ID`, `AGENT_ID`,
`CURSOR_CONVERSATION_ID`, or `CODESPACE_NAME`.
`LJOS_SEAT=ridley-ci-a` with run `555001` is the seat
`ridley-ci-a-555001`.
Unset, the seat is the harness name and that id, or the machine name
when there is no id.
A seat left in `~/.config/ljos/env` by an earlier boot does not hide a
new id.

Each seat signs its ballots and its handovers with
`~/.local/share/ljos/seats/SEAT/ballot.key`.
`cloud up` points `LJOS_SEAT_KEY` and `DEEDAR_HOST_SIGNING_KEY` at that
file, and writes `VISSUE_AGENT` as the same seat.
The machine key `~/.config/deedar/host.key` stays where it is.
A later process on that machine does not sign a ballot or a handover
that already has a signature.

`LJOS_CLOUD_AGE_SECRET` names the environment variable that carries the
age identity for scope `cloud`.
The value is an identity file as `age-keygen` writes it.
`ljos cloud up` writes that identity to
`$XDG_CONFIG_HOME/ljos/cloud.age`, or `~/.config/ljos/cloud.age` when
`XDG_CONFIG_HOME` is unset, with mode 0600.
The file sits beside this machine's own `age.key`.
It stays out of the tracker, out of `~/.config/ljos/env`, and out of the
harness config.
`ljos doctor` reports the file.
Sync opens scope `cloud`'s logs with this identity and with the machine
key, and every other scope's logs with the machine key alone.
With the variable unset, `cloud up` leaves any identity file already
written where it is.

`ljos cloud up` also writes `LJOS_WRITE_SCOPE=cloud` into
`~/.config/ljos/env` and into the process environment.
Memory and lessons written on that machine are tagged `scope:cloud`, so
they seal into `<host>+cloud.jsonl.age` when the tracker lists `cloud`
under `[scopes]`.
`cloud up` does not set `default_scope`.
An atom with no `scope:` entity stays on the primary log.
A primary scope named `cloud` is refused.

Every hosted VM has the host name `cursor`.
Logs named by it would overwrite each other, and each VM would skip the
others' logs as its own.
So `cloud up` writes `LJOS_SYNC_HOST=<seat>` into the env file and the
MCP entry, and the seat names the log instead.
A sitting under `LJOS_TRACKER_GIT=push` fetches the tracker and imports
every other seat's `+cloud` log this machine's identities open.
The box's own logs stay closed to the cloud identity.

`ljos memory export` names the machine `LJOS_SYNC_HOST` when that
variable is set and not empty, and otherwise the hostname.
`--machine NAME` sets the name for that file.
`ljos memory import --as-machine NAME` stores NAME as the machine for
that import and does not change the file bytes, so the import id stays
the digest of the file.

`ljos handover --scope cloud` carries memory to a peer without the rest
of the store.
The bag carries only the atoms tagged `scope:cloud`, in
`data/atoms/cloud.jsonl.age`.
They are sealed to the `cloud` recipients under `[scopes]` in the
tracker's `.ljos/sync.toml`, or to the cloud identity's key when none
are listed.
No atom is in the bag in plaintext.
The plaintext export is made in the runtime directory, outside the bag,
and removed before the bag is sealed.
When it cannot be removed, the handover stops and sends nothing.
The deeds that travel are the ones the satchel needs and the ones those
atoms cite.
`ljos receive` opens the file with the cloud identity.
A machine without it says the atoms stay closed.
A scope with no recipients writes no atoms and the handover fails.

`LJOS_TRACKER_DIR` is the clone.
The default is `~/.local/share/ljos/tracker`.
`LJOS_BIN_DIR` is the binary directory.
The default is `~/.local/bin`.
`LJOS_RELEASE_DIR` is an offline directory of binaries and a
`SHA256SUMS` file, and of the encoder archives with their `.sha256`
files.
A binary that already matches its sum is left alone.
Any other is written beside its target and renamed over it, so the
`ljos` running `cloud up` can replace itself.
`LJOS_TRACKER_PUSH_WAIT` is how many seconds `ljos doctor` waits before
an unpushed commit counts as stuck.
The default is 5.

`LJOS_WAKE_<SEAT>_URL` is the webhook that wakes a seat when mail from
this machine reaches it.
A wake fires on the sender's machine, so a VM that writes to a box seat
needs one.
`cloud up` writes each into `~/.config/ljos/wake.toml` with
`key_env = "LJOS_WAKE_<SEAT>_KEY"` and `source = "env"`, so the bearer
key is read from that variable when the wake fires and is never written
to disk.
`LJOS_WAKE_INKY_URL` and `LJOS_WAKE_INKY_KEY` wake the seat `inky`, and
`LJOS_WAKE_EXAMPLE_HOST_URL` wakes `example-host`.
The URL has to be https, or http when the host is exactly localhost, an
IPv4 loopback address, or ::1.
Pass both as secrets, so neither is in `environment.json`.
Each run writes the `source = "env"` entries again.
A wake without that source stays, and the line says so.
Two variables that name one seat are refused, and the line names both.
Other seats' wakes stay.

`ljos doctor` warns while the tracker has commits the remote lacks.
A harness MCP command that will not run on this machine fails the `mcp`
row.
On a cloud VM, a codespace, or CI the row says to run `ljos cloud up`.
Anywhere else it names `ljos onboard --harness` for that file, including
`~/.cursor/mcp.json`.
A shell wrapper at that path is this install when it execs this
`ljos-mcp`, through `$LJOS_MCP_BIN` or `$LJOS_BIN/ljos-mcp`, or when
`ljos-mcp --version` prints the same line.
A different binary still warns.
A desktop editor terminal sets `CURSOR_AGENT=1` and is not a hosted VM.
CI counts by value: `GITHUB_ACTIONS=true`, `GITLAB_CI=true`, `CI=true`,
`BUILDKITE=true`, `TF_BUILD=True`, `CIRCLECI=true`, or a `JENKINS_URL`.
`false` is not a job.
The row reads every harness file ljos writes.

A `STARTED` claim this machine made, whose process is gone and that is
older than the lease (`LJOS_LEASE_SECS`, default 900 seconds), goes back
to `TODO` when a sitting runs under `LJOS_TRACKER_GIT=push`.
`ljos cloud up` does the same for its own seat's claims only.
The release is pushed with the other tracker writes.
A claim is this machine's when a hold record here names it.
A claim another machine or seat has is not recorded here and stays,
however old it is.
A claim this machine still has is kept.
The hold is the nearest program above the command that is not a shell,
and it keeps only the issue it names, for as long as that program is
still running.
`ljos claim` commits and pushes that issue the same way a note does.

## The encoder

On a cloud VM, `cloud up` installs `packset-embed` and the ONNX Runtime
that binary finds through its rpath `$ORIGIN/../lib/onnxruntime`.
It fetches `onnxruntime-TARGET.tar.gz` and `packset-embed-TARGET.tar.gz`
from the release of its own version, each beside its `.sha256`.
TARGET is `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`,
`x86_64-apple-darwin` or `aarch64-apple-darwin`, the triple of this
machine.
Any other machine leaves search lexical.

It checks both sums before it unpacks either archive.
A sum that does not match unpacks neither and stops `cloud up`; the seat
binaries already installed stay.
Both archives unpack into one new directory under `lib/packset-embed`
beside the binary directory, which is `~/.local/lib/packset-embed` when
the binaries are in `~/.local/bin`.
That directory holds `bin/packset-embed` and `lib/onnxruntime`.
Once it is synced to disk, `packset-embed` in the binary directory
becomes a symlink to the binary in it, in one rename, and the previous
encoder's directory is removed.
The rpath follows the link to the real binary, so the binary and its
runtime always come from one directory, and a crash leaves either the
previous pair or the new one.
When the sync after that rename fails, `cloud up` says the new encoder
is in place and keeps the previous directory.
A release with no such archives leaves search lexical and does not stop
the command.

A hosted VM is a run with `CURSOR_AGENT_ID` or `CLOUD_AGENT_ID` set, or
a machine with `/run/cursor/api.sock`.
A CI job is not one, including GitHub Actions.
Anywhere else `cloud up` downloads no encoder and installs none.
`sh scripts/install.sh --cloud` sets `WITH_EMBED=0` and does not build
`packset-embed`.
Search stays lexical.

## A job step

A GitHub Actions job, including a self-hosted ephemeral runner, uses the
same bootstrap as a cloud runner.
The job environment sets the stable seat name and the tracker URL.
`GITHUB_RUN_ID` is already set.
After `cloud up`, `~/.config/ljos/env` carries the suffixed seat.
`vissue` reads the process environment, so that file is sourced before
the vote.
`ljos note` signs the ballot this seat cast and pushes the issue.

```yaml
- name: Seat on the shared tracker
  env:
    LJOS_SEAT: ridley-ci-a
    LJOS_TRACKER_REMOTE: ${{ secrets.LJOS_TRACKER_REMOTE }}
  run: |
    curl -fsSL -o /tmp/ljos-install.sh https://github.com/leidarljos/ljos/releases/latest/download/install.sh
    sh /tmp/ljos-install.sh --cloud
    set -a
    . "$HOME/.config/ljos/env"
    set +a
    vissue vote ISSUE --for ship --confidence 0.8 --used none
    ljos note ISSUE "the job result"
```

The step fetches the latest release's script, which takes `--cloud`.
On this repository the install line is `sh scripts/install.sh --cloud`.
The tracker URL stays in the job environment.
The runner's git credentials have to be able to clone it.

## Cloud runner environment

`install` runs once, on the image build.
`start` runs on every boot.
The harness can sync an MCP config from another machine over the file
`install` wrote, and the tracker clone has to be fetched again, so
`start` runs `ljos cloud up` as well.
Nothing waits on `start`.

The harness can list the plugin's tools before `install` or `start` has
run.
It starts `bin/ljos-plugin` with only `HOME`, `PATH`, `SHELL`, `TERM`,
`USER` and `LOGNAME` set.
The launcher looks on PATH, then in `~/.local/bin` and `~/.cargo/bin`.
On a cloud VM it then fetches `ljos` and `ljos-mcp` from the release
that matches the plugin's version.
It checks the tarball's SHA-256 before it installs anything into
`~/.local/bin`.
A second launcher waits for the first to finish.
A lock whose launcher died, or that names no pid, is taken over at once.
A binary that cannot be moved into place stops the install, and the
launcher says which one.
`LJOS_PLUGIN_FETCH=0` turns the fetch off, and `LJOS_PLUGIN_FETCH=1`
turns it on away from a cloud VM.
`LJOS_RELEASE_DIR` reads the tarball from a directory instead of GitHub.
`LJOS_BIN_DIR` moves the install.

This repository:

```json
{
  "name": "ljos",
  "install": "sh scripts/install.sh --cloud",
  "start": "\"$HOME/.local/bin/ljos\" cloud up"
}
```

Another repository:

```json
{
  "name": "ljos",
  "install": "curl -fsSL -o /tmp/ljos-install.sh https://github.com/leidarljos/ljos/releases/latest/download/install.sh && sh /tmp/ljos-install.sh --cloud",
  "start": "\"$HOME/.local/bin/ljos\" cloud up"
}
```

Set `LJOS_TRACKER_REMOTE` in the environment.
The tracker repository has to be one the git credentials on the machine
can clone.
The URL stays out of `environment.json`.

The machine's own git token often reaches only the workspace repository.
Set `LJOS_TRACKER_TOKEN` to a token that can push to the tracker.
`cloud up` keeps it in `~/.config/ljos/tracker.token`, mode 0600.
The clone fetches and pushes through `https://x-access-token@HOST/PATH`,
and its only credential helper reads that file.
Without `LJOS_TRACKER_TOKEN`, a password in the lending checkout's
origin URL is the token.
That is so whether the URL carries it or a global rewrite adds it to the
same repository.
The clone stores the URL without the password.
The clone itself runs with no global `insteadOf` rewrite and no global
credential helper, so no other token reaches the tracker host.
A rule written for exactly the clone's URL that adds a password stops
the clone, and the line says to remove it.
Writing a new token to the file is enough, and the next push uses it.

Without `LJOS_TRACKER_REMOTE`, the clone an earlier boot made names the
remote.
Failing that, a checkout of a tracker in `/workspace` or directly inside
it does.
A tracker checkout is one whose `vissue.toml` is committed beside its
prefix directory, `Software/` unless that file or `VISSUE_PREFIX` names
another; boards alone do not make one.
A checkout whose origin is the named remote lends its fetch URL, so the
clone gets the credentials the environment gave it.
`LJOS_TRACKER_SEARCH` replaces `/workspace` with a list of directories.

A clone that fails does not stop `cloud up`.
The line names the remote without its token and says what to set.
The machine then runs with no shared tracker, and the MCP entry does not
claim push mode.
Set `LJOS_CLOUD_AGE_SECRET` to the name of the secret that carries the
age identity for scope `cloud`.
The identity stays out of `environment.json` too.

`cloud up` rewrites the harness MCP command to the absolute path of this
install, whatever PATH the client has.
A claim, a note and a vote then push to the tracker, and another clone
sees them after a fetch.
A `STARTED` claim this seat made on this machine whose program has
exited returns to `TODO` after `LJOS_LEASE_SECS`.
A claim whose program is still running stays, and so does every claim
another machine has.
A hold record with no issue line keeps its seat's claims while its
program runs, and releases none of them once it exits.
The tracker URL has to be one the machine's git credentials can clone.

## The mesh

`ljos mesh up` joins this machine to the Headscale mesh.
`ljos mesh down` leaves it.
The key file, the login server, the pinned tailscale build and the
failure line are in [mesh.md](mesh.md).

ljos labels each write it records in the pack with `source.mesh`, mail
included.
It does so while the tailscaled `mesh up` started still runs.
The label names the node and the seat the writer claims.
Once that tailscaled exits or crashes, the next write carries no label.
Consensus reads the label like any other provenance.
Nothing waits on it, and nothing is refused for it.
The seat is whatever the writer says, so the label records a claim and
nothing more.

`ljos mesh acl` prints the Headscale access control list (ACL) policy as
JSON.
`ljos mesh acl` reads the policy fields in `mesh.toml`.
`ljos mesh up` takes `ports.socks` and `shields_up` from that file only
when no flag or environment variable supplies that field.
[mesh.md](mesh.md) states the file check and the environment variables.
`ljos mesh down` reads nothing in that file.
[mesh.md](mesh.md) describes the policy.

`ljos mesh pull --seat S --from DIR` reads lane JSONL exports from a
shared handoff directory into seat `S` and writes a deduplicated seed
for that seat.
A text or a lane row id already in the pack is unchanged.
The command then integrates the new rows, the same step as a full
`ljos memory integrate`, and relabels them `imported,integrated` so this
seat's search ranks them.
It prints `imported N, unchanged U, skipped M duplicates` and
`exports skipped S, imported I`.
An export whose size and modification time are unchanged is not read
again.
A second pull of those files does not call the pack or take the writer
lock, and a busy packsetd is not waited out.
Each export is stored before the next is read, so a stop keeps the
finished exports.
Run it as `LJOS_SEAT=S ljos mesh pull --seat S --from DIR`.
`ljos mesh push --seat S --to DIR` writes the seat's memories back as
one lane file.
A 503 from the pack is retried once after `Retry-After`, and a second
503, a 408, or a writer that is not answering stops the pull and exits
1\.
The line is:

```
Error: mesh: the pull stopped: CAUSE, and lessons already stored stay in the seed with rows still missing, so run `ljos mesh pull --seat SEAT --from DIR`.
```
[mesh.md](mesh.md) names the seed path, the lock, and the `lane:` tag.

## Deeds

A cloud seat's finish exports the deeds that seat cited on the issue
into `.ljos/deeds/<seat>/`.
The bag carries the deed, the inclusion receipt, the file bytes and any
supersedes link.
The tracker commit takes the bag, so a fetch brings it to the box.
A machine that never ran `ljos cloud up` writes no bag on finish.

## Slots

A run's seat is new, and the tracker pins its key the first time it
signs.
Any writer with push to the tracker can pin a name that way, and can set
the author date on that commit, so the date is not what decides.
A seat stands when its key was pinned in this tracker before slots
began: the pin is in the parents of the commit that brought the first
slot note, by commit order.
A vote finds those commits by reading the trees that hold the note and
keeps the answer for that checkout.
`ljos search` does not walk that history.
When the read stops early it prints `slot history: partial`.
A partial read records the ballot under `persona:CASTER:NAME`, and that
name counts.
The next vote continues the read.
Until a slot is committed, every committed pin stands.
A name does not stand by itself on a git tracker: the first writer to
sign as a name the tracker has not pinned pins it, so a name pinned
after the first slot is a run seat like any other.
A standing seat needs no slot and may sign one.
A slot is a recorded line on the issue.
The seat that launches a cloud runner or a job writes one on the issue
it hands over, before the run's first ballot:

```sh
ljos slot ISSUE ridley-review --model model-a --run "$AGENT_ID" --key "$RUN_KEY"
```

`ridley-review` is the run's `LJOS_SEAT`, and the run id is appended the
way `cloud up` appends it.
A seat already ending in that suffix is refused, because `ridley-review`
on that run boots as the same seat.
`RUN_KEY` is the public key on the `seat key:` line `cloud up` prints on
the run: the run mints its key on its own machine, and that key is
recorded with the ballot when the signature is written.
A writer that pins the run's seat first under another key leaves that
pin on the tracker.
Signing stops before a signature note (`the signature was not written`).
The drawer row still counts.
The slot is signed under the launcher's pinned key.
A launcher whose pin arrived after the first slot still records the
slot.
The count reads every named ballot on the issue.
A slot stays a recorded line.
A copy of the line on another issue is that issue's record, and an
author date is not read.
The slot also signs the tracker's root commits, and the check matches
the signature to those roots on the tracker that holds the line.
A copy on an issue with the same id on another tracker carries the roots
of the tracker that signed it.
The push check reads every named ballot `ljos consensus` counts.
Each voter name counts once, and a persona ballot counts with the rest.
Any other persona name is signed with its own key.
A standing seat, the person, or a name opening with the persona mark is
the caster's ballot and uses the caster's key.
Settling reads no slot, and counts either ballot with or without one.
A standing seat needs no slot.
A tracker that is not a git repository keeps no order to read, so there
the names on a list in ljos stand: `disk-saver`, `inky`, and `ljosbot`.
One line per seat comes from `.ljos-seat-keys`.
`pins()` keeps the last `voter key` line for a seat, and `signing_key`
reads that map, so an appended line re-pins the seat for a later
signature.
`parse_pins_strict` refuses a duplicate pin line, and `pins_for_check`
reads the file that way.
A pin the tracker once committed stays in the pin history.
The quorum counts `holder_parts` names, so `inky@a1` and `inky@b2` are
one name toward quorum and toward another name beside the pushing seat.
The listing shows each ballot row.

## A panel

`ljos panel ISSUE --cloud` writes one prompt file per persona under
`--out` (default `panel`).
Start one cloud seat from each file.
The file sets `LJOS_SEAT` and `VISSUE_AGENT` to the persona's slug and
`LJOS_TRACKER_GIT=push`, then says to run `ljos cloud up`, which appends
the run id and mints the key.
It says to load `~/.config/ljos/env` and cast the ballot
`--as "$LJOS_SEAT"`.
The slot line records the seat.
The slot line is `slot: SEAT model=FAMILY`.
Families rotate `grok`, `opus`, `codex` in persona name order.
The launcher signs `slot: SEAT model=FAMILY run=RUN` when the run id
exists; this command records the line and does not sign it.
The file also states the push rules: only the seat's named branches and
develop, no ref under `cursor/`, no `gh pr create`, no `gh pr merge`, no
force-push, no deleting a ref. It says the shell guard filters a command
as it is written and does not see inside a script, that `ljos cloud up`
installs no git hook, and that a push a script starts or a program that
calls the GitHub API with the token needs a server-side ruleset.
The brief is `ljos brief NAME ISSUE` on the seat after `cloud up`.
The prompt file does not carry the pack.
The tracker URL stays in the launcher's environment.

## A throwaway tracker on the mesh

A panel run can serve a copy of the tracker for that run alone.
Clone the tracker, then start
`ljos-mcp --listen ADDR:PORT --token-file PATH --tracker COPY --seat SEAT`.
Point the seat's client at `http://ADDR:PORT/mcp` with header
`Authorization: Bearer` set to the token in that file.
The token file is mode 0600 and owned by the user running the process.
A trailing CR LF or LF is dropped.
`ADDR` is the address this process binds, such as the mesh address of
this machine.
A present `Origin` outside the allow list is 403.
A loopback bind allows a loopback `Origin`.
An unspecified bind allows this machine's hostname and each `--host`
address in the `Host` header.
`SIGTERM`, `SIGINT` and `SIGHUP` stop the listener accepting new
connections.
The call in progress writes its result.
The process then flushes the batch window's notes and exits 0.
From the main tracker, `git fetch COPY HEAD` and
`git merge --ff-only FETCH_HEAD` bring the copy's commits back.
A fast-forward updates the main tracker.
When `issues.org` conflicts, `.gitattributes` sets
`*.org merge=ljos-org`.
The driver command is `ljos merge-org %O %A %B`.

```json
{
  "mcpServers": {
    "ljos": {
      "url": "http://100.64.0.2:9/mcp",
      "headers": {
        "Authorization": "Bearer TOKEN"
      }
    }
  }
}
```

## The cloud guard

`ljos cloud up` writes the push allowlist the shell guard reads.

The shell guard is a filter on commands as written.
It holds one push rule.
A `git push` may update `develop` and the branches named in the seat's
`ljos.toml`.
A cloud seat cannot force push, delete a remote branch or tag, or push
to a branch outside its allowlist.
A local `git branch -d` or `git branch -D` runs and prints
`allow\twarn\tgit-branch-delete`.
Every other push from a cloud seat runs with a warning.
The source side of a refspec, a remote URL, an option's value and the
body of a comment are never what is refused.
Opening or merging a pull request is not refused.
`gh`, `curl`, `wget` and HTTPie are not read, so a ref write through the
GitHub API is left to the server.
`git push origin develop` is allowed at the shell even when the remote
is another repository.
The branch name is all that line shows.
A `git send-pack` written on the line is judged by its refs. A send-pack
started inside a script is not read.

`cloud up` installs no git hook and sets no `core.hooksPath` at any
level.
Git runs only the hooks the repository and the login already name.
On a seat an earlier `cloud up` set up, it unsets a global or local
`core.hooksPath` that names `~/.config/ljos/hooks`.
It removes the pre-push script it wrote there, and it puts a booked hook
back where its chain stub wrapped one.
Each of those steps prints one `hooks:` line, and any other hooks path
stays as it was.
The allowlist names the repository and the branch.
This seat may push `develop` and the branches named in its `ljos.toml`
on the recorded repository, and any branch of the tracker.
The seat repository is recorded once, and a later `cloud up` from
another clone leaves that record in place.
The shell guard warns on `--no-verify`, a `-c` or
`--config core.hooksPath`, the `GIT_CONFIG_*` variables that set that
key, and a write to a gitconfig, the push allowlist, or a curl or wget
config.
Each of those still runs, with one allow-with-warning line that names
`cloud-cursor-push` and a `warn` row in the bypass log.
A write inside the git hooks directory names `writes-seat-file` instead.
The push that shares user rules keeps the configured `core.hooksPath`
intact rather than overriding it on the command line.

The shell guard reads only the line.
On this machine nothing checks a push that `./ship.sh`, `make`, `npm` or
dulwich starts, or a program that calls the GitHub API with the token.
A server-side ruleset stops those.

## The sitting check

Under a runner, `judge_line` labels a hold-record write.
It also labels a protected-branch push while the ticket still awaits a
settled consensus.
The labeled command runs.
`git commit`, `merge`, `rebase`, `cherry-pick`, `revert`, `am`, `pull`,
and a topic `push` stay outside that label.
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
`ljos consensus ID --no-file` prints a `protected push:` line.
The check lets a person at their own terminal through.

`quorum` and `consensus_branches` go under `[gates]` or at the top of
the file.
The user file is `ljos/ljos.toml` under `~/.config`, or under
`XDG_CONFIG_HOME` when that path is absolute.
The seat file is `ljos/seats/SEAT/ljos.toml` under that same base, and
`SEAT` is the `LJOS_SEAT` name.
`consensus_branches` starts as `develop` and `main`.
The repository's `ljos.toml`, `LJOS_CONFIG` and `.ljos/gates.toml` can
raise the `quorum` and can add branches.
A runner can write those files.
Under a runner, a `quorum` below 1 makes a protected push warn until the
file is fixed.
A key of the wrong kind does the same.

The guard reads the lines a runner types.
`ljos git-hooks install` adds `pre-commit` and `pre-push`.
`post-commit` and `post-rewrite` book the commit.
`pre-commit` returns success.
`git push --no-verify` bypasses `pre-push`.

`ljos doctor` prints a `sitting gate` row.
Under a runner it is `ok` and names the seat, the sitting it found and
the quorum, or `warn` when the settings do not read.
On the person's machine it is `info` and fails nothing.
