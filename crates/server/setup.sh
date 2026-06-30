#!/usr/bin/env bash
# ──────────────────────────────────────────────────────────────────
# setup.sh — Prepare build context for micro_proxy deployment
# ──────────────────────────────────────────────────────────────────
# Copies workspace dependencies into .docker/ so the Dockerfile can
# build inside the crates/server/ build context without reaching up
# to the parent directory.
#
# micro_proxy runs this automatically before docker build.
#
# Resulting .docker/ layout:
#   .docker/
#   ├── Cargo.toml     ← workspace root (cli member removed)
#   ├── Cargo.lock
#   └── crates/
#       └── core/      ← server's only workspace dependency
#
# The server crate itself is the build context — Dockerfile copies
# it directly into /app/crates/server/.
# ──────────────────────────────────────────────────────────────────
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
PROJECT_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"
DOCKER_DIR="${SCRIPT_DIR}/.docker"

echo "=== setup.sh: preparing build context ==="

# Clean up from previous build
rm -rf "${DOCKER_DIR}"
mkdir -p "${DOCKER_DIR}/crates"

# ── Step 1: Copy workspace root files ───────────────────────────
cp "${PROJECT_ROOT}/Cargo.toml" "${DOCKER_DIR}/Cargo.toml"
cp "${PROJECT_ROOT}/Cargo.lock" "${DOCKER_DIR}/Cargo.lock"
echo "  → Copied workspace Cargo.toml + Cargo.lock"

# ── Step 2: Copy dependent crates ───────────────────────────────
cp -r "${PROJECT_ROOT}/crates/core" "${DOCKER_DIR}/crates/core"
echo "  → Copied crates/core/"

# ── Step 3: Remove cli from workspace members ───────────────────
# CLI is not needed for server build. Handle three cases:
#   - ", \"crates/cli\""  → trailing member
#   - "\"crates/cli\", "  → leading member
#   - "\"crates/cli\""    → sole member
if [ "$(uname)" = "Darwin" ]; then
    sed -i '' 's/, *"crates\/cli"//; s/"crates\/cli", *//; s/"crates\/cli"//' "${DOCKER_DIR}/Cargo.toml"
else
    sed -i 's/, *"crates\/cli"//; s/"crates\/cli", *//; s/"crates\/cli"//' "${DOCKER_DIR}/Cargo.toml"
fi
echo "  → Removed cli from workspace members"

echo "=== setup.sh: done ==="
