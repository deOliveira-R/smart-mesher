#!/usr/bin/env bash
# Filtered one-thread pass: see onethread.py and tools/ci/onethread.txt.
set -euo pipefail
exec python3 -I "$(dirname "$0")/onethread.py" "$@"
