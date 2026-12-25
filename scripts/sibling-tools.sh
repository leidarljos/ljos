#!/usr/bin/env bash
# Build the pinned sibling tools the cargo test job runs, and install them
# into DEST.
#
#   scripts/sibling-tools.sh DEST
#
# Source it to build or reuse the pins and put that directory on PATH:
#
#   source scripts/sibling-tools.sh [DEST]
#
# With no DEST, the directory is $LJOS_SIBLING_DEST, else
# $XDG_CACHE_HOME/ljos/sibling-bin, else ~/.cache/ljos/sibling-bin.
# Running the file still takes DEST and installs there.
#
# .github/sibling-pin names vissue, claimdag and deedar. packset, phronesis,
# ljos-policyd and ljos-consensus are pinned below. Those four are not rows
# of the pin file: the tests parse that file as exactly vissue, claimdag and
# deedar, and these four are not built the same way. CI and a local run both
# call this script, so the commits live in one place.
#
# Each tool's first --version line has to be the whole pin. A substring
# such as 0.20 also matches 0.20.1. ljos-policyd is asked with `version`,
# and that line has to be the phronesis build, not the host table.
#
# Needs, when a binary is missing or wrong: git, cargo, rustc, gcc, g++,
# meson, ninja, pkg-config and capnp. age is not built here.
# A DEST that already holds every binary at its pin is checked and left
# as it is, so a restored CI cache does not compile again.

# The file's own path. $0 is bash when this file is sourced, and the pin
# would be read from //.github/sibling-pin.
script_path=${BASH_SOURCE[0]:-$0}

# Sourced: install or reuse the pins, then put that directory on PATH.
# A failing install returns. It does not exit the shell that sourced this.
if [ -n "${BASH_SOURCE[0]:-}" ] && [ "${BASH_SOURCE[0]}" != "$0" ]; then
  if [ "${1:-}" = "-h" ] || [ "${1:-}" = "--help" ]; then
    printf '%s\n' "usage: source scripts/sibling-tools.sh [DEST]"
    return 0
  fi
  dest=${1:-${LJOS_SIBLING_DEST:-${XDG_CACHE_HOME:-$HOME/.cache}/ljos/sibling-bin}}
  mkdir -p "$dest" || return $?
  dest=$(CDPATH= cd -- "$dest" && pwd) || return $?
  # `if ! cmd` makes `$?` the status of the negation, which is 0 when
  # the installer failed. Keep the installer's status, including under
  # `set -e`, and leave PATH unchanged until the install succeeds.
  # Do not store that status in a variable: the sourcing shell would
  # keep the name.
  if "$script_path" "$dest"; then :; else return $?; fi
  case ":${PATH}:" in
    *":${dest}:"*) ;;
    *) PATH="${dest}:${PATH}" ;;
  esac
  export PATH
  return 0
fi

set -euo pipefail

root=$(CDPATH= cd -- "$(dirname "$script_path")/.." && pwd)
pin=$root/.github/sibling-pin

# install.sh installs the latest release of these three when nobody passes
# --pin. Each commit is that of a release tag. A tag can move, so the commit
# is the pin.
packset_repo=https://github.com/leidarljos/packset.git
packset_sha=4b10cd6279fd24f873545cc005bc9ffb7af4f5dd
# workspace.package.version at that commit.
packset_version=0.20.1
# packset's build.rs stamps `git rev-parse --short=8 HEAD` into
# `NAME --version` on a clean tree. PACKSET_COMMIT sets that stamp, so a
# dirty tree does not append `+`.
packset_stamp=4b10cd62

# meson configures phronesis and installs it into a prefix, which the
# ljos-policyd build gets as PHRONESIS_DIR. This is v0.4.0.
phronesis_repo=https://github.com/leidarljos/phronesis.git
phronesis_sha=7d308e2d4019e0f5b083ab3d2ff7f09dc3886553

# Linked to phronesis, `ljos-policyd version` prints
# `ljos-policyd VERSION (phronesis)`.
policyd_repo=https://github.com/leidarljos/ljos-policyd.git
policyd_sha=b2290e8c41acfb78d631feaf24a11b05f6f752e4
policyd_version=0.10.1

consensus_repo=https://github.com/leidarljos/consensus.git
consensus_sha=1f57d1314a6835f9f618241674d4a91d55e86762
consensus_version=0.12.0

