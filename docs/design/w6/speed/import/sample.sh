#!/bin/zsh
# usage: sample.sh <smesh-bin> <deck> <seconds> [defeature]   ($W work dir, as run_import.py)
# Runs the import in the background and takes a macOS `sample` of it after 3 s; the sample goes to $W/<deck>.sample.txt.
bin=$1; deck=$2; secs=$3
[ -f $W/$deck/t.smesh ] || python3 ${0:A:h}/run_import.py $bin $deck $4 >/dev/null 2>&1
cd $W/$deck
RAYON_NUM_THREADS=${RAYON_NUM_THREADS:-4} $bin --json run t.smesh > out.json 2> err.txt &
pid=$!
sleep 3
sample $pid $secs -file $W/$deck.sample.txt > /dev/null 2>&1
wait $pid
echo "sampled $deck pid $pid -> $W/$deck.sample.txt"
