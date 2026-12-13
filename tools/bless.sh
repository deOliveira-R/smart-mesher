#!/usr/bin/env bash
# One command that recomputes every pin it can and rewrites it in place (docs/design/w6/pins.md has
# the full inventory: where each pin lives, what recomputes it, what checks it).
#
#   tools/bless.sh --list                     the pin kinds and what each one does
#   tools/bless.sh [--no-linux] KIND...       recompute KIND and rewrite it in place
#   tools/bless.sh --check [--strict] [--no-linux] KIND
#                                             recompute and diff, write nothing; exit 1 on a difference;
#                                             --strict also exits 3 when a row was NOT CHECKED
#
# KIND: expected   tools/platform/expected.txt (identity hashes; Linux container compare)
#       census     docs/design/w6/census-base.txt (tools/census/census.sh)
#       golden     golden files under crates/*/tests/golden, crates/sm-protocol/golden and
#                  crates/sm-view/web/test/fixtures/hexbox.json
#       rtbench    crates/sm-rt-bench/expected_sha256.txt (this platform's lines)
#       flat       the flat_golden literals of crates/sm-rt/tests/it/flat_golden.rs (this platform)
#       viewdist   crates/sm-view/web/dist.sha256
#       all        every kind above
# --no-linux skips the Linux rows: without it `expected` also runs tools/platform/run_container.sh
# and compares its rows with expected.txt (Linux differences are reported, never re-blessed: C12).
# Without Docker the Linux rows are reported as "NOT CHECKED", never as passing (with --check --strict
# they fail the run). A failing recompute step prints the tail of its log in either mode.
#
# After `expected` or `census` moved a hash, the same old value is replaced by the new one in the
# test sources under crates/*/tests that mirror it (exact whole-token matches only; the files are
# printed). A moved pin is a ruled change: bless only on a ruling, and review `git diff`.
# Env: BLESS_PROFILE=release|debug (binaries the rtbench kind runs; default release),
#      CARGO_TARGET_DIR (honoured), BLESS_TMP (scratch directory, default under TMPDIR).
set -euo pipefail
cd "$(dirname "$0")/.."
root="$PWD"
py=(python3 -I "$root/tools/census/bless.py")
mode=write
linux=1
strict=0
kinds=()
while [ $# -gt 0 ]; do
  case "$1" in
    --list) mode=list ;;
    --check) mode=check ;;
    --strict) strict=1 ;;
    --no-linux) linux=0 ;;
    -h | --help) sed -n '2,28p' "$0"; exit 0 ;;
    expected | census | golden | rtbench | flat | viewdist) kinds+=("$1") ;;
    all) kinds+=(expected census golden rtbench flat viewdist) ;;
    *) echo "bless.sh: unknown argument $1 (try --help)" >&2; exit 2 ;;
  esac
  shift
done

