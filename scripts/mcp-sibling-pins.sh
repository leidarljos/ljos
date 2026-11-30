#!/usr/bin/env bash
# Build the pinned vissue, claimdag and deedar the macOS MCP job runs,
# and install them into DEST.
#
#   `scripts/mcp-sibling-pins.sh DEST`
#
# `.github/sibling-pin` names those three. `scripts/sibling-tools.sh` also
# builds packset, phronesis and ljos-policyd, and a missing binary there
# asks for g++, meson, ninja, pkg-config and capnp. The macos-26 arm64
# image lists neither meson nor capnp. This file is only the pin rows,
# and the macOS cache key hashes it with the pin.
#
# A binary already in DEST is kept when `--version` exits 0 and the first
# line is the pin's "name version". Anything else fetches that row and
# builds it with `cargo build --locked`.
#
# With GITHUB_OUTPUT set, the step records rebuilt and whether to save.
# A cache miss saves under the primary key. An exact hit that rebuilt a
# row saves under that key plus `-rebuilt` when the repaired key was absent.
# An existing cache entry stays as it was saved, so the repaired set uses
# the fresh key.

set -euo pipefail

script_path=${BASH_SOURCE[0]:-$0}
root=$(unset CDPATH; cd -- "$(dirname "$script_path")/.." && pwd) || exit 1
pin=$root/.github/sibling-pin

usage() {
  printf '%s\n' "usage: scripts/mcp-sibling-pins.sh DEST"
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
  printf 'mcp-sibling-pins: no pin file at %s\n' "$pin" >&2
  exit 1
fi

# stdout is the first line. A non-zero status fails the check.
# A pipe into `head` can SIGPIPE a tool that writes more.
version_line() {
  local out
  out=$("$1" --version </dev/null) || return 1
  printf '%s' "${out%%$'\n'*}"
}

mkdir -p "$1"
dest=$(unset CDPATH; cd -- "$1" && pwd) || exit 1
export GIT_TERMINAL_PROMPT=0
rebuilt=0
saw_vissue=0
work_root=${RUNNER_TEMP:-${TMPDIR:-/tmp}}

pins=$(awk 'NF && $1 !~ /^#/ { print $1, $2, $3, $4 }' "$pin")
while read -r name repo commit version; do
  [ -n "$name" ] || continue
  case "$name" in
    vissue) pkg=vissue-cli; saw_vissue=1 ;;
    claimdag) pkg=claimdag-cli ;;
    deedar) pkg=deedar-cli ;;
    *)
      printf 'mcp-sibling-pins: no package for %s\n' "$name" >&2
      exit 1
      ;;
  esac
  bin="$dest/$name"
  if [ -x "$bin" ]; then
    if got=$(version_line "$bin") && [ "$got" = "$name $version" ]; then
      continue
    fi
  fi
  rebuilt=1
  src="$work_root/pin-${name}"
  rm -rf "$src"
  git init -q "$src"
  git -C "$src" remote add origin "$repo"
  git -C "$src" fetch --depth 1 origin "$commit"
  git -C "$src" checkout --detach FETCH_HEAD
  test "$(git -C "$src" rev-parse HEAD)" = "$commit"
  cargo build --locked --manifest-path "$src/Cargo.toml" -p "$pkg" --bin "$name"
  install -m 0755 "$src/target/debug/$name" "$bin"
  rm -rf "$src"
  if ! got=$(version_line "$bin"); then
    printf 'mcp-sibling-pins: %s --version failed\n' "$name" >&2
    exit 1
  fi
  if [ "$got" != "$name $version" ]; then
    printf "mcp-sibling-pins: %s printed '%s', pin says '%s'\n" "$name" "$got" "$name $version" >&2
    exit 1
  fi
done <<<"$pins"

if [ "$saw_vissue" -ne 1 ]; then
  printf 'mcp-sibling-pins: no vissue row\n' >&2
  exit 1
fi

word=false
if [ "$rebuilt" -eq 1 ]; then
  word=true
fi

if [ -n "${GITHUB_OUTPUT:-}" ]; then
  hit=${SIBLING_CACHE_HIT:-}
  repaired=${SIBLING_REPAIRED_HIT:-}
  primary=${SIBLING_PRIMARY_KEY:-${SIBLING_CACHE_KEY:-}}
  save=false
  save_key=$primary
  if [ "$hit" != true ]; then
    save=true
  elif [ "$word" = true ] && [ "$repaired" != true ]; then
    save=true
    save_key="${primary}-rebuilt"
  fi
  if [ "$save" = true ] && [ -z "$save_key" ]; then
    printf 'mcp-sibling-pins: save key is empty\n' >&2
    exit 1
  fi
  {
    printf 'rebuilt=%s\n' "$word"
    printf 'save=%s\n' "$save"
    if [ "$save" = true ]; then
      printf 'save-key=%s\n' "$save_key"
    fi
  } >> "$GITHUB_OUTPUT"
fi
