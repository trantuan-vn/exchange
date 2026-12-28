# ADR — Bảo mật 0: kiểm kê secret và biên tin cậy

**Ngày:** 09/12/2026
**Cập nhật Bảo mật 1:** mật khẩu database không còn trong file commit. Workload đọc qua Vault. Xem [ADR Bảo mật 1](adr-bao-mat-1-secrets.md).
**Cập nhật Bảo mật 5:** nợ Turnkey trên frontend đã gỡ. Đăng nhập khách là WebAuthn/passkey. Xem [ADR Bảo mật 5](adr-bao-mat-5-passkey.md).
**Sổ:** Việt Nam
**Đọc cùng:** [09 lệnh bảo mật](09-lenh-bao-mat-vault-mpc.md) mục Bảo mật 0, [kiến trúc](kien-truc-vault-kms-hsm-mpc-cex.md) mục 1, 2, 8, 16, [05 bảo mật](../core/05-kien-truc-bao-mat.md)

Bước này chỉ kiểm kê và chốt biên. Chưa có Vault, KMS, HSM, cụm MPC. Turnkey còn trong cây frontend vì chưa có đường đăng nhập thay thế.

Tài liệu này không ghi giá trị khóa, mật khẩu thật, organization id, hay project id.

## 1. Quyết định đã chốt

Những câu sau hết mơ hồ. Không còn phương án “tạm dùng SaaS ngoài lãnh thổ cho sổ Việt Nam”.

1. Sổ Việt Nam không dùng Turnkey và không dùng custody/wallet SaaS ngoài lãnh thổ để giữ khóa, ký rút, hay làm ví nhúng. Mã Turnkey còn lại là **nợ gỡ** ở Bảo mật 5, không phải đường được duyệt.
2. Ví nóng, ấm, lạnh của sàn thuộc **MPC self-hosted trong lãnh thổ Việt Nam** (Bảo mật 4). `SimSigner` và `KeyFileSigner` là lớp thử nghiệm hiện có, không phải cách giữ khóa production.
3. Khóa phía khách thuộc **WebAuthn/passkey + phiên máy chủ** (Bảo mật 5). Sàn không giữ seed khách. Khôi phục tài khoản đi qua KYC. `passkeyAuth` trong `TurnkeyProvider` là passkey của vendor, không phải đường này.
4. `PII_KEY` và `PII_HMAC_KEY` là vật liệu khóa của hồ sơ, đích **KMS** (DEK bọc bởi KEK; Bảo mật 2). KEK có thể đi qua HSM ở Bảo mật 3. Không giữ hai khóa này dài hạn trong env của bản vận hành.
5. Mật khẩu Postgres và ClickHouse là secret vận hành, đích **Vault** (credential động theo workload; Bảo mật 1).
6. API nghiệp vụ không giữ private key ký rút và không gọi MPC node. Binary `signer` là tiến trình ký riêng. `custodyd` phát, không ký.

## 2. Cố ý chưa chốt

Mục 16.2 của kiến trúc vẫn mở. Bước này không chọn vendor.

| Việc                                                                       | Ai chốt, khi nào                                |
| -------------------------------------------------------------------------- | ----------------------------------------------- |
| DC riêng, cloud nội địa, hay hybrid — miễn vùng khóa/ký nằm trong lãnh thổ | Hạ tầng, trước Bảo mật 1 triển khai thật        |
| Sản phẩm Vault/KMS, model HSM, chứng nhận, số thiết bị                     | Security và hạ tầng, trong Bảo mật 1–3          |
| Engine MPC, ngưỡng t-of-n, số site                                         | Security sau thẩm định, ở Bảo mật 4             |
| RTO/RPO từng lớp                                                           | Vận hành, trước Bảo mật 6                       |
| Quy trình phê duyệt và break-glass chi tiết                                | Pháp chế và vận hành, trước khi ký tài sản thật |

Ràng buộc không chờ các dòng trên: onshore, và không phụ thuộc Turnkey.

## 3. Kiểm kê

Cột **Đích** dùng đúng lớp ở kiến trúc mục 8: Vault, KMS, HSM, MPC, IAM, hoặc không thuộc.

`config.toml` và `config.vn.toml` chỉ có token và thị trường. Không có secret. CI (`.github/workflows/tests.yml`, `.github/actions/setup/action.yml`) không khai báo secret; `SQLX_OFFLINE=true`, không có URL database. Không có SMTP, không có URL/khóa RPC chain, không có JWT signing key, không có OAuth client secret trong repo. Khi các thứ đó xuất hiện, SMTP/OAuth/RPC credential về Vault, JWT signing key về KMS/HSM, không commit.

### 3.1 Đã commit — mật khẩu dev tĩnh

