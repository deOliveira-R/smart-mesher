#!/bin/bash
# W6-8 BEAVRS-PROFILE: legs on the instrumented release binary. usage (from the checkout root, on the cloud machine):
#   docs/design/w6/profile-beavrs/legs.sh LEG...      legs are defined in `run_leg` below
# Output under $JOB_OUT: summary.txt (a line per leg), <leg>/{time.txt,prof.txt,err.txt,reduced.json,perf-*.txt}.
set -u
OUT=${JOB_OUT:-/tmp/w68-out}
mkdir -p "$OUT"
ROOT=$(pwd)
P=$ROOT/docs/design/w6/profile-beavrs
CORPUS=${SM_REFCORPUS_DIR:?}
[ -x /usr/bin/time ] || apt-get install -y time perf-tools-unstable > "$OUT/apt.log" 2>&1
{ date; nproc; lscpu | grep -E 'Model name|Thread|Core|Socket'; free -g; } > "$OUT/machine.txt" 2>&1
BINDIR=/tmp/w68-bin; mkdir -p $BINDIR
if [ ! -x "$BINDIR/smesh" ]; then
  git apply "$P/instrumentation.patch" || { echo "patch failed" | tee -a "$OUT/summary.txt"; exit 1; }
  RUSTFLAGS="-C force-frame-pointers=yes" CARGO_PROFILE_RELEASE_DEBUG=line-tables-only \
    cargo build --release -p sm-cli > "$OUT/build.log" 2>&1 || { tail -30 "$OUT/build.log"; exit 1; }
  cp target/release/smesh "$BINDIR/smesh"
  # the same plus the prototype of the first fix (classes.rs), as a second binary
  git apply "$P/proto-classes.patch" || { echo "proto patch failed" | tee -a "$OUT/summary.txt"; exit 1; }
  RUSTFLAGS="-C force-frame-pointers=yes" CARGO_PROFILE_RELEASE_DEBUG=line-tables-only \
    cargo build --release -p sm-cli > "$OUT/build-p.log" 2>&1 || { tail -30 "$OUT/build-p.log"; exit 1; }
  cp target/release/smesh "$BINDIR/smesh-p"
fi
git rev-parse HEAD > "$OUT/commit.txt"

# decks: beavrs (the corpus one), mini (the repo fixture), nN (generated windows)
deck() {
  case $1 in
    beavrs) echo "$CORPUS/beavrs-assembly" ;;
    a17) echo "$CORPUS/openmc-assembly-17x17" ;;
    mini) echo "$ROOT/crates/sm-csgbrep/tests/fixtures/ref_beavrs_mini3x3" ;;
    n*) d=$OUT/deck-$1; [ -d "$d" ] || python3 "$P/gen_deck.py" "$CORPUS/beavrs-assembly" "$d" "${1#n}" > /dev/null; echo "$d" ;;
  esac
}

# runleg NAME DECK THREADS TIMEOUT PERF(0|1) MK-ARGS...
runleg() {
  local name=$1 dk=$2 th=$3 cap=$4 perf=$5; shift 5
  local W=$OUT/$name; mkdir -p "$W"
  local BIN=$BINDIR/smesh; case $name in *_p) BIN=$BINDIR/smesh-p ;; esac
  local D; D=$(deck "$dk")
  cp "$D/geometry.xml" "$D/materials.xml" "$W/"
  python3 "$P/mk.py" "$@" > "$W/w.smesh"
  local pre=""
  if [ "$perf" = 1 ] && command -v perf > /dev/null; then pre="perf record -F 97 -g -o $W/perf.data --"; fi
  ( cd "$W" && SM_PROF_FILE=$W/prof.txt SM_MESHER_TIMERS=1 RAYON_NUM_THREADS=$th \
      /usr/bin/time -v timeout -s TERM "$cap" $pre "$BIN" --json run w.smesh > out.json 2> err.txt; echo "exit $?" >> err.txt )
  grep -E 'Elapsed|Maximum resident|User time|System time' "$W/err.txt" > "$W/time.txt"
  tail -n 1 "$W/err.txt" >> "$W/time.txt"
  python3 "$P/reduce.py" "$W/out.json" "$W/prints.txt" > "$W/reduced.json"; rm -f "$W/out.json"
  if [ -f "$W/perf.data" ]; then
    ( cd "$W" && perf report -i perf.data --no-children --sort symbol --stdio -g none 2> /dev/null | grep -v '^#' | grep -v '^$' | head -70 > perf-self.txt
      perf report -i perf.data --children --sort symbol --stdio -g none 2> /dev/null | grep -v '^#' | grep -v '^$' | head -150 > perf-incl.txt
      perf report -i perf.data --no-children --sort symbol --stdio -g caller,0.5,callee --max-stack 14 2> /dev/null | grep -v '^$' | head -250 > perf-callers.txt
      rm -f perf.data )
  fi
  printf '%-22s deck=%-7s thr=%-2s %s\n' "$name" "$dk" "$th" "$(tr '\n' ' ' < "$W/time.txt")" | tee -a "$OUT/summary.txt"
  grep -E 'PROFO|PROFP' "$W/prof.txt" 2>/dev/null | tail -n 2 | tee -a "$OUT/summary.txt"
  df -h / | tail -n 1 >> "$OUT/summary.txt"
  rm -rf "$W/geometry.xml" "$W/materials.xml"
}

