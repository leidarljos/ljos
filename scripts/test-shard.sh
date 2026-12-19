#!/usr/bin/env bash
# Shard the workspace tests the `test` matrix job runs.
#
#   scripts/test-shard.sh shard
#   scripts/test-shard.sh --list shard
#   scripts/test-shard.sh --check
#
# `lib` runs the unit tests of every library. It builds the `ljos`
# binary first, because one lib test runs it. `runner` runs
# `release_runner`. `rest` runs every other integration test and the
# doc tests. It builds the `ljos-hud` binary first, because the
# `hud_flags` test runs it. `rest` also runs the `ljos`, `ljos-mcp`
# and `longmemeval_s_recall` binaries. No shard runs the `ljos-hud`
# binary as a test target, because it has no tests.
#
# `LJOS_TEST_SHARD_SLOW` is a space- or tab-separated single-line list of
# package:target names (a newline ends the list). Those targets run with
# the slow row of the table below. Every other integration test, every
# binary that has tests, and the doc tests run with the others row. The
# default is `ljos:release_runner`.
# A new slow test is another name in that list.
# An empty or unset `LJOS_TEST_SHARD_SLOW` takes the default
# `ljos:release_runner`.
# A value of spaces, with no names, leaves the `runner` shard with
# nothing to run, so it fails. The way out of a failing `runner` leg
# is to remove that matrix leg.
#
# --list prints the cargo lines for one shard and runs nothing.
# --check exits 1 when a test target is missing from the rows whose
# third column is 1, or when two of those rows run it. It also exits 1
# when the slow list names something that is not a test target.
#
# Rows: name, covers, part, cargo line.
# covers is libs, slow, others, or whole.
# part is 1 when the row is one of the rows --check covers.
# A repeated name adds another command for that shard, in that order.
# The `lib` commands build the `ljos` binary, then run the unit tests.
# Run mode runs that sequence and does not start the next command when
# one command fails. The `rest` row is the `ljos-hud` build. It prints
# before the generated lines, and only when there are some, so a `rest`
# with nothing to run still fails. A failed `rest` command does not
# stop the lines after it.
#
# Generated lines use gen_prefix and gen_suffix. One cargo invocation
# per package so that package's targets build together. Each target is
# still passed as -p package and --test name or --bin name.

set -euo pipefail

: "${LJOS_TEST_SHARD_SLOW:=ljos:release_runner}"

# Generated lines use this prefix and suffix. The libs row is the
# same pair around its workspace selector.
gen_prefix="cargo test --locked"
gen_suffix="--no-fail-fast"

shard_table() {
  cat <<'EOF'
lib|libs|1|cargo build --locked -p ljos --bin ljos
lib|libs|1|cargo test --locked --workspace --lib --no-fail-fast
runner|slow|1|
rest|others|1|cargo build --locked -p ljos-hud --bin ljos-hud
all|whole|0|cargo test --workspace --no-fail-fast
EOF
}

script_path=${BASH_SOURCE[0]:-$0}
root=$(CDPATH='' cd -- "$(dirname "$script_path")/.." && pwd)

usage() {
  printf '%s\n' \
    "usage: scripts/test-shard.sh shard" \
    "       scripts/test-shard.sh --list shard" \
    "       scripts/test-shard.sh --check"
}

die() {
  printf 'test-shard: %s\n' "$1" >&2
  exit 1
}