Giá trị trong các file này là mật khẩu local `password`, không phải secret production. Vẫn là mật khẩu dài hạn nằm trong mã nguồn.

| Tên                                      | Chỗ                                                             | Đích  | Ghi chú                                                                                        |
| ---------------------------------------- | --------------------------------------------------------------- | ----- | ---------------------------------------------------------------------------------------------- |
| `PG_URL`                                 | `apps/backend/.env.defaults`, `docker-compose.yaml` (`backend`) | Vault | Backend đọc biến này (`apps/backend/src/db/pg/mod.rs`). User/password tĩnh trong chuỗi kết nối |
| `POSTGRES_PASSWORD`                      | `docker-compose.yaml` (`postgres`)                              | Vault | Cùng họ với `PG_URL`                                                                           |
| `CH_PASSWORD`                            | `apps/backend/.env.defaults`, `docker-compose.yaml`             | Vault | `apps/backend/src/db/ch/mod.rs`. Rỗng thì client không gửi password (test)                     |
| `CH_USER`                                | cùng các file trên                                              | Vault | Định danh đi kèm password                                                                      |
| `CLICKHOUSE_PASSWORD`, `CLICKHOUSE_USER` | `docker-compose.yaml`, `.devcontainer/devcontainer.json`        | Vault | Biến của image ClickHouse và devcontainer                                                      |
| `DATABASE_URL`                           | `.devcontainer/devcontainer.json`                               | Vault | Devcontainer đặt tên này. Backend đang đọc `PG_URL`, không đọc `DATABASE_URL`                  |

`CH_URL`, `CLICKHOUSE_URL`, `EXCHANGE_URL` là địa chỉ dịch vụ, không thuộc lớp khóa.

### 3.2 Khóa hồ sơ và khóa ký nóng — không commit giá trị

| Tên            | Chỗ đọc                                                              | Đích        | Ghi chú                                                                                                                                                                                                     |
| -------------- | -------------------------------------------------------------------- | ----------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `PII_KEY`      | `apps/backend/src/kyc/crypto.rs`, cửa `VENUE_ID=vn` trong `venue.rs` | KMS         | AES-256-GCM, 32 byte. Hiện là một khóa trần trong env, chưa envelope, chưa `key_id`                                                                                                                         |
| `PII_HMAC_KEY` | cùng chỗ                                                             | KMS         | HMAC-SHA256 định danh. Phải khác `PII_KEY`. Không dùng chung với khóa ký rút                                                                                                                                |
| `KYC_STORE`    | `kyc`, compose mount `./data/kyc`                                    | không thuộc | Đường dẫn. Nội dung là hồ sơ đã seal, không phải khóa. `data/kyc/` nằm trong `.gitignore`                                                                                                                   |
| `HOT_KEY_FILE` | chỉ `apps/backend/src/bin/signer.rs`                                 | MPC         | Đường dẫn file ngoài git worktree. `KeyFileSigner` từ chối file nằm trong worktree và từ chối file ngắn hơn 32 byte. Chữ ký hiện tại là HMAC-SHA256, không phải khóa chain. Bảo mật 4 thay bằng `MpcSigner` |
| `SimSigner`    | `apps/backend/src/custody/signer.rs`, feature `test-tools`           | MPC         | Không giữ khóa. Chữ ký là SHA-256 thân `sim:`. Chỉ test                                                                                                                                                     |

`VENUE_ID`, `HOST`, `PORT`, `SIGNER_TICK_MS`, `CUSTODY_TICK_MS`, `FIAT_TICK_MS`, `METRICS_ADDR`, `CUSTODYD_METRICS_ADDR`, `FIATD_METRICS_ADDR`, `CUSTODY_CHAIN`, `TRUST_PROXY`, `ENGINE_FAULT`, `BOTS_CONFIG` là cấu hình vận hành, không thuộc lớp khóa.

Test giai đoạn B và C gán `PII_KEY` / `PII_HMAC_KEY` bằng khóa giả trong process test. Đó không phải vật liệu production.

### 3.3 File local bị gitignore — có giá trị, không đưa vào git

`.gitignore` có `.env`. `.dockerignore` chặn `.env` ở context build, trừ ngoại lệ ở mục 4.

| File                 | Biến đang có trên máy làm việc                                                                                                     | Đích                                                    |
| -------------------- | ---------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------- |
| `.env` (gốc repo)    | `VENUE_ID`, `PII_KEY`, `PII_HMAC_KEY`, `KYC_STORE`                                                                                 | Khóa hồ sơ → KMS. `VENUE_ID` và `KYC_STORE` không thuộc |
| `apps/frontend/.env` | `NEXT_PUBLIC_ORGANIZATION_ID`, `NEXT_PUBLIC_AUTH_PROXY_CONFIG_ID`, `NEXT_PUBLIC_WALLETCONNECT_PROJECT_ID`, cùng URL API và cờ test | Nợ gỡ Bảo mật 5. Xem mục 4                              |

