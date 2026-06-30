# Testing Coverage Record

> 创建于 2026-07-20。记录 blogstore 项目的测试实现情况，作为新增功能时参考的测试基线。

## 总览

| Crate | 测试数 | 类型 | 框架 |
|-------|--------|------|------|
| `blogstore-core` | 80 | 单元测试 (inline, `#[cfg(test)]`) | `#[tokio::test]`, in-memory SQLite |
| `blogstore-server` | 36 | 集成测试 (`tests/*.rs`) | Axum TestClient, MockStorage |
| `blogstore-cli` | 37 | 单元 + 集成测试 | Mock axum server |
| **总计** | **153** | — | — |

## 测试文件结构

```
crates/core/src/
├── rendering.rs   ── 26 tests  (slugify, excerpt, frontmatter, markdown, template)
├── models.rs      ── 14 tests  (serde round-trip, defaults)
└── db.rs          ── 40 tests  (CRUD, pagination, tags, files, API keys, cascade)

crates/server/tests/
├── common/mod.rs  ── Test helpers (MockStorage, test templates, server startup)
├── auth.rs        ── 5 tests  (middleware: no header, bad key, valid key, DB fallback)
├── posts_api.rs   ── 15 tests (create, update, delete, publish, list, upload file)
├── pages_api.rs   ── 10 tests (index, post page, tag page, archive, 404, draft hidden)
├── config.rs      ── 4 tests  (defaults, TOML deserialize, partial override)
└── static_files.rs ── 2 tests (serve file, 404)

crates/cli/src/
└── main.rs        ── 24 tests (mask_key, extract_image_paths, command parsing)

crates/cli/tests/
└── client.rs      ── 13 tests (BlogstoreClient all methods via mock server)
```

## 关键实现决策

### 1. Server crate 重构为 lib + bin
原 `main.rs` 包含路由构建逻辑，测试无法访问。将 `create_app()` 和 `AppState` 移到 `lib.rs`，`main.rs` 调用 `blogstore_server::create_app()`。Axum 集成测试通过 `lib.rs` 导出创建 TestClient。

### 2. CLI crate 重构为 lib + bin
原 `cli/src/` 只有 `main.rs`，集成测试 (`tests/client.rs`) 无法引用内部模块。新增 `lib.rs` 导出 `pub mod client; pub mod config;`，`main.rs` 改为 `use blogstore_cli::client;`。

### 3. Mock 策略
- **Server 测试**: `MockStorage` 实现 `StorageBackend` trait（纯内存 HashMap），固定 mock 模板，随机端口启动 Axum server
- **CLI 测试**: 启动 Axum mock server 响应对应 API 路由，验证请求头和响应解析

### 4. 数据库测试
所有 db.rs 测试使用 in-memory SQLite (`SqlitePool::connect(":memory:")`)，每次测试前 `init_db()` 建表。操作间通过 shared pool 隔离，并行执行安全。

### 5. Config 默认值
`config.rs` 各 sub-config 手动实现 `Default` 以匹配 `#[serde(default = "...")]` 的值。避免 `derive(Default)` 给出空字符串导致测试与运行时行为不一致。

### 6. MinIO 全新环境冒烟脚本
`scripts/smoke-minio.sh`：启动无数据卷的全新 MinIO 容器 + 构建并运行 server，断言「检测到桶缺失 → 自动创建 → 启动就绪」。修复 2026-08-09 线上事故（全新 MinIO 上桶缺失检测失败导致启动崩溃）后新增，防止该路径再次回归。改动 `crates/core/src/storage.rs` 的桶检测逻辑时必须运行。`scripts/local-dev.sh` 另含桶存在性提示（`ensure_bucket`，信息性不阻断）。

## 修复的 Bug

| Bug | 根因 | 修复 |
|-----|------|------|
| slugify 连续空格变成多个 `-` | `split_whitespace()` 在空格已被映射为 `-` 后无法折叠 | 新增连字符折叠步骤 |
| config 默认值测试失败 | `derive(Default)` 给空字符串，不匹配生产 serde default | 手动实现 `Default` |
| template_render_error 测试 panic | 模板语法错误在构造函数 `add_template_owned` 时 panic | 改用运行时错误模板 `{{ bad() }}` |
| frontmatter invalid YAML 测试误判 | `"title: unclosed string"` 是合法 YAML | 改用 `title: *bad_ref` 触发 YAML 解析错误 |
| client 集成测试 404 | axum 0.7 用 `:param` 语法而非 `{param}` | 修正路由路径 |
| client 测试状态隔离 | `test_app()` 创建了两个 `MockState` 实例 | 改为 `Arc::clone` 共享同一实例 |
| MinIO 桶不存在时启动失败（远程部署） | MinIO 对 `head_bucket` 404 返回空响应体，SDK 错误 Display 为 "service error"，子串匹配 `NotFound`/`NoSuchBucket`/`404` 落空，自动建桶被跳过 | 改用 HTTP 状态码判断：`e.raw_response().map(|r| r.status().as_u16()) == Some(404)` 才建桶；错误消息附带状态码便于排查 |

## 如何运行

```bash
# 全部测试
cargo test --workspace

# 按 crate
cargo test -p blogstore-core
cargo test -p blogstore-server
cargo test -p blogstore-cli

# 覆盖率（需 cargo-llvm-cov）
cargo llvm-cov --workspace --html
```
