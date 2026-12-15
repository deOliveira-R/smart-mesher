#!/usr/bin/env bash
# S17 census job body. Usage: run.sh base|cbrt   (outputs under $JOB_OUT). base = geom.rs of 9709a78e.
set -u
mode="$1"
out="${JOB_OUT:-$PWD/out}/$mode"; mkdir -p "$out"
export CARGO_PROFILE_DEV_DEBUG=line-tables-only CARGO_PROFILE_TEST_DEBUG=line-tables-only CARGO_INCREMENTAL=0
cd "$(dirname "$0")/../../../.."
if [ "$mode" = base ]; then cp docs/design/w6/s17-census/geom_base.rs crates/sm-scheme-tet/src/geom.rs; fi
sha256sum crates/sm-scheme-tet/src/geom.rs > "$out/geom.sha"; uname -a > "$out/uname"; nproc >> "$out/uname"; uptime >> "$out/uname"
tools/census/census.sh > "$out/census.txt" 2> "$out/census.err"; echo "census exit $?" >> "$out/status"
SM_REFCORPUS_DIR="$SM_REFCORPUS_DIR" cargo test --release -p sm-cli --all-features --test milestone_w5_intake -- --nocapture > "$out/intake.txt" 2>&1; echo "intake exit $?" >> "$out/status"
for t in "-p sm-scheme-tet --all-features" "-p sm-mesher --all-features" "-p sm-poly --all-features" "-p sm-cli --all-features --test it"; do
  n=$(echo $t | tr -c 'a-z0-9\n' _)
  cargo test --release --no-fail-fast $t > "$out/test$n.txt" 2>&1; echo "test $t exit $?" >> "$out/status"
done
# speed: tet 2x2 lattice, 1 thread, user CPU
d="$out/deck"; python3 docs/design/w6/profile-lattice/gen_deck.py 2 0.5 "$d" >/dev/null
for i in 1 2 3; do
  RAYON_NUM_THREADS=1 SMESH="$PWD/target/release/smesh" python3 docs/design/w6/profile-lattice/gen.py "$d" thick:0.25:0.00035:0.65 run 3000 > "$out/speed$i.txt" 2>&1
done
uptime >> "$out/uname"
