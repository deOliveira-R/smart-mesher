#!/bin/zsh
# durability: 400 small ops in a project, full (default) vs fast (atomic rename, no fsync)
cd /private/tmp/claude-501/s/606246766085/scratchpad/w6s-session
export RAYON_NUM_THREADS=1
for b in stock fast stock fast; do
  rm -rf pops; ./smesh-stock new pops > /dev/null
  /usr/bin/time -l -o tm.txt ./smesh-$b -p pops run ops_size_400.smesh > out.txt 2> err.txt
  echo "proj size400 $b rc=$? user=$(awk '/ user /{print $3}' tm.txt) sys=$(awk '/ user /{print $5}' tm.txt) real=$(awk '/ real /{print $1}' tm.txt)"
done
ls pops/timeline/ops | wc -l
