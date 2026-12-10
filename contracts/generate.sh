#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
if (( $# == 0 )); then
  set -- --check
fi
python3 contracts/generate.py "$@"
