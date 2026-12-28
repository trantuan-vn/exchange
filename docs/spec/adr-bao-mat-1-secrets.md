# ADR — Bảo mật 1: nền secret

**Ngày:** 09/12/2026
**Sổ:** Việt Nam
**Đọc cùng:** [09](09-lenh-bao-mat-vault-mpc.md) mục Bảo mật 1, [kiến trúc](kien-truc-vault-kms-hsm-mpc-cex.md) mục 4, 9, 10, [kiểm kê Bảo mật 0](adr-bao-mat-0-kiem-ke.md)

## 1. Backend đã chọn

**HashiCorp Vault, binary tự chạy trên hạ tầng trong lãnh thổ.** Không dùng HCP Vault và không dùng dịch vụ secret nào chỉ chạy ngoài Việt Nam.

Môi trường dev trong repo là bản giả lập của chính binary đó: file storage, một unseal key, TLS tắt, trong `deploy/vault/`. File đó không phải cấu hình production. Unseal, root token và audit nằm ở `data/vault/server/`, gitignore, không mount vào `backend`, `signer`, hay `custodyd`.

KMS, model HSM, engine MPC vẫn mở theo mục 16.2.

## 2. Path

Mount được tạo lúc bootstrap, không ghi giá trị vào git:

| Mount       | Việc                                                                                             |
| ----------- | ------------------------------------------------------------------------------------------------ |
| `kv/` (v2)  | Secret tĩnh                                                                                      |
| `database/` | Role động sau này. Chưa cấu hình plugin                                                          |
| `pki/`      | Mount trống. Chưa có CA                                                                          |
| `transit/`  | KEK envelope. Bảo mật 2 tạo `pii-field-encryption` và `totp-seed-encryption`, `exportable=false` |

Giá trị database và PII, khi có, nằm ở logical path:

- `kv/cex/infrastructure/postgres` — `username`, `password`, `database`
- `kv/cex/infrastructure/clickhouse` — cùng các field, `database` phải là `exchange`
- `kv/cex/iam/pii` — `hmac_key` (hex) là khóa HMAC định danh, không phải DEK. `seal_key` chỉ còn để mở bản `0x01` khi `PII_LEGACY_READ=1`. Khóa mã hóa trường nằm ở Transit, xem [Bảo mật 2](adr-bao-mat-2-envelope.md)

API KV v2 thêm đoạn `data`: policy và code dùng `kv/data/cex/...`.

Các path gợi ý ở kiến trúc mục 4.2 (`kv/cex/iam/oauth`, `smtp`, `notification`, `trading/...`, `wallet/...`, `infrastructure/observability`, `infrastructure/messaging`) được tạo với field `present=true`, không có secret.

`database/creds/<workload>` nằm trong policy. Nếu Vault trả credential thì username/password đó đè bản KV. `404` thì dùng KV. `403` thì đóng, không đọc tiếp.

Host và port không phải secret và khác nhau giữa mạng compose và máy host (`PG_HOST`, `PG_PORT`, `CH_HOST`, `CH_PORT`). URL được ghép lúc chạy.

## 3. Policy

Mỗi workload một AppRole, một policy, token chu kỳ 1 giờ. Process gia hạn token. Hết hạn hoặc Vault từ chối thì lần đọc sau đóng.

| Workload   | Được đọc                                                                        |
| ---------- | ------------------------------------------------------------------------------- |
| `backend`  | Postgres, ClickHouse, PII, `database/creds/backend`                             |
| `signer`   | Postgres, `database/creds/signer`                                               |
| `custodyd` | Postgres, `database/creds/custodyd`                                             |
| `fiatd`    | Postgres, PII, `database/creds/fiatd`                                           |
| `init`     | Postgres, ClickHouse                                                            |
| `migrate`  | Postgres, ClickHouse                                                            |
| `staff`    | Postgres, PII. Các CLI một lần dùng chung policy này vì cùng `connect_as_staff` |

`signer` và `custodyd` không có path PII. File `HOT_KEY_FILE` vẫn nằm ngoài git; Bảo mật 4 thay lớp ký.

Đăng nhập local dùng AppRole. File `role_id` / `secret_id` do bootstrap ghi vào `data/vault/tokens/`, không vào git. Production thay bằng token ngắn hạn bơm sẵn: đặt `VAULT_TOKEN_FILE`, cùng client, không đổi path. Root token không vào ứng dụng.

`PII_KEY`, `PII_HMAC_KEY`, `PG_URL` và các biến mật khẩu bị xóa khỏi môi trường process sau khi đọc file env. Bản seed trong `.env` chỉ để bootstrap đẩy vào Vault.

## 4. Đã rời mã nguồn

Không còn mật khẩu hay URL có mật khẩu trong `justfile`, `docker-compose.yaml`, `apps/backend/.env.defaults`, `.devcontainer/devcontainer.json`. `config.toml` và `config.vn.toml` vốn không có secret.

Volume Postgres tạo trước bước này vẫn mang mật khẩu dev cũ và sẽ không khớp password Vault sinh ra. `just db-reset` tạo lại volume. `data/vault/` được giữ để password mới và volume mới trùng nhau.

Bot và frontend không còn nhận `.env` gốc, nên không còn thấy khóa hồ sơ.

## 5. Audit

Bootstrap bật file audit device trước khi ghi secret. Vault HMAC giá trị trong audit log. Nếu audit device lỗi, Vault không trả secret.

Bản giả lập trong test ghi `secret read path=... result=ok|deny|missing|expired` và không ghi giá trị. Sink lỗi thì hàm trả `secrets audit failed` và không trả secret.

Log process dùng cùng một dòng đó. `Debug` của credential in `<redacted>`. Lỗi kết nối database bị xóa phần `user:password@`.

## 6. Quét secret

`python3 scripts/scan_secrets.py` chạy trong CI trên `git ls-files`. Rule: URL có mật khẩu, chuỗi `sk-`, PEM private key, token Vault `hvs.`, id Turnkey không rỗng, literal gán vào password/secret/unseal. Ngoại lệ duy nhất có mật khẩu trong git là URL testcontainer ở `packages/test-utils/src/db.rs` (user/password `postgres` của container test, sống cùng process test).

## 7. Chưa làm

- Chưa gắn thiết bị HSM, chưa làm MPC. KMS envelope cho PII là [Bảo mật 2](adr-bao-mat-2-envelope.md). Ranh giới HSM là [Bảo mật 3](adr-bao-mat-3-hsm.md).
- Không gỡ Turnkey.
- Chưa nối plugin database của Vault để cấp user động và chưa nối lại pool khi lease hết. Path và policy đã chừa chỗ. Credential hiện tại là static KV, đổi bằng cách ghi lại Vault rồi khởi động lại process.
- Unseal một key và TLS tắt chỉ đúng với giả lập local.
