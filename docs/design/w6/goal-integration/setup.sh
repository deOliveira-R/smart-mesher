#!/bin/bash
# builds the four deck dirs with a plan-only script
set -e
export SM_REFCORPUS_DIR=/Users/rodrigo/.cache/smart-mesh/refcorpus
S=/private/tmp/claude-501/s/606246766085/scratchpad/w61-goal
GD=$1   # directory holding gen_deck.py
cd $S
python3 $GD/gen_deck.py 3 0.5 n3
python3 $GD/gen_deck.py 5 0.5 n5
cp -r $SM_REFCORPUS_DIR/openmc-mini-3x3 mini
cp -r $SM_REFCORPUS_DIR/openmc-assembly-17x17 a17
for d in mini a17 n3 n5; do
  case $d in
    n3|n5) sz='thickness", params: {k: 0.25, tol: 0.00035, h_max: 0.65}';;
    mini) sz='curvature", params: {tol: 0.004096, h_max: 2.5878}';;
    a17) sz='curvature", params: {tol: 0.004096, h_max: 4.5374}';;
  esac
  cat > $d/plan.smesh <<EOF
let gs = session.stage("geometry.xml")
let ms = session.stage("materials.xml")
let imp = model.import_openmc(geometry: {sha256: gs.sha256}, materials: {sha256: ms.sha256})
mesh.default_size(function: "$sz)
let pl = mesh.plan(targets: all volumes)
print "plan done"
EOF
done
ls mini a17 n3 n5
