# blog store

## 技术栈
- Rust + Axium + SQLite + MinIO
- SQLite: 存储博客的相关字段以及博客数据
- MinIO: 存储博客中的引用文件信息，如图片和视频文件

## 项目结构

- `crates/cli`: cli端，用于上传博客文件
- `crates/server`: server端，用于管理博客文件
- `crates/core`: 公共库
- `crates/minio`: 对象存储

## 功能需求参考
- 系统的功能需求和使用说明，参考 [README.md](README.md)
- **维护代码和修改功能时**，先评估是否与已有功能冲突
- 如果冲突，停下来找用户一起决策，不要自行取舍

启动本地环境: `./scripts/local-dev.sh` — 详见 [本地开发指南](docs/local-development.md)

当前任务状态: 查看 [TODO.md](TODO.md)

### TODO 工作流规则
- **开始新任务前**：回顾 TODO.md 中「已完成」部分，检查新任务是否与已完成的决定/变更冲突
- **完成任务后**：更新 TODO.md，将完成项移至「已完成」并保留最近 10 条，同步更新「当前进行中」状态
- 如果新任务与既有完成内容冲突，先确认取舍再动手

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

## Test Documentation

| #                                          | Document                 | Purpose                                          |
| ------------------------------------------ | ------------------------ | ------------------------------------------------ |
| [TP-0001](docs/test-verification-plan.md)  | Test & Verification Plan | **蓝本** — 新增功能前，在这里规划哪些可以自动化测试、哪些需要人工验证、分层策略和执行顺序 |
| [TEST-RECORD-0001](docs/testing-record.md) | Testing Coverage Record  | **记录** — 实现完成后，记录实际测试覆盖情况、文件结构、关键决策和已修复的 bug     |

### 如何使用
- **新增功能前** → 参考 `TP-0001` 的分层思路（单元 → 集成 → E2E）规划测试策略，更新计划文档
- **新增功能后** → 参考 `TEST-RECORD-0001` 的文件结构和测试模式编写测试，然后更新记录文档
- **当前基线**：153 tests 覆盖 core (80) + server (36) + cli (37)

