# ljos seat protocol. One schema for the HUD, a peer seat and a projection
# reader. docs/design/share.md is the design this file belongs to.
#
#   HUD / peer seat / `ljos` verb
#           |  this file, over a Unix socket or a mesh TCP port
#           v
#        ljos serve  -->  vissue, packsetd, deedar, claimdag
#
# Nothing here is trusted because of where it connected from. The bootstrap
# capability is a Gate. A Gate hands out a Seat only for a signature made
# with a key the tracker pins in `.ljos-seat-keys`.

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

  challenge @0 () -> (nonce :Data, tracker :Text);
  # 32 random bytes, good for one `enter`, and the tracker's root digest so
  # a signature for one tracker is useless at another.

  enter @1 (seat :SeatId, proof :Signature) -> (seat :Seat, grants :List(Grant));
  # `proof` covers "ljos-gate/v1\n" + tracker + "\n" + nonce + "\n" + seat.name.
  # A key that is not pinned for that seat gets no Seat.

  enum Grant {
    read @0;          # snapshot, watch, show
    vote @1;          # cast
    note @2;          # note, claim, release
    project @3;       # open a projection log this seat is a recipient of
  }
}

interface Seat {
  board @0 (project :Text) -> (board :Board);
  projection @1 (name :Text) -> (log :Log);
  whoami @2 () -> (seat :SeatId, grants :List(Gate.Grant));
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
  options @8 :List(Text);         # a decision issue's options, empty otherwise
  ballots @9 :List(Ballot);
  generation @10 :UInt64;         # count of ledger records folded into this row
}

struct Ballot {
  # One signed vote. The covered bytes are the `ljos-ballot/v3` message in
  # crates/ljos-cli/src/ballot_sig.rs, unchanged, so a ballot that arrived
  # over this interface and one that arrived through git verify alike.
  issue @0 :Text;
  voter @1 :Text;
  choice @2 :Text;
  used @3 :List(Text);            # memory ids the voter says it used
  confidence @4 :Float32;         # 0 when not given
  harness @5 :Text;
  nonce @6 :Data;
  session @7 :Text;
  link @8 :Text;
  castAt @9 :Int64;               # unix seconds, not covered by the signature
  signature @10 :Signature;
}

struct Tally {
  issue @0 :Text;
  settled @1 :Bool;
  outcome @2 :Text;
  support @3 :List(Share);
  missing @4 :List(Text);         # seats with a trust row and no ballot

  struct Share {
    choice @0 :Text;
    weight @1 :Float64;
  }
}

struct Event {
  seq @0 :UInt64;                 # this server's count, not a tracker fact
  at @1 :Int64;
  union {
    issue @2 :IssueRow;           # the row as it stands after the change
    dropped @3 :Text;             # an issue id that left the board
    claim @4 :ClaimChange;
    deed @5 :DeedRow;
    due @6 :UInt32;               # reviews due in the pack
    resync @7 :Void;              # the watcher fell behind; take a snapshot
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

  cast @3 (ballot :Ballot) -> (tally :Tally);
  # Verified against the pins, written as `vissue vote` plus the
  # `ballot-sig:` note, committed, then answered. A ballot whose voter is
  # not the seat that entered is refused.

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
  # One line of a projection log, after decryption and decompression.
  issue @0 :Text;
  seq @1 :UInt64;                 # position in the log, dense from 0
  op @2 :Text;                    # a vissue ledger op: state, log, body, ...
  payload @3 :Data;
  author @4 :Text;
  signature @5 :Signature;        # set on a ballot record, empty otherwise
}

interface Log {
  # A projection: the records of the issues one recipient set may read.
  head @0 () -> (seq :UInt64, chain :Data);
  read @1 (from :UInt64, limit :UInt32) -> (records :List(Record), chain :Data);
  append @2 (records :List(Record)) -> (seq :UInt64, chain :Data);
  # A recipient with the `vote` grant appends ballot records and nothing
  # else. The owner appends anything.
}
