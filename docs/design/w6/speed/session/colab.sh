#!/bin/bash
# Session cost on the tet N2 workload (Colab, 4 physical cores): build a project from the script,
# then time each CLI call that replays it. Needs SM_REFCORPUS_DIR and JOB_OUT. Run from the checkout.
. $HOME/.cargo/env
W=/content/job/work; P=$PWD/docs/design/w6/profile-lattice; E=$PWD/docs/design/w6/exit-assembly
mkdir -p $W $JOB_OUT
t0=$(date +%s); cargo build --release -p sm-cli > $JOB_OUT/build.log 2>&1; echo "build rc=$? $(( $(date +%s)-t0 ))s"
SM=$PWD/target/release/smesh
{ lscpu | grep -E "Model name|^CPU\(s\)|Thread|Core"; uptime; } > $JOB_OUT/machine.txt
python3 $E/gen_deck.py 2 0.5 $W/n2z0.5 > /dev/null 2>&1 || python3 $P/gen_deck.py 2 0.5 $W/n2z0.5 > /dev/null
D=$W/n2z0.5
( cd $W && GENONLY=1 python3 $P/gen.py $D thick:0.25:0.00035:0.65 run )
S=$D/run_thick_0.25_0.00035_0.65.smesh
sed "s#session.stage(\"#session.stage(\"$D/#" $S > $W/tet_abs.smesh
tm() { # label, then smesh args under -p
  local l=$1; shift
  /usr/bin/time -f "$l user=%U sys=%S real=%e rss_kb=%M" -a -o $JOB_OUT/calls.txt $SM -p $W/proj "$@" > $W/last.out 2>&1
  echo "$l rc=$?" >> $JOB_OUT/calls.txt
}
rm -rf $W/proj; $SM new $W/proj > /dev/null
export RAYON_NUM_THREADS=8
tm run-script run $W/tet_abs.smesh
tail -4 $W/last.out > $JOB_OUT/run-tail.txt
$SM -p $W/proj log > $JOB_OUT/log.txt
tm status-t8 status
tm hash-t8 hash
tm export-vtu-t8 export $W/out.vtu
tm export-smsh-t8 export $W/out.smsh
tm query-mesh.info-t8 query mesh.info '{"mesh":"Mesh#1"}'
tm apply-mesh.size-t8 apply mesh.size '{"targets":["TopoVolume#3"],"size":0.5}'
ls -la $W/out.* >> $JOB_OUT/calls.txt
export RAYON_NUM_THREADS=1
tm status-t1 status
cp $W/tet_abs.smesh $JOB_OUT/
cat $JOB_OUT/calls.txt
