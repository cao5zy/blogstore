#!/usr/bin/env bash
# ──────────────────────────────────────────────────────────────────
# BlogStore Remote Deployment Script
# ──────────────────────────────────────────────────────────────────
# Rsync source to remote (excludes build artifacts). After this
# script completes, log into the remote and run:
#   micro_proxy start
#
# micro_proxy will run setup.sh automatically before building.
#
# Usage:
#   ./scripts/remote-deploy.sh
#
# The script prompts interactively for required values. To skip
# prompts (CI / automation), export env vars beforehand:
#   REMOTE_HOST=vps.example.com ./scripts/remote-deploy.sh
#
# Env vars (all optional; script prompts when unset):
#   REMOTE_HOST         — SSH host
#   REMOTE_USER         — SSH user (default: ubuntu)
#   REMOTE_PROJECT_DIR  — remote project path (default: ~/apps/blogstore)
#   RSYNC_IGNORE        — rsync exclude file (default: .rsyncignore)
#   RSYNC_OPTS          — extra rsync options (default: -avz --delete)
# ──────────────────────────────────────────────────────────────────
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
PROJECT_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"

# ── Interactive prompt helper ────────────────────────────────────
# Usage: prompt VAR_NAME "Description" "default_value"
# If VAR_NAME is already set in env, keeps it silently.
# Otherwise prompts the user with the default shown; empty input
# uses the default.
prompt() {
    local var_name="$1"
    local desc="$2"
    local default="$3"

    if [ -n "${!var_name:-}" ]; then
        return 0
    fi

    if [ -t 0 ]; then
        read -r -p "${desc} [${default}]: " input
        if [ -z "${input}" ]; then
            input="${default}"
        fi
        printf -v "${var_name}" '%s' "${input}"
    else
        printf -v "${var_name}" '%s' "${default}"
    fi
}

# ── Gather config ────────────────────────────────────────────────
# Defaults are set here; prompt() uses them as fallback when env
# is empty and running interactively.
DEFAULT_REMOTE_HOST=""
DEFAULT_REMOTE_USER="ubuntu"
DEFAULT_REMOTE_PROJECT_DIR="~/apps/blogstore"

REMOTE_HOST="${REMOTE_HOST:-}"
prompt REMOTE_HOST "Remote SSH host"               "${DEFAULT_REMOTE_HOST}"
prompt REMOTE_USER "Remote SSH user"               "${DEFAULT_REMOTE_USER}"
prompt REMOTE_PROJECT_DIR "Remote project dir"     "${DEFAULT_REMOTE_PROJECT_DIR}"

: "${RSYNC_IGNORE:=.rsyncignore}"
: "${RSYNC_OPTS:=-avz --delete}"

echo ""
echo "============================================"
echo " BlogStore Remote Deploy"
echo "============================================"
echo " Remote host:   ${REMOTE_USER}@${REMOTE_HOST}"
echo " Project dir:   ${REMOTE_PROJECT_DIR}"
echo ""

# ── Rsync source to remote ──────────────────────────────────────
echo "Syncing project files to ${REMOTE_HOST}..."
rsync ${RSYNC_OPTS} \
    --exclude-from="${PROJECT_ROOT}/${RSYNC_IGNORE}" \
    "${PROJECT_ROOT}/" \
    "${REMOTE_USER}@${REMOTE_HOST}:${REMOTE_PROJECT_DIR}/"
echo "✓ Rsync complete"

echo ""
echo "============================================"
echo " Deployment finished"
echo "============================================"
echo ""
echo " Next step:"
echo "   ssh ${REMOTE_USER}@${REMOTE_HOST}"
