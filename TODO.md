# 工作状态跟踪

> 最后更新：2026-08-29

## 当前进行中

<!-- 正在进行的工作项 -->

（暂无）

## 计划中

<!-- 已规划但尚未开始的任务，按优先级排列 -->

（暂无）

## 已完成

<!-- 近期完成的任务，保留最近 10 条 -->

- 2026-08-29 default_retention_days 支持浮点小数天（如 0.5=12h）：config/CLI/multipart 字段与 DB 层统一改为 f64，显式拒绝 NaN/±inf，校验范围 [1 分钟, 365 天]（下限 1/1440 天，防止取整为 0 秒导致立即过期），保留期换算取整到秒（chrono::Duration::try_seconds，溢出转错误而非 panic），同步 ADR-0009/README/example.toml。
- 2026-08-28 新增静态站点托管功能：完成 ADR-0009 决策记录，同步 README/TODO/AGENTS 文档；功能规格包括 zip 上传、入口层级解析、HTML 入口选择、1–365 天过期懒删除、CSP sandbox 安全头、CLI `upload-site`、配置项 `[static_sites]` 等。
- 2026-08-26 修复 CLI `--update` 路径缺陷：`UpdatePostPayload` 增加 `file_ids`/`draft` 字段；提取 `save_post_relations` 共享 helper（create/update 共用 tags + file linking）；新增 `clear_post_files` DB 函数（更新时先清后连）；`update_post` SQL 增加 status 列更新；CLI client/main 适配新签名。176 项测试全过。
- 2026-08-13 修正文档与代码脱节：README/ADR/示例配置中的 env 变量名改为实际生效的双下划线形式 `BLOGSTORE__SECTION__KEY`（dumbo_config 0.3.4 默认分隔符，已实测验证）；CLI 部分删除无效的 env 说明（`BLOGSTORE_CLI_SERVER_API_URL` 等因 config crate 分隔符规则无法映射到 `api_url`/`api_key` 字段），改为只讲文件配置；README 的 API 章节改为「`/api` 前缀 + 相对路径」呈现。
- 2026-08-09 复盘落地：新增 `scripts/smoke-minio.sh` 全新 MinIO 启动冒烟测试（自动建桶 + 就绪断言，已验证通过）；`scripts/local-dev.sh` 增加桶存在性自检（`ensure_bucket`，信息性提示，已验证持久化/全新两种场景）；TP-0001 将桶自动创建测试项升级为 🤖 脚本化。
- 2026-08-09 修复 MinIO 桶不存在时启动失败：`crates/core/src/storage.rs` 改为用 HTTP 状态码（404）判断桶缺失，替代对错误字符串的子串匹配；MinIO 对 `head_bucket` 404 返回空响应体（SDK 显示 "service error"）导致自动建桶被跳过。已在全新 MinIO 上本地复现并验证修复，153 项测试全过。

## 待决策

<!-- 需要讨论或确认的设计/技术决策 -->

（暂无）

## 已知问题

<!-- 已发现但暂不修复的 bug 或技术债 -->

（暂无）
