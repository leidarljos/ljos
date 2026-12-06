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
# Failures that come from the job's environment rather than the code show
# on both sides and cancel out: no vissue or shellcheck on the job's PATH,
# and a packsetd already listening on the default port.
set -uo pipefail
baseline=
if [ "${1:-}" = --baseline ]; then
    baseline=${2:?--baseline needs a git ref}
    shift 2
fi
repo=${1:?repository path}; shift || true
cd "$repo" || exit 1
# A tree synced over the checkout is not what upstream holds; it is tested as it is.
dirty=
[ -z "$(git status --porcelain 2>/dev/null)" ] || dirty=" (dirty)"
echo "== $(basename "$repo") $(git log --oneline -1 | cut -c1-70)$dirty"
[ -n "$dirty" ] || git pull -q --ff-only 2>&1 | tail -1
cargo fmt --all --check && echo FMT-CLEAN
cargo clippy --workspace --all-targets -- -D warnings 2>&1 | grep -E "^(error|warning)" -A 8 | head -30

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

if [ -z "$baseline" ]; then
    cargo test --locked --workspace --no-fail-fast "$@" 2>&1 | grep -E "^(test result:|failures:|---- )|panicked|assertion|left:|right:|stalled|error(\[|:)" -A2 | head -60
    echo CRATE-TEST-DONE
    exit 0
fi

out=$repo/target/crate-test
mkdir -p "$out"

# One side's tests; a run that ends with no test result is RUN-FAILED.
run_side() {
    local log=$1
    shift
    cargo test --locked --workspace --no-fail-fast "$@" >"$log" 2>&1
    local code=$?
    # No test result at all, or cargo ended by a signal (Slurm's time or
    # memory limit) with targets left unrun.
    if { [ "$code" -ne 0 ] && ! grep -q '^test result:' "$log"; } || [ "$code" -gt 128 ]; then
        echo "RUN-FAILED: cargo exited $code before every test ran; see $log"
        tail -5 "$log"
        exit 1
    fi
}

run_side "$out/branch.log" "$@"
failures "$out/branch.log" >"$out/branch.fail"

git fetch -q origin 2>&1 | tail -1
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
(cd "$base_tree" && CARGO_TARGET_DIR=$out/baseline-target run_side "$out/baseline.log" "$@")
[ -s "$out/baseline.log" ] && grep -q '^test result:' "$out/baseline.log" || exit 1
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
