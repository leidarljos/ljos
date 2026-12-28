#!/usr/bin/env bash
#SBATCH --job-name=crate-test
#SBATCH --time=00:45:00
#SBATCH --nodes=1
#SBATCH --ntasks-per-node=1
#SBATCH --cpus-per-task=4
#SBATCH --mem=8G
#SBATCH --partition=cpu
#SBATCH --output=%x-%j.out
# fmt, clippy and the tests of one Rust checkout on the build host:
#   sbatch crate-test.sbatch ~/Git/Github/OmniPotentRPC/rgmin [cargo test args]
# With --baseline REF the same cargo test argv also runs in a shared clone
# of REF, and the failures are compared: NEW failed here and not at REF,
# FIXED failed at REF and not here. Both sides run the same scope, so a
# crate only one side tested is not reported as broken. The job exits 1
# when there is a NEW failure.
#   sbatch --time=03:00:00 --mem=16G crate-test.sbatch --baseline origin/main ~/Git/Github/ljos
# The normal run reports the test exit code, then any format or lint
# failure if the tests passed. A comparison reports new test failures.
set -uo pipefail
# Batch shells can start without the user tools the tests call.
export PATH="$HOME/.local/bin:$HOME/.local/pkgs/usr/bin:$HOME/.cargo/bin:$PATH"
export CARGO_BUILD_JOBS=${SLURM_CPUS_PER_TASK:?missing job CPU count}
baseline=
if [ "${1:-}" = --baseline ]; then
    baseline=${2:?--baseline needs a git ref}
    shift 2
fi
repo=${1:?repository path}; shift || true
cd "$repo" || exit 1
repo=$PWD
# A tree synced over the checkout is tested as it is.
dirty=
[ -z "$(git status --porcelain 2>/dev/null)" ] || dirty=" (dirty)"
if [ -z "$dirty" ]; then
    git pull -q --ff-only || exit 1
fi
echo "== $(basename "$repo") $(git log --oneline -1 | cut -c1-70)$dirty"
out=$repo/target/crate-test
if [ -z "$baseline" ]; then
    out=$out/${SLURM_JOB_ID:?missing job id}
fi
mkdir -p "$out" || exit 1

# Drain each command before reading the log. Closing a pipe while Cargo
# is still writing can stop a check before it reaches the last crate.
cargo fmt --all --check >"$out/fmt.log" 2>&1
fmt=$?
if [ "$fmt" = 0 ]; then echo FMT-CLEAN; else cat "$out/fmt.log"; fi
cargo clippy --locked -j "$SLURM_CPUS_PER_TASK" --workspace --all-targets -- -D warnings >"$out/clippy.log" 2>&1
lint=$?
if [ "$lint" != 0 ]; then cat "$out/clippy.log"; fi
echo "cargo fmt exit=$fmt, cargo clippy exit=$lint (logs in $out)"

# The failing tests of one full run, sorted, each named with its test
# binary: `ljos_cli tests::x`. A doc test's line number is left out, so a
# moved line is not a new failure. A target that does not build is
# `BUILD crate`, one that failed is `TARGET argv`, and one a signal ended
# is `CRASH binary`.
failures() {
    # shellcheck disable=SC2016 # the backticks are cargo's, not a command
    awk '
        /^ *Running .*\(.*\)$/ {
            t = $0; sub(/.*\(/, "", t); sub(/\)$/, "", t)
            n = split(t, part, "/"); t = part[n]; sub(/-[0-9a-f]+$/, "", t); next
        }
        /^ *Doc-tests / { t = "doc-" $2; next }
        /^failures:$/ { listed = 1; next }
        /^successes:$/ || /^test result:/ { listed = 0; next }
        listed && /^---- .* stdout ----$/ {
            name = $0; sub(/^---- /, "", name); sub(/ stdout ----$/, "", name)
            sub(/ \(line [0-9]+\)/, "", name); print t " " name; next
        }
        /^error: could not compile `/ {
            c = $0; sub(/^error: could not compile `/, "", c); sub(/`.*/, "", c)
            print "BUILD " c; next
        }
        /^error: test failed, to rerun pass / {
            r = $0; sub(/^error: test failed, to rerun pass /, "", r); print "TARGET " r; next
        }
        /process didn.t exit successfully: .*\(signal: / {
            b = $0; sub(/^[^`]*`/, "", b); sub(/[` ].*/, "", b)
            n = split(b, part, "/"); b = part[n]; sub(/-[0-9a-f]+$/, "", b)
            print "CRASH " b; next
        }
    ' "$1" | sort -u
}

