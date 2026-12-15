#!/usr/bin/env bash
# The heavy checks, run on a cloud machine (profile `gate` in .job-profiles), so no laptop runs them:
#
#   tools/cloud/run.sh crates sm-sizing sm-mesher   one task: tests at N and 1 thread, clippy
#   tools/cloud/run.sh downstream                   the sm-mesher, sm-cli and intake tests
#   tools/cloud/run.sh gate                         tools/ci.sh, py.sh, intake
#   tools/cloud/run.sh default-features             the tests with default features (GitHub runs it too)
#   tools/cloud/run.sh save                         builds everything and records it for the cache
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
mode="${1:?usage: run.sh crates <crate>...|downstream|gate|default-features|save}"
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
