#!/bin/zsh
# A/B: stock sha2 (portable code on aarch64) vs sha2 with the "asm" feature (hardware SHA-256), interleaved
cd /private/tmp/claude-501/s/606246766085/scratchpad/w6s-session
export TMPD=$PWD RAYON_NUM_THREADS=1
uptime
cu() { awk '/ user /{print $3}' tm.txt; }
for rep in 1 2 3; do
  for b in stock asm; do
    /usr/bin/time -l -o tm.txt ./smesh-$b -p proj status > out.txt 2>&1
    echo "status  $b rep=$rep user=$(cu)"
  done
done
for rep in 1 2; do
  for b in stock asm; do
    /usr/bin/time -l -o tm.txt ./smesh-$b run ops_move_400.smesh > out.txt 2>&1
    echo "move400 $b rep=$rep user=$(cu)"
  done
done
for b in stock asm; do
  /usr/bin/time -l -o tm.txt ./smesh-$b run hexfull_abs.smesh > out.txt 2>&1
  echo "mini-full-run $b user=$(cu)"
done
./smesh-stock -p proj hash > h1.txt; ./smesh-asm -p proj hash > h2.txt; cmp h1.txt h2.txt && echo "state hash identical"
./smesh-stock run ops_move_100.smesh > o1.txt 2>&1; ./smesh-asm run ops_move_100.smesh > o2.txt 2>&1; cmp o1.txt o2.txt && echo "move100 output identical"
