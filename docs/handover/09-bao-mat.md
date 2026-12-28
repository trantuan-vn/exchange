# 09. Bảo mật

| Trường    | Giá trị                                                                                                                                                        |
| --------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Mã        | HO-EX-SEC                                                                                                                                                      |
| Phiên bản | 1.0                                                                                                                                                            |
| Ngày      | 28/12/2026                                                                                                                                                     |
| Đọc thêm  | [kiến trúc bảo mật](../core/05-kien-truc-bao-mat.md), [Vault/KMS/HSM/MPC](../spec/kien-truc-vault-kms-hsm-mpc-cex.md), [ADR](../spec/adr-bao-mat-0-kiem-ke.md) |

Tài liệu này tóm tắt biên tin cậy đang có trong mã và Compose. Nó không thay hồ sơ thẩm định cấp độ 4.

## 1. Biên tin cậy

| Vùng              | Được tin                                    | Không được tin               |
| ----------------- | ------------------------------------------- | ---------------------------- |
| Trình duyệt khách | Passkey trên thiết bị khách                 | Mọi trường body chưa qua cửa |
| API khách `:8888` | Phiên, chữ ký khóa, cửa engine              | Client tự khai `source`      |
| Cổng ops          | Phiên staff, vai, loopback trên sổ `vn` lab | Phiên khách                  |
| Engine            | Lệnh đã qua cửa                             | KYC, chain, ngân hàng        |
| Signer            | Hàng `approved`                             | Frontend                     |
| MPC participant   | Đúng một mảnh                               | Secret đầy đủ                |
| Vault             | Token workload theo role                    | Root token trong app         |
| Postgres          | Nguồn sự thật sau commit                    | ClickHouse cho số dư         |

## 2. Danh tính khách

- Đăng nhập bằng passkey WebAuthn. Server giữ public key.
- Origin và RP ID cấu hình bằng `PASSKEY_ORIGIN`, `PASSKEY_RP_ID`.
- Phiên Bearer. Thu hồi bằng `DELETE /api/session`.
- Khóa API có quyền tách. Secret hiện một lần.
- Lệnh có thể ký từng lần. Có cả Bearer lẫn chữ ký thì cả hai phải cùng một tài khoản.
- Sổ `vn` bắt IP trước khi ghi `received`.

Không còn thiết kế “tin `user_address` trong body”. Nếu thấy mô tả đó trong tài liệu cũ, đó là hiện trạng trước giai đoạn A.

## 3. Danh tính nhân sự

- Bootstrap bằng `staff_bootstrap` trên đúng sổ.
- Đăng nhập bằng chữ ký địa chỉ đã gắn.
- Phân quyền theo `staff_role`.
- Việc nhạy cảm cần hai người khác nhau: rút ấm, duyệt phí, thí điểm, niêm phong, arm sổ nước ngoài.
- Nhân sự không tự duyệt hồ sơ của chính mình.
- Phiên staff tách phiên khách.

## 4. Tách mặt

- Cổng khách và cổng ops khác listener.
- Sổ `vn` lab: `OPS_ADDR` loopback, `ops-proxy` đưa ra `127.0.0.1:8002` trên host.
- Frontend khách không gọi `/ops`.
- Admin không gọi `/api/trade`.
- Metric mặc định `127.0.0.1:9090`. Compose không publish.

## 5. Bí mật

- `.env` là hạt giống Vault local, không commit.
- Workload đọc token trong `VAULT_TOKEN_DIR`.
- Backend gọi `secrets::scrub` sau khi nạp môi trường.
- Signer không lấy path PII.
- Postgres và ClickHouse lấy mật khẩu từ material Vault local.
- Vault Compose là giả lập file storage, một unseal key, TLS tắt. Không mang cấu hình này lên vận hành thật.

Khóa PII trên sổ `vn`: hai khóa khác nhau, lấy qua Vault.

## 6. PII và KYC

- Byte giấy tờ ở `KYC_STORE`, không ở Postgres.
- Metadata và trạng thái đơn ở Postgres.
- Mã hóa PII trong `kyc/crypto.rs`.
- Cổng nhân sự xem hồ sơ. Không đưa số giấy tờ vào URL, toast, tiêu đề tab.
- Sổ `internal` không cài khóa PII; route KYC tắt.

## 7. Khóa ví và MPC

- API không ký.
- Signer không giữ mảnh, không phát sóng.
- Cụm 2-of-3: `mpc-han`, `mpc-hcm`, `mpc-sgn`. Một participant chết vẫn ký được nếu còn hai. Dưới hai thì từ chối. Không có đường rơi về file khóa nóng.
- Coordinator kiểm policy: sổ, tạm dừng, whitelist, trần.
- Policy local `paused = true`. Đó là trạng thái cố ý.
- Image API không bật `hot-signer`. Image MPC không nhận lệnh khách.

HSM lab: overlay có lệnh patch khi chưa có HSM. Bản lab đó không nhận tiền thật.

## 8. Bất biến tiền như kiểm soát bảo mật

Sửa số dư ngoài sổ cái là sự cố bảo mật, không phải “hotfix dữ liệu”. Lệch đối soát thì ngắt rút. Một người không vừa kết luận sổ sạch vừa tắt ngắt.

Faucet chỉ sau `test-tools`. Process `vn` kèm feature đó thoát lúc khởi động.

## 9. Tách sổ

- Một process, một `VENUE_ID`, một database.
- Sổ đã niêm từ chối database thừa và sai vùng.
- Không có bút toán xuyên sổ.
- Bot `vn` không mở socket mirror.

## 10. Việc đội mới làm ngay khi nhận repo

1. Kiểm tra `.env` không nằm trong git.
2. Đổi secret local nếu máy dùng chung.
3. Không dùng địa chỉ staff mẫu trên môi trường thật.
4. Không tắt `paused` MPC trên local nếu chưa có chủ trương ký thử.
5. Không publish cổng ops, Vault, Postgres ra ngoài máy khi không cần.
6. Đọc [khoảng trống](14-khoang-trong-rui-ro.md) trước khi nói hệ thống đã sẵn sàng tiền thật.

## 11. Báo sự cố bảo mật

Làm theo [runbook](../core/12-runbook-ir-dr.md): giữ hiện trường, ngắt đúng mức, gọi người thứ hai. Nghi mất khóa thì người giữ mảnh mới vào cuộc. Không xoay khóa một mình trên chat.