# kind, package, target. Doc rows are kind doc. A binary row is emitted
# only when that binary's own sources contain a test attribute.
target_py=$(cat <<'PY'
import json
import os
import re
import sys

TEST_RE = re.compile(
    r"#\s*\[\s*(?:[\w:]+::)*test\b|#\s*\[\s*cfg\s*\(\s*test\s*\)"
)
MOD_RE = re.compile(
    r"(?m)^[ \t]*(?:pub(?:\([^)]*\))?[ \t]+)?mod[ \t]+([A-Za-z_][A-Za-z0-9_]*)[ \t]*;"
)
PATH_MOD_RE = re.compile(
    r"(?s)#\s*\[\s*path\s*=\s*\"([^\"]+)\"\s*\]\s*"
    r"(?:pub(?:\([^)]*\))?\s+)?mod\s+([A-Za-z_][A-Za-z0-9_]*)\s*;"
)


def bin_has_tests(src_path):
    seen = set()

    def walk(path, depth):
        if depth > 40 or len(seen) > 200:
            return False
        path = os.path.normpath(path)
        if path in seen or not os.path.isfile(path):
            return False
        seen.add(path)
        try:
            with open(path, encoding="utf-8", errors="replace") as handle:
                text = handle.read()
        except OSError:
            return False
        if TEST_RE.search(text):
            return True
        directory = os.path.dirname(path)
        named = set()
        for match in PATH_MOD_RE.finditer(text):
            named.add(match.group(2))
            child = os.path.normpath(os.path.join(directory, match.group(1)))
            if walk(child, depth + 1):
                return True
        for match in MOD_RE.finditer(text):
            name = match.group(1)
            if name in named:
                continue
            file_rs = os.path.join(directory, name + ".rs")
            file_mod = os.path.join(directory, name, "mod.rs")
            if os.path.isfile(file_rs):
                child = file_rs
            elif os.path.isfile(file_mod):
                child = file_mod
            else:
                continue
            if walk(child, depth + 1):
                return True
        return False

    return walk(src_path, 0)


data = json.load(sys.stdin)
members = set(data["workspace_members"])
rows = []
for pkg in data["packages"]:
    if pkg["id"] not in members:
        continue
    pname = pkg["name"]
    for target in pkg["targets"]:
        kinds = set(target["kind"])
        tname = target["name"]
        tested = bool(target.get("test"))
        docs = bool(target.get("doctest"))
        if "test" in kinds:
            rows.append(("test", pname, tname))
        elif "bin" in kinds and tested and bin_has_tests(target["src_path"]):
            rows.append(("bin", pname, tname))
        elif kinds & {"lib", "rlib", "proc-macro"} and tested:
            rows.append(("library", pname, tname))
        if docs and (kinds & {"lib", "rlib", "proc-macro", "bin"}):
            rows.append(("doc", pname, tname))

rows.sort(key=lambda row: (row[1], row[0], row[2]))
for kind, pname, tname in rows:
    sys.stdout.write(f"{kind}\t{pname}\t{tname}\n")
PY
)

shard_names=()
declare -A covers_of=()
declare -A part_of=()
declare -A line_of=()

load_table() {
  local name covers part line row already
  shard_names=()
  while IFS='|' read -r name covers part line; do
    [ -n "$name" ] || continue
    case "$name" in
      \#*) continue ;;
    esac
    already=
    for row in ${shard_names[@]+"${shard_names[@]}"}; do
      if [ "$row" = "$name" ]; then
        already=1
        break
      fi
    done
    if [ -n "$already" ]; then
      if [ "${covers_of[$name]}" != "$covers" ] || [ "${part_of[$name]}" != "$part" ]; then
        die "table row ${name} disagrees with itself"
      fi
      line_of[$name]="${line_of[$name]}"$'\n'"${line}"
      continue
    fi
    shard_names+=("$name")
    covers_of[$name]=$covers
    part_of[$name]=$part
    line_of[$name]=$line
  done < <(shard_table)
}

# True when `name` is one of the shard names. Compare strings so an
# empty name, `@`, `*` or `a]` never becomes an array subscript.
known_shard() {
  local name=$1
  local row
  for row in "${shard_names[@]}"; do
    if [ "$row" = "$name" ]; then
      return 0
    fi
  done
  return 1
}

target_rows=()
targets_loaded=

load_targets() {
  local json rows_text
  if [ -n "$targets_loaded" ]; then
    return 0
  fi
  cd "$root"
  if ! json=$(cargo metadata --no-deps --format-version 1); then
    printf 'test-shard: cargo metadata failed\n' >&2
    return 1
  fi
  if ! rows_text=$(printf '%s\n' "$json" | PYTHONDONTWRITEBYTECODE=1 python3 -c "$target_py"); then
    printf 'test-shard: could not read cargo metadata\n' >&2
    return 1
  fi
  target_rows=()
  if [ -n "$rows_text" ]; then
    mapfile -t target_rows <<< "$rows_text"
  fi
  targets_loaded=1
}

lib_ids=()
doc_ids=()
every_id=()
slow_ids=()
other_move_ids=()
unknown_ids=()
immovable_ids=()
declare -A id_kind=()
classified=