`docker-compose.yaml` nạp `.env` gốc vào service `backend`, `bots`, và `frontend`. Khóa hồ sơ vì vậy đang vào môi trường process bot và frontend, dù hai process không đọc chúng. Bảo mật 1 tách policy: mỗi binary một tập secret. Chưa sửa compose ở bước này.

## 4. Nợ Turnkey — gỡ ở Bảo mật 5

Không xóa ở bước này. Chưa có WebAuthn/passkey + `POST /api/session` thay thế. Không thêm import mới.

`@turnkey/react-wallet-kit` khai báo trong `apps/frontend/package.json`.

| Chỗ                                                         | Việc đang làm                                                                                                                    |
| ----------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------- |
| `apps/frontend/src/lib/providers/turnkey-provider.tsx`      | `TurnkeyProvider`. Đọc `NEXT_PUBLIC_ORGANIZATION_ID`, `NEXT_PUBLIC_AUTH_PROXY_CONFIG_ID`, `NEXT_PUBLIC_WALLETCONNECT_PROJECT_ID` |
| `apps/frontend/src/lib/providers/index.tsx`                 | Bọc cây React bằng `TurnkeyProviderWrapper`                                                                                      |
| `apps/frontend/src/app/layout.tsx`                          | CSS `@turnkey/react-wallet-kit/styles.css`                                                                                       |
| `apps/frontend/src/components/shell/AccountChip.tsx`        | `useTurnkey`                                                                                                                     |
| `apps/frontend/src/components/FaucetDialog.tsx`             | `useTurnkey`                                                                                                                     |
| `apps/frontend/src/components/account/AccountView.tsx`      | `useTurnkey`                                                                                                                     |
| `apps/frontend/src/components/trade-panel/SubmitButton.tsx` | `useTurnkey`                                                                                                                     |
| `apps/frontend/.env.example`                                | Ba biến trên để trống, đã ghi là legacy                                                                                          |
| `apps/frontend/Dockerfile`                                  | `ARG`/`ENV` cho ba biến. Build inline `NEXT_PUBLIC_*` vào bundle client                                                          |
| `docker-compose.yaml`                                       | Build-arg cùng tên, lấy từ env máy                                                                                               |
| `.dockerignore`                                             | Dòng `!apps/frontend/.env` cố ý đưa file local vào context để Next inline cấu hình Turnkey                                       |

WalletConnect (Reown) chỉ phục vụ đường ví ngoài của Turnkey. `NEXT_PUBLIC_WALLETCONNECT_PROJECT_ID` không phải khóa custody. Gỡ cùng Turnkey nếu đường đó không còn. Không dùng project id này làm identity sổ Việt Nam.

Backend, `signer`, `custodyd`, `fiatd` không import Turnkey và không gọi API Turnkey.

## 5. Biên tin cậy lúc này

| Biên (kiến trúc 3.1) | Thực tế trong repo                                                                                        | Lệch so với đích                                                                          |
| -------------------- | --------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------- |
| Ứng dụng             | `backend` nhận lệnh. Frontend khách. Bot nói HTTP với API                                                 | Frontend còn SDK ví ngoài lãnh thổ. Bot và frontend đang nhận env có khóa hồ sơ (mục 3.3) |
| Secret               | Chưa có Vault. Secret là env, compose, và file khóa                                                       | Mật khẩu dev nằm trong git. Khóa hồ sơ là biến tĩnh                                       |
| Mật mã               | AES-GCM và HMAC chạy trong process backend, khóa từ env                                                   | Chưa có KMS/HSM. Ứng dụng đang nắm khóa seal                                              |
| Custody              | `signer` tách process, chỉ ký yêu cầu `approved` trong hạn mức. `custodyd` không ký. Chain giả trong test | Khóa nóng là một file HMAC, chưa phải cụm MPC. Không có participant, không có share       |
| Audit                | `audit_log` của các giai đoạn sản phẩm đã đóng                                                            | Pipeline bất biến Vault/KMS/MPC là Bảo mật 6                                              |

Khớp lệnh và sổ cái không giữ khóa ví. Điều đó giữ nguyên.

## 6. Không làm ở bước này

- Không dựng Vault, KMS, HSM, MPC.
- Không xóa `@turnkey/*`, không đổi chip đăng nhập.
- Không đổi bút toán, không đổi `hot_per_tx`.
- Không đưa giá trị từ `.env` local vào git.

Bước kế tiếp trong [hàng đợi](10-thu-tu-lenh.md) là `Làm bảo mật 1`.