TH=thick:0.25:0.00035:0.65     # the 17x17 exit setting
for leg in "$@"; do
  case $leg in
    imp8)  runleg imp8 beavrs 8 600 1 --import-only ;;
    imp1)  runleg imp1 beavrs 1 900 0 --import-only ;;
    tetprint) runleg tetprint beavrs 8 900 1 --size thick:0.25:0.000039:57.6 --strategy tet --budget 100000000 --post run ;;
    tetfine)  runleg tetfine beavrs 8 900 1 --size $TH --strategy tet --budget 1000 ;;
    rr1_s) runleg rr1_s beavrs 8 900 0 --size $TH --hz 10 --strategy prism --budget 100000000 --post run ;;
    rr1_p) runleg rr1_p beavrs 8 900 0 --size $TH --hz 10 --strategy prism --budget 100000000 --post run ;;
    rr2_s) runleg rr2_s beavrs 8 900 0 --size $TH --hz 10 --strategy prism --budget 100000000 --post run ;;
    rr2_p) runleg rr2_p beavrs 8 900 0 --size $TH --hz 10 --strategy prism --budget 100000000 --post run ;;
    rr3_s) runleg rr3_s beavrs 8 900 0 --size $TH --hz 10 --strategy prism --budget 100000000 --post run ;;
    rr3_p) runleg rr3_p beavrs 8 900 0 --size $TH --hz 10 --strategy prism --budget 100000000 --post run ;;
    prism10)  runleg prism10 beavrs 8 2700 1 --table --size $TH --hz 10 --strategy prism --budget 100000000 --post run ;;
    hex10)    runleg hex10 beavrs 8 1800 1 --size $TH --hz 10 --strategy default --budget 100000000 --post plan ;;
    m_tet)    runleg m_tet mini 8 600 0 --table --size $TH --strategy tet --budget 100000000 --post plan ;;
    m_prism)  runleg m_prism mini 8 900 1 --table --size $TH --hz 10 --strategy prism --budget 100000000 --post full ;;
    m_hex)    runleg m_hex mini 8 900 0 --size $TH --hz 10 --strategy default --budget 100000000 --post plan ;;
    m_prism1) runleg m_prism1 mini 1 1200 0 --size $TH --hz 10 --strategy prism --budget 100000000 --post run ;;
    n5_prism8) runleg n5_prism8 n5 8 900 0 --size $TH --hz 10 --strategy prism --budget 100000000 --post run ;;
    n9_prism8) runleg n9_prism8 n9 8 1500 0 --size $TH --hz 10 --strategy prism --budget 100000000 --post run ;;
    imp_n5) runleg imp_n5 n5 8 300 0 --import-only ;;
    imp_n9) runleg imp_n9 n9 8 300 0 --import-only ;;
    imp_n13) runleg imp_n13 n13 8 300 0 --import-only ;;
    table_a17) runleg table_a17 a17 8 300 0 --table ;;
    table_mini) runleg table_mini mini 8 300 0 --table ;;
    table)    runleg table beavrs 8 300 0 --table ;;
    probe_mini)   runleg probe_mini mini 8 600 0 --probe auto ;;
    probe_beavrs_p) runleg probe_beavrs_p beavrs 8 2400 0 --probe auto ;;
    prism10_p)  runleg prism10_p beavrs 8 1800 1 --size $TH --hz 10 --strategy prism --budget 100000000 --post run ;;
    prism10_1)  runleg prism10_1 beavrs 1 1200 0 --size $TH --hz 10 --strategy prism --budget 100000000 --post run ;;
    prism10_1_p) runleg prism10_1_p beavrs 1 1200 0 --size $TH --hz 10 --strategy prism --budget 100000000 --post run ;;
    hex10s_p)   runleg hex10s_p beavrs 8 300 1 --size $TH --hz 10 --strategy default --budget 100000000 --post run ;;
    hex10_p)    runleg hex10_p beavrs 8 1800 1 --size $TH --hz 10 --strategy default --budget 100000000 --post run ;;
    tetintake)  runleg tetintake beavrs 8 900 1 --size thick:0.25:0.0006459:57.62451 --strategy tet ;;   # the intake row's script (tol = smallest volume bbox extent / 200, h_max = diagonal / 8; the default budget)
    tetintake1) runleg tetintake1 beavrs 1 2400 0 --size thick:0.25:0.0006459:57.62451 --strategy tet ;;
    tetfine1)   runleg tetfine1 beavrs 1 1200 0 --size $TH --strategy tet --budget 100000000 ;;
    tetscout)   runleg tetscout beavrs 8 900 1 --size curv:0.004096:57.6 --strategy tet --budget 100000000 --post run ;;
    tet_E3)   runleg tet_E3 beavrs 8 900 0 --size thick:0.5:0.0007:1.3 --strategy tet --budget 100000000 ;;
    tet_E6)   runleg tet_E6 beavrs 8 900 0 --size curv:0.01:5.0 --strategy tet --budget 100000000 ;;
    zone_lt35_p)   runleg zone_lt35_p beavrs 8 1800 1 --zone lt:35 --size $TH --hz 10 --strategy prism --budget 100000000 --post full ;;
    zone_lt35_1_p) runleg zone_lt35_1_p beavrs 1 2400 0 --zone lt:35 --size $TH --hz 10 --strategy prism --budget 100000000 --post full ;;
    zone_ge419_p)  runleg zone_ge419_p beavrs 8 1800 1 --zone ge:419 --size $TH --hz 10 --strategy prism --budget 100000000 --post full ;;
    est_E1_p) runleg est_E1_p beavrs 8 2400 0 --probe auto --size thick:0.25:0.00035:0.65 --hz 10 ;;
    est_E2_p) runleg est_E2_p beavrs 8 2400 0 --probe auto --size thick:0.25:0.00035:0.65 --hz 2 ;;
    est_E3_p) runleg est_E3_p beavrs 8 2400 0 --probe auto --size thick:0.5:0.0007:1.3 --hz 10 ;;
    est_E4_p) runleg est_E4_p beavrs 8 2400 0 --probe auto --size curv:0.004096:57.6 --hz 10 ;;
    inspect_mini) runleg inspect_mini mini 8 300 0 --inspect 253,170,82,87,280 ;;
    exit17)   runleg exit17 a17 8 900 0 --exit-script ;;
    exit17_p) runleg exit17_p a17 8 900 0 --exit-script ;;
    exit17_1_p) runleg exit17_1_p a17 1 1200 0 --exit-script ;;
    p_mini_map)   runleg p_mini_map mini 8 600 0 --probe map ;;
    p_mini_sweep) runleg p_mini_sweep mini 8 600 0 --probe sweep ;;
    p_mini_tet)   runleg p_mini_tet mini 8 600 0 --probe tetmesh ;;
    pp_beavrs_sweep_p) runleg pp_beavrs_sweep_p beavrs 8 1800 0 --probe sweep ;;
    pp_beavrs_map_p)   runleg pp_beavrs_map_p beavrs 8 1800 0 --probe map ;;
    sc_*)  # sc_<deck>[_p]: the prism script on a deck until it stops (plan-stage scaling, stock or prototype binary)
      d=${leg#sc_}; d=${d%_p}; runleg "$leg" "$d" 8 1500 0 --size $TH --hz 10 --strategy prism --budget 100000000 --post run ;;
    imp_mini) runleg imp_mini mini 8 300 0 --import-only ;;
    *) echo "unknown leg $leg" | tee -a "$OUT/summary.txt" ;;
  esac
done
