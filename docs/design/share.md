# Sharing: a tracker with the project, one wire, sealed projections

This page designs three things on top of ljos 0.x as it stands on `develop` at `c61a9f4cb` and vissue `f80dace`:

1. a tracker that lives with the project it tracks;
2. one Cap'n Proto interface that the HUD, a peer seat and a projection reader all speak, so a vote cast on one machine lands on another without a git round trip;
3. a projection: a chosen subset of a tracker, compressed, sealed to named readers, and appended to without sealing the rest again.

`schema/ljos.capnp` is the interface. The storage format for part 3 is specified with the sealing tool that owns it, as its `log` entry kind. Nothing on this page is implemented yet; each section ends with the files the change touches.

## What exists

| Piece | Today | Where |
|---|---|---|
| Tracker root | `VISSUE_ROOT`, then a `vissue.toml` in the cwd, then the seat file. A tracker inside a product checkout is refused unless the checkout gitignores the path. | `tracker_place.rs` |
| Tracker sync | `git push` to `origin` after each write, rebase on a non-fast-forward, org conflicts merged per field. | `tracker_push.rs` |
| Issue storage | One `issues.org` per project, rewritten whole on each write. Ledger mode: one `issues/ID.org` per issue, records appended as `%% <op> <len>`. | vissue `store.rs`, `ledger.rs` |
| Ballots | A line in the issue's `:VOTES:` drawer plus a `ballot-sig:` note, ed25519, key pinned on first use in `.ljos-seat-keys`. They cross machines only through the tracker's git. | `ballot_sig.rs` |
| HUD | iced GUI. Reads packsetd over HTTP, `work.bin` and the tracker through library calls in its own process, and stats two files every 2 s. It shows only the machine it runs on. | `ljos-hud/src/data.rs` |
| Sealed memory | Per-host `snap-<seq>.jsonl.age` and `seg-<seq>-<hash>.jsonl.age` under `.ljos/atoms/`, sealed with `age` to the recipients in `.ljos/sync.toml`. Not compressed. | `sync.rs` |
| Subset of a tracker | `vissue satchel pack`: a BagIt directory of issues plus their blockers and parents. Plaintext, one shot, no import. | vissue `satchel.rs` |
| Wire | vissue: JSON-RPC on a Unix socket, no check beyond file mode. deedar and policyd: Cap'n Proto RPC. ljos: none; it runs the other tools as subprocesses. | |

Two of those rows are the problem. The `ljos` project's tracker has its source on another machine, so an issue filed here sits in `Software/ljos/inbox.org` until that machine folds it, and no sitting can open on it from this seat. And the only way a ballot reaches another seat is a commit, a push, a fetch and a rebase of a repository that holds every other project's notes.

## 1. The tracker lives with the project

### Placement

A project's tracker is an orphan branch of the project's own repository, `ljos/tracker`, checked out as a linked worktree at `.ljos/tracker/` in the checkout. `.ljos/` is in `.git/info/exclude`, so the product tree never sees it and `tracker_place::kept_out` already lets it through.

```
myproject/                     branch main, the product
  .git/info/exclude            .ljos/
  .ljos/
    tracker/                   worktree of branch ljos/tracker
      vissue.toml              prefix = "issues"
      issues/myproject/issues/ID.org      ledger mode, one file per issue
      .ljos-seat-keys          pinned ballot keys
      .ljos/sync.toml          scopes and their recipients
      .ljos/atoms/             sealed memory logs, as today
      .vault/                  sealed projections (part 3)
```

The alternatives lose on one point each:

- A committed `.ljos/` directory on `main` puts a `chore(issues)` commit between every pair of product commits and makes every note a diff a reviewer scrolls past.
- A ref outside `refs/heads/` (`refs/ljos/tracker`) is not fetched by a plain clone, so a second machine starts with no tracker and no hint that one exists.
- A separate tracker repository is what runs today, and it is what leaves the `ljos` project without a source on this machine.

A branch is fetched by every clone, pushes with the credentials the checkout already has, and is deleted with one command by a project that does not want it.

### Rules

