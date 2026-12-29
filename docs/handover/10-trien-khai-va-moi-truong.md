# 10. Triển khai và môi trường

| Trường             | Giá trị                                    |
| ------------------ | ------------------------------------------ |
| Mã                 | HO-EX-DEP                                  |
| Phiên bản          | 1.0                                        |
| Ngày               | 28/12/2026                                 |
| Mục lục triển khai | [deploy/README.md](../../deploy/README.md) |

## 1. Các môi trường

| Môi trường           | Sổ                   | Mục đích                      | Tài liệu                                                     |
| -------------------- | -------------------- | ----------------------------- | ------------------------------------------------------------ |
| Compose local thử    | `internal`           | Dev, faucet, bot USDC         | [deploy/local](../../deploy/local/README.md)                 |
| Compose local VN     | `vn`                 | Dev sát luật sổ Việt Nam, MPC | cùng file, `just compose-vn-up`                              |
| Host từng phần       | `internal`           | Sửa backend/frontend nhanh    | [README gốc](../../README.md)                                |
| Kind                 | cả hai namespace     | Thử Kubernetes local          | [k8s/kind](../../deploy/k8s/kind/README.md)                  |
| K8s lab              | `vn` hoặc `internal` | Một replica                   | [k8s/vn](../../deploy/k8s/vn/README.md)                      |
| Overlay prod         | `vn`                 | Tách vai, custodyd, fiatd     | [overlays/prod](../../deploy/k8s/vn/overlays/prod/README.md) |
| Demo OCI / GCP / AWS | `vn`                 | Cụm thu nhỏ                   | README từng overlay demo                                     |
| Prod OCI / GCP / AWS | `vn`                 | Mốc nhiều tài khoản           | README từng overlay prod                                     |
| Railway              | `vn`                 | PaaS                          | [railway/vn](../../deploy/railway/vn/README.md)              |

Bản vận hành sổ `vn`: không `test-tools`, không faucet, `BACKEND_CONFIG=config.vn.toml`.

## 2. Local

```bash
just compose-internal-up
just compose-vn-up
```

Dữ liệu: `data/internal/` hoặc `data/vn/`. Hai stack dùng chung cổng host.

`just compose` không tham số vào sổ `vn`.

Process `vn` biên dịch `test-tools` thì thoát lúc khởi động.

Compose sổ `vn` chạy `custodyd`. Compose không chạy `fiatd` và `vault_token_renewer`. Sao kê VND trên local dừng ở hàng PostgreSQL.

## 3. Biến cần biết

Không chép secret vào tài liệu này. Tên biến thường gặp:

| Biến                                        | Việc                                |
| ------------------------------------------- | ----------------------------------- |
| `VENUE_ID`                                  | `internal` hoặc `vn`                |
| `BACKEND_CONFIG`                            | `config.toml` hoặc `config.vn.toml` |
| `CARGO_FEATURES`                            | Trống trên bản vận hành             |
| `PASSKEY_ORIGIN`, `PASSKEY_RP_ID`           | Khớp origin trình duyệt             |
| `NEXT_PUBLIC_API_URL`, `NEXT_PUBLIC_WS_URL` | URL công khai backend               |
| `NEXT_PUBLIC_OPS_BASE_URL`                  | URL cổng nhân sự                    |
| `NEXT_PUBLIC_TEST_TOOLS`                    | `1` chỉ trên sổ thử                 |
| `OPS_ADDR`                                  | Cổng ops                            |
| `VAULT_ADDR`, `VAULT_TOKEN_DIR`             | Vault                               |
| `KYC_STORE`                                 | Thư mục hồ sơ sổ `vn`               |
| `PG_*`, `CH_*`                              | Database                            |
| `SCALE_OVERLAY`                             | `prod` khi tách vai                 |
| `SEQUENCER_URL`, `NATS_URL`                 | Khi tách process                    |

Mẫu Railway: `deploy/railway/vn/env.example`. Mẫu K8s: `deploy/k8s/vn/secrets.example.yaml`. Copy thành secret thật, không commit.

## 4. Image

| Image          | Dockerfile                       | Ghi chú                                                       |
| -------------- | -------------------------------- | ------------------------------------------------------------- |
| backend        | `apps/backend/Dockerfile`        | Chứa `backend`, `init_exchange`, `custodyd`, `fiatd`, renewer |
| frontend       | `apps/frontend/Dockerfile`       | Cần URL API lúc build                                         |
| frontend-admin | `apps/frontend_admin/Dockerfile` | Cần URL ops lúc build                                         |
| bots           | `apps/bots/Dockerfile`           | Sổ `vn` thoát nếu mirror bật                                  |
| MPC            | `apps/backend/Dockerfile.mpc`    | signer, coordinator, participant, keygen                      |

## 5. Kubernetes sổ `vn`

1. Sửa host trong ingress và configmap.
2. Tạo Secret từ mẫu, không commit.
3. Đổi registry và tag image.
4. Build bốn image ứng dụng.
5. `kubectl apply -k deploy/k8s/vn` cho lab, hoặc overlay prod tương ứng.

Postgres, ClickHouse, Vault trong manifest lab là bản tối thiểu. Cụm vận hành thay bằng dịch vụ có backup. Vault HA trong lãnh thổ khi vận hành sổ Việt Nam.

Lab chưa có HSM thì dùng lệnh patch trong README Kubernetes. Bản đó không nhận tiền thật.

## 6. Railway

Mỗi service một file toml trong `deploy/railway/vn/`. Root directory giữ nguyên repo. Vault phải có trước backend. `CARGO_FEATURES` trống. Passkey origin khớp trình duyệt.

## 7. Thứ tự lên một sổ mới

1. Vault unseal và policy.
2. PostgreSQL, migrate.
3. ClickHouse schema.
4. `init_exchange` đúng config sổ.
5. Backend.
6. Frontend khách và admin.
7. Bots nếu sổ cho phép.
8. Sổ `vn`: MPC keygen một lần, participant, coordinator, signer.
9. Overlay prod: `custodyd`, `fiatd`, tách vai.
10. Bootstrap nhân sự.
11. Niêm phong sổ khi đủ điều kiện vận hành.

## 8. Sao lưu và dữ liệu

- Sao lưu PostgreSQL là việc bắt buộc trước tiền thật.
- ClickHouse dựng lại được từ Postgres.
- `KYC_STORE` sao lưu riêng, mã hóa, cùng lãnh thổ với sổ `vn`.
- Volume MPC và unseal không để cùng một chỗ với bản sao ứng dụng.
- Không copy `data/internal` sang môi trường `vn`.

## 9. Kiểm tra sau triển khai

- `GET /api/health` sống.
- Swagger đúng bản có hoặc không có faucet.
- Passkey đăng nhập được trên origin đã cấu hình.
- Cổng ops không mở trên mặt khách.
- Sổ `vn`: `/api/drip` không tồn tại; bot không mirror; KYC bật.
- Metric không lộ ra Internet nếu chưa có lớp bảo vệ.
- Policy MPC đúng chủ trương môi trường.
