#!/usr/bin/env bash
# scripts/test-shard-test.sh checks `scripts/test-shard.sh` with no build.
# A stub `cargo` answers `metadata` and fails every other subcommand.
# `''`, no arguments, `--list` alone and an extra argument print the
# usage and exit 2. `bogus`, `@`, `*`, `a]` and `a b` exit 2 with
# `unknown shard`. `runner` and `rest` exit 1 when `metadata` fails or
# when `LJOS_TEST_SHARD_SLOW` names a target the stub lacks. `runner`
# also exits 1 when `LJOS_TEST_SHARD_SLOW` is only spaces. An empty
# `LJOS_TEST_SHARD_SLOW` takes the default. `--check` passes on the stub
# workspace and fails when the `lib` row is gone. `--list lib` prints
# the build line, then the `--lib` line. `--list runner` and `--list all`
# do not print a build line. `--list rest` prints the `ljos-hud` build
# line, then its test lines, and prints nothing when it has no test
# line. Run mode on `rest` names the build line before the first test
# line.
# A failed build does not start the lib tests.
# `.github/workflows/ci.yml` names `Shard coverage` before `Workspace tests`.
# The `test` job sets `fail-fast: false` and does not set `fail-fast: true`.
# `MCP tool list size`, `Doc samples` and `Doc export builds under Sphinx -W`
# each carry `matrix.shard == 'rest'`.
# A commented-out `fail-fast: false` or `if:` line does not count.
# `scripts/test-shard.sh` enables `set -e`.
# The `cargo test` job compares `needs.test.result` with `!= "success"` and
# does not accept `failure`, `cancelled` or `skipped`.
# The matrix names the shards `--list` accepts, apart from `all`.
# `rest` fails when the stub has nothing for it to run.
set -euo pipefail

root=$(CDPATH='' cd -- "$(dirname "$0")/.." && pwd)
script=$root/scripts/test-shard.sh
ci=$root/.github/workflows/ci.yml

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/bin"

cat > "$tmp/bin/cargo" << 'EOF'
#!/bin/bash
if [ "${1:-}" != metadata ]; then
  printf 'stub cargo: refusing %s\n' "${1:-}" >&2
  exit 1
fi
if [ -n "${STUB_METADATA_FAIL:-}" ]; then
  printf 'stub cargo: metadata failed\n' >&2
  exit 1
fi
# `STUB_ONLY_RUNNER` leaves `release_runner` as the only movable target.
# The lib has no doc tests, so `rest` has nothing to run.
if [ -n "${STUB_ONLY_RUNNER:-}" ]; then
  cat << 'JSON'
{
  "packages": [
    {
      "name": "ljos",
      "id": "path+file:///workspace/ljos#0.0.0",
      "targets": [
        {
          "kind": ["lib"],
          "name": "ljos",
          "src_path": "/workspace/ljos/src/lib.rs",
          "test": true,
          "doctest": false
        },
        {
          "kind": ["test"],
          "name": "release_runner",
          "src_path": "/workspace/ljos/tests/release_runner.rs",
          "test": true,
          "doctest": false
        }
      ]
    }
  ],
  "workspace_members": ["path+file:///workspace/ljos#0.0.0"]
}
JSON
  exit 0
fi
cat << 'JSON'
{
  "packages": [
    {
      "name": "ljos",
      "id": "path+file:///workspace/ljos#0.0.0",
      "targets": [
        {
          "kind": ["lib"],
          "name": "ljos",
          "src_path": "/workspace/ljos/src/lib.rs",
          "test": true,
          "doctest": true
        },
        {
          "kind": ["test"],
          "name": "release_runner",
          "src_path": "/workspace/ljos/tests/release_runner.rs",
          "test": true,
          "doctest": false
        },
        {
          "kind": ["test"],
          "name": "other_case",
          "src_path": "/workspace/ljos/tests/other_case.rs",
          "test": true,
          "doctest": false
        }
      ]
    }
  ],
  "workspace_members": ["path+file:///workspace/ljos#0.0.0"]
}
JSON
EOF
chmod 755 "$tmp/bin/cargo"
PATH="$tmp/bin:$PATH"
export PATH

status=0

run_to() {
  status=0
  if "$@" >"$tmp/out" 2>"$tmp/err"; then
    status=0
  else
    status=$?
  fi
}

need_exit() {
  local desc=$1
  local want=$2
  if [ "$status" -ne "$want" ]; then
    echo "test-shard-test: $desc: exit $status, want $want" >&2
    cat "$tmp/err" >&2
    exit 1
  fi
}

