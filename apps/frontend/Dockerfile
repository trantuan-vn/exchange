# Stage 1: Builder
FROM oven/bun:1 AS builder

WORKDIR /app

# Copy workspace root package files first
COPY package.json bun.lock* ./

# Copy workspace member package files
COPY apps/frontend/package.json ./apps/frontend/
COPY packages/sdk-typescript/package.json ./packages/sdk-typescript/

# Install dependencies (workspace aware)
RUN bun install --frozen-lockfile

# Copy shared schemas (needed for SDK generation)
COPY packages/shared ./packages/shared

# Copy SDK source
COPY packages/sdk-typescript ./packages/sdk-typescript

# Build the SDK first (generates types and compiles)
RUN cd packages/sdk-typescript && bun run build

# Copy frontend source
COPY apps/frontend ./apps/frontend

# Set working directory to frontend app
WORKDIR /app/apps/frontend

ARG NEXT_PUBLIC_API_URL
ARG NEXT_PUBLIC_WS_URL
ARG NEXT_PUBLIC_ORGANIZATION_ID
ARG NEXT_PUBLIC_AUTH_PROXY_CONFIG_ID
ARG NEXT_PUBLIC_WALLETCONNECT_PROJECT_ID
ARG NEXT_PUBLIC_WALLETCONNECT_PROJECT_URL
ARG NEXT_PUBLIC_TEST_TOOLS

ENV NEXT_TELEMETRY_DISABLED=1

# Compose interpolates these args from the repo-root .env, which is often empty.
# The real values are in apps/frontend/.env. An empty process env would override
# that file, so drop blank args and let Next load it. Non-empty args (CI) still win.
RUN set -eu; \
    if [ -z "${NEXT_PUBLIC_API_URL:-}" ]; then unset NEXT_PUBLIC_API_URL; fi; \
    if [ -z "${NEXT_PUBLIC_WS_URL:-}" ]; then unset NEXT_PUBLIC_WS_URL; fi; \
    if [ -z "${NEXT_PUBLIC_ORGANIZATION_ID:-}" ]; then unset NEXT_PUBLIC_ORGANIZATION_ID; fi; \
    if [ -z "${NEXT_PUBLIC_AUTH_PROXY_CONFIG_ID:-}" ]; then unset NEXT_PUBLIC_AUTH_PROXY_CONFIG_ID; fi; \
    if [ -z "${NEXT_PUBLIC_WALLETCONNECT_PROJECT_ID:-}" ]; then unset NEXT_PUBLIC_WALLETCONNECT_PROJECT_ID; fi; \
    if [ -z "${NEXT_PUBLIC_WALLETCONNECT_PROJECT_URL:-}" ]; then unset NEXT_PUBLIC_WALLETCONNECT_PROJECT_URL; fi; \
    if [ -z "${NEXT_PUBLIC_TEST_TOOLS:-}" ]; then unset NEXT_PUBLIC_TEST_TOOLS; fi; \
    bun run build

# Stage 2: Runtime
FROM oven/bun:1-slim

WORKDIR /app

# Copy built application from builder (monorepo structure)
COPY --from=builder /app/apps/frontend/.next/standalone ./
COPY --from=builder /app/apps/frontend/.next/static ./apps/frontend/.next/static
COPY --from=builder /app/apps/frontend/public ./apps/frontend/public

ENV HOSTNAME=0.0.0.0
ENV PORT=3000

EXPOSE 3000

# In monorepo, server.js is at apps/frontend/server.js within standalone output
CMD ["bun", "apps/frontend/server.js"]