usage() {
  printf '%s\n' "usage: scripts/sibling-tools.sh DEST"
}

# stdout is the first line. A pipe into head can SIGPIPE a tool that
# writes more, and pipefail would then fail a good pin.
tool_line() {
  local out
  out=$("$@") || return 1
  printf '%s' "${out%%$'\n'*}"
}

matches() {
  local bin=$1 want=$2
  shift 2
  local got
  [ -x "$bin" ] || return 1
  got=$(tool_line "$bin" "$@") || return 1
  [ "$got" = "$want" ]
}

expect_line() {
  local what=$1 bin=$2 want=$3
  shift 3
  local got
  if [ ! -x "$bin" ]; then
    printf 'sibling-tools: %s: %s is not executable\n' "$what" "$bin" >&2
    return 1
  fi
  if ! got=$(tool_line "$bin" "$@"); then
    printf 'sibling-tools: %s failed\n' "$what" >&2
    return 1
  fi
  if [ "$got" != "$want" ]; then
    printf "sibling-tools: %s printed '%s', pin says '%s'\n" "$what" "$got" "$want" >&2
    return 1
  fi
  printf '%s\n' "$got"
}

parse_pins() {
  names=()
  repos=()
  commits=()
  versions=()
  local line_no=0 line trim name repo commit version extra
  while IFS= read -r line || [ -n "$line" ]; do
    line_no=$((line_no + 1))
    trim=${line#"${line%%[![:space:]]*}"}
    trim=${trim%"${trim##*[![:space:]]}"}
    case "$trim" in
      '' | \#*) continue ;;
    esac
    extra=
    # Four fields. The version in this file has no spaces.
    read -r name repo commit version extra <<<"$trim"
    if [ -n "$extra" ] || [ -z "${version:-}" ]; then
      printf 'sibling-pin:%s: want name repository commit version\n' "$line_no" >&2
      exit 1
    fi
    case "$repo" in
      https://github.com/leidarljos/*.git) ;;
      *)
        printf 'sibling-pin:%s: %s repository is not a leidarljos git url\n' "$line_no" "$name" >&2
        exit 1
        ;;
    esac
    # git names these objects with SHA-1: 40 hexadecimal digits.
    if [[ ! $commit =~ ^[0-9a-f]{40}$ ]]; then
      printf 'sibling-pin:%s: %s commit is not a full SHA-1\n' "$line_no" "$name" >&2
      exit 1
    fi
    case "$name" in
      vissue | claimdag | deedar) ;;
      *)
        printf 'sibling-pin:%s: no package for %s\n' "$line_no" "$name" >&2
        exit 1
        ;;
    esac
    names+=("$name")
    repos+=("$repo")
    commits+=("$commit")
    versions+=("$version")
  done <"$pin"
}

already() {
  local i
  for i in "${!names[@]}"; do
    matches "$dest/${names[$i]}" "${names[$i]} ${versions[$i]}" --version || return 1
  done
  matches "$dest/packset" "packset ${packset_version} (${packset_stamp})" --version || return 1
  matches "$dest/packsetd" "packsetd ${packset_version} (${packset_stamp})" --version || return 1
  matches "$dest/ljos-policyd" "ljos-policyd ${policyd_version} (phronesis)" version || return 1
  matches "$dest/ljos-consensus" "ljos-consensus ${consensus_version}" --version || return 1
}

verify() {
  local i ok=0
  for i in "${!names[@]}"; do
    expect_line "${names[$i]} --version" "$dest/${names[$i]}" "${names[$i]} ${versions[$i]}" --version || ok=1
  done
  expect_line "packset --version" "$dest/packset" "packset ${packset_version} (${packset_stamp})" --version || ok=1
  expect_line "packsetd --version" "$dest/packsetd" "packsetd ${packset_version} (${packset_stamp})" --version || ok=1
  expect_line "ljos-policyd version" "$dest/ljos-policyd" "ljos-policyd ${policyd_version} (phronesis)" version || ok=1
  expect_line "ljos-consensus --version" "$dest/ljos-consensus" "ljos-consensus ${consensus_version}" --version || ok=1
  return "$ok"
}

need() {
  command -v "$1" >/dev/null 2>&1 || {
    printf 'sibling-tools: need %s on PATH (%s)\n' "$1" "$2" >&2
    exit 1
  }
}