need_err() {
  local desc=$1
  local needle=$2
  if ! grep -F -x -q -- "$needle" "$tmp/err"; then
    echo "test-shard-test: $desc: missing stderr line: $needle" >&2
    cat "$tmp/err" >&2
    exit 1
  fi
}

ban_err() {
  local desc=$1
  local needle=$2
  if grep -F -q -- "$needle" "$tmp/err"; then
    echo "test-shard-test: $desc: unexpected stderr: $needle" >&2
    cat "$tmp/err" >&2
    exit 1
  fi
}

need_out() {
  local desc=$1
  shift
  printf '%s\n' "$@" > "$tmp/want"
  if ! cmp -s "$tmp/want" "$tmp/out"; then
    echo "test-shard-test: $desc: stdout differs" >&2
    cat "$tmp/out" >&2
    exit 1
  fi
}

need_empty_out() {
  local desc=$1
  if [ -s "$tmp/out" ]; then
    echo "test-shard-test: $desc: stdout was not empty" >&2
    cat "$tmp/out" >&2
    exit 1
  fi
}

ban_out() {
  local desc=$1
  local needle=$2
  if grep -F -q -- "$needle" "$tmp/out"; then
    echo "test-shard-test: $desc: unexpected stdout: $needle" >&2
    cat "$tmp/out" >&2
    exit 1
  fi
}

run_to "$script" ""
need_exit "empty argument" 2
need_err "empty argument" "usage: scripts/test-shard.sh shard"

run_to "$script"
need_exit "no arguments" 2
need_err "no arguments" "usage: scripts/test-shard.sh shard"

run_to "$script" --list
need_exit "list alone" 2
need_err "list alone" "usage: scripts/test-shard.sh shard"

run_to "$script" lib extra
need_exit "extra argument" 2
need_err "extra argument" "usage: scripts/test-shard.sh shard"

run_to "$script" bogus
need_exit "bogus" 2
need_err "bogus" "test-shard: unknown shard bogus"

run_to "$script" "@"
need_exit "at" 2
need_err "at" "test-shard: unknown shard @"

run_to "$script" "*"
need_exit "star" 2
need_err "star" "test-shard: unknown shard *"

run_to "$script" "a]"
need_exit "a-bracket" 2
need_err "a-bracket" "test-shard: unknown shard a]"

run_to "$script" "a b"
need_exit "space" 2
need_err "space" "test-shard: unknown shard a b"

STUB_METADATA_FAIL=1 run_to "$script" runner
need_exit "runner metadata" 1
need_err "runner metadata" "test-shard: cargo metadata failed"
ban_err "runner metadata" "not a test target"
ban_err "runner metadata" "nothing to run"

STUB_METADATA_FAIL=1 run_to "$script" rest
need_exit "rest metadata" 1
need_err "rest metadata" "test-shard: cargo metadata failed"
ban_err "rest metadata" "not a test target"
ban_err "rest metadata" "nothing to run"

LJOS_TEST_SHARD_SLOW='   ' run_to "$script" runner
need_exit "blank slow list" 1
need_err "blank slow list" "test-shard: nothing to run"

LJOS_TEST_SHARD_SLOW='   ' run_to "$script" --list runner
need_exit "list blank slow" 0
need_empty_out "list blank slow"

LJOS_TEST_SHARD_SLOW='' run_to "$script" --list runner
need_exit "empty slow list" 0
need_out "empty slow list" "cargo test --locked -p ljos --test release_runner --no-fail-fast"

STUB_ONLY_RUNNER=1 LJOS_TEST_SHARD_SLOW='ljos:release_runner' run_to "$script" rest
need_exit "rest with nothing" 1
need_err "rest with nothing" "test-shard: nothing to run"
ban_err "rest with nothing" "cargo build"

LJOS_TEST_SHARD_SLOW='ljos:not_in_the_stub' run_to "$script" runner
need_exit "runner missing target" 1
need_err "runner missing target" "test-shard: not a test target ljos:not_in_the_stub"
ban_err "runner missing target" "stub cargo: refusing"

LJOS_TEST_SHARD_SLOW='ljos:not_in_the_stub' run_to "$script" rest
need_exit "rest missing target" 1
need_err "rest missing target" "test-shard: not a test target ljos:not_in_the_stub"
ban_err "rest missing target" "stub cargo: refusing"

run_to "$script" --check
need_exit "check" 0