totals() {
    grep -E '^test result:' "$1" | awk -v side="$2" '{p+=$4; f+=$6} END {print "== " side " totals: " p+0 " passed, " f+0 " failed"}'
}

run_side() {
    local log=$1 code
    shift
    cargo test --locked -j "$SLURM_CPUS_PER_TASK" --workspace --no-fail-fast "$@" >"$log" 2>&1
    code=$?
    echo "cargo test exit=$code (full log: $log)"
    if [ -z "$baseline" ]; then
        grep -E "^(test result:|failures:|---- )|panicked|assertion|left:|right:|stalled|error(\\[|:)" -A2 "$log"
        if [ "$code" -ne 0 ]; then return "$code"; fi
    fi
    # An interrupted run is not a usable side of a comparison.
    if ! grep -q '^test result:' "$log" || [ "$code" -gt 128 ]; then
        echo "RUN-FAILED: cargo exited $code without a complete run; see $log"
        tail -5 "$log"
        return 1
    fi
    if [ "$code" -ne 0 ] && [ -z "$(failures "$log")" ]; then
        return "$code"
    fi
}

run_side "$out/branch.log" "$@"
status=$?
if [ -z "$baseline" ]; then
    echo CRATE-TEST-DONE
    if [ "$status" -ne 0 ]; then exit "$status"; fi
    if [ "$fmt" -ne 0 ]; then exit "$fmt"; fi
    exit "$lint"
fi
[ "$status" -eq 0 ] || exit "$status"
failures "$out/branch.log" >"$out/branch.fail"

git fetch -q origin || exit 1
sha=$(git rev-parse --verify -q "$baseline^{commit}") || { echo "BASELINE-FAILED: no commit $baseline"; exit 1; }
# A clone, not a worktree, so .git is a directory on both sides, and with
# its own config; cargo also reads the checkout's .cargo/config.toml above
# it. It keeps one path, so the next run reuses its build.
base_tree=$out/baseline-src
if [ ! -d "$base_tree/.git" ] && ! git clone -q --shared --no-checkout "$repo" "$base_tree"; then
    echo "BASELINE-FAILED: no clone in $base_tree"
    exit 1
fi
# The clone shares the checkout's objects, so every commit it has is there.
if ! git -C "$base_tree" checkout -q --force --detach "$sha" || ! git -C "$base_tree" clean -fdxq; then
    echo "BASELINE-FAILED: cannot check out $baseline in $base_tree"
    exit 1
fi
(cd "$base_tree" && CARGO_TARGET_DIR=$out/baseline-target run_side "$out/baseline.log" "$@") || exit 1
failures "$out/baseline.log" >"$out/baseline.fail"

echo "== branch: $(grep -c '' "$out/branch.fail") failing; $baseline ($(git rev-parse --short "$sha")): $(grep -c '' "$out/baseline.fail") failing"
totals "$out/branch.log" branch
totals "$out/baseline.log" "$baseline"
comm -23 "$out/branch.fail" "$out/baseline.fail" >"$out/new"
sed 's/^/NEW: /' "$out/new"
if grep -q '^BUILD ' "$out/baseline.fail"; then
    echo "== a crate does not build at $baseline, so a NEW failure in it may have failed there too"
fi
if grep -q '^BUILD ' "$out/branch.fail"; then
    echo "== a crate does not build on the branch, so its tests did not run and FIXED is not listed"
else
    comm -13 "$out/branch.fail" "$out/baseline.fail" | sed 's/^/FIXED: /'
fi
echo "== logs in $out"
echo CRATE-TEST-DONE
[ ! -s "$out/new" ]
