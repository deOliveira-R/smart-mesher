#!/bin/zsh
# superlinear growth of N model.move ops in memory
cd /private/tmp/claude-501/s/606246766085/scratchpad/w6s-session
export SM=$(cat smpath) TMPD=$PWD RAYON_NUM_THREADS=1
deck=${DECK:-$PWD/mini}
uptime
for n in 50 100 200 400 800; do
  python3 mkops.py $deck move $n > ops_move_$n.smesh
  /usr/bin/time -l -o tm.txt $SM run ops_move_$n.smesh > out.txt 2> err.txt
  echo "mem move n=$n rc=$? user=$(awk '/ user /{print $3}' tm.txt) real=$(awk '/ real /{print $1}' tm.txt) rss_mb=$(( $(awk '/maximum resident/{print $1}' tm.txt) / 1048576 ))"
done
