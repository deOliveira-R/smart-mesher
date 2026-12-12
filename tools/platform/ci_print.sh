#!/usr/bin/env bash
# Print the recomputed platform identity hashes (W5 OR-c: information, never a gate).
# Runs tools/platform/hashes.sh --extras, prints the lines of the keys pinned in expected.txt
# (`script|key|value`, expected.txt format, sorted), the extras (platform line, flat_golden
# tuples, smrt-bench lines) and a diff against the untagged lines of expected.txt, between
# ::group::platform-hashes markers. Always exits 0 so a Linux row that differs shows up in the
# log without failing the run; the asserts in crates/sm-cli/tests/it/platform_pins.rs gate.
#
# The milestone scripts run through a RELEASE smesh (the debug build needs about 26 of 30 minutes
# for w4_regions and the two round-pin scripts). Measured on a 10-core macOS arm64: 3m28s warm, 5m30s from an empty target.
# The identity hashes do not depend on the profile (checked 108/108 against expected.txt on macOS).
# SMESH_BIN set by the caller overrides the release build.
#
#   tools/platform/ci_print.sh [OUT_DIR]     (env as hashes.sh; OUT_DIR default: target/platform-print)
set -uo pipefail
cd "$(dirname "$0")/../.."
dir="${1:-${CARGO_TARGET_DIR:-$PWD/target}/platform-print}"
mkdir -p "$dir"
if [ -z "${SMESH_BIN:-}" ]; then
  if ! cargo build --release -p sm-cli --locked; then
    echo "ci_print: release build of sm-cli failed; nothing to compare (information only)"
    exit 0
  fi
  export SMESH_BIN="${CARGO_TARGET_DIR:-$PWD/target}/release/smesh"
  export SMESH_SKIP_BUILD=1 # hashes.sh would build the unused debug smesh
fi
all="$dir/all.txt"
echo "::group::platform-hashes"
partial=0
if ! tools/platform/hashes.sh "$all" --extras; then
  if [ ! -s "$all" ]; then
    echo "ci_print: hashes.sh failed; nothing to compare (information only)"
    echo "::endgroup::"
    exit 0
  fi
  partial=1
  echo "ci_print: hashes.sh failed; printing the partial table (extras skipped)"
  echo "--- error keys ---"
  grep -E '^[^|]*\|error\.' "$all" || true
fi
# Keys of the data lines of expected.txt (tagged `[os-arch]` lines are other platforms' values).
grep -vE '^(#|\[|$)' tools/platform/expected.txt | LC_ALL=C sort > "$dir/expected.data"
awk -F'|' 'NR==FNR { k[$1 "|" $2] = 1; next } (($1 "|" $2) in k)' \
  "$dir/expected.data" "$all" | LC_ALL=C sort > "$dir/pinned.txt"
echo "--- recomputed pinned lines ($(wc -l < "$dir/pinned.txt") of $(wc -l < "$dir/expected.data") expected) ---"
cat "$dir/pinned.txt"
if [ "$partial" = 0 ]; then
  echo "--- extras (platform, flat_golden, smrt-bench) ---"
  cat "$all.extras"
fi
echo "--- diff expected.txt (<) vs recomputed (>) ---"
if diff "$dir/expected.data" "$dir/pinned.txt"; then echo "no difference"; fi
echo "::endgroup::"
exit 0