classify() {
  local kind pkg target id item slow_pkg slow_tgt
  local -A slow_wanted=()
  local -A seen_item=()
  if [ -n "$classified" ]; then
    return 0
  fi
  # `load_targets` writes its line and returns 1. Exit so `runner` and
  # `rest` fail instead of treating that failure as an empty list.
  # A command substitution turns `errexit` off, and `||` still sees it.
  load_targets || exit 1
  lib_ids=()
  doc_ids=()
  every_id=()
  slow_ids=()
  other_move_ids=()
  unknown_ids=()
  immovable_ids=()
  id_kind=()
  if [ "${#target_rows[@]}" -gt 0 ]; then
    for id in "${target_rows[@]}"; do
      [ -n "$id" ] || continue
      IFS=$'\t' read -r kind pkg target <<< "$id"
      if [ "$kind" = doc ]; then
        id="${pkg}:${target}:doc"
      else
        id="${pkg}:${target}"
      fi
      if [ -n "${id_kind[$id]:-}" ]; then
        die "duplicate target ${id}"
      fi
      id_kind[$id]=$kind
      every_id+=("$id")
      case "$kind" in
        library) lib_ids+=("$id") ;;
        doc) doc_ids+=("$id") ;;
      esac
    done
  fi
  read -r -a slow_items <<< "${LJOS_TEST_SHARD_SLOW}" || true
  if [ "${#slow_items[@]}" -gt 0 ]; then
    for item in "${slow_items[@]}"; do
      case "$item" in
        *:*) ;;
        *)
          die "${item} is not package:target"
          ;;
      esac
      slow_pkg=${item%%:*}
      slow_tgt=${item#*:}
      if [ -z "$slow_pkg" ] || [ -z "$slow_tgt" ]; then
        die "${item} is not package:target"
      fi
      if [ -n "${seen_item[$item]:-}" ]; then
        continue
      fi
      seen_item[$item]=1
      slow_wanted[$item]=1
      case "${id_kind[$item]:-}" in
        bin|test) slow_ids+=("$item") ;;
        library|doc) immovable_ids+=("$item") ;;
        *) unknown_ids+=("$item") ;;
      esac
    done
  fi
  if [ "${#target_rows[@]}" -gt 0 ]; then
    for id in "${target_rows[@]}"; do
      [ -n "$id" ] || continue
      IFS=$'\t' read -r kind pkg target <<< "$id"
      case "$kind" in
        bin|test) ;;
        *) continue ;;
      esac
      id="${pkg}:${target}"
      if [ -z "${slow_wanted[$id]:-}" ]; then
        other_move_ids+=("$id")
      fi
    done
  fi
  classified=1
}

# Print cargo lines for bins and integration tests in want_ids.
emit_moves() {
  local -A want=()
  local id kind pkg target
  local cur_key="" cur_kind="" cur_pkg=""
  local -a names=()
  local flag line n
  for id in "$@"; do
    want[$id]=1
  done
  flush_group() {
    if [ -z "$cur_pkg" ]; then
      return 0
    fi
    if [ "$cur_kind" = bin ]; then
      flag=--bin
    else
      flag=--test
    fi
    line="${gen_prefix} -p ${cur_pkg}"
    for n in "${names[@]}"; do
      line="${line} ${flag} ${n}"
    done
    printf '%s %s\n' "$line" "$gen_suffix"
  }
  if [ "${#target_rows[@]}" -gt 0 ]; then
    while IFS=$'\t' read -r kind pkg target; do
      [ -n "${kind:-}" ] || continue
      id="${pkg}:${target}"
      if [ -z "${want[$id]:-}" ]; then
        continue
      fi
      if [ "${pkg} ${kind}" != "$cur_key" ]; then
        flush_group
        cur_key="${pkg} ${kind}"
        cur_kind=$kind
        cur_pkg=$pkg
        names=("$target")
      else
        names+=("$target")
      fi
    done < <(printf '%s\n' "${target_rows[@]}")
  fi
  flush_group
}

commands_for() {
  local shard=$1
  local covers=${covers_of[$shard]}
  local body
  case "$covers" in
    libs|whole)
      printf '%s\n' "${line_of[$shard]}"
      ;;
    slow)
      classify
      report_bad_slow || exit 1
      if [ "${#slow_ids[@]}" -gt 0 ]; then
        emit_moves "${slow_ids[@]}"
      fi
      ;;
    others)
      classify
      report_bad_slow || exit 1
      body=
      if [ "${#other_move_ids[@]}" -gt 0 ]; then
        body=$(emit_moves "${other_move_ids[@]}")
      fi
      if [ "${#doc_ids[@]}" -gt 0 ]; then
        body+=${body:+$'\n'}$(printf '%s --workspace --doc %s' "$gen_prefix" "$gen_suffix")
      fi
      if [ -n "$body" ]; then
        printf '%s\n%s\n' "${line_of[$shard]}" "$body"
      fi
      ;;
    *)
      die "table row ${shard} has covers ${covers}"
      ;;
  esac
}

print_sorted() {
  local label=$1
  shift
  local id
  local -a sorted=()
  if [ "$#" -eq 0 ]; then
    return 0
  fi
  mapfile -t sorted < <(printf '%s\n' "$@" | sort)
  for id in "${sorted[@]}"; do
    printf 'test-shard: %s %s\n' "$label" "$id" >&2
  done
}

