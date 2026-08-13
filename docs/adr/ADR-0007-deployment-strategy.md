# ADR-0007: Deployment Strategy

**Status:** Accepted  
**Date:** 2026-06-30  
**Tags:** deployment, docker

## Context

BlogStore needs to be deployable in various environments: self-hosted on a VPS, containerized with Docker, or as part of an nginx reverse proxy setup. The deployment should be simple and reproducible.

## Decision

### Build Process

- **MSRV:** Rust 1.88 (required by dependencies `time` and `idna_adapter`).
- **Cargo profile:** Release build with optimizations.
- **Output:** Two binaries — `blogstore-server` and `blogstore-cli`.

### Docker Multi-Stage Build

**Stage 1 — Build:**
- Base image: `rust:1.88-bookworm`.
- Dependencies are cached in a separate layer before copying source code, for faster rebuilds.
- Release build produces optimized binaries.

**Stage 2 — Runtime:**
- Base image: `debian:bookworm-slim` (minimal Debian, ~80MB).
- Only `ca-certificates` installed (for HTTPS connections to MinIO/S3).
- Working directory: `/data` (SQLite DB and config live here).
- Exposes port `8080`.
- Entrypoint: `blogstore-server`.

### Docker Compose Setup

Two services:

1. **blogstore** — the application server.
   - Environment variables for all configuration (overrides TOML config).
   - Depends on `minio` service (waits for healthy status).
   - Persistent volume for SQLite database.
   - Configurable via environment variables.

2. **minio** — S3-compatible object storage.
   - Official `minio/minio:latest` image.
   - Console on port `9001`.
   - Healthcheck via `mc ready local`.
   - Persistent volume for uploaded files.

### Configuration

Configuration is loaded in this priority order:

1. Environment variables with `BLOGSTORE__` prefix (e.g., `BLOGSTORE__SERVER__PORT=9090`).
2. Local `blogstore.toml` file in the working directory.
3. Default values for all settings.

**Config sections:**
- `[server]` — host, port, base_url.
- `[database]` — SQLite file path.
- `[site]` — name, description.
- `[minio]` — endpoint, bucket, credentials, region.
- `[auth]` — api_key.
- `[cache]` — max_capacity, ttl_seconds.

### Deployment Options

1. **Docker Compose (recommended):** Single `docker compose up -d` command, includes MinIO.
2. **micro_proxy remote (VPS):** See [Remote Deployment Guide](../local-development.md#remote-deployment-via-micro_proxy). Uses micro_proxy platform with `scripts/remote-deploy.sh` for rsync-based sync + Docker multi-stage build on the remote host.
3. **Manual binary:** Run `blogstore-server` directly with a `blogstore.toml` — requires external MinIO.
4. **Nginx reverse proxy:** Set `server.base_url` to subpath (e.g., `/blog`), proxy pass to the server.

### Deployment Files Quick Reference

| File | Purpose |
|---|---|
| `scripts/remote-deploy.sh` | Rsync project source to remote host (micro_proxy) |
| `crates/server/Dockerfile` | Multi-stage Rust build for micro_proxy container |
| `crates/server/setup.sh` | Prepare self-contained workspace context before Docker build |
| `crates/server/micro-app.yml` | micro_proxy app configuration |
| `deploy/minio/micro-app.yml` | MinIO dependency as Internal micro-app |
| `.dockerignore` | Docker build context excludes |
| `.rsyncignore` | rsync exclude patterns for remote sync |

The micro_proxy workflow is based on the `micro-app-development` skill (`SKILL.md`) which defines the platform's build pipeline: `micro_proxy start` calls `setup.sh` → `Dockerfile` multi-stage build → container launch.

### License

- MIT — chosen for maximum permissiveness and adoption.

## Consequences

- Pro: Docker Compose provides a one-command deployment with all dependencies.
- Pro: Multi-stage build produces a small runtime image (~80MB + binary).
- Pro: Environment variable overrides make it easy to configure in container orchestration (Kubernetes, etc.).
- Pro: Config file supports local development without Docker.
- Con: Static binary would be even simpler for some deployment scenarios (no Docker needed).
- Con: MinIO healthcheck dependency means the app waits for MinIO to be ready before starting.
- Con: SSL/TLS termination requires a reverse proxy (nginx/caddy) in front.