LJOS_TEST_SHARD_SLOW='ljos:not_in_the_stub' run_to "$script" --check
need_exit "check missing target" 1
need_err "check missing target" "test-shard: not a test target ljos:not_in_the_stub"

LJOS_TEST_SHARD_SLOW='ljos:ljos' run_to "$script" --check
need_exit "check immovable" 1
need_err "check immovable" "test-shard: not moved by the slow list ljos:ljos"

mkdir -p "$tmp/tree/scripts"
sed '/^lib|libs|1|/d' "$script" > "$tmp/tree/scripts/test-shard.sh"
chmod 755 "$tmp/tree/scripts/test-shard.sh"
if ! grep -q '^lib|libs|1|' "$script"; then
  echo "test-shard-test: the real script lost the lib row" >&2
  exit 1
fi
if grep -q '^lib|libs|1|' "$tmp/tree/scripts/test-shard.sh"; then
  echo "test-shard-test: sed left the lib row" >&2
  exit 1
fi
run_to "$tmp/tree/scripts/test-shard.sh" --check
need_exit "check without lib row" 1
need_err "check without lib row" "test-shard: missing ljos:ljos"

build_line='cargo build --locked -p ljos --bin ljos'
hud_build_line='cargo build --locked -p ljos-hud --bin ljos-hud'
lib_line='cargo test --locked --workspace --lib --no-fail-fast'
runner_line='cargo test --locked -p ljos --test release_runner --no-fail-fast'
rest_test='cargo test --locked -p ljos --test other_case --no-fail-fast'
rest_doc='cargo test --locked --workspace --doc --no-fail-fast'
all_line='cargo test --workspace --no-fail-fast'

STUB_METADATA_FAIL=1 run_to "$script" --list lib
need_exit "list lib" 0
need_out "list lib" "$build_line" "$lib_line"
ban_err "list lib" "cargo metadata failed"

run_to "$script" lib
need_exit "lib build fails" 1
need_err "lib build fails" "test-shard: ${build_line}"
need_err "lib build fails" "stub cargo: refusing build"
ban_err "lib build fails" "$lib_line"

run_to "$script" --list runner
need_exit "list runner" 0
need_out "list runner" "$runner_line"
ban_out "list runner" "$build_line"
ban_out "list runner" "$hud_build_line"

# The hud_flags test runs the built ljos-hud binary, so rest builds it
# before its first test line.
run_to "$script" --list rest
need_exit "list rest" 0
need_out "list rest" "$hud_build_line" "$rest_test" "$rest_doc"
ban_out "list rest" "$build_line"
hud_at=$(grep -n -F -x -- "$hud_build_line" "$tmp/out" | head -n 1 | cut -d : -f 1)
first_test_at=$(grep -n -- '^cargo test ' "$tmp/out" | head -n 1 | cut -d : -f 1)
if [ -z "$hud_at" ] || [ -z "$first_test_at" ] || [ "$hud_at" -ge "$first_test_at" ]; then
  echo "test-shard-test: list rest: the ljos-hud build is not before the first test line" >&2
  cat "$tmp/out" >&2
  exit 1
fi

run_to "$script" rest
need_exit "rest build fails" 1
need_err "rest build fails" "test-shard: ${hud_build_line}"
need_err "rest build fails" "stub cargo: refusing build"
need_err "rest build fails" "test-shard: ${rest_test}"
hud_at=$(grep -n -F -x -- "test-shard: $hud_build_line" "$tmp/err" | head -n 1 | cut -d : -f 1)
first_test_at=$(grep -n -- '^test-shard: cargo test ' "$tmp/err" | head -n 1 | cut -d : -f 1)
if [ -z "$hud_at" ] || [ -z "$first_test_at" ] || [ "$hud_at" -ge "$first_test_at" ]; then
  echo "test-shard-test: rest: the ljos-hud build did not run before the first test line" >&2
  cat "$tmp/err" >&2
  exit 1
fi

run_to "$script" --list all
need_exit "list all" 0
need_out "list all" "$all_line"
ban_out "list all" "$build_line"
ban_out "list all" "$hud_build_line"

cover_line=$(awk '/name: Shard coverage/ { print NR; exit }' "$ci")
tests_line=$(awk '/name: Workspace tests/ { print NR; exit }' "$ci")
script_line=$(awk '/name: Shard script tests/ { print NR; exit }' "$ci")
if [ -z "$cover_line" ] || [ -z "$tests_line" ] || [ "$cover_line" -ge "$tests_line" ]; then
  echo "test-shard-test: Shard coverage is not before Workspace tests" >&2
  exit 1