- Ledger mode is required. A project-local tracker is created split, and `ljos tracker here` refuses a board that has not run `vissue migrate-ledger`. A note then appends one record to one small file, and two machines that both wrote notes merge as a union of records.
- Resolution order gains one step, ahead of the seat file: a `.ljos/tracker/vissue.toml` found by walking up from the cwd to the git root. `VISSUE_ROOT` still wins.
- The seat's own tracker stays. `ljos ready` and `ljos list` read both and label each row with its root. An issue id is unique per root, and a cross-root reference is written `root:id`.
- `vissue.toml` in the project tracker carries the seat rows and grants, so who may close and who may push travels with the project.
- Push policy is the product repository's. A fork pushes `ljos/tracker` to the fork.

### Verbs

```
ljos tracker here            create the branch and the worktree, or attach to origin/ljos/tracker
ljos tracker adopt PROJECT   move PROJECT's issues from the seat tracker into this one, ids kept
ljos tracker where           print each root this cwd reads and why
```

`adopt` is `vissue refile` across roots, one commit in each tracker, and it leaves a tombstone record that names the new root.

Touches: `tracker_place.rs` (resolution step, `where`), `tracker_attach.rs` (worktree attach), vissue `config.rs` (walk up to `.ljos/tracker`), vissue `ops.rs` (refile across roots).

## 2. One wire for the HUD and for votes

### Shape

`ljos serve` is one process per seat. It listens on `$XDG_RUNTIME_DIR/ljos/seat.sock` and, when the mesh is up and `mesh.toml` names a port, on the mesh address. It speaks `schema/ljos.capnp` and reaches the stores the way `ljos` does now.

```
 HUD (this machine) ----unix----+
                                |
 HUD (laptop) ------mesh tcp----+--> ljos serve --> vissue-core, packsetd, deedar, claimdag
                                |         |
 peer seat: ljos vote --mesh----+         +--> tracker commit, then git push as today
```

The schema has four interfaces:

| Interface | Holds | Who gets it |
|---|---|---|
| `Gate` | `challenge`, `enter` | anyone who can connect |
| `Seat` | `board`, `projection`, `whoami` | a peer whose signature matches a pinned key |
| `Board` | `snapshot`, `show`, `watch`, `cast`, `tally`, `note`, `claim`, `release` | per grant |
| `Log` | `head`, `read`, `append` | a recipient of that projection |

### Who is on the other end

Cap'n Proto RPC has no authentication, and the mesh label is "a claim and nothing more" (`docs/mesh.md`). So the bootstrap capability is a `Gate` and nothing else. `enter` takes a signature over

```
ljos-gate/v1\n<tracker root digest>\n<nonce>\n<seat name>
```

made with the seat's ballot key, the same 32-byte ed25519 seed under `$XDG_DATA_HOME/ljos/seats/SEAT/ballot.key`. The server checks it against `.ljos-seat-keys` in the tracker it serves. A key pinned for that seat gets a `Seat` with the grants `vissue.toml` gives it. Any other key gets an error and holds no capability beyond the `Gate`.

Three consequences:

- The Unix socket takes the same path. File mode keeps other users out, and the signature says which seat of this user is calling, which the socket alone never did.
- A new machine is admitted by committing its key to `.ljos-seat-keys`, a reviewed diff in the tracker. There is no second list of who may connect.
- The tracker digest in the signed bytes stops a proof for one project being replayed at another project's server.

Transport privacy on the mesh is WireGuard's. The Unix socket needs none.

### A vote across machines

`ljos vote ISSUE --for X` on machine B, for a tracker whose serving seat is on machine A:

1. B builds the `ljos-ballot/v3` message and signs it, as it does now.
2. B calls `Board.cast(ballot)` on A.
3. A checks that the ballot's voter is the seat that entered, verifies the signature against the pins, runs `vissue vote` and the `ballot-sig:` note, commits, and answers with the `Tally`.
4. A's `watch` streams push the changed `IssueRow` to every HUD and peer.
5. A pushes the tracker on its own schedule.

When A does not answer, B writes the ballot into its own checkout and pushes, which is today's path. The ballot bytes are the same on both paths, so a ballot that arrives twice is one ballot: vissue keeps one line per voter and the merge driver merges ballots per voter.

`cast` answers after the commit, so a `Tally` never counts a ballot that a crash could lose.

### The HUD

`ljos-hud/src/data.rs` gains a `Source` trait with two implementations.

- `Local` is today's code.
- `Remote` holds a `Board` capability and a `watch` stream.

