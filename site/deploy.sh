#!/usr/bin/env bash
# Upload site/ to the Zoner host over SFTP/SSH with rsync.
# Credentials never live here: the host, user and key come from the `szyk-zoner`
# entry in ~/.ssh/config on the machine that runs this (see site/README.md).
# Usage: site/deploy.sh [--dry-run]
set -euo pipefail
cd "$(dirname "$0")"

HOST_ALIAS="${SZYK_HOST_ALIAS:-szyk-zoner}"
REMOTE_DIR="${SZYK_REMOTE_DIR:?set SZYK_REMOTE_DIR to the web root on Zoner, e.g. /home/deb4030058/<web root>}"

# The ROVE sample pack is gitignored but deployed from disk; make sure it exists.
[ -d assets/samples ] || echo "warning: assets/samples is missing (run node tools/make_sample_pack.mjs)" >&2

# --delete keeps the host identical to this folder; --dry-run shows what would change.
rsync -avz --delete --exclude-from=.deployignore "${@}" ./ "${HOST_ALIAS}:${REMOTE_DIR}/"
