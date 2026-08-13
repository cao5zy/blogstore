# 本地开发环境启动指南

## 前置条件

- Docker（用于运行 MinIO）
- Rust toolchain（`cargo`）

## 首次配置

```bash
cp blogstore.example.toml blogstore.toml
```

## 启动

```bash
# 完整启动：MinIO + Server
./scripts/local-dev.sh

# 只启动 MinIO
./scripts/local-dev.sh --minio

# 停止 MinIO
./scripts/local-dev.sh --stop
```

Ctrl+C 退出时自动清除脚本启动的 MinIO 容器。

## 默认端口与服务

| 服务 | 地址 | 凭证 |
|---|---|---|
| blogstore Server | `http://localhost:8080` | — |
| MinIO API | `http://localhost:9000` | `minioadmin` / `minioadmin` |
| MinIO Console | `http://localhost:9001` | `minioadmin` / `minioadmin` |

## 环境变量覆盖

| 变量 | 默认值 | 说明 |
|---|---|---|
| `SERVER_PORT` | `8080` | 服务端口 |
| `MINIO_PORT` | `9000` | MinIO API 端口 |
| `MINIO_CONSOLE_PORT` | `9001` | MinIO Console 端口 |
| `MINIO_ROOT_USER` | `minioadmin` | MinIO 用户名 |
| `MINIO_ROOT_PASSWORD` | `minioadmin` | MinIO 密码 |
| `MINIO_DATA_DIR` | `./data/minio` | MinIO 数据持久化目录 |

## 数据存储

- SQLite 数据库：`data/blogstore.db`（首次启动自动创建）
- MinIO 文件：`data/minio/`（Docker volume 挂载）

## 运行测试

```bash
# 全部测试
cargo test --workspace

# 按 crate
cargo test -p blogstore-core
cargo test -p blogstore-server
cargo test -p blogstore-cli

# MinIO 全新环境启动冒烟（自动建桶 + 启动就绪，需 docker）
./scripts/smoke-minio.sh
```

> 冒烟脚本复现线上事故场景：全新 MinIO（无桶）+ server 启动，断言桶被自动创建且服务就绪。改动 `storage.rs` 的桶检测逻辑后必须运行（见 `docs/testing-record.md` 修复记录）。

## Remote Deployment via micro_proxy

远端 VPS 部署基于 [micro_proxy](https://github.com/caozy/micro_proxy) 平台，通过 `micro-app-development` skill 规范进行配置。

### 部署文件清单

| 文件 | 用途 |
|---|---|
| `scripts/remote-deploy.sh` | rsync 同步项目源码到远端 |
| `crates/server/Dockerfile` | 多阶段 Rust 构建，从 `.docker/` 读取 workspace 依赖 |
| `crates/server/setup.sh` | 将 workspace 依赖（Cargo.toml、Cargo.lock、core）复制到 `.docker/` 临时目录 |
| `crates/server/clean.sh` | 构建后清理 `.docker/` 目录 |
| `crates/server/micro-app.yml` | blogstore 微应用配置（API 类型，路由 `/blog-store`） |
| `crates/server/.env` | 服务运行时环境变量（micro_proxy 自动注入容器） |
| `crates/minio/micro-app.yml` | MinIO 依赖（Internal 类型，container_name: blogstore-minio） |
| `.dockerignore` | Docker 构建上下文排除项 |
| `.rsyncignore` | rsync 同步排除项 |

### 部署流程

**1. 同步源码到远端：**

```bash
./scripts/remote-deploy.sh <remote_user@host> <remote_app_dir>
```

脚本仅做 rsync — 读取 `.rsyncignore` 排除 target/、.git、本地配置等，同步项目源码到远端微应用目录。

**2. 远端构建并启动：**

```bash
# SSH 登录远端后
micro_proxy start
```

`micro_proxy start` 自动执行：
1. 调用 `setup.sh` → 将 workspace 依赖（`Cargo.toml`/`Cargo.lock` + `core` crate）复制到 `.docker/` 临时目录，并 patch workspace members（去 `crates/` 前缀 + 移除 `cli`）
2. 执行 `Dockerfile` 多阶段构建 — 从 `.docker/` 读取 workspace 文件，fabricate `cli` 最小化 stub 使 Cargo 能解析 workspace
3. 调用 `clean.sh` → 删除 `.docker/`
4. 启动容器，挂载 `/data` volume

### 配置一致性要点

部署配置与 server 代码之间通过以下约定保持一致性：

- `micro-app.yml` routes `["/blog-store"]` ↔ `.env` `BASE_URL=/blog-store` ↔ server `nest(base_url)`
- `volume target /data` ↔ `Dockerfile` `WORKDIR /data` ↔ `.env` `DATABASE_PATH=/data/blogstore.db`
- `container_name: blogstore-minio` ↔ `.env` `BLOGSTORE__MINIO__ENDPOINT=http://blogstore-minio:9000`
- `setup.sh` 通过 `../..` 推导 workspace 根目录，将 `Cargo.toml`/`Cargo.lock` + `core` crate 复制到 `.docker/`，patch workspace members（去 `crates/` 前缀，移除 `cli`）。Dockerfile 中 fabricate 最小化 `cli` stub 使 Cargo 能解析 workspace

### 添加新依赖

如果 `crates/server/Cargo.toml` 新增了 workspace 内其他 crate 的依赖，需要在 `setup.sh` 中同步添加对应的 `cp -r` 搬运逻辑。如果依赖 crate 不在 workspace members 中但 server 需要它，还需在 `.docker/Cargo.toml` 的 members 中补上。
