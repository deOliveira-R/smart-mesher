#!/usr/bin/env bash
# The heavy checks, run on a cloud machine (profile `gate` in .job-profiles), so no laptop runs them:
#
#   tools/cloud/run.sh crates sm-sizing sm-mesher   one task: tests at N and 1 thread, clippy
#   tools/cloud/run.sh downstream                   the sm-mesher, sm-cli and intake tests
#   tools/cloud/run.sh gate                         tools/ci.sh, py.sh, intake
#   tools/cloud/run.sh default-features             the tests with default features (GitHub runs it too)
#   tools/cloud/run.sh exitcaps                     the 17x17 exit test, three rounds, with its caps (F14)
#   tools/cloud/run.sh save                         builds everything and records it for the cache
#
# exitcaps: the caps in crates/sm-cli/tests/it/milestone_w6_exit.rs only mean something on the
# Xeon 8481C of a c3-standard-8, so the mode refuses to run elsewhere (SM_EXITCAPS_FORCE=1 overrides).
# Submit it as one job, never on the laptop, and read the per-leg lines in summary.txt:
#   job submit --profile smart-mesh --profile gate --backend gce --machine c3-standard-8 --retry \
#     --time-cap 60 --worktree . --name exitcaps -- 'tools/cloud/run.sh exitcaps'
#
# Every step runs even after a failure; $JOB_OUT/summary.txt has one line per step, and a log each.
# The exit code is 1 if any step failed. macOS pins and the macOS census stay on the laptop.
set -uo pipefail
cd "$(dirname "$0")/../.."
out="${JOB_OUT:-target/cloud}"
mkdir -p "$out"
failed=0
step() {
    local name="$1" start=$SECONDS rc=0
    shift
    "$@" > "$out/$name.log" 2>&1 || rc=$?
    printf '%-18s rc=%-3s %5ss\n' "$name" "$rc" $((SECONDS - start)) | tee -a "$out/summary.txt"
    if [ "$rc" != 0 ]; then
        failed=1
        grep -E '^(error|test .* FAILED|failures:|---- )|panicked at|FAIL \[' "$out/$name.log" | head -n 40
        tail -n 15 "$out/$name.log"
    fi
}
# The sm-cli milestones would each build the wheel into one target directory and race: build it once.
wheel() {
    W3B_PYTHON="$(tools/ci/w3b_wheel.sh 2> "$out/wheel.log")"
    if [ -z "$W3B_PYTHON" ]; then unset W3B_PYTHON; echo "wheel not built, see wheel.log" | tee -a "$out/summary.txt"; failed=1; else export W3B_PYTHON; fi
}
intake() { cargo test -p sm-cli --all-features --test milestone_w5_intake; }
# One round of the 17x17 exit test with the caps on; its per-leg lines go to summary.txt.
exitcap_round() {
    SM_QUIET_MACHINE=1 cargo test --release -p sm-cli --all-features --test it \
        milestone_w6_exit::assembly_17x17 -- --ignored --nocapture --test-threads=1
}
mode="${1:?usage: run.sh crates <crate>...|downstream|gate|default-features|exitcaps|save}"
shift
case "$mode" in
    crates)
        packages=()
        for crate in "$@"; do packages+=(-p "$crate"); done
        [ ${#packages[@]} -gt 0 ] || { echo "run.sh crates: name at least one crate" >&2; exit 2; }
        case " $* " in *" sm-cli "*) wheel ;; esac
        step fmt cargo fmt --all -- --check
        step build cargo build --workspace --exclude sm-py --all-features
        step test cargo test "${packages[@]}" --all-features --no-fail-fast
        step test-1thread env RAYON_NUM_THREADS=1 cargo test "${packages[@]}" --all-features --no-fail-fast
        step clippy cargo clippy "${packages[@]}" --all-targets --all-features -- -D warnings
        step clippy-libm cargo clippy "${packages[@]}" --lib --all-features -- -D clippy::disallowed_methods
        ;;
    downstream)
        wheel
        step mesher cargo test -p sm-mesher --all-features --no-fail-fast
        step cli cargo test -p sm-cli --all-features --no-fail-fast
        ;;
    gate)
        step ci tools/ci.sh
        step py crates/sm-py/ci/py.sh
        step intake intake
        ;;
    default-features)
        wheel
        step default-features cargo test --workspace --exclude sm-py --no-fail-fast
        ;;
    exitcaps)
        cpu="$(grep -m1 'model name' /proc/cpuinfo 2>/dev/null || true)"
        case "$cpu" in
            *"Xeon(R) Platinum 8481C"*) ;;
            *) if [ "${SM_EXITCAPS_FORCE:-}" != 1 ]; then
                echo "run.sh exitcaps: CPU is '${cpu:-unknown}', not the Xeon 8481C of c3-standard-8; the caps mean nothing here (SM_EXITCAPS_FORCE=1 to run anyway)" | tee -a "$out/summary.txt" >&2
                exit 2
            fi ;;
        esac
        echo "cpu: $cpu" >> "$out/summary.txt"
        step build cargo test --release -p sm-cli --all-features --test it --no-run
        for round in 1 2 3; do
            step "round$round" exitcap_round
            grep -oE 'milestone_w6_exit [^ ]+ \((default threads|1 thread)\).*' "$out/round$round.log" | sed "s/^/round$round /" >> "$out/summary.txt"
            # A skipped test (no corpus) passes without measuring: that is a failure here.
            if ! grep -qE 'milestone_w6_exit [^ ]+ \(1 thread\)' "$out/round$round.log"; then
                echo "round$round: no leg was measured (corpus missing?)" | tee -a "$out/summary.txt"
                failed=1
            fi
        done
        ;;
    save)
        step ci-build cargo build --workspace --exclude sm-py --all-features
        step test-build cargo test --workspace --exclude sm-py --all-features --no-run
        step clippy cargo clippy --workspace --exclude sm-py --all-targets --all-features -- -D warnings
        step clippy-libm cargo clippy --workspace --lib --bins --all-features -- -D clippy::disallowed_methods
        step release cargo build --release -p sm-cli
        [ "$failed" = 0 ] && python3 tools/cloud/mtimes.py record target/sources.json
        du -sh target/* | tee -a "$out/summary.txt"
        mv target /content/sm-target # where the profile's cache is read from and saved
        ;;
    *) echo "run.sh: unknown mode $mode" >&2; exit 2 ;;
esac
df -h / | tail -n 1 >> "$out/summary.txt"
exit "$failed"
