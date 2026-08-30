# 工作状态跟踪

> 最后更新：2026-09-02

## 当前进行中

<!-- 正在进行的工作项 -->

（暂无）

## 计划中

<!-- 已规划但尚未开始的任务，按优先级排列 -->

（暂无）

## 已完成

<!-- 近期完成的任务，保留最近 10 条 -->

- 2026-09-02 `public_url` 文档显著化：README Page Routes 增加醒目提示（未设置时订阅仍能成功，但文章链接为纯路径、阅读器打不开，sitemap 违反协议必须绝对 URL）、配置注释措辞由「Optional」改为「Required in production for usable feeds/sitemaps」、Deployment Production Binary 增加一行配置提醒；blogstore.example.toml 注释同步。纯文档变更，无代码改动。
- 2026-09-02 页脚订阅链接：`base.html` 页脚全站增加可见订阅入口（内联 SVG RSS 图标 + 「RSS 订阅」文字，指向 `{base_url}/atom.xml`），样式跟随页脚次级配色（text-secondary，hover 转 accent），深色模式/响应式自动适配。补齐 head rel=alternate 机器发现之外的普通读者可见订阅入口。ADR-0010 修订登记，README Features 同步。258 tests 全绿。
- 2026-09-01 Atom feed + sitemap（ADR-0010）：`/atom.xml`（`/feed.xml` 同文档别名）+ `/sitemap.xml`，Atom 1.0 only、最近 20 篇已发布、excerpt-only；新增可选 `[site] public_url`（绝对 URL 拼接，未设置时 path-absolute + 启动 warn）；base.html 加 rel=alternate discovery；复用 moka 缓存（写路径 invalidate_all 覆盖）、独立 handler 不碰 views；XML 手写 + xml_escape，无新依赖。258 tests 全绿（新增 29：core 5 + server 单元 13 + 集成 11）。同步 README（Features/Page Routes/Configuration/env/Frontmatter date 修正/项目结构）、AGENTS.md ADR 表与测试基线、TEST-RECORD-0001、TP-0001 人工验证清单。
- 2026-08-30 博客底部访问量统计展示：posts 表新增 views 列（探测式 ALTER 迁移，幂等）+ PostDetail.views（serde(default)，CLI 兼容）+ 文章页底部占位符替换展示（缓存外计数，缓存命中也计数；草稿/404/爬虫 UA 不计数）+ JSON API 只读返回 views。同步修订 ADR-0003（加列迁移模式）、README（schema 章节修正 + API 示例）。全量测试通过。
- 2026-08-29 default_retention_days 支持浮点小数天（如 0.5=12h）：config/CLI/multipart 字段与 DB 层统一改为 f64，显式拒绝 NaN/±inf，校验范围 [1 分钟, 365 天]（下限 1/1440 天，防止取整为 0 秒导致立即过期），保留期换算取整到秒（chrono::Duration::try_seconds，溢出转错误而非 panic），同步 ADR-0009/README/example.toml。
- 2026-08-28 新增静态站点托管功能：完成 ADR-0009 决策记录，同步 README/TODO/AGENTS 文档；功能规格包括 zip 上传、入口层级解析、HTML 入口选择、1–365 天过期懒删除、CSP sandbox 安全头、CLI `upload-site`、配置项 `[static_sites]` 等。
- 2026-08-26 修复 CLI `--update` 路径缺陷：`UpdatePostPayload` 增加 `file_ids`/`draft` 字段；提取 `save_post_relations` 共享 helper（create/update 共用 tags + file linking）；新增 `clear_post_files` DB 函数（更新时先清后连）；`update_post` SQL 增加 status 列更新；CLI client/main 适配新签名。176 项测试全过。
- 2026-08-13 修正文档与代码脱节：README/ADR/示例配置中的 env 变量名改为实际生效的双下划线形式 `BLOGSTORE__SECTION__KEY`（dumbo_config 0.3.4 默认分隔符，已实测验证）；CLI 部分删除无效的 env 说明（`BLOGSTORE_CLI_SERVER_API_URL` 等因 config crate 分隔符规则无法映射到 `api_url`/`api_key` 字段），改为只讲文件配置；README 的 API 章节改为「`/api` 前缀 + 相对路径」呈现。
- 2026-08-09 复盘落地：新增 `scripts/smoke-minio.sh` 全新 MinIO 启动冒烟测试（自动建桶 + 就绪断言，已验证通过）；`scripts/local-dev.sh` 增加桶存在性自检（`ensure_bucket`，信息性提示，已验证持久化/全新两种场景）；TP-0001 将桶自动创建测试项升级为 🤖 脚本化。
- 2026-08-09 修复 MinIO 桶不存在时启动失败：`crates/core/src/storage.rs` 改为用 HTTP 状态码（404）判断桶缺失，替代对错误字符串的子串匹配；MinIO 对 `head_bucket` 404 返回空响应体（SDK 显示 "service error"）导致自动建桶被跳过。已在全新 MinIO 上本地复现并验证修复，153 项测试全过。

## 待决策

<!-- 需要讨论或确认的设计/技术决策 -->

- 2026-09-02 【订阅页 `/subscribe`】feature 规划（路线 A 已确认，待选型与排期）
  - **背景**：RSS 只覆盖装了阅读器的小众读者，博客与普通读者的关系仍弱；邮件是唯一「零门槛 + 可主动触达」的大众通道，但自建邮件投递（送达率/垃圾箱/退订合规/持续运维）对自托管个人博客不划算。
  - **路线 A（已确认）**：第三方 feed→email。服务器端**不新增任何邮件发送能力**；第三方服务轮询已有的 `/atom.xml`，发现新条目即代为向订阅者发信（含退订合规）。博客侧只新增一个订阅页。feed（ADR-0010）即本 feature 的基础设施，已就绪。
  - **工作范围**：① 新增 `/subscribe` 页面模板（RSS 地址 + 用法说明 + 邮件订阅表单/第三方嵌入代码）；② 首页/页脚入口（现有页脚「RSS 订阅」链接可改为指向订阅页）；③ 注册第三方服务并获取嵌入代码；④ README/ADR 文档同步。
  - **明确不做**：路线 B 自建邮件（订阅者表 + double opt-in + 邮件 API + 退订合规）——除非日后订阅规模使「名单自有」价值超过运维成本；feed 两条路线通用，不返工。
  - **待决策点**：① 第三方服务选型对比（候选 follow.it / FeedBlitz / Blogtrottr：免费额度、品牌标识、数据可导出性）；② 订阅页路由命名（`/subscribe` vs 其他）；③ 页脚链接指向是否从 `/atom.xml` 改为 `/subscribe`。
  - **已知风险**：订阅者名单存于第三方（通道自有性打折）；免费版带品牌标识；服务关停风险（FeedBurner 前车之鉴）。

## 已知问题

<!-- 已发现但暂不修复的 bug 或技术债 -->

（暂无）
