# ── Multi-stage build for micro_proxy deployment ─────────────────
# Build context = crates/server/ (the micro-app directory).
# setup.sh stages workspace dependencies into .docker/ before build.
#
# Docker internal structure (retains original crates/ layout):
#   /app/
#   ├── Cargo.toml     ← workspace root (cli member removed by setup.sh)
#   ├── Cargo.lock
#   └── crates/
#       ├── core/      ← from .docker/crates/core/
#       └── server/    ← from build context (Cargo.toml, src, templates, static)

# ── Build Stage ─────────────────────────────────────────────────
FROM rust:1.93-bookworm AS build

WORKDIR /app

# ── Layer 1: manifests only (dependency caching) ────────────────
# Workspace root
COPY .docker/Cargo.toml .docker/Cargo.lock ./

# Core crate (workspace dependency)
COPY .docker/crates/core/Cargo.toml crates/core/Cargo.toml

# Server crate (from build context root)
COPY Cargo.toml crates/server/Cargo.toml

# Create stub sources for dependency pre-compilation
RUN mkdir -p crates/core/src && echo "" > crates/core/src/lib.rs && \
    mkdir -p crates/server/src && echo "fn main() {}" > crates/server/src/main.rs

# Pre-build dependencies (fetches + compiles deps into cache layer)
RUN cargo build --release -p blogstore-server 2>/dev/null || true

# ── Layer 2: real source ────────────────────────────────────────
# Core crate (real source over stubs)
COPY .docker/crates/core/ crates/core/

# Server crate (real source over stubs)
COPY src/ crates/server/src/
COPY templates/ crates/server/templates/
COPY static/ crates/server/static/

# Touch source files to invalidate Cargo's mtime-based fingerprints
# (stubs have older mtimes; touch ensures recompilation of real code)
RUN touch crates/core/src/lib.rs crates/server/src/main.rs
RUN cargo build --release -p blogstore-server

# ── Runtime Stage ──────────────────────────────────────────────
FROM debian:bookworm-slim

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    && rm -rf /var/lib/apt/lists/*

COPY --from=build /app/target/release/blogstore-server /usr/local/bin/blogstore-server

WORKDIR /data
VOLUME ["/data"]

EXPOSE 8080

ENTRYPOINT ["blogstore-server"]
