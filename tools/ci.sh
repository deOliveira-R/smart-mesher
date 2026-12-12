#!/usr/bin/env bash
# Workspace gate: same checks the orchestrator runs before merging.
# sm-py is excluded from --all-features: its `python` feature (pyo3 extension-module)
# cannot be linked by cargo test; it is gated by crates/sm-py/ci/py.sh. It still gets
# build/test/clippy/doc here with default features. tests/it/milestone_w3b.rs (sm-cli) builds the
# wheel into its own venv with maturin and compiles tools/w3b_driver.c against libsm_rt_capi; it
# skips the Python row with a printed reason only when maturin cannot be installed.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo fmt --all -- --check
cargo build --workspace --exclude sm-py --all-features
cargo build -p sm-py
# Build the wheel once: the sm-cli milestones that need it would each run tools/w3b_python.sh
# (maturin into one shared target dir) concurrently and race. They read W3B_PYTHON first. Empty
# output (no maturin) leaves it unset and the milestones skip their Python row as before. A
# W3B_PYTHON already exported by the caller is used as is (a stale local venv would then serve the
# milestone Python legs; CI never sets it beforehand).
if [ -z "${W3B_PYTHON:-}" ]; then
    W3B_PYTHON="$(tools/ci/w3b_wheel.sh)"
    [ -n "$W3B_PYTHON" ] && export W3B_PYTHON
fi
# sm-rt-capi without the loader: smrt_open answers SMRT_ERR_UNSUPPORTED (-5), which only this
# configuration still tests (the workspace runs build the loader in). Own target directory: the
# cdylib is written to deps/libsm_rt_capi.<ext> whatever the features, so one directory shared by
# two feature sets would leave the other set's tests with the wrong library.
CAPI_STUBS_TARGET="${CAPI_STUBS_TARGET:-target/capi-stubs}"
CARGO_TARGET_DIR="$CAPI_STUBS_TARGET" cargo test -p sm-rt-capi --no-default-features --features stubs
# Default-threads pass. With cargo-nextest (one process per test, binaries in parallel) it is
# about 37% faster on 10 cores (docs/design/w6/nextest.md); without it, the cargo test line.
# nextest skips doctests, so those run as their own step. Same test set either way.
if cargo nextest --version > /dev/null 2>&1; then
    echo "ci.sh: default-threads pass runs with cargo-nextest ($(cargo nextest --version | head -n 1))"
    cargo nextest run --workspace --no-fail-fast --exclude sm-py --all-features
    cargo test --workspace --no-fail-fast --exclude sm-py --all-features --doc
else
    echo "ci.sh: default-threads pass runs with cargo test (cargo-nextest not installed)"
    cargo test --workspace --no-fail-fast --exclude sm-py --all-features
fi
# Passing tests have their output captured; rerun with --nocapture so the CI log carries the
# flat_golden hash tuples (needed to record the bundle hashes of a new platform).
# Workspace flags, not `-p sm-rt --all-features`: that form unifies features differently and
# recompiles 39 units in the test profile (W6-0a GATE item 3); this one reuses the step above.
cargo test --workspace --exclude sm-py --all-features -- flat_golden:: --nocapture
cargo test -p sm-py
# One-thread pass (CLAUDE.md: 1 thread vs N). Every crate compares 1 thread with N in-process, so
# the pass runs the filtered list tools/ci/onethread.txt (determinism tests and every test that
# asserts a pinned hash or golden, in a process whose default pool is 1). SM_CI_FULL=1 repeats the
# whole suite instead (ci.yml sets it on push to main).
if [ "${SM_CI_FULL:-0}" = 1 ]; then
    RAYON_NUM_THREADS=1 cargo test --workspace --no-fail-fast --exclude sm-py --all-features
else
    tools/ci/onethread.sh
fi
RAYON_NUM_THREADS=1 cargo test -p sm-py
cargo clippy --workspace --exclude sm-py --all-targets --all-features -- -D warnings
# C12: library and binary code uses sm_fmath, not platform libm (clippy.toml); tests are exempt.
cargo clippy --workspace --lib --bins --all-features -- -D clippy::disallowed_methods
CARGO_TARGET_DIR="$CAPI_STUBS_TARGET" cargo clippy -p sm-rt-capi --no-default-features --features stubs --all-targets -- -D warnings
cargo clippy -p sm-py --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --exclude sm-py --no-deps --all-features
RUSTDOCFLAGS="-D warnings" cargo doc -p sm-py --no-deps
python3 tools/graph.py > /dev/null
# tools/bench/x86_64.sh (the x86 bench session script) is linted where shellcheck exists
# (ubuntu runners ship it). Severity warning: shellcheck >= 0.10 adds info SC2329 for the step
# functions, which the script calls indirectly through its `step` runner ("$@").
if command -v shellcheck > /dev/null; then
    shellcheck -S warning tools/bench/x86_64.sh
else
    echo "ci.sh: shellcheck not installed, skipping the tools/bench/x86_64.sh lint"
fi
# tools/refcorpus: the unittest needs only python3; ruff and mypy run where installed (the
# mypy config imports openmc with ignores, so no OpenMC is needed).
python3 -I -B -m unittest discover -s tools/refcorpus -p 'test_*.py'
if command -v ruff > /dev/null; then
    ruff check --no-cache --config tools/refcorpus/ruff.toml tools/refcorpus
else
    echo "ci.sh: ruff not installed, skipping the tools/refcorpus lint"
fi
if command -v mypy > /dev/null; then
    (cd tools/refcorpus && mypy --cache-dir=/dev/null --config-file mypy.ini)
else
    echo "ci.sh: mypy not installed, skipping the tools/refcorpus type check"
fi
# The recomputed platform hashes are printed by tools/platform/ci_print.sh, run as its own CI step
# after this script with `if: failure()` (W6-0a): only a failed gate needs the Linux values.
# Opt-in (ci.yml runs it as the `default-features` job): the gate above tests --all-features only,
# so a crate whose default features do not compile or pass would not be seen. Same tests, default
# features, own build (features unify differently, so it recompiles the workspace: about as long as
# the test-profile build).
if [ "${SM_CI_DEFAULT_FEATURES:-0}" = 1 ]; then
    cargo test --workspace --exclude sm-py --no-fail-fast
fi