# Slow-list names that are not a movable test target. The lines match
# what `--check` prints. Return 1 when any remain.
report_bad_slow() {
  local status=0
  if [ "${#unknown_ids[@]}" -gt 0 ]; then
    print_sorted "not a test target" "${unknown_ids[@]}"
    status=1
  fi
  if [ "${#immovable_ids[@]}" -gt 0 ]; then
    print_sorted "not moved by the slow list" "${immovable_ids[@]}"
    status=1
  fi
  return "$status"
}

check_cover() {
  local shard id n status=0
  local -A cover_n=()
  local -a missing=() doubled=()
  classify
  for shard in "${shard_names[@]}"; do
    [ "${part_of[$shard]}" = 1 ] || continue
    case "${covers_of[$shard]}" in
      libs)
        for id in ${lib_ids[@]+"${lib_ids[@]}"}; do
          cover_n[$id]=$((${cover_n[$id]:-0} + 1))
        done
        ;;
      slow)
        for id in ${slow_ids[@]+"${slow_ids[@]}"}; do
          cover_n[$id]=$((${cover_n[$id]:-0} + 1))
        done
        ;;
      others)
        for id in ${other_move_ids[@]+"${other_move_ids[@]}"}; do
          cover_n[$id]=$((${cover_n[$id]:-0} + 1))
        done
        for id in ${doc_ids[@]+"${doc_ids[@]}"}; do
          cover_n[$id]=$((${cover_n[$id]:-0} + 1))
        done
        ;;
      *)
        die "table row ${shard} has covers ${covers_of[$shard]}"
        ;;
    esac
  done
  if [ "${#every_id[@]}" -gt 0 ]; then
    for id in "${every_id[@]}"; do
      n=${cover_n[$id]:-0}
      if [ "$n" -eq 0 ]; then
        missing+=("$id")
      elif [ "$n" -gt 1 ]; then
        doubled+=("$id")
      fi
    done
  fi
  if [ "${#missing[@]}" -gt 0 ]; then
    print_sorted missing "${missing[@]}"
    status=1
  fi
  if [ "${#doubled[@]}" -gt 0 ]; then
    print_sorted doubled "${doubled[@]}"
    status=1
  fi
  if ! report_bad_slow; then
    status=1
  fi
  if [ "$status" -ne 0 ]; then
    exit 1
  fi
}

# `halt` is 1 when a failed command ends the shard. Otherwise a later
# command still runs, and the function returns 1 after the list.
run_lines() {
  local halt=${1:-0}
  local line status=0
  local -a argv=()
  while IFS= read -r line || [ -n "$line" ]; do
    [ -n "$line" ] || continue
    printf 'test-shard: %s\n' "$line" >&2
    argv=()
    read -r -a argv <<< "$line" || true
    if [ "${#argv[@]}" -eq 0 ]; then
      continue
    fi
    if ! "${argv[@]}"; then
      if [ "$halt" -eq 1 ]; then
        return 1
      fi
      status=1
    fi
  done
  return "$status"
}

main() {
  local mode=run
  local shard lines
  case "${1:-}" in
    -h|--help)
      usage
      exit 0
      ;;
    --check)
      mode=check
      shift
      ;;
    --list)
      mode=list
      shift
      ;;
  esac
  load_table
  cd "$root"
  if [ "$mode" = check ]; then
    if [ "$#" -ne 0 ]; then
      usage >&2
      exit 2
    fi
    check_cover
    exit 0
  fi
  if [ "$#" -ne 1 ]; then
    usage >&2
    exit 2
  fi
  shard=$1
  if [ -z "$shard" ]; then
    usage >&2
    exit 2
  fi
  if ! known_shard "$shard"; then
    printf 'test-shard: unknown shard %s\n' "$shard" >&2
    exit 2
  fi
  if ! lines=$(commands_for "$shard"); then
    exit 1
  fi
  if [ "$mode" = list ]; then
    if [ -n "$lines" ]; then
      printf '%s\n' "$lines"
    fi
    exit 0
  fi
  # Run mode fails when the shard printed no command. `--list` returned above.
  if [ -z "$lines" ]; then
    die "nothing to run"
  fi
  # `libs` is the build, then the unit tests. A failed build stops there.
  if [ "${covers_of[$shard]}" = libs ]; then
    printf '%s\n' "$lines" | run_lines 1
  else
    printf '%s\n' "$lines" | run_lines
  fi
}

main "$@"
