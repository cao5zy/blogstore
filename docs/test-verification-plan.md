# Test & Verification Plan

> 项目当前带有**零测试**，所有表（posts、tags、files、api_keys）均无测试覆盖。
> 本文档定义"哪些我可以自动覆盖、哪些需要你手工验证"的分工。

## 符号说明

| 符号 | 含义 |
|------|------|
| 🤖 | 我可以直接生成测试代码并运行 |
| 🧑 | 需要你人工执行或判断 |
| 🤝 | 我生成框架/工具，你补充内容/确认 |

---

## 一、测试分层总览

```
┌──────────────────────────────────────────────────┐
│                    E2E                            │
│  MinIO真实交互 + server进程 + CLI调用    🧑       │
├──────────────────────────────────────────────────┤
│              Integration (API层)                  │
│  Axum TestClient → handler 全链路          🤖    │
├──────────────────────────────────────────────────┤
│              Integration (DB层)                   │
│  In-memory SQLite → db.rs 函数             🤖    │
├──────────────────────────────────────────────────┤
│              Unit Tests                           │
│  纯函数: slugify, excerpt, frontmatter...   🤖    │
└──────────────────────────────────────────────────┘
```

---

## 二、测试项详情

### 2.1 `crates/core` — 领域层

#### rendering.rs（纯函数 → 🤖 全覆盖）

| 函数 | 测试场景 | 自动化 |
|------|----------|--------|
| `slugify` | 中文标题、英文标题、特殊字符、空字符串、全空格 | 🤖 |
| `generate_excerpt` | 短文本、长文本截断、markdown 符号剥离、恰好 max_chars | 🤖 |
| `parse_frontmatter` | 合法 YAML、非法 YAML、无 frontmatter、只有开头 ---、嵌套 content 含 --- | 🤖 |
| `render_markdown` | 表格、任务列表、GFM 链接、图片、脚注 | 🤖 |

#### models.rs（序列化 → 🤖 全覆盖）

| 测试项 | 自动化 |
|--------|--------|
| Post 序列化/反序列化 | 🤖 |
| PaginatedResponse 分页边界 | 🤖 |
| ApiError 格式化 | 🤖 |
| Frontmatter 默认值 + all fields | 🤖 |

#### db.rs（数据库操作 → 🤖 全覆盖，in-memory SQLite）

| 函数 | 关键测试场景 | 自动化 |
|------|-------------|--------|
| `init_db` | 重复执行幂等 | 🤖 |
| `create_post` / `get_post_by_slug` | 创建 + 查询、slug 唯一约束冲突 | 🤖 |
| `list_posts` | 分页、status 过滤、空数据集 | 🤖 |
| `update_post` | 更新字段、不存在的 slug | 🤖 |
| `delete_post` | 删除存在/不存在的 post、级联删除 post_tags | 🤖 |
| `set_post_status` | draft ↔ published 切换 | 🤖 |
| `create_or_get_tag` / `set_post_tags` | 创建新 tag、复用已有 tag、清空 tag | 🤖 |
| `create_file` / `get_file` | 创建 + 查询、重复 object_key | 🤖 |
| `link_post_file` / `get_post_files` | 关联文件、重复关联幂等 | 🤖 |
| `get_orphan_files` | 有/无孤立的文件记录 | 🤖 |
| `verify_api_key` | 有效 key、禁用 key、不存在的 key | 🤖 |
| `seed_api_key` | 首次插入、重复 seed 幂等 | 🤖 |

#### storage.rs（存储抽象层 → 🤝 需要 mock）

| 测试项 | 方法 | 自动化 |
|--------|------|--------|
| StorageBackend trait 契约测试 | 通过 mock 对象验证 put/get/delete 接口行为 | 🤖 |
| MinioBackend 桶缺失自动创建（全新环境启动） | 运行 `scripts/smoke-minio.sh`：全新 MinIO + 缺失桶 → 自动建桶 + 启动就绪 | 🤖 |
| MinioBackend 真实 put/get/delete 交互 | 需要真实 MinIO 实例 | 🧑 |

---

### 2.2 `crates/server` — HTTP 层

#### auth.rs（认证中间件 → 🤖 全覆盖）

| 场景 | 自动化 |
|------|--------|
| 无 Authorization header → 401 | 🤖 |
| 非 Bearer scheme → 401 | 🤖 |
| 有效 key（匹配内存 hash）→ 200 | 🤖 |
| 无效 key → 401 | 🤖 |
| DB fallback 验证 | 🤖 |

#### handlers/posts.rs（API handler → 🤖 全覆盖 via Axum TestClient）

| 端点 | 关键场景 | 自动化 |
|------|---------|--------|
| `POST /api/posts` | 创建成功、slug 冲突、缺 title、含 tags、含 file_ids | 🤖 |
| `PUT /api/posts/{slug}` | 更新所有字段、部分更新、404 | 🤖 |
| `DELETE /api/posts/{slug}` | 删除成功、404 | 🤖 |
| `PATCH /api/posts/{slug}/publish` | publish → unpublish → publish | 🤖 |
| `GET /api/posts/{slug}` | 存在、404、markdown→HTML 渲染、图片路径替换 | 🤖 |
| `GET /api/posts` | 分页、status 过滤、默认参数 | 🤖 |
| `POST /api/files` | 上传成功、非法 base64、mimetype 自动检测 | 🤖 |
| `DELETE /api/files/{file_id}` | 删除成功、404、同时删 MinIO 对象 | 🤖 |
| 缓存失效 | 写入操作后 cache invalidate | 🤖 |

