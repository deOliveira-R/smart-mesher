#!/bin/zsh
# warm session (smesh serve --stdio): one open, then N queries; cost of open vs per-query, hex mini and tet N2
cd /private/tmp/claude-501/s/606246766085/scratchpad/w6s-session
SM=$(cat smpath); export RAYON_NUM_THREADS=${RAYON_NUM_THREADS:-4}
for p in proj projtet; do
  for nq in 0 1 9; do
    { printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"session.open","params":{"path":"'$PWD'/'$p'"}}'
      i=2; while [ $i -lt $((nq+2)) ]; do printf '%s\n' '{"jsonrpc":"2.0","id":'$i',"method":"query","params":{"name":"mesh.info","input":{"mesh":"Mesh#1"}}}'; i=$((i+1)); done; } > req.txt
    /usr/bin/time -l -o tm.txt $SM serve --stdio < req.txt > resp.txt 2> err.txt
    echo "serve $p queries=$nq user=$(awk '/ user /{print $3}' tm.txt) real=$(awk '/ real /{print $1}' tm.txt) ok=$(grep -c '"result"' resp.txt)"
  done
done
