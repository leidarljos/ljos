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
# With --baseline REF the same cargo test argv also runs in a worktree at
# REF, and the failures are compared: NEW failed here and not at REF,
# FIXED failed at REF and not here. Both sides run the same scope, so a
# crate only one side tested is not reported as broken.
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
echo "== $(basename "$repo") $(git log --oneline -1 | cut -c1-70)"
# A tree synced over the checkout is not what upstream holds; it is tested as it is.
if git diff --quiet 2>/dev/null; then git pull -q --ff-only 2>&1 | tail -1; fi
cargo fmt --all --check && echo FMT-CLEAN
cargo clippy --workspace --all-targets -- -D warnings 2>&1 | grep -E "^(error|warning)" -A 8 | head -30

# The failing tests of one full run, one name per line, sorted. A test
# target that does not build is named by its compile error.
failures() {
    # shellcheck disable=SC2016 # the backticks are cargo's, not a command
    grep -E '^---- .* stdout ----$|^error: could not compile' "$1" |
        sed -E 's/^---- (.*) stdout ----$/\1/; s/^error: could not compile `([^`]*)`.*/BUILD \1/' |
        sort -u
}

if [ -z "$baseline" ]; then
    cargo test --locked --workspace --no-fail-fast "$@" 2>&1 | grep -E "^(test result:|failures:|---- )|panicked|assertion|left:|right:|stalled|error(\[|:)" -A2 | head -60
    echo CRATE-TEST-DONE
    exit 0
fi

out=$repo/target/crate-test
mkdir -p "$out"
cargo test --locked --workspace --no-fail-fast "$@" >"$out/branch.log" 2>&1
failures "$out/branch.log" >"$out/branch.fail"

base_tree=$repo/target/crate-test/baseline
git worktree remove --force "$base_tree" 2>/dev/null
git fetch -q origin 2>&1 | tail -1
if ! git worktree add -q --detach "$base_tree" "$baseline"; then
    echo "BASELINE-FAILED: no worktree at $baseline"
    exit 1
fi
(cd "$base_tree" && cargo test --locked --workspace --no-fail-fast "$@") >"$out/baseline.log" 2>&1
failures "$out/baseline.log" >"$out/baseline.fail"
git worktree remove --force "$base_tree"

echo "== branch: $(grep -c '' "$out/branch.fail") failing; $baseline: $(grep -c '' "$out/baseline.fail") failing"
grep -E '^test result:' "$out/branch.log" | awk '{p+=$4; f+=$6} END {print "== branch totals: " p " passed, " f " failed"}'
comm -23 "$out/branch.fail" "$out/baseline.fail" | sed 's/^/NEW: /'
comm -13 "$out/branch.fail" "$out/baseline.fail" | sed 's/^/FIXED: /'
echo "== logs in $out"
echo CRATE-TEST-DONE
