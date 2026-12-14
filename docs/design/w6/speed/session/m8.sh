#!/bin/zsh
# tet N2 (the profile-lattice workload): build a project, then time CLI calls that replay it
R=/Users/rodrigo/git/smart-mesh/.claude/worktrees/wf_d08e0750-307-5
cd /private/tmp/claude-501/s/606246766085/scratchpad/w6s-session
export SM_REFCORPUS_DIR=/Users/rodrigo/.cache/smart-mesh/refcorpus
export SM=$(cat smpath) TMPD=$PWD RAYON_NUM_THREADS=${RAYON_NUM_THREADS:-4}
D=$PWD/n2z0.5
[ -f $D/geometry.xml ] || python3 $R/docs/design/w6/exit-assembly/gen_deck.py 2 0.5 $D > /dev/null 2>&1 || python3 $R/docs/design/w6/profile-lattice/gen_deck.py 2 0.5 $D
sed "s#/content/job/work/n2z0.5#$D#" tet_abs.smesh > tet_local.smesh
uptime
rm -rf projtet; $SM new projtet > /dev/null
export PROJ=$PWD/projtet
./timed.sh run-script run $PWD/tet_local.smesh
tail -3 out.txt | cut -c1-200
./timed.sh status status
./timed.sh export-vtu export $PWD/tet.vtu
./timed.sh query-mesh.info query mesh.info '{"mesh":"Mesh#1"}'
./timed.sh apply-mesh.size apply mesh.size '{"targets":["TopoVolume#3"],"size":0.5}'
ls -la tet.vtu
uptime
