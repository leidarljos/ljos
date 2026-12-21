# House rules

A runner reads this file at the start of a sitting in this checkout.

## Checks

The `test` job in [`.github/workflows/ci.yml`](.github/workflows/ci.yml)
is a matrix over `lib`, `runner` and `rest`.
Each leg runs these, in this order.

```
cargo fmt --all --check
```

```
cargo clippy --locked --workspace --all-targets -- -D warnings
```

The Shard script tests step runs this.

```bash
scripts/test-shard-test.sh
```

The Shard coverage step runs this.

```bash
scripts/test-shard.sh --check
```

The Workspace tests step runs this for that leg.

```bash
scripts/test-shard.sh "<shard>"
```

The `lib` leg builds the `ljos` binary first.
One lib test runs that binary.

```bash
cargo build --locked -p ljos --bin ljos
```

The `rest` leg builds the `ljos-hud` binary first.
The `hud_flags` test runs that binary.

```bash
cargo build --locked -p ljos-hud --bin ljos-hud
```

The Model Context Protocol (MCP) tool list size step runs on the `rest`
leg only.
It installs the tokenizer.
Then it runs this command.

```
scripts/mcp-size.sh --check
```

The Doc samples step runs on the `rest` leg only.
It runs these two.

```
python3 docs/scripts/gen_samples.py
```

```
git diff --exit-code
```

The Doc export step runs on the `rest` leg only.
It runs this.

```
bash docs/scripts/check_docs_export.sh
```

The job named `cargo test` reports one result for the whole set.

The `deny` job runs this one.

```
cargo deny check
```

## Tests

The programs a test run needs are named under
[Tests](CONTRIBUTING.md#tests).
Run the suite from a shell with no `LJOS_OFF` set and outside a runner.
Watch for a pre-push hook that asks for a yes on `/dev/tty`.
Nobody answers it, so a test or push run under it hangs with no output.
Leave `core.hooksPath` unset, so that hook is not named.
Run the suite, and every push, from a shell with no terminal attached.

```
setsid -w cargo test --workspace --no-fail-fast < /dev/null
```

If a run stops printing, check for a hook waiting on `/dev/tty` before
you read it as a slow test.

## Changelog fragments

Add one fragment per change.
A change needs no fragment when every edit in it is formatting, a lint
attribute, or a CI-only fix with no user-visible effect.
[Changelog entries](CONTRIBUTING.md#changelog-entries) states that
exception.
That section gives the name, the types and the draft check.
[`towncrier.toml`](towncrier.toml) gives the types as `directory` values
and sets `ignore = []`.
The draft command is `towncrier build --draft --version <version>`.

## Version copies

The version is written by hand in `[workspace.package]` in
[`Cargo.toml`](Cargo.toml).
Every copy [`cogfiles.txt`](cogfiles.txt) lists follows it.
[`scripts/ljos_version.py`](scripts/ljos_version.py) rewrites those
copies, and the version in the doctor and help samples.
The Version copies step in
[`.github/workflows/ci.yml`](.github/workflows/ci.yml) only runs
`cog --check` on the copies.
The sample versions are checked by `--check-versions` and by the Doc
samples step below.

## Doc samples

[`gen_samples.py`](docs/scripts/gen_samples.py) writes the doctor,
version and help samples the docs commit.
The Doc samples step runs that script and then `git diff --exit-code`,
and fails when a committed sample differs.
`docs/scripts/finish_export.py --check-versions` needs no binary.
It reads both `ljos X.Y.Z` and the `crates.io (cached) X.Y.Z` column of
the doctor row.
The bump keeps a `v` before the number, as the check reads one.
[`gen_samples.py`](docs/scripts/gen_samples.py) takes the doctor and
help pages and markers from the bump script.

## Commit identity

A push, a tag push or a pull request checks every commit reachable from
that commit with
[`scripts/identity-history.sh`](scripts/identity-history.sh).
The rule is [Commit identity](CONTRIBUTING.md#commit-identity).

## Cloud briefs

Step 0 is `ljos mesh up`.
Run it before the rest of the brief.
Pass the join key with `--key-file` or `LJOS_MESH_KEY_FILE`.
The key stays in that file.
A failure prints one line on stderr and exits non-zero.
A brief that should continue past a missing key does not stop on that
status.
`ljos mesh down` leaves the mesh when the brief is finished.
[docs/mesh.md](docs/mesh.md) has the login server, the hostname and the
flags.

## Shell guard rules

By default each guard rule prints one warning line and the command runs.
Blocking is the person's choice, through the `block-on-warning` setting.
Do not add a rule that refuses or stalls a command by default.
On a cloud seat, three push checks stay refusals: a push to a branch
outside the allowlist, a force push, and a branch delete.
Keep those three as they are.
A rule may name a risk in its warning line, and docs may carry security
notes, but code stays runnable.
