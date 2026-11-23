#!/usr/bin/env bash
# Deploy site/ to szyk.fi on Zoner over FTPS (lftp). The password is read from the
# macOS Keychain, never stored in the repo. One-time setup on the Mac:
#   brew install lftp
#   security add-generic-password -a 'deploy@szyk.fi' -s szyk-zoner-ftp -w   # prompts for the password
# Usage:
#   site/deploy.sh backup            download the current public_html to ~/szyk-backup-<date>
#   site/deploy.sh dry-run [--delete] show what would be uploaded (and deleted)
#   site/deploy.sh upload  [--delete] upload; --delete also removes host files not in site/
set -euo pipefail
cd "$(dirname "$0")"

HOST="${SZYK_FTP_HOST:-www74.zoner.fi}"
USER_NAME="${SZYK_FTP_USER:-deploy@szyk.fi}"
REMOTE="${SZYK_REMOTE_DIR:-/public_html}"
PASS="$(security find-generic-password -a "$USER_NAME" -s szyk-zoner-ftp -w)"

cmd="${1:-}"; shift || true
extra=""; [ "${1:-}" = "--delete" ] && extra="--delete"

# Exclude patterns come from .deployignore (comment lines skipped); entries are used as regex-safe globs.
excl=""
while IFS= read -r line; do
  case "$line" in ''|\#*) continue;; esac
  excl="$excl --exclude-glob ${line#/}"
done < .deployignore

# Homebrew's lftp often cannot find the system CA list; point it at one (verification stays on).
CA=""
for f in "$HOME/.config/szyk/ca.pem" /etc/ssl/cert.pem /opt/homebrew/etc/openssl@3/cert.pem /opt/homebrew/etc/ca-certificates/cert.pem; do
  [ -f "$f" ] && CA="$f" && break
done
[ -n "$CA" ] && cafile="set ssl:ca-file '$CA'; " || cafile=""

open="${cafile}set ftp:ssl-force true; set ftp:ssl-protect-data true; set net:max-retries 2; open -u '$USER_NAME','$PASS' $HOST"

# lftp prints full URLs, password included, in its verbose output; mask it before it reaches the screen.
mask() { sed "s#${USER_NAME//@/%40}:[^@]*@#${USER_NAME//@/%40}:***@#g"; }

case "$cmd" in
  backup)
    dest="$HOME/szyk-backup-$(date +%Y%m%d-%H%M)"; mkdir -p "$dest"
    lftp -c "$open; mirror --verbose $REMOTE '$dest'" 2>&1 | mask; echo "Saved to $dest" ;;
  dry-run)
    lftp -c "$open; mirror -R --dry-run --verbose $extra $excl . $REMOTE" 2>&1 | mask ;;
  upload)
    lftp -c "$open; mirror -R --verbose --only-newer $extra $excl . $REMOTE" 2>&1 | mask ;;
  *) echo "usage: $0 backup | dry-run [--delete] | upload [--delete]" >&2; exit 2 ;;
esac
