#!/bin/zsh
# CLI calls on the stored hex project: query, appended op, validate, quality
cd /private/tmp/claude-501/s/606246766085/scratchpad/w6s-session
export SM=$(cat smpath) PROJ=$PWD/proj TMPD=$PWD RAYON_NUM_THREADS=${RAYON_NUM_THREADS:-1}
T=./timed.sh
uptime
$T status status
$T query-mesh.info query mesh.info '{"mesh":"Mesh#1"}'
$T validate validate --mesh Mesh#1
$T quality quality --mesh Mesh#1
$T apply-mesh.size apply mesh.size '{"targets":["TopoVolume#3"],"size":0.5}'
$T status-after-apply status
