#!/usr/bin/env bash
# Setup step of the `gate` job profile (.job-profiles): what the GitHub runner has and a bare cloud
# machine lacks, and the cached build directory moved in as target/.
set -euo pipefail
cd "$(dirname "$0")/../.."
missing=()
command -v gfortran > /dev/null || missing+=(gfortran)
command -v shellcheck > /dev/null || missing+=(shellcheck)
python3 -c 'import yaml' 2> /dev/null || missing+=(python3-yaml)
if [ ${#missing[@]} -gt 0 ]; then apt-get update -qq; apt-get install -y -qq "${missing[@]}" > /dev/null; fi
# Same pinned version as .github/workflows/ci.yml.
curl -LsSf --retry 5 https://get.nexte.st/0.9.152/linux | tar zxf - -C /usr/local/bin
# Moved, not linked: tools/refcorpus and maturin resolve links and would see a path outside the repo.
if [ -d /content/sm-target ] && [ ! -e target ]; then mv /content/sm-target target; fi
python3 tools/cloud/mtimes.py apply target/sources.json
