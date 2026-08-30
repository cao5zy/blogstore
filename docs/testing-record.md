# Testing Coverage Record

> 创建于 2026-07-20，最后核对 2026-09-01（`cargo test --workspace` 实测）。记录 blogstore 项目的测试实现情况，作为新增功能时参考的测试基线。
>
> 测试文件的组织可直接查看 `crates/*/src/` 与 `crates/*/tests/`，本文不重复记录，避免同步负担。

## 总览

| Crate | 测试数 | 类型 | 框架 |
|-------|--------|------|------|
| `blogstore-core` | 114 | 单元测试 (inline, `#[cfg(test)]`) | `#[tokio::test]` / `#[sqlx::test]`, in-memory SQLite |
| `blogstore-server` | 79 | 单元 + 集成测试 (`tests/*.rs`) | Axum TestClient, MockStorage |
| `blogstore-cli` | 65 | 单元 + 集成测试 | Mock axum server |
| **总计** | **258** | — | — |

## 关键实现决策

### 1. Server crate 重构为 lib + bin
原 `main.rs` 包含路由构建逻辑，测试无法访问。将 `create_app()` 和 `AppState` 移到 `lib.rs`，`main.rs` 调用 `blogstore_server::create_app()`。Axum 集成测试通过 `lib.rs` 导出创建 TestClient。

### 2. CLI crate 重构为 lib + bin
原 `cli/src/` 只有 `main.rs`，集成测试 (`tests/client.rs`) 无法引用内部模块。新增 `lib.rs` 导出 `pub mod client; pub mod config;`，`main.rs` 改为 `use blogstore_cli::client;`。

### 3. Mock 策略
- **Server 测试**: `MockStorage` 实现 `StorageBackend` trait（纯内存 HashMap），固定 mock 模板，随机端口启动 Axum server
- **CLI 测试**: 启动 Axum mock server 响应对应 API 路由，验证请求头和响应解析

### 4. 数据库测试
所有 db.rs 测试标注 `#[sqlx::test]`，每个测试通过 `setup_pool()` 独立创建 in-memory SQLite 池（`PRAGMA foreign_keys=ON` + `init_db()` 建表），测试间天然隔离，并行执行安全。

### 5. Config 默认值
`config.rs` 各 sub-config 手动实现 `Default` 以匹配 `#[serde(default = "...")]` 的值。避免 `derive(Default)` 给出空字符串导致测试与运行时行为不一致。

### 6. MinIO 全新环境冒烟脚本
`scripts/smoke-minio.sh`：启动无数据卷的全新 MinIO 容器 + 构建并运行 server，断言「检测到桶缺失 → 自动创建 → 启动就绪」。修复 2026-08-09 线上事故（全新 MinIO 上桶缺失检测失败导致启动崩溃）后新增，防止该路径再次回归。改动 `crates/core/src/storage.rs` 的桶检测逻辑时必须运行。`scripts/local-dev.sh` 另含桶存在性提示（`ensure_bucket`，信息性不阻断）。

### 7. Static Site Hosting
Static site hosting 完成后新增测试覆盖：

- `blogstore-core`: `static_sites` 表/schema、CRUD helper、配置校验测试
- `blogstore-server`: `tests/static_sites.rs` 集成测试，包括：过期清理（直接修改 DB `expires_at` 触发 lazy expiry）、zip 路径穿越防护、大小/数量限制、percent-encoded 路径、multipart zip 上传与删除
- `blogstore-cli`: zip 打包逻辑、mock-server 上传路径解析与 URL 拼接测试

关键决策：

- Lazy expiry 以 DB 删除为仲裁：请求时发现过期先删 DB 记录，再尽力清理 MinIO 对象，返回 `410 Gone`
- 传输格式限定为单个 zip 的 `multipart/form-data`，CLI 本地把目录打成 zip 再上传
- 响应头 `Content-Security-Policy: sandbox allow-scripts allow-forms allow-popups`（不含 `allow-same-origin`）

### 8. Atom Feed and Sitemap
Atom feed + sitemap（ADR-0010）完成后新增测试覆盖：

- `blogstore-core`: feed/sitemap 窄查询测试（`recent_published_posts_for_feed`、`published_posts_for_sitemap`、`max_updated_at_published`、`sitemap_tags`）
- `blogstore-server`: `handlers/feed.rs` 纯函数单测（`xml_escape` 含 `& <` 与中文标题、Atom/sitemap 渲染）+ 4 个 `public_url` 配置单测 + `tests/feed_sitemap.rs` 11 个集成测试：空站 200、草稿排除/发布/取消发布的缓存失效、条目上限 20、`/feed.xml` 与 `/atom.xml` body+Content-Type 一致、`base_url` 前缀与 discovery 标签、views 不增加、sitemap 排除静态站点前缀与分页、`public_url` 绝对/相对 URL

关键决策：

- XML 手写 + `xml_escape`，不引 XML crate、不用模板；纯函数可直接单测
- feed/sitemap 复用页面 moka 缓存（`/feed.xml` 与 `/atom.xml` 共用 key），写路径 `invalidate_all()` 自动覆盖
- 独立 handler 不经过 `post_handler`，浏览量天然隔离（集成测试断言）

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

`cargo test --workspace`（或 `-p <crate>` 按 crate 运行）；覆盖率需 `cargo-llvm-cov`：`cargo llvm-cov --workspace --html`
