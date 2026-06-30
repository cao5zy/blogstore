# ── Build Stage ─────────────────────────────────────────────────
FROM rust:1.80-bookworm AS build

WORKDIR /build

# Cache dependencies
COPY Cargo.toml Cargo.lock* ./
COPY crates/core/Cargo.toml crates/core/
COPY crates/server/Cargo.toml crates/server/
COPY crates/cli/Cargo.toml crates/cli/
RUN mkdir crates/core/src crates/server/src crates/cli/src && \
    echo "fn main() {}" > crates/core/src/lib.rs && \
    echo "fn main() {}" > crates/server/src/main.rs && \
    echo "fn main() {}" > crates/cli/src/main.rs

# Build dependencies only (cached layer)
RUN cargo build --release 2>/dev/null || true

# Now build the actual project
COPY . .
RUN touch crates/core/src/lib.rs crates/server/src/main.rs crates/cli/src/main.rs
RUN cargo build --release

# ── Runtime Stage ──────────────────────────────────────────────
FROM debian:bookworm-slim

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    && rm -rf /var/lib/apt/lists/*

COPY --from=build /build/target/release/blogstore-server /usr/local/bin/blogstore-server
COPY --from=build /build/target/release/blogstore-cli /usr/local/bin/blogstore-cli

WORKDIR /data
VOLUME ["/data"]

EXPOSE 8080

ENTRYPOINT ["blogstore-server"]
CMD []
