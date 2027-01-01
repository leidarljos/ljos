# Sharing a board across seats

A maintainer can see an issue before its first fold without taking a
copy of the entire tracker.
That read works on a board with a mirror, a pending inbox or both.
Letting a reader cast a ballot on the source is a separate decision.

The [shared board schema](../../schema/draft/share.capnp) is a proposal.
It starts no service and changes no permissions.
The [local schema](../../schema/ljos.capnp) keeps its file ID and all
its generated bindings.
The two schemas describe different messages.

## Which issue the reader sees

The caller can choose a root explicitly.
Keep the configured root and the checks in `tracker_place.rs`.
Opening a project must never create a tracker inside it or add tracker
files to the project's index.

For an issue ID, consult the authoritative tracker first.
Keep any routing error.
When only a projection is available, search every mirror before any
inbox, as `tracker_projection.rs` does.
A mirror on the second board thus wins over a pending copy on the first.
Repeated reads leave the inbox, mirror and source byte for byte intact.
Only the writer at the source folds pending records.
A projected title or claim does not establish that the viewer holds a claim.

If a project and its tracker travel together, give the tracker a
separate checkout and keep its history out of product commits.
An explicit move between trackers needs a source ID, a destination
receipt and a redirect at the source.
On retry, look up the receipt before writing.
No move is implicit in a read, a switch of branch or a change of seat.
For Git delivery, integrate each configured push destination before
publishing and report a conflict at the destination that raised it.

## How a board stays current

The HUD reads a local snapshot today.
A remote view would start at `Gate.challenge` and require protocol
version 2.
The host would bind the challenge to one tracker, version and seat,
consume it once and check its signature against a pinned key.
An absent version, an unknown version or an unknown seat ends the call.
A display name, host name or reported grant confers no permission.
Check each operation against the current rights on the server.
A missing permissions record gives the caller no rights.

A snapshot and its sequence number describe one point in the stream.
The viewer requests events strictly after that number.
A gap, a restart or a resync event invalidates the view.
Fetch another snapshot before accepting further events.
Do not retain rows when the reader loses access.
An unavailable remote board must not switch without notice to a local board.
Closing a view drops its watch handle.
The server bounds each queue and coalesces overflow into one resync.

Bound the frame before decoding it.
Set traversal and nesting limits, cap row and record counts and check
the expanded byte count before decompressing a segment.
Reject unknown tags, absent required pointers and malformed text.
Identifiers must be nonempty and free of control characters and
surrounding whitespace.
Never retry a malformed binary message as text.

## What a ballot verifies

The tracker counts the verified vote.
The transport cannot count it a second time.
Use the same `ballot_sig::message_v3` bytes as the local writer.
The prefix is `ljos-ballot/v3` followed by a newline.
These eight fields follow, one per line, including a final newline.

| Field numbers | Fields in order |
| --- | --- |
| 1 to 3 | `issue`, `voter`, `choice` |
| 4 and 5 | `harness`, `nonce` |
| 6 to 8 | `claimedHarness`, `claimedNonce`, `link` |

The observed nonce carries UTF-8 bytes.
Keep the observed and claimed values separate, even when they agree.
The link is either `shell` or `harness`.
The display session, timestamp, cited memories and confidence are
outside the signature.
The ballot version is 3, independent of the board protocol version.
An omitted confidence differs from an explicit zero.

A ballot signature alone cannot verify which tracker the voter meant.
Bind the request to the authenticated tracker and board, check its
generation, compare the voter with the admitted seat and verify the
pin before recording a new vote.
Persist the vote and signature together.
A retry after a lost reply must first check for that signed vote.
Return its recorded result once, even if the board has advanced.
Reject a different request against a stale generation.
A disconnected client cannot infer that a write failed.

A tally reports its rule, missing seats, a split and any block.
An advisory count can inform one holder's decision.
An ordinary issue can close on verified evidence and receive a
second check.
A required quorum or signoff still applies.
A blocking or split vote stays visible.
A missing rule cannot authorize a close.
Reading or watching a board never casts a ballot.

## What can leave the tracker

A projection selects issues, their required context and one recipient
set within one sync scope.
Screen the entire selection, including titles, parents, blockers,
notes, ballots and evidence references.
Reject the selection if any record crosses the scope.
Omit local drafts, keys, other scopes and private memory.
The [memory import rules](memory-import.md) keep unpublished drafts
local to their checkout.

Give each exported record a stable source ID and a dense sequence
within its projection.
An epoch starts with a snapshot.
Compress and seal each subsequent segment independently.
A reader verifies the epoch, ordered sequence and authenticated head
before it applies a bounded batch.
A writer supplies its expected head and epoch.
Only one append at that head can succeed.
A competing writer rereads, drops records already acknowledged by ID
and proposes a new batch.
On interruption, the old head must still describe a complete log.
On rotation, a new snapshot and a new epoch start together.
Do not splice records from a retired epoch into the new one.
Changing recipients cannot recall copies already read.

Nimvault 0.6 records signed checkpoints for the files in a vault.
Those checkpoints do not provide a compressed append stream for each
projection.
Record verification on a read and a full vault check answer different
questions.
The proposed `Log` interface cannot substitute one for the other.
Keep it disconnected from live storage until an implementation can
verify concurrent append, interruption, rotation and replay
against a persisted head.

## Decisions that need a ballot

| Decision | Options | Until decided |
| --- | --- | --- |
| `branch-or-ref` | Branch or separate ref | Keep the configured root |
| `gate-key` | A ballot key or a transport key | No remote admission |
| `hud-writes` | Permit casting or keep the HUD read-only | Read only |
| `write-only-append` | Blind ballot or read access | No remote append |

A vote on one row grants nothing on the others.
The first interoperability check must take one board from a local
snapshot through a gap and a resync without a write.
A write check must show the same result after a lost reply, a duplicate
delivery through Git and a rejected ballot with a mismatched holder.