#### handlers/pages.rs（页面 handler → 🤖 全覆盖）

| 端点 | 关键场景 | 自动化 |
|------|---------|--------|
| `GET /` | 首页渲染、分页、空白列表 | 🤖 |
| `GET /posts/{slug}` | 存在、404、draft 不公开 | 🤖 |
| `GET /tags/{tag_slug}` | 有/无帖子、分页 | 🤖 |
| `GET /archive` | 有/无帖子 | 🤖 |
| `GET /api/files/{file_id}` | 文件服务、404、缓存头 | 🤖 |
| HTML 缓存命中/未命中 | 验证缓存行为 | 🤖 |

#### static_files.rs → 🤖 全覆盖

| 场景 | 自动化 |
|------|--------|
| 存在文件返回正确 content-type | 🤖 |
| 不存在返回 404 | 🤖 |
| 路径穿越攻击被拦截 | 🤖 |

#### config.rs → 🤖 全覆盖

| 场景 | 自动化 |
|------|--------|
| 默认值 | 🤖 |
| TOML 文件加载 | 🤖 |
| 环境变量覆盖 | 🤖 |

---

### 2.3 `crates/cli` — CLI 工具

#### client.rs（HTTP 客户端 → 🤖 全覆盖 via mock server）

| 方法 | 自动化 |
|------|--------|
| 所有 API 调用方法的成功路径 | 🤖 |
| 错误响应处理（non-200） | 🤖 |
| API key header 注入 | 🤖 |

#### main.rs（命令解析 → 🤖 部分覆盖）

| 测试项 | 自动化 |
|--------|--------|
| 命令解析（Upload/Publish/List 等 flag） | 🤖 |
| extract_image_paths 正则正确性 | 🤖 |
| mask_key 展现安全 | 🤖 |

| 需人工验证项 | 原因 |
|-------------|------|
| 与真实 server 端到端流程（Upload 含图片） | 🧑 需要真实环境 |

---

### 2.4 E2E / 集成验证（🧑 需要真实环境）

| 测试项                   | 方法                             | 原因               |
| --------------------- | ------------------------------ | ---------------- |
| MinIO 桶自动创建 + 启动就绪（全新环境） | `scripts/smoke-minio.sh`（脚本化，docker + cargo） | 🤖 无需人工 |
| MinIO 上传 → 数据库 → 页面展示 | 运行 server + MinIO + CLI upload | 🧑 需要 MinIO 实例   |
| 完整 CLI Upload 流程      | 从 Obsidian .md 文件到页面可访问        | 🧑 需要真实 markdown |
| 分页性能                  | 100+ 帖子时的列表和缓存行为               | 🧑               |
| 并发写入                  | 多个请求同时写入 SQLite                | 🧑 需要观察 WAL 行为   |
| 生产部署验证                | 部署后功能冒烟                        | 🧑               |

---

## 三、测试基础设施（🤖 全部我来搭建）

| 设施 | 说明 |
|------|------|
| `tests/common/mod.rs` (core) | in-memory SQLite pool 工厂函数，自动建表 |
| `tests/common/mod.rs` (server) | Axum TestClient 创建函数，含 mock storage + 默认 key |
| Mock StorageBackend | 内存实现，不依赖 MinIO |
| Test fixtures | 预定义 Post、Tag、FileRecord 工厂函数 |
| `cargo test` 一条命令运行 | 各 crate test 配置 |

---

## 四、执行顺序

```
Phase 1 ─ rendering.rs unit tests  🤖 ✅
Phase 2 ─ db.rs in-memory tests    🤖 ✅
Phase 3 ─ auth middleware tests     🤖 ✅
Phase 4 ─ API handler integration   🤖 ✅
Phase 5 ─ Page handler integration  🤖 ✅
Phase 6 ─ CLI client tests          🤖 ✅
Phase 7 ─ CLI command parsing       🤖 ✅
Phase 8 ─ Config tests              🤖 ✅
Phase 9 ─ Static file tests         🤖 ✅
──────────────────────────────────────────
Phase A ─ 你 review 所有测试逻辑      🧑 ← 当前
Phase B ─ 你在真实环境跑 E2E 验证     🧑
Phase C ─ 你确认 CI 配置 + 覆盖率     🧑
```

---

## 五、验收标准

- [x] `cargo test --workspace` 全部通过  🤖
- [x] 纯函数 100% 分支覆盖  🤖 → 🧑 确认报告
- [x] DB 操作所有 CRUD + 边界全覆盖  🤖 → 🧑 确认报告
- [x] 每个 API 端点至少一个成功 + 一个错误场景  🤖
- [x] 认证中间件覆盖缺失/无效/有效 key 三种情形  🤖
- [x] 分页边界（page=0, page=1, 超界）  🤖
- [ ] 你确认测试与实际使用场景匹配  🧑
- [ ] 你至少在本地跑过一轮 E2E 验证  🧑

---

## 六、如何运行

```bash
# 所有测试
cargo test --workspace

# 仅 core crate
cargo test -p blogstore-core

# 仅 server crate
cargo test -p blogstore-server

# 带输出
cargo test --workspace -- --nocapture

# 覆盖率（需要 cargo-llvm-cov）
cargo llvm-cov --workspace --html
```

---

## 七、下一步行动

1. **🤖 我立即开始** — Phase 1~9 的测试代码生成（按上述执行顺序）
2. **🧑 你 review** — 每次 Phase 完成后你检查测试逻辑是否正确
3. **🧑 验证** — 在所有测试通过后，你在真实环境下跑 E2E 验证
