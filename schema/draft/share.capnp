# Draft for a shared board. See docs/design/share.md.
# No runtime imports this file. Its ID and ordinals belong to this
# proposal. The local IPC schema has a different ID and different users.

@0xa2a908bcf24dc7b9;

struct SeatId {
  name @0 :Text;      # the seat, as `ljos seat` prints it
  host @1 :Text;      # the machine the seat sits on
}

struct Signature {
  key @0 :Data;       # ed25519 public key, 32 bytes
  sig @1 :Data;       # ed25519 signature, 64 bytes
}

interface Gate {
  # The only capability an unauthenticated peer holds.

  challenge @0 () -> (nonce :Data, tracker :Text, version :UInt16);
  # Return a single-use challenge of 32 random bytes with a tracker
  # digest. Both endpoints require board protocol version 2.

  enter @1 (seat :SeatId, proof :Signature, version :UInt16)
      -> (seat :Seat, grants :List(Grant), permissions :Permissions);
  # The server checks the tracker, version, seat and single-use
  # challenge before it issues a capability. The key choice is open.

  # Retain the original ordinals for display. Zero denotes read in
  # this list. Only the server can grant access to a capability.
  enum Grant {
    read @0;          # snapshot, watch, show
    vote @1;          # cast
    note @2;          # note, claim, release
    project @3;       # read an admitted projection
  }
}

struct Permissions {
  read @0 :Bool;
  vote @1 :Bool;
  note @2 :Bool;
  project @3 :Bool;
}

interface Seat {
  board @0 (project :Text) -> (board :Board);
  projection @1 (name :Text) -> (log :Log);
  whoami @2 () -> (seat :SeatId, grants :List(Gate.Grant),
                   permissions :Permissions);
}

struct IssueRow {
  id @0 :Text;
  project @1 :Text;
  title @2 :Text;
  state @3 :Text;
  priority @4 :Text;
  tags @5 :List(Text);
  claimedBy @6 :Text;
  blockedBy @7 :List(Text);
  options @8 :List(Text);         # choices for a decision
  ballots @9 :List(Ballot);
  generation @10 :UInt64;         # records folded into this row
}

struct Ballot {
  # Verify the same ljos-ballot/v3 bytes as a vote delivered by Git.
  # See crates/ljos-cli/src/ballot_sig.rs.
  issue @0 :Text;
  voter @1 :Text;
  choice @2 :Text;
  used @3 :List(Text);            # memory ids the voter says it used
  confidence @4 :Float32;         # present if hasConfidence is set
  harness @5 :Text;
  nonce @6 :Data;                 # UTF-8 bytes of the observed nonce
  session @7 :Text;               # display label only
  link @8 :Text;
  castAt @9 :Int64;               # unsigned Unix time
  signature @10 :Signature;
  claimedHarness @11 :Text;
  claimedNonce @12 :Text;
  hasConfidence @13 :Bool;
  version @14 :UInt16;            # ballot transcript version, 3
}

struct Tally {
  issue @0 :Text;
  settled @1 :Bool;
  outcome @2 :Text;
  support @3 :List(Share);
  missing @4 :List(Text);         # seats with a trust row and no ballot

  rule @5 :DecisionRule;
  blocked @6 :Bool;
  split @7 :Bool;

  enum DecisionRule {
    unset @0;
    advisory @1;
    quorum @2;
    signoff @3;
  }

  struct Share {
    choice @0 :Text;
    weight @1 :Float64;
  }
}

struct Event {
  seq @0 :UInt64;                 # local to this stream
  at @1 :Int64;
  union {
    issue @2 :IssueRow;           # row after the change
    dropped @3 :Text;             # an issue id that left the board
    claim @4 :ClaimChange;
    deed @5 :DeedRow;
    due @6 :UInt32;               # reviews due in the pack
    resync @7 :Void;              # the watcher needs a snapshot
  }
}

struct ClaimChange {
  issue @0 :Text;
  holder @1 :Text;                # empty when released
  since @2 :Int64;
}

struct DeedRow {
  accession @0 :Text;
  kind @1 :Text;
  name @2 :Text;
  issue @3 :Text;
  at @4 :Int64;
}

interface Board {
  snapshot @0 () -> (rows :List(IssueRow), seq :UInt64);
  show @1 (issue :Text) -> (row :IssueRow, org :Text);

  watch @2 (from :UInt64, sink :Sink) -> (handle :Handle);
  # Events after `from`. Dropping `handle` ends the stream.

  cast @3 (ballot :Ballot, tracker :Text, generation :UInt64)
      -> (tally :Tally);
  # Check the seat, tracker and pins. Persist the vote and signature
  # together before returning the tally. Deduplicate signed retries.

  tally @4 (issue :Text) -> (tally :Tally);
  note @5 (issue :Text, text :Text) -> ();
  claim @6 (issue :Text) -> (held :Bool, holder :Text);
  release @7 (issue :Text) -> ();

  interface Sink {
    push @0 (event :Event) -> stream;
    done @1 ();
  }

  interface Handle {}
}

struct Record {
  # One entry of a projection log, after decryption and decompression.
  issue @0 :Text;
  seq @1 :UInt64;                 # position in the log, dense from 0
  op @2 :Text;                    # a vissue ledger operation
  payload @3 :Data;
  author @4 :Text;
  signature @5 :Signature;        # ballot signature only
  version @6 :UInt16;
  source @7 :Text;                # stable source record ID
}

interface Log {
  # These records share one set of recipients.
  head @0 () -> (seq :UInt64, chain :Data, epoch :UInt64);
  read @1 (from :UInt64, limit :UInt32, epoch :UInt64)
      -> (records :List(Record), chain :Data, epoch :UInt64);
  append @2 (records :List(Record), epoch :UInt64, expected :Data)
      -> (seq :UInt64, chain :Data);
  # Compare the epoch and expected head before accepting a batch.
  # An append request alone grants no access to this projection.
}
