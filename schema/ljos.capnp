@0xd3c7a9b481e205f6;

# Cap'n Proto wire protocol for ljos IPC, CLI outputs, and sibling interoperability.

struct HookdRequest {
  waitMs @0 :UInt64;
}

struct HookdResponse {
  union {
    go @0 :UInt64;
    full @1 :UInt64;
    late @2 :Void;
  }
}

enum HudSummonAction {
  show @0;
  hide @1;
  toggle @2;
}

struct HudSummonRequest {
  action @0 :HudSummonAction;
  token @1 :Text;
}

struct HabitatStatus {
  name @0 :Text;
  state @1 :Text;
  ok @2 :Bool;
}

struct DoctorReport {
  healthy @0 :Bool;
  summary @1 :Text;
  habitats @2 :List(HabitatStatus);
}

struct PolicyOutput {
  denied @0 :Bool;
  verdict @1 :Text;
  text @2 :Text;
}

# Wire-compatible with ljos-policyd (schema/phronesis/policy.capnp).
struct PolicyAgentId {
  hi @0 :UInt64;
  lo @1 :UInt64;
}

enum PolicyDecisionKind {
  deny @0;
  allow @1;
  prompt @2;
}

struct PolicyDecision {
  decision @0 :PolicyDecisionKind;
  reason @1 :Text;
  agentId @2 :PolicyAgentId;
  code @3 :UInt16;
}

struct PolicyShellCheck {
  agentId @0 :PolicyAgentId;
  cwd @1 :Text;
  argv @2 :List(Text);
}

# Wire-compatible with ljos-consensus (schema/consensus.capnp).
struct ConsensusNamedFloat {
  name @0 :Text;
  value @1 :Float64;
}

struct ConsensusCluster {
  agents @0 :List(Text);
  position @1 :List(Float64);
}

struct ConsensusOutcome {
  options @0 :List(Text);
  shares @1 :List(Float64);
  rounds @2 :UInt64;
  settled @3 :Bool;
  converged @4 :Bool;
  residual @5 :Float64;
  engine @6 :Text;
  polarization @7 :Float64;
  disagreement @8 :Float64;
  agents @9 :List(Text);
  influence @10 :List(Float64);
  effectiveVoters @11 :Float64;
  margin @12 :Float64;
  tie @13 :Bool;
  clusters @14 :List(ConsensusCluster);
  hasNote @15 :Bool;
  note @16 :Text;
}

struct ConsensusFloatRow {
  values @0 :List(Float64);
}

struct ConsensusCountRow {
  values @0 :List(UInt64);
}

struct ConsensusCorrelation {
  agents @0 :List(Text);
  rho @1 :List(ConsensusFloatRow);
  shared @2 :List(ConsensusCountRow);
  gate @3 :Float64;
  discount @4 :List(ConsensusNamedFloat);
  effectiveVoters @5 :Float64;
  independentVoters @6 :Float64;
  items @7 :UInt64;
  named @8 :UInt64;
}

struct ConsensusReputation {
  alpha @0 :Float64;
  converged @1 :Bool;
  rounds @2 :UInt64;
  standing @3 :List(ConsensusNamedFloat);
  unrated @4 :List(Text);
}

struct ConsensusSurprise {
  options @0 :List(Text);
  actual @1 :List(Float64);
  predicted @2 :List(Float64);
  surprise @3 :List(Float64);
  margin @4 :Float64;
  tie @5 :Bool;
  hasAnswer @6 :Bool;
  answer @7 :Text;
  predictors @8 :UInt64;
  ignored @9 :List(Text);
}
