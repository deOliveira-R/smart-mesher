#!/bin/zsh
# usage: go.sh <deck> <name> <size-stmt> <strategy> [timeout]  -- runs with post.txt (mesh.run, info, validate, CAD volumes)
here=${0:A:h}
export W=${W:-/private/tmp/claude-501/s/606246766085/scratchpad/w61-EXIT}
export SM_BIN=${SM_BIN:-${here:h:h:h:h}/target/release/smesh}
$here/run.sh $1 $2 "$3" $4 $here/post.txt ${5:-1200}
