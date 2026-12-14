#!/bin/zsh
# undo / redo cost: does moving HEAD replay twice?
cd /private/tmp/claude-501/s/606246766085/scratchpad/w6s-session
export SM=$(cat smpath) PROJ=$PWD/projtet TMPD=$PWD RAYON_NUM_THREADS=4
./timed.sh status status
./timed.sh undo undo
./timed.sh redo redo
./timed.sh status-after status
