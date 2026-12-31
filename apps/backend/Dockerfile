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
# Engine embeds this SQL at compile time to check the ledger after replay.
COPY scripts/postgres/ledger_invariants.sql ./scripts/postgres/ledger_invariants.sql

# Empty by default, so a production image has no faucet and no signing code.
# Local compose passes `--features test-tools`. The signer and the MPC binaries
# are built by Dockerfile.mpc. Do not add `hot-signer` here.
ARG CARGO_FEATURES=""
RUN cargo build --release --bin backend --bin init_exchange --bin vault_token_renewer --bin custodyd --bin fiatd --bin mock_bank $CARGO_FEATURES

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
    curl \
    && rm -rf /var/lib/apt/lists/*

# Copy binaries
COPY --from=builder /app/target/release/backend /usr/local/bin/backend
COPY --from=builder /app/target/release/init_exchange /usr/local/bin/init_exchange
COPY --from=builder /app/target/release/vault_token_renewer /usr/local/bin/vault_token_renewer
COPY --from=builder /app/target/release/custodyd /usr/local/bin/custodyd
COPY --from=builder /app/target/release/fiatd /usr/local/bin/fiatd
COPY --from=builder /app/target/release/mock_bank /usr/local/bin/mock_bank

# Copy config to the path expected by CARGO_MANIFEST_DIR (compiled into binary).
# Internal books use config.toml (USDC). Vietnam books use config.vn.toml (VND).
ARG BACKEND_CONFIG=config.toml
COPY --from=builder /app/apps/backend/${BACKEND_CONFIG} /app/apps/backend/config.toml

ENV HOST=0.0.0.0
ENV PORT=8888
EXPOSE 8888

# Health check
HEALTHCHECK --interval=30s --timeout=3s --start-period=10s --retries=3 \
    CMD curl -f http://localhost:8888/api/health || exit 1

# Run backend server
CMD ["backend"]
