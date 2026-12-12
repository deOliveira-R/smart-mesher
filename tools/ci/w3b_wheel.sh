#!/usr/bin/env bash
# Build the smartmesh wheel once and print the venv python on stdout (empty when maturin cannot
# be installed here). sm-cli's milestone_w3b, w3c_pin, w4_pin, w4_poly and w5_transport tests each
# run tools/w3b_python.sh (maturin build into one shared target dir) when W3B_PYTHON is unset, and
# run concurrently: a race on target/maturin. With W3B_PYTHON exported from this script's output
# none of them builds. Usage: tools/ci/w3b_wheel.sh [venv-dir] (default target/ci-w3b-venv);
# the printed python path is absolute.
set -euo pipefail
cd "$(dirname "$0")/../.."
VENV="${1:-target/ci-w3b-venv}"
case "$VENV" in /*) ;; *) VENV="$PWD/$VENV" ;; esac
mkdir -p "$(dirname "$VENV")"
rc=0
out=$(bash tools/w3b_python.sh "$VENV") || rc=$?
case "$rc" in
    0) printf '%s\n' "$out" | tail -n 1 ;;
    3) echo "w3b_wheel.sh: no maturin; the milestones skip their Python row" >&2 ;;
    *) exit "$rc" ;;
esac
