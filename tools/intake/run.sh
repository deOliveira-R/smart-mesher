#!/bin/sh
# W5 intake milestone runner: prints the table of tools/intake/manifest.json.
#
#   tools/intake/run.sh                 repo rows only when the corpus is absent; every row when it is present
#   SM_INTAKE_PRINTED=1 tools/intake/run.sh   also run the printed (not asserted) mesh attempts
#   SM_REFCORPUS_DIR=/path tools/intake/run.sh
#
# Extra arguments go to the test binary (for example `table_is_deterministic`).
set -eu
cd "$(dirname "$0")/../.."
: "${SM_REFCORPUS_DIR:=$HOME/.cache/smart-mesh/refcorpus}"
export SM_REFCORPUS_DIR
if [ ! -d "$SM_REFCORPUS_DIR" ]; then
  echo "intake: no reference corpus at $SM_REFCORPUS_DIR; corpus rows are skipped (build it with tools/refcorpus/build.py)" >&2
fi
exec cargo test -p sm-cli --test milestone_w5_intake -- --nocapture "$@"