list() {
  cat <<'EOF'
BLESSABLE (tools/bless.sh KIND)
  expected  tools/platform/expected.txt (120 rows, one value on every platform, C12)
            recomputed by: PLATFORM_PINS_EMIT=<file> cargo test -p sm-cli --test it platform_pins::
            checked by:    sm-cli platform_pins::identity_hashes_match_expected_on_every_platform
            Linux rows:    tools/platform/run_container.sh (compared, never re-blessed)
  census    docs/design/w6/census-base.txt        by: tools/census/census.sh
  golden    crates/sm-csgio, sm-diag, sm-lang, sm-mesh-api, sm-mcp, sm-protocol, sm-testkit golden files
            and crates/sm-view/web/test/fixtures/hexbox.json (12 sha256 state/node hashes, moves with identity hashes)
            by: the SMCSG_BLESS / SM_DIAG_BLESS / UPDATE_GOLDEN / SM_MCP_BLESS / SM_PROTOCOL_BLESS
            switches of their own tests (sm-mcp twice: default features and --features respell)
            by: SM_BLESS=1 cargo test -p sm-view --test it fixtures:: ; checked by fixtures::hexbox_fixture_is_current
  rtbench   crates/sm-rt-bench/expected_sha256.txt, this platform's lines   by: smrt-bench gen --print
  flat      crates/sm-rt/tests/it/flat_golden.rs literals, this platform    by: the test's own output
  viewdist  crates/sm-view/web/dist.sha256                                  by: sha256 of web/dist
LISTED ONLY (a literal in test source or a file another tool owns; nothing is skipped silently)
  OpenMC oracle expected files, NEVER blessed (external oracle, one value on every platform; regenerated only on a ruling, C7):
  crates/sm-csgio/tests/fixtures/openmc/*/oracle.json (29), crates/sm-csgio/tests/fixtures/openmc_hex/*/oracle.json (5),
  crates/sm-rt/tests/fixtures/openmc_hex/*/oracle.json (2)
      by: gen.py / gen_hex.py with /Users/rodrigo/opt/miniforge/envs/openmc/bin/python
      checked by: sm-csgio openmc_oracle, openmc_hex; sm-csgbrep oracle, oracle_mesh; sm-rt openmc_hex
  literals that mirror an expected.txt or census row follow it automatically (see header); the rest:
  crates/sm-csgio/tests/it/content_hash_golden.rs  28 u128 pins (macOS arm64)
      new values: cargo test -p sm-csgio --test it content_hashes_of_the_existing_fixtures_are_pinned (assert output)
  crates/sm-cli/tests/it/milestone_w4_poly.rs      pin.smrt/pin.smsh file hashes (line ~313), GEOMETRY_SHA/MATERIALS_SHA
  crates/sm-cli/tests/it/milestone_w5_transport.rs a*.smsh/smrt file hashes (line ~64), GEOMETRY_SHA/MATERIALS_SHA
  crates/sm-cli/tests/it/milestone_w4_regions.rs   raw-bit hashes (line ~52), per platform
      new values: run the test; the assert message prints expected and actual
  hash literals of other tests and testkit source (hex u64); each assert message prints the new value:
  crates/sm-exodus/tests/it/exodus_write.rs        REGRESSION_HASH_20_CUBED (Exodus bytes of the 20^3 block); message prints got in {h:#018x}
  crates/sm-mesh-api/tests/it/w0f.rs, crates/sm-mesh/tests/it/contract_w0f.rs   GOLDEN_PLAIN/GOLDEN_TAGGED (v2 geometry-hash encoding freeze); prints got (..)
  crates/sm-modify/tests/it/local_bytes.rs         digest 0xe6fb_1f40_d562_a7e3 (line ~63); prints digest {d:#018x}
  crates/sm-testkit/src/topo_conformance/freeze.rs GOLDEN_POLY/GOLDEN_NURBS (pcurve canonical hash); prints got (..)
  crates/sm-model/tests/it/vtopo.rs                an_overlay_state_hash_is_pinned "Hash256(83cf0a9aba4e)" (Debug form); assert_eq prints left (got)
  hash literals written as decimal integers (a hex grep does not find them); the message prints the got value in decimal:
  crates/sm-poly/tests/it/mixed.rs                 PIN_BLOCK/PIN_TWO/PIN_L (u64 pairs); the failing assert prints only {name}: rerun with the (topology, geometry) tuple printed by a temporary dbg (R1)
  crates/sm-poly/tests/it/htet_closure.rs          PIN_N2/PIN_N3 (u64 pairs); assert_eq prints left (the got pair) in decimal
  crates/sm-rt/tests/it/keys.rs                    PINNED (4 u128 pairs); message prints got: {got:?}
  crates/sm-rt/tests/it/w4_0_3.rs                  2 u128 decimals (smrt bytes hash, structure hash, line ~68); assert_eq prints left (got)
  crates/sm-rt-api/src/world.rs                    2 u128 decimals (Rect/Hex world hash, line ~444, #[cfg(test)]); assert_eq prints left (got)
  crates/sm-core/src/geom.rs                       ROT_BITS_A/ROT_BITS_B (f64 bits as u64, #[cfg(test)] rotation_in_range_bits_unchanged); assert_eq prints left (got)
  crates/sm-rt-capi/bench/expected_sha256.txt      by: crates/sm-rt-capi/bench/gen_case.py
  crates/sm-rt-bench/tests/it/cases.rs             W3a legacy hashes (history of the capi file; never moves)
  crates/sm-rt-bench/src/cases.rs                  A17 model hashes (OpenMC deck bytes, never moves)
  crates/sm-testkit/src/step.rs, w3a.rs            sha256 of committed STEP text (never moves)
  crates/sm-server/tests/it/regions_split.rs       pin.smsh/pin.smrt hashes
  tools/refcorpus/manifest.toml                    by: python3 tools/refcorpus/build.py bless (needs the corpus)
  tools/intake/manifest.json                       counts and verdicts, no hashes; edited by hand on a ruling
  docs/design/w4/census-base.txt, docs/design/w5/census-base.txt   history, never edited
EOF
}

if [ "$mode" = list ]; then
  list
  exit 0
fi
[ ${#kinds[@]} -gt 0 ] || { echo "bless.sh: no KIND given (try --list)" >&2; exit 2; }
[ "$strict" = 0 ] || [ "$mode" = check ] || { echo "bless.sh: --strict needs --check" >&2; exit 2; }

tmp="${BLESS_TMP:-$(mktemp -d "${TMPDIR:-/tmp}/bless.XXXXXX")}"
mkdir -p "$tmp"
[ -n "${BLESS_TMP:-}" ] || trap 'rm -rf "$tmp"' EXIT
tgt="${CARGO_TARGET_DIR:-$root/target}"
profile="${BLESS_PROFILE:-release}"
rc=0     # a pin differs (check) or was rewritten (write)
hard=0   # a failure in either mode
notchecked=()

# apply KIND NEW OLD: in check mode diff, in write mode copy. Returns 1 if they differ.
apply() {
  local new="$1" cur="$2"
  if cmp -s "$new" "$cur"; then
    echo "  unchanged: ${cur#"$root"/}"
    return 0
  fi
  if [ "$mode" = check ]; then
    echo "  DIFFERS: ${cur#"$root"/}"
    diff -u "$cur" "$new" | sed -n '1,40p' | sed 's/^/    /' || true
    return 1
  fi
  cp "$new" "$cur"
  echo "  rewritten: ${cur#"$root"/}"
  return 1
}

# step LOG CMD...: append CMD's output to LOG; on failure print the tail of LOG and fail (the
# scratch directory, and with it LOG, is removed on exit). Env settings go through `env VAR=1 cmd`.
step() {
  local log="$1"
  shift
  "$@" >> "$log" 2>&1 || { tail -30 "$log" >&2; echo "bless.sh: failed: $*" >&2; return 1; }
}

# follow FIELDS OLD NEW: mirrored literals in test sources.
follow() {
  if [ "$mode" = check ]; then
    "${py[@]}" follow "$1" "$2" "$3" "$root" || true
  else
    "${py[@]}" follow "$1" "$2" "$3" "$root" --write
  fi
}

bless_expected() {
  echo "== expected: tools/platform/expected.txt"
  local cur="$root/tools/platform/expected.txt" new="$tmp/expected.new"
  PLATFORM_PINS_EMIT="$new" cargo test -p sm-cli --locked --test it \
    platform_pins::identity_hashes_match_expected_on_every_platform >"$tmp/expected.log" 2>&1 \
    || { tail -30 "$tmp/expected.log" >&2; echo "bless.sh: the emit run failed" >&2; return 1; }
  [ -s "$new" ] || { echo "bless.sh: the test wrote no emit file" >&2; return 1; }
  cp "$cur" "$tmp/expected.old"
  if ! apply "$new" "$cur"; then
    follow 3 "$tmp/expected.old" "$new"
    rc=1
  fi
  if [ "$linux" = 0 ]; then
    notchecked+=("expected: Linux rows (--no-linux)")
  elif ! docker info > /dev/null 2>&1; then
    notchecked+=("expected: Linux rows (docker is not available)")
  else
    echo "  Linux container run (tools/platform/run_container.sh) ..."
    local out="$root/target/platform-out/rust-arm64"
    if tools/platform/run_container.sh -- tools/platform/hashes.sh /out/hashes.txt > "$tmp/linux.log" 2>&1 \
      && "${py[@]}" linuxcmp "$out/hashes.txt" "$cur"; then
      echo "  Linux arm64 container: every expected.txt row equal"
    else
      tail -15 "$tmp/linux.log" >&2
      echo "  Linux rows DIFFER or the run failed: never re-blessed per platform (C12); find the first diverging op" >&2
      hard=1
    fi
    notchecked+=("expected: Linux x86_64 (only the GitHub gate measures it; the container ran arm64)")
  fi
}

bless_census() {
  echo "== census: docs/design/w6/census-base.txt"
  local cur="$root/docs/design/w6/census-base.txt"
  tools/census/census.sh --no-linux > "$tmp/census.new" 2> "$tmp/census.err" \
    || { tail -30 "$tmp/census.err" >&2; echo "bless.sh: census.sh failed" >&2; return 1; }
  "${py[@]}" census-merge "$cur" "$tmp/census.new" "$tmp/census.merged"
  cp "$cur" "$tmp/census.old"
  if ! apply "$tmp/census.merged" "$cur"; then
    follow 4 "$tmp/census.old" "$tmp/census.merged"
    rc=1
  fi
}

bless_golden() {
  echo "== golden: files under crates/*/tests/golden"
  local before after
  before="$(git status --porcelain -- crates | LC_ALL=C sort)"
  if [ "$mode" = check ]; then
    # The tests compare with the files; a failure names the file that drifted.
    cargo test --locked -p sm-csgio -p sm-diag -p sm-lang -p sm-mesh-api -p sm-protocol -p sm-testkit \
      -p sm-mcp -p sm-view >"$tmp/golden.log" 2>&1 || { tail -30 "$tmp/golden.log" >&2; return 1; }
    cargo test --locked -p sm-mcp --features respell >"$tmp/golden2.log" 2>&1 || { tail -30 "$tmp/golden2.log" >&2; return 1; }
    echo "  every golden test passes"
    return 0
  fi
  local log="$tmp/golden.log"
  : > "$log"
  step "$log" env SMCSG_BLESS=1 cargo test --locked -p sm-csgio --test it json_output_of_the_overlap_deck_matches_the_golden
  step "$log" env SM_DIAG_BLESS=1 cargo test --locked -p sm-diag
  step "$log" env UPDATE_GOLDEN=1 cargo test --locked -p sm-lang --test it golden_files
  step "$log" env UPDATE_GOLDEN=1 cargo test --locked -p sm-mesh-api --test it
  step "$log" env UPDATE_GOLDEN=1 cargo test --locked -p sm-testkit --test it validate_is_golden
  step "$log" env SM_PROTOCOL_BLESS=1 cargo test --locked -p sm-protocol --test it
  step "$log" env SM_MCP_BLESS=1 cargo test --locked -p sm-mcp --test it
  step "$log" env SM_MCP_BLESS=1 cargo test --locked -p sm-mcp --features respell --test it
  step "$log" env SM_BLESS=1 cargo test --locked -p sm-view --test it fixtures::
  after="$(git status --porcelain -- crates | LC_ALL=C sort)"
  if [ "$before" = "$after" ]; then
    echo "  unchanged: no golden file moved"
  else
    # Lines that appeared or vanished in `git status` (a bless can also restore a dirty file).
    echo "  golden files rewritten (git status lines of crates/ that changed):"
    LC_ALL=C comm -3 <(printf '%s\n' "$before") <(printf '%s\n' "$after") | awk 'NF { sub(/^\t/, ""); print "    " $0 }'
    rc=1
  fi
}

