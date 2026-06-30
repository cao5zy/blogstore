#!/usr/bin/env bash
# ──────────────────────────────────────────────────────────────────
# MinIO 全新环境启动冒烟测试
# ──────────────────────────────────────────────────────────────────
# 复现生产事故场景：全新 MinIO（无任何桶）+ server 启动。
# 期望行为：server 检测到桶缺失 → 自动创建 → 启动就绪。
# 回归保护：storage.rs 中"桶缺失检测"逻辑（曾因 MinIO HEAD 404
# 空响应体 + 字符串匹配落空而失败，见 docs/testing-record.md）。
#
# Usage:
#   ./scripts/smoke-minio.sh
#
# Env vars (optional):
#   SMOKE_MINIO_PORT   MinIO API 端口 (默认: 自动选取 19000+)
#   SMOKE_SERVER_PORT  server 端口     (默认: 自动选取 18081+)
#   SMOKE_BUCKET       测试桶名        (默认: blogstore-smoke)
#
# 需要: docker, cargo。结束后自动清理容器与临时文件。
# ──────────────────────────────────────────────────────────────────
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$SCRIPT_DIR"

RED='\033[0;31m'; GREEN='\033[0;32m'; YELLOW='\033[1;33m'; CYAN='\033[0;36m'; NC='\033[0m'
info() { echo -e "${CYAN}[INFO]${NC} $1"; }
ok()   { echo -e "${GREEN}[OK]${NC}   $1"; }
warn() { echo -e "${YELLOW}[WARN]${NC} $1"; }
err()  { echo -e "${RED}[ERR]${NC}  $1"; }

CONTAINER="blogstore-smoke-minio"
BUCKET="${SMOKE_BUCKET:-blogstore-smoke}"
WORK_DIR="$(mktemp -d)"
SERVER_PID=""

cleanup() {
    if [ -n "${SERVER_PID}" ] && kill -0 "${SERVER_PID}" 2>/dev/null; then
        kill "${SERVER_PID}" 2>/dev/null || true
    fi
    docker rm -f "${CONTAINER}" >/dev/null 2>&1 || true
    rm -rf "${WORK_DIR}"
}
trap cleanup EXIT

# ── 找空闲端口 ───────────────────────────────────────────────────
find_free_port() {
    local base="$1" port
    for port in $(seq "${base}" $((base + 5))); do
        if ! lsof -i ":${port}" -sTCP:LISTEN -P 2>/dev/null | grep -q LISTEN; then
            echo "${port}"
            return 0
        fi
    done
    err "端口 ${base}-$((base + 5)) 均被占用，请用环境变量指定空闲端口"
    exit 1
}

MINIO_PORT="${SMOKE_MINIO_PORT:-$(find_free_port 19000)}"
SERVER_PORT="${SMOKE_SERVER_PORT:-$(find_free_port 18081)}"

info "冒烟测试: 全新 MinIO + 缺失桶 '${BUCKET}' → 期望自动建桶并启动"
echo "  MinIO port:  ${MINIO_PORT}"
echo "  Server port: ${SERVER_PORT}"
echo ""

# ── 1. 启动全新 MinIO（无数据卷 = 全新环境） ───────────────────
info "启动全新 MinIO 容器..."
docker run --rm -d \
    --name "${CONTAINER}" \
    -p "${MINIO_PORT}:9000" \
    -e MINIO_ROOT_USER=minioadmin \
    -e MINIO_ROOT_PASSWORD=minioadmin \
    minio/minio:latest server /data >/dev/null

info "等待 MinIO 就绪..."
for i in $(seq 1 30); do
    if curl -sf "http://localhost:${MINIO_PORT}/minio/health/live" >/dev/null 2>&1; then
        ok "MinIO 已就绪"
        break
    fi
    [ "$i" -eq 30 ] && { err "MinIO 启动超时"; exit 1; }
    sleep 1
done

# 断言：桶确实不存在（模拟事故现场）
if docker exec "${CONTAINER}" sh -c 'mc alias set l http://127.0.0.1:9000 minioadmin minioadmin >/dev/null 2>&1 && mc ls l' | grep -q "${BUCKET}/"; then
    err "前置条件失败: 桶 '${BUCKET}' 已存在，无法模拟全新环境"
    exit 1
fi
ok "前置条件: 桶 '${BUCKET}' 不存在"

# ── 2. 构建并启动 server ────────────────────────────────────────
info "构建 blogstore-server..."
cargo build --bin blogstore-server 2>&1 | tail -1

info "启动 server（指向全新 MinIO）..."
BLOGSTORE__SERVER__PORT="${SERVER_PORT}" \
BLOGSTORE__DATABASE__PATH="${WORK_DIR}/smoke.db" \
BLOGSTORE__MINIO__ENDPOINT="http://localhost:${MINIO_PORT}" \
BLOGSTORE__MINIO__BUCKET="${BUCKET}" \
BLOGSTORE__MINIO__ACCESS_KEY=minioadmin \
BLOGSTORE__MINIO__SECRET_KEY=minioadmin \
./target/debug/blogstore-server > "${WORK_DIR}/server.log" 2>&1 &
SERVER_PID=$!

# ── 3. 等待就绪标记 ─────────────────────────────────────────────
ready=0
for i in $(seq 1 30); do
    if ! kill -0 "${SERVER_PID}" 2>/dev/null; then
        err "server 进程提前退出（启动失败）"
        cat "${WORK_DIR}/server.log"
        exit 1
    fi
    if grep -q "MinIO backend ready" "${WORK_DIR}/server.log"; then
        ready=1
        break
    fi
    sleep 1
done

if [ "${ready}" -eq 0 ]; then
    err "server 未在 30s 内就绪"
    cat "${WORK_DIR}/server.log"
    exit 1
fi

# ── 4. 断言 ─────────────────────────────────────────────────────
grep -q "Creating bucket: ${BUCKET}" "${WORK_DIR}/server.log" \
    && ok "server 检测到桶缺失并自动创建" \
    || { err "server 未记录建桶动作"; cat "${WORK_DIR}/server.log"; exit 1; }

if docker exec "${CONTAINER}" sh -c 'mc alias set l http://127.0.0.1:9000 minioadmin minioadmin >/dev/null 2>&1 && mc ls l' | grep -q "${BUCKET}/"; then
    ok "MinIO 中确认桶 '${BUCKET}' 已创建"
else
    err "MinIO 中未找到桶 '${BUCKET}'"
    exit 1
fi

echo ""
echo "════════════════════════════════════════════"
echo " 冒烟测试通过 ✅  全新 MinIO 启动路径正常"
echo "════════════════════════════════════════════"
