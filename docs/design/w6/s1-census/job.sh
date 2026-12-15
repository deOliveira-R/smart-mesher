#!/usr/bin/env bash
# S1 census: everything one candidate needs, in one Colab job (run from the worktree root).
#   job submit ... -- 'bash docs/design/w6/s1-census/job.sh <label>'
# Outputs go to $JOB_OUT/<label>/. A failing step is logged and the next step runs.
set -u
label=${1:?label}
out=${JOB_OUT:?}/$label
mkdir -p "$out"
root=$PWD
D=$root/docs/design/w6
EA=$D/exit-assembly
SC=$D/s1-census
w=/content/job/work
mkdir -p "$w"

curl -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain none --profile minimal >/dev/null 2>&1
. "$HOME/.cargo/env"
/tools/google-cloud-sdk/bin/gcloud storage cp -r "gs://$JOB_BUCKET/smart-mesh/refcorpus" "$w/" >/dev/null
export SM_REFCORPUS_DIR=$w/refcorpus
export CARGO_PROFILE_DEV_DEBUG=line-tables-only CARGO_PROFILE_TEST_DEBUG=line-tables-only CARGO_INCREMENTAL=0

step() { echo "== $(date +%T) $*" | tee -a "$out/steps.log"; }
{ echo "label $label"; git rev-parse HEAD; uname -a; nproc; uptime; lscpu | grep -E "Model name|^CPU\(s\)"; free -g | head -2; rustc -V; } > "$out/env.txt" 2>&1

step build release smesh
cargo build --release -p sm-cli --bin smesh > "$out/build.log" 2>&1
SM=$root/target/release/smesh

# Decks: mini 3x3 from the corpus, generated 5x5 and 9x9 at full height (z = +-10).
mkdir -p "$w/mini" "$w/n5" "$w/n9"
cp "$SM_REFCORPUS_DIR/openmc-mini-3x3/geometry.xml" "$SM_REFCORPUS_DIR/openmc-mini-3x3/materials.xml" "$w/mini/"
python3 "$EA/gen_deck.py" 5 10 "$w/n5"
python3 "$EA/gen_deck.py" 9 10 "$w/n9"

# run <deck> <name> <size file> <post file>: one thread, user CPU from stagerun.
run() {
  local deck=$1 name=$2 size=$3 post=$4
  ( cd "$w/$deck" && python3 "$EA/mk.py" "$name" "$(cat "$size")" default "$post" \
    && echo "uptime: $(uptime)" \
    && RAYON_NUM_THREADS=1 python3 "$EA/stagerun.py" . "$name.smesh" "$SM" 3000 \
    && echo "uptime after: $(uptime)" ) > "$out/run-$deck-$name.log" 2>&1
  cp "$w/$deck/$name.smesh.prints.txt" "$out/prints-$deck-$name.txt" 2>/dev/null
  grep -h "^==" "$out/run-$deck-$name.log" | sed "s/^/$deck $name /" | tee -a "$out/speed.txt"
}

step meshes
for d in mini n5; do
  run $d hex "$EA/size_thick_z.txt" "$SC/post_s1.txt"
  run $d wedge "$EA/size_thick_z_wedge.txt" "$SC/post_s1.txt"
done
step speed
for rep in 1 2; do
  run n5 hexspeed$rep "$EA/size_thick_z.txt" "$EA/post.txt"
  run n9 hexspeed$rep "$EA/size_thick_z.txt" "$EA/post.txt"
done

step census
timeout 5400 tools/census/census.sh > "$out/census.txt" 2> "$out/census.err"

step bless check
timeout 5400 tools/bless.sh --check all --no-linux > "$out/bless.txt" 2>&1

step intake
timeout 5400 cargo test -p sm-cli --all-features --test milestone_w5_intake -- --nocapture > "$out/intake.txt" 2>&1

step workspace tests
timeout 7200 cargo test --workspace --all-features --no-fail-fast > "$out/tests.txt" 2>&1
grep -E "^test .* FAILED$|^test result|Running |^failures:" "$out/tests.txt" > "$out/tests.summary.txt"

step done