bless_rtbench() {
  echo "== rtbench: crates/sm-rt-bench/expected_sha256.txt (this platform, $profile binaries)"
  local flag=()
  [ "$profile" = release ] && flag=(--release)
  cargo build "${flag[@]}" --locked -p sm-rt-bench --bin smrt-bench >&2
  local bin="$tgt/$profile/smrt-bench" scale
  : > "$tmp/rtb.txt"
  for scale in tiny reduced full; do
    "$bin" gen --scale "$scale" --print >> "$tmp/rtb.txt"
  done
  local cur="$root/crates/sm-rt-bench/expected_sha256.txt"
  "${py[@]}" rtbench "$tmp/rtb.txt" "$cur" "$tmp/rtb.new"
  apply "$tmp/rtb.new" "$cur" || rc=1
}

bless_flat() {
  echo "== flat: crates/sm-rt/tests/it/flat_golden.rs (this platform)"
  local cur="$root/crates/sm-rt/tests/it/flat_golden.rs"
  cargo test -p sm-rt --locked --all-features --test it flat_golden:: -- --nocapture > "$tmp/flat.log" 2>&1 || true
  "${py[@]}" flat "$tmp/flat.log" "$cur" "$tmp/flat.new"
  apply "$tmp/flat.new" "$cur" || rc=1
}

