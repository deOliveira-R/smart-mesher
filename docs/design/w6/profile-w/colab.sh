#!/bin/bash
# W6-4 PROFILE: the real 17x17 exit script (crates/sm-cli/tests/it/milestone_w6_exit.rs, SCRIPT_HEAD)
# on the stock release binary, one process per leg, `/usr/bin/time -v` around each (F9 caps),
# then the same script plus two exports on the instrumented binary (docs/design/w6/profile-w/
# instrumentation.patch) at 1 and 8 threads for the span table (wall and CPU on a quiet machine).
# Run from the checkout root on a Colab runtime after the toolchain and the decks are in place.
set -u
OUT=${JOB_OUT:-/tmp/w64-out}
mkdir -p "$OUT"
ROOT=$(pwd)
[ -x /usr/bin/time ] || apt-get install -y time > "$OUT/apt.log" 2>&1
{ date; nproc; lscpu | head -20; free -g; uptime; } > "$OUT/machine.txt" 2>&1
cargo build --release -p sm-cli > "$OUT/build.log" 2>&1 || { tail -30 "$OUT/build.log"; exit 1; }
cp target/release/smesh "$OUT/smesh-stock"
STOCK=$OUT/smesh-stock

# The script text: SCRIPT_HEAD of the exit test; the profile variant adds the exports.
python3 - <<'E'
import re, os
out = os.environ.get('JOB_OUT', '/tmp/w64-out')
t = open('crates/sm-cli/tests/it/milestone_w6_exit.rs').read()
m = re.search(r'const SCRIPT_HEAD: &str = r#"(.*?)"#;', t, re.S)
s = m.group(1)
open(out + '/w.smesh', 'w').write(s)
open(out + '/wx.smesh', 'w').write(s + 'session.export("a17.exo", mesh: m.mesh[0])\nsession.export("case", format: "openfoam", mesh: m.mesh[0])\n')
E

# leg NAME BIN DECKDIR THREADS SCRIPT [ENV...]
leg() {
  local name=$1 bin=$2 deck=$3 th=$4 script=$5; shift 5
  local W=$OUT/run-$name
  mkdir -p "$W"
  cp "$deck/geometry.xml" "$deck/materials.xml" "$OUT/$script" "$W/"
  ( cd "$W" && env RAYON_NUM_THREADS=$th "$@" /usr/bin/time -v "$bin" --json run "$script" > out.json 2> time.txt; echo "exit $?" >> time.txt )
  echo "== leg $name threads $th script $script: $(grep -E 'Elapsed|Maximum resident|User time|System time|exit ' "$W/time.txt" | sed 's/^[[:space:]]*//' | tr '\n' ';')"
  python3 - "$W/out.json" <<'E'
import json, sys
try:
    j = json.load(open(sys.argv[1]))
except Exception as e:
    print("   no JSON:", e); raise SystemExit
if 'error' in j:
    print("   ERROR", str(j['error'])[:600])
for e in j.get('events', []):
    if e.get('event') == 'print' and e['text'].split(' ')[0] in ('estimated', 'cells', 'shapes', 'valid', 'final_hashes', 'final_valid', 'final_metric', 'metric'):
        print("   ", e['text'][:200])
print("    state", j.get('state'))
E
  rm -rf "$W/case" "$W/a17.exo"
  uptime
}

MINI=$ROOT/crates/sm-csgio/tests/fixtures/openmc/ref_mini3x3
DECK=${SM_REFCORPUS_DIR:?}/openmc-assembly-17x17
# a quick mini leg first, so a script or tool problem shows at once
leg mini "$STOCK" "$MINI" 8 w.smesh
for l in 8a:8 4:4 1:1 8b:8 8c:8; do
  leg "${l%%:*}" "$STOCK" "$DECK" "${l##*:}" w.smesh
done

# instrumented binary: apply the patch, rebuild, two legs with the export
git apply docs/design/w6/profile-w/instrumentation.patch || { echo "patch does not apply"; exit 0; }
cargo build --release -p sm-cli > "$OUT/build-instr.log" 2>&1 || { tail -30 "$OUT/build-instr.log"; exit 0; }
cp target/release/smesh "$OUT/smesh-instr"
leg i8 "$OUT/smesh-instr" "$DECK" 8 wx.smesh SM_MESHER_TIMERS=1
leg i1 "$OUT/smesh-instr" "$DECK" 1 wx.smesh SM_MESHER_TIMERS=1
rm -f "$OUT/smesh-stock" "$OUT/smesh-instr"
