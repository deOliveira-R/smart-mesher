#!/usr/bin/env bash
# Hash census (docs/design/w4/plan.md section 3.3 and 7): measures, at the checked-out commit, the
# values of the hash population that no gate test asserts (docs/design/w6/pins.md section 4 lists the
# rows that were dropped and why) and prints one sorted line per value,
#   <group>|<key>|<os-arch or any>|<value>
# after a `#` header (commit, uname -sm, rustc -V). No date: two runs are byte-identical.
#
#   tools/census/census.sh                     > census.txt
#   tools/census/census.sh --compare docs/design/w6/census-base.txt
#                                              prints keys that differ or are on one side only; exit 1 if any
#   tools/bless.sh census                      re-measures and rewrites the base
#
# Options: --no-linux      accepted and ignored: no Linux rows are collected (every Linux value is
#                          asserted by a test of the GitHub gate)
# Env:     CENSUS_PROFILE  release (default) or debug: the cargo profile of the binaries run (the
#                          rows are equal in both, pins.md section 3)
#          CARGO_TARGET_DIR (honoured), RAYON_NUM_THREADS (passed through; output must not depend on it)
# Values come from running code (the CLI on committed scripts, smrt-bench, a small probe crate in
# tools/census/probe for values no test prints) and from sha256 of committed files.
# Wall times: docs/design/w6/pins.md section 3.
set -euo pipefail
cd "$(dirname "$0")/../.."
root="$PWD"
here="$root/tools/census"

compare=""
while [ $# -gt 0 ]; do
  case "$1" in
    --compare) compare="${2:?--compare needs a file}"; shift 2 ;;
    --no-linux) shift ;;
    -h | --help) sed -n '2,17p' "$here/census.sh"; exit 0 ;;
    *) echo "census.sh: unknown argument $1" >&2; exit 2 ;;
  esac
done
if [ -n "$compare" ]; then
  [ -f "$compare" ] || { echo "census.sh: no such file $compare" >&2; exit 2; }
  compare="$(cd "$(dirname "$compare")" && pwd)/$(basename "$compare")"
fi

tmp="$(mktemp -d "${TMPDIR:-/tmp}/census.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT
census() { python3 -I "$here/census.py" "$@"; }

tgt="${CARGO_TARGET_DIR:-$root/target}"
profile="${CENSUS_PROFILE:-release}"
case "$profile" in
  release) pflag=(--release) ;;
  debug) pflag=() ;;
  *) echo "census.sh: CENSUS_PROFILE must be release or debug" >&2; exit 2 ;;
esac
smesh="$tgt/$profile/smesh"

cargo build ${pflag[@]+"${pflag[@]}"} -p sm-cli -p sm-rt-bench --bin smesh --bin smrt-bench --locked >&2

# The conformance scripts the W3a milestone emits (their sha256 is a row; the identity hashes of
# what they build are expected.txt, asserted by platform_pins).
emit="$tmp/w3a-emit"
MILESTONE_W3A_EMIT="$emit" cargo test -p sm-cli --locked --test it milestone_w3a::emit_conformance_scripts > /dev/null
: > "$tmp/rows"

# w3c_pin enclosed/leftout/warped scripts, mesh.auto_tet entities
census w3c "$smesh" "$root" >> "$tmp/rows"

# p0_rows: the rows no test asserts
census p0 "$smesh" >> "$tmp/rows"

# rtbench: every file hash of the full scale (tiny and reduced are asserted by sm-rt-bench)
"$tgt/$profile/smrt-bench" gen --scale full --print > "$tmp/rtb.txt"
census rtbench "$tmp/rtb.txt" >> "$tmp/rows"

# export formats and format goldens
census export "$smesh" "$root" >> "$tmp/rows"

# probe: poly counts and acc7 hashes, DAGMC export reports, sm-csgio content hashes
osarch="$(uname -s | sed 's/Darwin/macos/; s/Linux/linux/')-$(uname -m | sed 's/arm64/aarch64/')"
# The probe is its own workspace; its lock is the workspace lock (same versions), never committed.
cp "$root/Cargo.lock" "$here/probe/Cargo.lock"
CARGO_TARGET_DIR="$tgt/census-probe" cargo build ${pflag[@]+"${pflag[@]}"} --quiet --manifest-path "$here/probe/Cargo.toml" >&2
# content_hash.<fixture> rows are pinned by sm-csgio content_hashes_of_the_existing_fixtures_are_pinned
# (macOS arm64); only outer_structured, which that test skips, stays.
"$tgt/census-probe/$profile/census-probe" "$osarch" "$root/crates/sm-csgio/tests/fixtures/openmc" \
  | awk -F'|' '$1 == "csgio" && $2 ~ /^content_hash\./ && $2 != "content_hash.outer_structured" { next } { print }' >> "$tmp/rows"

# committed files: conformance fixtures, csgio oracles, goldens
census files "$root" "$emit" >> "$tmp/rows"

{
  echo "# smart-mesh hash census (tools/census/census.sh)"
  echo "# commit: $(git rev-parse HEAD)"
  echo "# uname: $(uname -sm)"
  echo "# rustc: $(rustc -V)"
} > "$tmp/header"

if [ -n "$compare" ]; then
  census finish "$tmp/rows" "$tmp/header" > "$tmp/now.txt"
  census compare "$compare" "$tmp/now.txt"
else
  census finish "$tmp/rows" "$tmp/header"
fi