`ljos hud --seat NAME@HOST` opens a remote board; with no flag the HUD connects to the local socket and falls back to `Local` when no server answers. A `watch` stream replaces the 2 s stat loop: the server sends an `Event` when a ledger record, a claim or a deed lands, and `resync` when a slow watcher fell more than 1024 events behind. The HUD then takes a `snapshot` and resumes from its `seq`.

The HUD gets one write: a ballot. A decision issue's row carries its `options`, the HUD shows the tally and the seats that have not voted, and the person's own seat casts through `Board.cast`. Every other change stays a verb.

### Why Cap'n Proto here

deedar and policyd already speak it, and claimdag's `work.bin` is a Cap'n Proto snapshot, so the build already carries the compiler and the runtime. A `watch` stream is a capability the client hands the server, which JSON-RPC over a socket has to imitate with polling. And `enter` returning a `Seat` makes the grant an object the peer holds, so no later call re-checks a token.

vissue's JSON-RPC socket stays as the tool's own surface. `ljos serve` calls `vissue-core` in process for reads, the way the HUD does now.

Touches: new `crates/ljos-serve` (capnp, capnp-rpc, tokio), `schema/ljos.capnp`, `ljos-hud/src/data.rs` and `app.rs`, `main.rs` vote path (try `cast`, then fall back), `mesh.rs` (a `ports.seat` key), `ballot_sig.rs` (the gate message).

## 3. Projections

### What one is

A projection is a named subset of one tracker, written as a log that only its recipients can open.

```toml
# .ljos/tracker/.ljos/projections.toml
[projection.review-2027]
select  = { tags = ["review"], issues = ["myproject-4kq1"], closure = "blockers" }
readers = ["age1alice...", "age1bob..."]
voters  = ["alice", "bob"]          # seats whose ballots are taken back
drop    = ["noexport", "private"]   # a tag that keeps an issue out, whatever selected it
```

Selection is by tag, by id, or by project, widened by the same closure `vissue satchel pack` computes: blockers and parents to a fixed point. `drop` is checked last and wins. An issue whose text matches the credential screen (`public_text.rs`) is refused, and the write stops with the issue id; vissue's satchel packs such text as it is, and a projection does not.

A projection whose scope differs from an issue's scope is refused. The scope is the one `.ljos/sync.toml` already names, so a personal-scope issue cannot be selected into a log that a company key reads, and the other way round.

### What the log holds

The log's plaintext is the selected issues' ledger records, in the order they were written, each as a `Record` from the schema: issue id, a dense sequence number, the vissue ledger op and its payload, the author, and a signature when the record is a ballot. A reader folds them exactly as vissue folds `issues/ID.org`. No second format exists for an issue.

An issue that enters the selection later contributes a `replace` record with its state at that moment, then its records as they come. An issue that leaves contributes a `tombstone`.

### How it is stored

The log is a `log` entry in the tracker's `.vault/`: a snapshot and the segments sealed after it, each compressed with zstd and encrypted under the entry's data key.

```
.vault/l/<id>/
  snap-3.zst.age                 everything up to the snapshot, with a zstd dictionary inside
  seg-3-000001-9f2c41aa.zst.age  the records one write added
  seg-3-000002-07be113d.zst.age
  head                           one line per file: name, sha256, chain
```

One append writes one new file and one line of `head`. No existing ciphertext is opened or rewritten, so git stores each appended byte once.

Measured on this tracker's own text (340 issue files as the base, 720 kB; 60 appends of at most 1500 bytes each, 76 303 bytes in all; `age` 1.3.2, `zstd` 1.5.7 at level 19, a 64 kB dictionary trained on 200 of the base files):

| Layout | Bytes added to the repository by the 60 appends |
|---|---|
| whole log sealed again each time, age only | 45 608 099 |
| whole log sealed again each time, zstd then age | 10 356 276 |
| one segment per append, age only | 88 303 |
| one segment per append, zstd then age | 58 920 |
| one segment per append, zstd with the snapshot's dictionary, then age | 29 124 |

The last row is 485 bytes per append, 200 of them the age header. It is 1566 times smaller than the first row and 356 times smaller than the second. Compression has to come before encryption, since ciphertext does not compress, and it is per segment, since a compressor's state cannot be carried across files that are sealed apart. The dictionary is what gives a 1.3 kB segment the context a small input lacks: it halves the segment (58 920 to 29 124 bytes).

