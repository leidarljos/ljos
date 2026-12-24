#!/bin/sh
# Cargo reads the formatter's exit code. A signal leaves it without a
# code. Wait in the shell so a signal becomes a failing numeric status.
rustfmt "$@" || {
    status=$?
    if [ "$status" -gt 128 ]; then
        printf 'rustfmt stopped on signal %s\n' "$((status - 128))" >&2
    fi
    exit "$status"
}
