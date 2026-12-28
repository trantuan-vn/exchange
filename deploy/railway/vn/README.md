# Railway — sổ `vn`

Bộ này deploy sổ Việt Nam. Không bật `test-tools`. Không dùng faucet. Bot USDC trên `vn` đứng idle.

Mỗi service Railway trỏ một file `.railway.toml` trong thư mục này. Root directory của repo giữ nguyên; Dockerfile nằm trong `apps/`.

## Service

| Service        | File                          | Dockerfile                       |
| -------------- | ----------------------------- | -------------------------------- |
| backend        | `backend.railway.toml`        | `apps/backend/Dockerfile`        |
| frontend       | `frontend.railway.toml`       | `apps/frontend/Dockerfile`       |
| frontend-admin | `frontend-admin.railway.toml` | `apps/frontend_admin/Dockerfile` |
| bots           | `bots.railway.toml`           | `apps/bots/Dockerfile`           |

Postgres và ClickHouse dùng plugin Railway hoặc instance riêng. Backend đọc `PG_HOST` / `CH_HOST`, không đọc `DATABASE_URL`.

Vault phải có trước backend. Token workload mount vào `VAULT_TOKEN_DIR`. Không đưa root token vào biến môi trường của backend.

## Biến backend

Xem `env.example`. Bắt buộc: `VENUE_ID=vn`, `KYC_STORE`, `VAULT_ADDR`, `PG_HOST`, `CH_HOST`, `PASSKEY_*`.

`HSM_ENV=production` và `HSM_PROVIDER=pkcs11` trên máy thật. Lab Railway chưa có HSM thì process ký rút sẽ đóng; đừng đặt `HSM_PROVIDER=fake` trên deploy `vn` công khai.

Build backend:

- `CARGO_FEATURES` để trống
- `BACKEND_CONFIG=config.vn.toml`

## Frontend

`NEXT_PUBLIC_API_URL` và `NEXT_PUBLIC_WS_URL` là URL công khai của backend. `NEXT_PUBLIC_TEST_TOOLS` để trống.

Passkey: `PASSKEY_ORIGIN` phải khớp origin trình duyệt.

## Việc không làm trên Railway `vn`

- `CARGO_FEATURES=--features test-tools`
- Mount `config.toml` USDC
- Ghi ref `fixture:` để mở `pilot_arm`