Compaction has two rules. When the segments' bytes exceed half the snapshot's, they fold into a new snapshot; each snapshot is then at least 1.5 times the one before, so all the snapshots ever written sum to at most three times the last one. When the segment count passes 64 and the byte rule has not fired, the segments merge into one segment and the snapshot stays the same blob. A cold read is then at most 65 decryptions, and a large log that takes many small appends never pays for its snapshot again because of them.

### Who can read, and who can only write

The vault's wrap rules decide the readers. The entry's data key sits in a key file sealed to the projection's `readers` and to no one else. Adding a reader rewrites that one small key file (the vault's `rotate`); the snapshot and the segments are untouched.

With the age backend the data key is an x25519 identity, so its public half can be published in `head`. A seat that holds only the public half can seal a segment and cannot open one. That is the path for ballots coming back: a voter appends a ballot record to a projection it may not be able to read in full, and the owner, who can open it, verifies the ed25519 signature on the record against the pins before folding it into the tracker. A segment from an unknown writer costs the owner one decryption and is dropped at the signature check. The gpg backend's data key is a passphrase with no public half, so a gpg projection takes appends from readers only.

Removing a reader is `rotate --rekey` on the entry: a new data key, a new snapshot sealed under it, and the old snapshot and segments deleted from the tree. A removed reader keeps what it already fetched; git history keeps the old ciphertext, which the old key still opens. The page says so because rotation that only rewraps a key is not removal.

### Verbs

```
ljos project out NAME        select, screen, append the new records, commit
ljos project in  REMOTE NAME open a projection as a read-only board in the HUD and in `ljos list`
ljos project who NAME        readers, voters and the matching wrap rule, without decrypting
ljos project vote NAME ISSUE --for X    append one ballot record with the log's public half
ljos project compact NAME
```

`project out` runs at the end of `ljos finish` for every projection whose selection the sitting touched, in the same tracker commit. `project in` reads through `Log.read` when the owner's seat answers and from the fetched branch when it does not; both give the same records and the same `chain` value, so a reader can tell that the server and the repository agree.

### Integrity

Each line of `head` carries `chain = sha256(previous chain || sha256(file))`. The entry's signed vault record names the snapshot's chain value, so a snapshot is anchored by the vault's signer. A segment is anchored by position: a reader that fetched chain value `c` at sequence `n` refuses a later `head` whose line `n` differs. That detects a rewritten history. It does not prove who wrote a segment; the per-record ballot signature does that for the only records a non-owner may add.

Touches: new `crates/ljos-cli/src/projection.rs`, `sync.rs` (the atoms logs move to the same layout and gain zstd), vissue `satchel.rs` (selection by tag, exposed as a library call), vissue `ledger.rs` (export records with sequence numbers), the vault tool (`log` entries, below).

## What changes in the vault tool

A new entry kind, `log`, beside `file` and `dir`, with five verbs: `log new`, `log append`, `log read`, `log compact`, `log check`. `rotate` and `rotate --rekey` learn the kind. The format and the reasons are in that tool's `docs/design/log-entries.org`. ljos calls its binary the way it calls `age` today, and `sync.rs` keeps its own reader for logs written before the change.

## Order of work

1. vissue: `.ljos/tracker` resolution and cross-root refile. ljos: `tracker here`, `adopt`, `where`. This alone ends the inbox-only state of a project whose source is elsewhere.
2. The vault tool: `log` entries with zstd and the chain. ljos `sync.rs` moves onto them; the atoms logs shrink by the snapshot ratio measured above (720 353 to 166 197 bytes, 4.3 times).
3. `ljos serve` with `Gate`, `Seat` and a read-only `Board`; the HUD's `Remote` source.
4. `Board.cast` and the vote fallback.
5. `ljos project out|in|who`, then `project vote` over the public half.

Each step ships alone and leaves the earlier paths working.

## Open decisions

These want a ballot before code, not a guess:

- **branch-or-ref**: `ljos/tracker` as a branch (recommended, fetched by default) or as `refs/ljos/tracker` (hidden from branch lists).
- **gate-key**: reuse the ballot key for `enter` (recommended, one pin file) or mint a separate transport key per seat.
- **hud-writes**: the HUD casts ballots (recommended) or stays read-only.
- **write-only-append**: publish the data key's public half so voters can append blind (recommended for age) or require every voter to be a reader.