fi
if [ -z "$script_line" ] || [ "$script_line" -ge "$cover_line" ]; then
  echo "test-shard-test: Shard script tests is not before Shard coverage" >&2
  exit 1
fi
if ! grep -F -q 'scripts/test-shard.sh --check' "$ci"; then
  echo "test-shard-test: Shard coverage does not run --check" >&2
  exit 1
fi

awk '
  /^  test:$/ { injob = 1; next }
  injob && /^  [^ ]/ { exit }
  injob { print }
' "$ci" > "$tmp/testjob"
if [ ! -s "$tmp/testjob" ]; then
  echo "test-shard-test: test job was not found" >&2
  exit 1
fi
if ! grep -E -q '^ *fail-fast: false( |$)' "$tmp/testjob"; then
  echo "test-shard-test: test job does not set fail-fast false" >&2
  exit 1
fi
if grep -F -q 'fail-fast: true' "$tmp/testjob"; then
  echo "test-shard-test: test job sets fail-fast true" >&2
  exit 1
fi

for rest_step in "MCP tool list size" "Doc samples" "Doc export builds under Sphinx -W"; do
  awk -v name="$rest_step" '
    $0 == "      - name: " name { hit = 1; next }
    hit && /^      - / { exit }
    hit && /^  [^ ]/ { exit }
    hit { print }
  ' "$ci" > "$tmp/step"
  if [ ! -s "$tmp/step" ]; then
    echo "test-shard-test: rest step not found: $rest_step" >&2
    exit 1
  fi
  if ! awk -v needle="matrix.shard == 'rest'" '
    index($0, needle) && /^ *if:/ { found = 1 }
    END { exit found ? 0 : 1 }
  ' "$tmp/step"; then
    echo "test-shard-test: rest step has no rest condition: $rest_step" >&2
    exit 1
  fi
done

if ! grep -E -q '^set -e' "$script"; then
  echo "test-shard-test: test-shard.sh does not enable set -e" >&2
  exit 1
fi

awk '
  /^  cargo-test:$/ { injob = 1; next }
  injob && /^  [^ ]/ { exit }
  injob { print }
' "$ci" > "$tmp/aggregate"
if [ ! -s "$tmp/aggregate" ]; then
  echo "test-shard-test: cargo test job was not found" >&2
  exit 1
fi
if ! grep -F 'needs.test.result' "$tmp/aggregate" | grep -F -q '!= "success"'; then
  echo "test-shard-test: cargo test job does not compare the result with != \"success\"" >&2
  exit 1
fi
if grep -F -q 'skipped' "$tmp/aggregate"; then
  echo "test-shard-test: cargo test job accepts skipped" >&2
  exit 1
fi
if grep -F -q 'failure' "$tmp/aggregate"; then
  echo "test-shard-test: cargo test job accepts failure" >&2
  exit 1
fi
if grep -F -q 'cancelled' "$tmp/aggregate"; then
  echo "test-shard-test: cargo test job accepts cancelled" >&2
  exit 1
fi

mapfile -t table_names < <(grep -E '^[a-z][a-z0-9]*\|' "$script" | cut -d '|' -f 1 | sort -u)
listed=()
table_name=
for table_name in "${table_names[@]}"; do
  if [ "$table_name" = all ]; then
    continue
  fi
  run_to "$script" --list "$table_name"
  if [ "$status" -ne 0 ]; then
    echo "test-shard-test: --list ${table_name} exited ${status}" >&2
    cat "$tmp/err" >&2
    exit 1
  fi
  listed+=("$table_name")
done
mapfile -t matrix_lines < <(grep -E '^[[:space:]]*shard:[[:space:]]*\[' "$ci" || true)
if [ "${#matrix_lines[@]}" -ne 1 ]; then
  echo "test-shard-test: shard matrix count ${#matrix_lines[@]}" >&2
  exit 1
fi
matrix_inner=${matrix_lines[0]#*[}
matrix_inner=${matrix_inner%]*}
matrix_inner=${matrix_inner//,/ }
read -r -a matrix_names <<< "$matrix_inner"
printf '%s\n' "${listed[@]}" | sort > "$tmp/listed"
printf '%s\n' "${matrix_names[@]}" | sort > "$tmp/matrix"
if ! cmp -s "$tmp/listed" "$tmp/matrix"; then
  echo "test-shard-test: matrix shards differ from the list" >&2
  diff -u "$tmp/listed" "$tmp/matrix" >&2 || true
  exit 1
fi

echo "test-shard-test: ok" >&2
