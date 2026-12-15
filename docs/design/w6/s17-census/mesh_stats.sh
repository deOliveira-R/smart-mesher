#!/usr/bin/env bash
# usage: mesh_stats.sh <smesh-binary> <outdir>: the tet 2x2 lattice mesh (gen_deck 2 0.5, thick:0.25:0.00035:0.65),
# then info (topology and geometry hashes), validate and quality; RAYON_NUM_THREADS (default 1).
# Needs SM_REFCORPUS_DIR (gen_deck copies materials.xml from it). Prints the script output and user CPU.
set -eu
bin="$1"; out="$2"; here="$(cd "$(dirname "$0")" && pwd)"; pl="$here/../profile-lattice"
mkdir -p "$out"
python3 "$pl/gen_deck.py" 2 0.5 "$out" > /dev/null
GENONLY=1 python3 "$pl/gen.py" "$out" thick:0.25:0.00035:0.65 run > /dev/null
s="$out/run_thick_0.25_0.00035_0.65.smesh"
cat >> "$s" <<'Q'
print "hashes", mi.topology_hash, mi.geometry_hash
print "volume", mi.volume
let val = mesh.validate(mesh: m.mesh[0])
print "valid", val.valid, "violations", val.total
let q = mesh.quality(mesh: m.mesh[0], profile: "openfoam")
for mt in q.metrics {
  print "metric", mt.metric, "count", mt.count, "mean", mt.summary.mean, "min", mt.summary.min, "max", mt.summary.max, "warn", mt.n_warn, "fail", mt.n_fail
}
Q
cd "$out"
RAYON_NUM_THREADS="${RAYON_NUM_THREADS:-1}" /usr/bin/time -p "$bin" run "$(basename "$s")" 2>&1 | tail -30
