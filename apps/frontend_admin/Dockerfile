FROM oven/bun:1

WORKDIR /app

COPY package.json bun.lock* ./
COPY apps/frontend/package.json ./apps/frontend/
COPY apps/frontend_admin/package.json ./apps/frontend_admin/
COPY packages/sdk-typescript/package.json ./packages/sdk-typescript/

RUN bun install --frozen-lockfile

COPY apps/frontend_admin ./apps/frontend_admin

WORKDIR /app/apps/frontend_admin

ARG NEXT_PUBLIC_OPS_BASE_URL=http://127.0.0.1:8002
ENV NEXT_PUBLIC_OPS_BASE_URL=$NEXT_PUBLIC_OPS_BASE_URL
ENV NEXT_TELEMETRY_DISABLED=1

RUN bun run build

EXPOSE 3001

CMD ["bun", "run", "start"]
