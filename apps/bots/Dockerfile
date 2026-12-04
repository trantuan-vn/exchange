# Stage 1: Builder
FROM rust:1.90-bookworm AS builder
WORKDIR /app

# Install build dependencies
ARG DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y \
    -o Dpkg::Options::="--force-confdef" \
    -o Dpkg::Options::="--force-confold" \
    pkg-config \
    libssl-dev \
    curl \
    && rm -rf /var/lib/apt/lists/*

# Copy workspace manifests
COPY Cargo.toml Cargo.lock ./

# Copy all workspace members (needed for workspace dependencies)
COPY apps/backend ./apps/backend
COPY apps/bots ./apps/bots
COPY packages/sdk-rust ./packages/sdk-rust
COPY packages/test-utils ./packages/test-utils
COPY scripts/postgres/ledger_invariants.sql ./scripts/postgres/ledger_invariants.sql

# Build from workspace root (env vars injected at runtime by Railway)
RUN cargo build --release --bin bots

# Stage 2: Runtime
FROM debian:bookworm-slim AS runtime
WORKDIR /app

# Install runtime dependencies
ARG DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y \
    -o Dpkg::Options::="--force-confdef" \
    -o Dpkg::Options::="--force-confold" \
    ca-certificates \
    libssl3 \
    && rm -rf /var/lib/apt/lists/*

# Copy binary and config
COPY --from=builder /app/target/release/bots /usr/local/bin/bots
COPY --from=builder /app/apps/bots/config.toml /app/config.toml

# Set config path
ENV BOTS_CONFIG=/app/config.toml

# Run
CMD ["bots"]