bless_viewdist() {
  echo "== viewdist: crates/sm-view/web/dist.sha256"
  local cur="$root/crates/sm-view/web/dist.sha256" sum=(shasum -a 256)
  command -v shasum > /dev/null || sum=(sha256sum)
  (cd crates/sm-view/web/dist && "${sum[@]}" index.html viewer.js viewer.js.map) > "$tmp/dist.new"
  apply "$tmp/dist.new" "$cur" || rc=1
}

# Run in dependency order: expected before census (census reads no pins, but both may move literals).
for k in expected census golden rtbench flat viewdist; do
  for want in "${kinds[@]}"; do
    if [ "$want" = "$k" ]; then
      "bless_$k"
      break
    fi
  done
done

for ((i = 0; i < ${#notchecked[@]}; i++)); do
  echo "NOT CHECKED: ${notchecked[i]}"
done
if [ "$rc" != 0 ]; then
  if [ "$mode" = check ]; then
    echo "bless.sh --check: pins differ from the committed files" >&2
  else
    echo "bless.sh: pins were rewritten; review git diff (every moved pin needs its ruling)" >&2
  fi
  [ "$mode" = check ] && exit 1
fi
if [ "$strict" = 1 ] && [ ${#notchecked[@]} -gt 0 ]; then
  echo "bless.sh --check --strict: ${#notchecked[@]} row group(s) NOT CHECKED" >&2
  [ "$hard" = 0 ] && exit 3
fi
exit "$hard"
