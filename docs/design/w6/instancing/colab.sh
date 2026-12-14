#!/bin/bash
# One Colab job: build the release smesh (with the SM_W62 timers of instrumentation.patch in the tree),
# then time the lattice meshes stage by stage. Results go to $JOB_OUT (one .err/.out/.time per case).
# Usage inside `job submit ... -- 'bash docs/design/w6/instancing/colab.sh'`
set -u
curl -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain none --profile minimal >/dev/null 2>&1
. "$HOME/.cargo/env"
/tools/google-cloud-sdk/bin/gcloud storage cp -r "gs://$JOB_BUCKET/smart-mesh/refcorpus" /content/job/work/ >/dev/null
export SM_REFCORPUS_DIR=/content/job/work/refcorpus
export CARGO_PROFILE_RELEASE_DEBUG=line-tables-only CARGO_INCREMENTAL=0
OUT=${JOB_OUT:-/tmp/w62out}
mkdir -p "$OUT"
nproc > "$OUT/nproc.txt"
cargo build --release -p sm-cli > "$OUT/build.log" 2>&1 || { tail -30 "$OUT/build.log"; exit 1; }
BIN=$PWD/target/release/smesh
I=docs/design/w6/instancing
D=docs/design/w6/exit-assembly
mkdir -p /content/job/decks
python3 $D/gen_deck.py 3 10 /content/job/decks/g3 > /dev/null
python3 $D/gen_deck.py 5 10 /content/job/decks/g5 > /dev/null
python3 $D/gen_deck.py 9 10 /content/job/decks/g9 > /dev/null
python3 $D/gen_deck.py 7 10 /content/job/decks/g7 > /dev/null
run() { # deck route stage threads [tag]
  local deck=$1 route=$2 stage=$3 thr=$4
  local tag="${deck}_${route}_${stage}_t${thr}"
  local wd=/content/job/work/$tag
  python3 $I/mkcase.py /content/job/decks/$deck $wd $route $stage case > /dev/null
  export TIMEFORMAT='real %R user %U sys %S'
  { time ( cd $wd && env SM_W62=1 ${thr:+RAYON_NUM_THREADS=$thr} "$BIN" --json run case.smesh > "$OUT/$tag.json" 2> "$OUT/$tag.err" ) ; } 2> "$OUT/$tag.timing"
  { cat "$OUT/$tag.timing"; grep -E "W62" "$OUT/$tag.err"; } > "$OUT/$tag.time"
  python3 -I - "$OUT/$tag.json" > "$OUT/$tag.prints" <<'PY'
import json, sys
j = json.load(open(sys.argv[1]))
for e in j.get("events", []):
    if e.get("event") == "print":
        print(e["text"])
if "error" in j:
    print("ERROR", str(j["error"].get("message", ""))[:300])
PY
  rm -rf $wd
}
# the stage ladder on g3 and g5 (hex and wedge), threads default
for deck in g3 g5; do
  for route in hex wedge; do
    for stage in run validate quality vtu exo smrt foam; do
      run $deck $route $stage ""
    done
  done
done
# threads: 1 against default on g3 and g5 (hash must agree)
for deck in g3 g5; do
  for route in hex wedge; do
    run $deck $route run 1
  done
done
# a larger lattice, mesh.run only
for route in wedge hex; do
  run g9 $route run ""
done
run g9 wedge vtu ""
echo done > "$OUT/done.txt"
