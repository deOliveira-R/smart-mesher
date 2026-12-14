#!/bin/zsh
# per-op overhead: N small ops after an import, in memory and in a project (autosave per op)
cd /private/tmp/claude-501/s/606246766085/scratchpad/w6s-session
export SM=$(cat smpath) TMPD=$PWD RAYON_NUM_THREADS=1
deck=${DECK:-$PWD/mini}
uptime
for kind in size move; do
  for n in 0 100 400; do
    python3 mkops.py $deck $kind $n > ops_${kind}_$n.smesh
    # in memory
    /usr/bin/time -l -o tm.txt $SM run ops_${kind}_$n.smesh > out.txt 2> err.txt
    echo "mem  $kind n=$n rc=$? user=$(awk '/ user /{print $3}' tm.txt) real=$(awk '/ real /{print $1}' tm.txt) rss_mb=$(( $(awk '/maximum resident/{print $1}' tm.txt) / 1048576 ))"
    # in a project
    rm -rf pops; $SM new pops > /dev/null
    /usr/bin/time -l -o tm.txt $SM -p pops run ops_${kind}_$n.smesh > out.txt 2> err.txt
    echo "proj $kind n=$n rc=$? user=$(awk '/ user /{print $3}' tm.txt) sys=$(awk '/ user /{print $5}' tm.txt) real=$(awk '/ real /{print $1}' tm.txt) rss_mb=$(( $(awk '/maximum resident/{print $1}' tm.txt) / 1048576 ))"
    # reopen: status
    PROJ=$PWD/pops ./timed.sh "reopen $kind n=$n" status
  done
done
