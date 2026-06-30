#!/usr/bin/env bash
set -euo pipefail

# ─── blogstore 本地开发环境 ───────────────────────────────────────
# 在本地启动 MinIO (Docker) + blogstore Server (cargo run)
#
# Usage:
#   ./scripts/local-dev.sh            # 启动 MinIO + Server
#   ./scripts/local-dev.sh --server   # 同上，显式指定
#   ./scripts/local-dev.sh --minio    # 只启动 MinIO
#   ./scripts/local-dev.sh --stop     # 停止 MinIO 容器
#   ./scripts/local-dev.sh --help     # 显示帮助

SCRIPT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$SCRIPT_DIR"

MINIO_CONTAINER="blogstore-minio"

# ─── 颜色输出 ──────────────────────────────────────────────────────
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
CYAN='\033[0;36m'
NC='\033[0m' # No Color

info()  { echo -e "${CYAN}[INFO]${NC} $1"; }
ok()    { echo -e "${GREEN}[OK]${NC}   $1"; }
warn()  { echo -e "${YELLOW}[WARN]${NC} $1"; }
err()   { echo -e "${RED}[ERR]${NC}  $1"; }

# ─── MinIO 配置 ───────────────────────────────────────────────────
MINIO_PORT=${MINIO_PORT:-9000}
MINIO_CONSOLE_PORT=${MINIO_CONSOLE_PORT:-9001}
MINIO_ROOT_USER=${MINIO_ROOT_USER:-minioadmin}
MINIO_ROOT_PASSWORD=${MINIO_ROOT_PASSWORD:-minioadmin}
MINIO_DATA_DIR=${MINIO_DATA_DIR:-"$SCRIPT_DIR/data/minio"}
BUCKET_NAME=${BUCKET_NAME:-blog-files}

# ─── Server 配置 ─────────────────────────────────────────────────
SERVER_PORT=${SERVER_PORT:-8080}

# ─── 帮助 ─────────────────────────────────────────────────────────
show_help() {
    cat <<EOF
blogstore 本地开发环境

启动 MinIO (Docker) 和/或 blogstore Server (cargo run)。

用法:
  $(basename "$0") [选项]

选项:
  --server     启动 MinIO + Server（默认）
  --minio      只启动 MinIO
  --stop       停止 MinIO 容器
  --help       显示帮助

环境变量:
  MINIO_PORT          MinIO API 端口         (默认: 9000)
  MINIO_CONSOLE_PORT  MinIO Console 端口      (默认: 9001)
  MINIO_ROOT_USER     MinIO 用户名            (默认: minioadmin)
  MINIO_ROOT_PASSWORD MinIO 密码             (默认: minioadmin)
  MINIO_DATA_DIR      MinIO 数据目录          (默认: ./data/minio)
  BUCKET_NAME         要检查的桶名            (默认: blog-files)
  SERVER_PORT         blogstore 服务端口      (默认: 8080)

首次使用前，请先复制配置文件:
  cp blogstore.example.toml blogstore.toml
EOF
}

# ─── MinIO 管理 ─────────────────────────────────────────────────

# 标记是否为"本脚本启动的 MinIO"，用于清理
MINIO_STARTED_BY_US=false

start_minio() {
    # 检查 Docker
    if ! command -v docker &>/dev/null; then
        err "Docker 未安装，请先安装 Docker"
        exit 1
    fi

    # 情况 1：我们自己的容器已在运行（之前启动的）
    if docker ps --format '{{.Names}}' | grep -q "^${MINIO_CONTAINER}$"; then
        ok "MinIO 容器 (${MINIO_CONTAINER}) 已在运行"
        MINIO_STARTED_BY_US=true
        return 0
    fi

    # 情况 2：9000 端口已被占用（其他项目的 MinIO）
    if lsof -i ":${MINIO_PORT}" -sTCP:LISTEN -P 2>/dev/null | grep -q LISTEN; then
        # 确认是 MinIO 在提供服务
        if curl -s "http://localhost:${MINIO_PORT}/minio/health/live" >/dev/null 2>&1; then
            ok "检测到端口 ${MINIO_PORT} 已有 MinIO 在运行，直接连接"
            echo ""
            echo "  MinIO API:     http://localhost:${MINIO_PORT}"
            echo "  (由外部启动，本脚本不管理其生命周期)"
            echo ""
            return 0
        else
            warn "端口 ${MINIO_PORT} 已被占用，但不是 MinIO 服务"
            warn "请关闭占用进程或通过 MINIO_PORT 环境变量指定其他端口"
            return 1
        fi
    fi

    # 情况 3：端口空闲，启动 MinIO 容器
    info "正在启动 MinIO..."
    MINIO_STARTED_BY_US=true
    mkdir -p "$MINIO_DATA_DIR"

    docker run --rm -d \
        --name "$MINIO_CONTAINER" \
        -p "${MINIO_PORT}:9000" \
        -p "${MINIO_CONSOLE_PORT}:9001" \
        -e "MINIO_ROOT_USER=${MINIO_ROOT_USER}" \
        -e "MINIO_ROOT_PASSWORD=${MINIO_ROOT_PASSWORD}" \
        -v "${MINIO_DATA_DIR}:/data" \
        minio/minio:latest \
        server /data --console-address ":9001"

    # 等待 MinIO 就绪
    info "等待 MinIO 就绪..."
    for i in $(seq 1 30); do
        if curl -s "http://localhost:${MINIO_PORT}/minio/health/live" >/dev/null 2>&1; then
            ok "MinIO 已就绪"
            echo ""
            echo "  MinIO API:     http://localhost:${MINIO_PORT}"
            echo "  MinIO Console: http://localhost:${MINIO_CONSOLE_PORT}"
            echo "  Access Key:    ${MINIO_ROOT_USER}"
            echo "  Secret Key:    ${MINIO_ROOT_PASSWORD}"
            echo ""
            return 0
        fi
        sleep 1
    done

    err "MinIO 启动超时，请检查 docker logs ${MINIO_CONTAINER}"
    return 1
}

