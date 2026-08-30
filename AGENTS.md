# blog store

## 技术栈
- Rust + Axum + SQLite + MinIO
- SQLite: 存储博客的相关字段以及博客数据
- MinIO: 存储博客中的引用文件信息，如图片和视频文件

## 项目结构

- `crates/cli`: cli端，用于上传博客文件
- `crates/server`: server端，用于管理博客文件
- `crates/core`: 公共库
- `crates/minio`: 对象存储

## Oracle

### 角色定位
深度推理与架构决策专家。不写代码，只做分析和判断。

### 必须分配给 Oracle 的场景（强制规则）
以下场景中，orchestrator 必须将任务分配给 oracle，不得自行处理或直接交给 fixer：

1. **架构决策**：模块划分、技术选型、设计模式选择
2. **方案权衡**：存在 ≥2 种可行方案需要对比取舍
3. **复杂调试**：bug 原因不明，需要假设-验证式推理
4. **重构策略**：跨模块/跨层级的重构规划
5. **代码审查**：对已有代码的质量、安全性、可维护性做深度评估
6. **性能分析**：需要推理瓶颈根因而非直接改代码

### 判断口诀
> 如果一个任务需要"先想清楚再动手"，就必须先经过 oracle。
> 如果一个任务可以"直接动手"，则交给 fixer 或 explorer。
## 功能需求参考
- 系统的功能需求和使用说明，参考 [README.md](README.md)
- 修改代码前后与文档/任务状态的对齐流程，见下文「修改工作流闭环」

## 修改工作流闭环（每次代码修改必须执行）

代码修改前后必须执行「冲突检查 → 文档同步」闭环。**通用流程由全局 skill `change-closure` 提供，修改代码前必须加载该 skill。** 本项目在其默认约定之上的具体落地：

- **冲突检查对象**：README.md 相关章节（Features、Page Routes、API Endpoints / API Reference、Configuration、CLI Usage、Frontmatter Reference、Project Structure）、`docs/adr/`（见下文 Architecture Decisions 表）、TODO.md「已完成」部分
- **ADR 登记**：新增 / 修订的 ADR 须登记到本文件的 Architecture Decisions 表格
- **任务日志**：TODO.md，完成项移至「已完成」（保留最近 10 条），同步更新「当前进行中」

启动本地环境: `./scripts/local-dev.sh` — 详见 [本地开发指南](docs/local-development.md)

当前任务状态: 查看 [TODO.md](TODO.md)

## Architecture Decisions

| #                                                                         | Decision                                 |
| ------------------------------------------------------------------------- | ---------------------------------------- |
| [ADR-0001](docs/adr/ADR-0001-rendering-strategy-and-content-model.md)     | Rendering Strategy and Content Model     |
| [ADR-0002](docs/adr/ADR-0002-project-structure-and-crate-organization.md) | Project Structure and Crate Organization |
| [ADR-0003](docs/adr/ADR-0003-database-design.md)                          | Database Design                          |
| [ADR-0004](docs/adr/ADR-0004-file-storage-backend-abstraction.md)         | File Storage Backend Abstraction         |
| [ADR-0005](docs/adr/ADR-0005-api-design-authentication-and-caching.md)    | API Design, Authentication, and Caching  |
| [ADR-0006](docs/adr/ADR-0006-cli-tool-design.md)                          | CLI Tool Design                          |
| [ADR-0007](docs/adr/ADR-0007-deployment-strategy.md)                      | Deployment Strategy                      |
| [ADR-0008](docs/adr/ADR-0008-unicode-safe-string-truncation)              | Unicode safe string truncation           |
| [ADR-0009](docs/adr/ADR-0009-static-site-hosting.md)                       | Static Site Hosting                      |
| [ADR-0010](docs/adr/ADR-0010-atom-feed-and-sitemap.md)                     | Atom Feed and Sitemap                    |

## Test Documentation

| #                                          | Document                 | Purpose                                          |
| ------------------------------------------ | ------------------------ | ------------------------------------------------ |
| [TP-0001](docs/test-verification-plan.md)  | Test & Verification Plan | **蓝本** — 长期有效的测试分层思路（单元 → 集成 → E2E）与人工验证清单（🧑 项） |
| [TEST-RECORD-0001](docs/testing-record.md) | Testing Coverage Record  | **记录** — 实现完成后，记录实际测试覆盖情况、关键决策和已修复的 bug     |

### 如何使用
- **新增功能前** → 参考 `TP-0001` 的分层思路（单元 → 集成 → E2E）规划测试策略；引入新的人工验证项时，同步到 `TP-0001` 的人工验证清单
- **完成修改后**（新增或变更了测试时）→ 参考 `TEST-RECORD-0001` 的测试模式编写测试，并同步更新记录文档（总览测试数、相关决策）
- **当前基线**：258 tests 覆盖 core (114) + server (79) + cli (65)

