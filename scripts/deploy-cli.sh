#!/usr/bin/env bash
set -euo pipefail

# ─── blogstore CLI 本地编译 & 部署 ──────────────────────────────
# 编译 crates/cli (release) 并将二进制安装到本地路径。
#
# Usage:
#   ./scripts/deploy-cli.sh              # 编译并安装到 ~/.local/bin
#   ./scripts/deploy-cli.sh --uninstall  # 卸载已安装的二进制
#   ./scripts/deploy-cli.sh --help       # 显示帮助

SCRIPT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$SCRIPT_DIR"

# ─── 配置 ────────────────────────────────────────────────────────
BINARY_NAME="blogstore-cli"
INSTALL_NAME="blogstore"
INSTALL_DIR="${INSTALL_DIR:-$HOME/.local/bin}"
CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$SCRIPT_DIR/target}"

# ─── 颜色输出 ────────────────────────────────────────────────────
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
CYAN='\033[0;36m'
NC='\033[0m'

info()  { echo -e "${CYAN}[INFO]${NC} $1"; }
ok()    { echo -e "${GREEN}[OK]${NC}   $1"; }
warn()  { echo -e "${YELLOW}[WARN]${NC} $1"; }
err()   { echo -e "${RED}[ERR]${NC}  $1"; }

# ─── 帮助 ────────────────────────────────────────────────────────
show_help() {
    cat <<EOF
blogstore CLI 本地编译 & 部署

编译 crates/cli (release mode) 并将二进制安装到本地。

用法:
  $(basename "$0") [选项]

选项:
  (无)         编译并安装到 ~/.local/bin（默认）
  --uninstall  卸载已安装的二进制
  --help       显示帮助

环境变量:
  INSTALL_DIR   安装目录             (默认: ~/.local/bin)

安装后，确保 INSTALL_DIR 在 PATH 中:
  export PATH="\$HOME/.local/bin:\$PATH"

  CLI 环境变量配置:
    优先级: 环境变量 > ./blogstore.toml > ~/.config/blogstore/config.toml > 默认值
    注意: 使用双下划线 "__" 作为层级分隔符

    BLOGSTORE_CLI__SERVER__API_URL   Server API 地址   (默认: http://localhost:8080)
    BLOGSTORE_CLI__SERVER__API_KEY   Server API 密钥   (默认: 空)

    也支持以下别名（与 server 共享配置）:
    BLOGSTORE__SERVER__API_URL       同上
    BLOGSTORE__SERVER__API_KEY       同上

    日志级别:
    RUST_LOG                       日志过滤器         (默认: warn)
                                   可选: trace, debug, info, warn, error
                                   示例: blogstore_cli=debug,reqwest=info
EOF
}

# ─── 卸载 ────────────────────────────────────────────────────────
uninstall() {
    local target="$INSTALL_DIR/$INSTALL_NAME"
    if [ -f "$target" ]; then
        rm -f "$target"
        ok "已卸载: $target"
    else
        info "未找到已安装的二进制: $target"
    fi
}

# ─── 编译 ────────────────────────────────────────────────────────
build() {
    info "正在编译 blogstore-cli (release)..."
    cargo build --release -p blogstore-cli

    local binary="$CARGO_TARGET_DIR/release/$BINARY_NAME"
    if [ ! -f "$binary" ]; then
        err "编译产物不存在: $binary"
        exit 1
    fi

    ok "编译完成: $binary"

    # 显示二进制大小
    local size
    size=$(du -h "$binary" | cut -f1)
    info "二进制大小: $size"
}

# ─── 安装 ────────────────────────────────────────────────────────
install_binary() {
    local src="$CARGO_TARGET_DIR/release/$BINARY_NAME"
    local dest="$INSTALL_DIR/$INSTALL_NAME"

    mkdir -p "$INSTALL_DIR"
    cp "$src" "$dest"
    chmod +x "$dest"

    ok "已安装: $dest"

    # 检查 PATH
    if echo "$PATH" | tr ':' '\n' | grep -q "^${INSTALL_DIR}$"; then
        ok "$INSTALL_DIR 已在 PATH 中"
    else
        warn "$INSTALL_DIR 不在 PATH 中，请添加:"
        echo ""
        echo "  export PATH=\"\$HOME/.local/bin:\$PATH\""
        echo ""
        echo "  建议添加到 ~/.zshrc 或 ~/.bashrc"
    fi

    echo ""
    echo "────────────────────────────────────────────────────"
    ok "部署完成！"
    echo ""
    echo "  使用方式:"
    echo "    $INSTALL_NAME config          # 查看当前配置"
    echo "    $INSTALL_NAME list            # 列出文章"
    echo "    $INSTALL_NAME upload post.md  # 上传文章"
    echo "    $INSTALL_NAME --help          # 查看所有命令"
    echo ""
    echo "  环境变量配置 (可选, 使用双下划线 __ 分隔):"
    echo "    export BLOGSTORE_CLI__SERVER__API_URL=http://localhost:8080"
    echo "    export BLOGSTORE_CLI__SERVER__API_KEY=your-api-key"
    echo "    export RUST_LOG=warn"
    echo "────────────────────────────────────────────────────"
}

# ─── 入口 ────────────────────────────────────────────────────────
MODE="${1:-}"

case "$MODE" in
    --uninstall)
        uninstall
        ;;
    --help|-h)
        show_help
        ;;
    "")
        build
        install_binary
        ;;
    *)
        err "未知选项: $MODE"
        show_help
        exit 1
        ;;
esac