require_tools() {
  need git "to fetch the pinned commits"
  need cargo "to build the Rust tools"
  need rustc "to build the Rust tools"
  need gcc "the g++ package installs it; phronesis is C"
  need g++ "package g++; phronesis's c-capnproto wrap is C++"
  need meson "package meson"
  need ninja "package ninja-build"
  need pkg-config "package pkg-config"
  need capnp "package capnproto"
}

fetch_commit() {
  local dir=$1 repo=$2 commit=$3
  rm -rf "$dir"
  git init -q "$dir"
  git -C "$dir" remote add origin "$repo"
  git -C "$dir" fetch --depth 1 origin "$commit"
  git -C "$dir" checkout --detach FETCH_HEAD
  test "$(git -C "$dir" rev-parse HEAD)" = "$commit"
}

build_siblings() {
  local i dir pkg
  for i in "${!names[@]}"; do
    case "${names[$i]}" in
      vissue) pkg=vissue-cli ;;
      claimdag) pkg=claimdag-cli ;;
      deedar) pkg=deedar-cli ;;
    esac
    dir=$work/src-${names[$i]}
    printf 'sibling-tools: building %s %s\n' "${names[$i]}" "${commits[$i]}"
    fetch_commit "$dir" "${repos[$i]}" "${commits[$i]}"
    cargo build --locked --manifest-path "$dir/Cargo.toml" -p "$pkg" --bin "${names[$i]}"
    install -m 0755 "$dir/target/debug/${names[$i]}" "$dest/${names[$i]}"
  done
}

build_packset() {
  local dir=$work/packset
  printf 'sibling-tools: building packset %s\n' "$packset_sha"
  fetch_commit "$dir" "$packset_repo" "$packset_sha"
  PACKSET_COMMIT=$packset_stamp \
    cargo build --locked --manifest-path "$dir/Cargo.toml" -p packset --bin packset --bin packsetd
  install -m 0755 "$dir/target/debug/packset" "$dest/packset"
  install -m 0755 "$dir/target/debug/packsetd" "$dest/packsetd"
}

build_policyd() {
  local phr=$work/phronesis pol=$work/ljos-policyd prefix=$work/phronesis-prefix
  printf 'sibling-tools: building phronesis %s\n' "$phronesis_sha"
  fetch_commit "$phr" "$phronesis_repo" "$phronesis_sha"
  # meson and the policyd C shim follow CC and CXX. The g++ package is
  # the compiler this script asks for. `c++` on PATH may be another one.
  (
    cd "$phr"
    CC=gcc CXX=g++ meson setup build --prefix="$prefix" -Dtests=disabled
    meson compile -C build
    meson install -C build
  )
  printf 'sibling-tools: building ljos-policyd %s\n' "$policyd_sha"
  fetch_commit "$pol" "$policyd_repo" "$policyd_sha"
  CC=gcc CXX=g++ PHRONESIS_DIR=$prefix \
    cargo build --locked --release --manifest-path "$pol/Cargo.toml"
  install -m 0755 "$pol/target/release/ljos-policyd" "$dest/ljos-policyd"
}

build_consensus() {
  local dir=$work/consensus
  printf 'sibling-tools: building ljos-consensus %s\n' "$consensus_sha"
  fetch_commit "$dir" "$consensus_repo" "$consensus_sha"
  cargo build --locked --manifest-path "$dir/Cargo.toml" --bin ljos-consensus
  install -m 0755 "$dir/target/debug/ljos-consensus" "$dest/ljos-consensus"
}

if [ "${1:-}" = "-h" ] || [ "${1:-}" = "--help" ]; then
  usage
  exit 0
fi
if [ "$#" -ne 1 ] || [ -z "$1" ]; then
  usage >&2
  exit 2
fi
if [ ! -f "$pin" ]; then
  printf 'sibling-tools: no pin file at %s\n' "$pin" >&2
  exit 1
fi

mkdir -p "$1"
dest=$(CDPATH= cd -- "$1" && pwd)
export GIT_TERMINAL_PROMPT=0
parse_pins

if already; then
  verify
  exit 0
fi

require_tools
printf 'sibling-tools: building into %s\n' "$dest"
work=$(mktemp -d "${TMPDIR:-/tmp}/sibling-tools.XXXXXX")
trap 'rm -rf "$work"' EXIT
build_siblings
build_packset
build_policyd
build_consensus
verify