stop_minio() {
    if docker ps -a --format '{{.Names}}' | grep -q "^${MINIO_CONTAINER}$"; then
        info "正在停止 MinIO 容器..."
        docker stop "$MINIO_CONTAINER" >/dev/null 2>&1
        ok "MinIO 容器已停止"
    else
        info "MinIO 容器 (${MINIO_CONTAINER}) 不存在，无需停止"
    fi
}

# 清理时只停我们自己启动的 MinIO（不影响外部已有的实例）
cleanup_stop_minio() {
    if "$MINIO_STARTED_BY_US" && docker ps -a --format '{{.Names}}' | grep -q "^${MINIO_CONTAINER}$"; then
        info "正在停止 MinIO 容器..."
        docker stop "$MINIO_CONTAINER" >/dev/null 2>&1
        ok "MinIO 容器已停止"
    else
        info "跳过停止 MinIO（非本脚本启动）"
    fi
}

# ─── 桶存在性检查 ────────────────────────────────────────────────
# 信息性提示，不阻断启动：storage.rs 会在 server 启动时自动创建
# 缺失的桶（曾因全新 MinIO 无桶 + 检测逻辑缺陷导致启动失败）。
ensure_bucket() {
    local bucket="${BUCKET_NAME}"

    # 本脚本管理的容器：用容器内 mc 检查
    if docker ps --format '{{.Names}}' | grep -q "^${MINIO_CONTAINER}$"; then
        if docker exec "${MINIO_CONTAINER}" sh -c \
            "mc alias set local http://127.0.0.1:9000 '${MINIO_ROOT_USER}' '${MINIO_ROOT_PASSWORD}' >/dev/null 2>&1 && mc ls local" \
            | grep -q "${bucket}/"; then
            ok "桶 '${bucket}' 存在"
        else
            warn "桶 '${bucket}' 不存在（全新 MinIO 环境）"
            warn "无需手动处理：server 启动时会自动创建（若 blogstore.toml 配置了其他桶名，请自行确认）"
        fi
    elif command -v mc &>/dev/null; then
        # 外部启动的 MinIO：本机装有 mc 则用 mc 检查
        if mc alias set local "http://localhost:${MINIO_PORT}" "${MINIO_ROOT_USER}" "${MINIO_ROOT_PASSWORD}" >/dev/null 2>&1 \
            && mc ls local 2>/dev/null | grep -q "${bucket}/"; then
            ok "桶 '${bucket}' 存在"
        else
            warn "桶 '${bucket}' 不存在（全新 MinIO 环境）"
            warn "无需手动处理：server 启动时会自动创建（若 blogstore.toml 配置了其他桶名，请自行确认）"
        fi
    else
        warn "无法验证桶 '${bucket}'（容器不可用且本机未安装 mc）— server 启动时会自动创建缺失桶"
    fi
}

# ─── Server 管理 ─────────────────────────────────────────────────
start_server() {
    echo "────────────────────────────────────────────────────"
    info "启动 blogstore Server..."
    echo "  Port:        ${SERVER_PORT}"
    echo "  MinIO:       http://localhost:${MINIO_PORT}"
    echo "  Config:      blogstore.toml"
    echo "────────────────────────────────────────────────────"
    echo ""

    # 确保数据库目录存在 (blogstore.example.toml 默认路径 data/blogstore.db)
    mkdir -p data

    if [ ! -f "blogstore.toml" ]; then
        warn "blogstore.toml 不存在，使用环境变量启动"
        BLOGSTORE_SERVER_PORT="${SERVER_PORT}" \
        BLOGSTORE_MINIO_ENDPOINT="http://localhost:${MINIO_PORT}" \
        BLOGSTORE_MINIO_BUCKET="blog-files" \
        BLOGSTORE_MINIO_ACCESS_KEY="${MINIO_ROOT_USER}" \
        BLOGSTORE_MINIO_SECRET_KEY="${MINIO_ROOT_PASSWORD}" \
        cargo run --bin blogstore-server
    else
        BLOGSTORE_MINIO_ENDPOINT="http://localhost:${MINIO_PORT}" \
        cargo run --bin blogstore-server
    fi
}

# ─── 清理（Ctrl+C 时回调） ─────────────────────────────────────
cleanup() {
    echo ""
    warn "收到中断信号，正在清理..."
    cleanup_stop_minio
    exit 0
}

# ─── 入口 ─────────────────────────────────────────────────────────
MODE="${1:---server}"

case "$MODE" in
    --server)
        # 捕获 Ctrl+C 以同时停止 MinIO
        trap cleanup SIGINT SIGTERM
        start_minio
        ensure_bucket
        start_server
        ;;
    --minio)
        start_minio
        ensure_bucket
        ;;
    --stop)
        stop_minio
        ;;
    --help|-h)
        show_help
        ;;
    *)
        err "未知选项: $MODE"
        show_help
        exit 1
        ;;
esac
