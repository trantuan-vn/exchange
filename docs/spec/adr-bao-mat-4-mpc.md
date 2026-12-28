# ADR — Bảo mật 4: MPC tự host cho chữ ký rút

**Ngày:** 10/12/2026
**Sổ:** Việt Nam
**Đọc cùng:** [09](09-lenh-bao-mat-vault-mpc.md) mục Bảo mật 4, [kiến trúc](kien-truc-vault-kms-hsm-mpc-cex.md) mục 7 và 16.2, [giai đoạn C](03-giai-doan-c.md), [runbook](../core/12-runbook-ir-dr.md) mục 4.9

## 1. Ranh giới giữ nguyên

`backend` khóa yêu cầu rút. Process `signer` ký. `custodyd` phát sóng. Engine khớp lệnh không gọi cụm. API image (`apps/backend/Dockerfile`) không bật `hot-signer` và không copy binary ký. Frontend không gọi coordinator.

`signer` chỉ gửi yêu cầu đã ở trạng thái `approved` (nóng hoặc ấm đã đủ hai người duyệt). Cụm tự kiểm tra lại: sổ `vn`, tầng, whitelist, trần, thân giao dịch dựng lại từ các trường, và tạm dừng. Cụm không tin dữ liệu ví chỉ vì process ký nói đã duyệt.

## 2. Cụm 2-of-3

Ba participant: `vn-han-1`, `vn-hcm-2`, `vn-sgn-3`. Ngưỡng là 2. Không có biến môi trường để hạ xuống 1.

Adapter trong repo là Schnorr ngưỡng trên secp256k1, dùng `k256` đã có. Dealer chạy một lần trong `mpc-keygen`, ghi ba mảnh và điểm công khai, rồi thoát. Secret không nằm trong giá trị trả về. Coordinator không dựng lại secret. Một mảnh không phải khóa ký.

Đây chưa phải engine TSS đã được đánh giá. Kiến trúc 16.2 vẫn để việc chọn engine sau đánh giá. Không khóa tên nhà cung cấp.

Process `signer` nói chuyện với coordinator qua `MPC_COORDINATOR_URL`. Process đó từ chối `HOT_KEY_FILE`, file mảnh, token peer, và URL participant. `KeyFileSigner` không được process này nạp. `SimSigner` chỉ còn cho test chính sách giai đoạn C (`WAL-6`, `LIM-1`).

## 3. Mạng và chỗ để bí mật

URL chỉ nhận host loopback, một nhãn DNS không có dấu chấm, hoặc IPv4 private. Chuỗi host chứa Turnkey, Fireblocks, DFNS, BitGo, Cobo, Copper, và các endpoint cloud bị từ chối. Bind `0.0.0.0` chỉ khi `MPC_PRIVATE_NETWORK=1`. Compose profile `mpc` không publish cổng.

| Vật liệu       | Chỗ ở local                                                                 | Ai được mount                                               |
| -------------- | --------------------------------------------------------------------------- | ----------------------------------------------------------- |
| Mảnh 1, 2, 3   | Volume `mpc_share_han`, `mpc_share_hcm`, `mpc_share_sgn`, nhãn `region: vn` | `mpc-keygen` ghi. Mỗi participant chỉ mount volume của mình |
| Điểm công khai | Volume `mpc_public`                                                         | Keygen, participant, coordinator, signer                    |
| Token peer     | Volume `mpc_peer`                                                           | Keygen, participant, coordinator                            |
| Token client   | Volume `mpc_client`                                                         | Keygen, coordinator, signer                                 |
| State và audit | Volume `mpc_state`                                                          | Coordinator                                                 |

File chế độ `0600`. `data/mpc/` nằm trong `.gitignore`. Policy mẫu `deploy/mpc/policy.toml` đang `paused = true`, trần `1` atom, whitelist rỗng. Trần này không sửa `asset_policies.hot_per_tx`.

Token hoặc mảnh lỡ nằm trong môi trường thì `secrets::open` xóa khỏi process. Signer đọc token từ file.

## 4. Khi ký và khi giữ

Cùng `withdrawal_id` và cùng nonce thì cùng attempt id, nên lần thử lại sau sự cố trình cùng một thân giao dịch. Cùng thân thì coordinator trả chữ ký đã lưu, không làm lễ mới. Cùng nonce mà khác thân là xung đột, yêu cầu giữ ở `approved`. Nonce cao hơn (phát lại sau `dead`) là lễ mới nếu chính sách cho phép.

Một participant chết mà còn đủ hai: ký được. Dưới hai: `MPC_UNAVAILABLE`, không ghi chữ ký, không gọi dịch vụ ngoài lãnh thổ, không rơi về `KeyFileSigner`.

Nhật ký một dòng JSON: mã yêu cầu, mã chủ thể, cho phép hay từ chối, lý do, tên site đã tham gia, kết quả. Không có đích, số lượng, thân, chữ ký, mảnh, hay seed. Hex chữ ký chỉ nằm trong file state của coordinator.

Nếu cụm đã ghi chữ ký mà giao dịch sổ cái bị rollback, lần thử lại với thân khác sẽ xung đột và yêu cầu ở lại `approved`. Attempt id cố định khiến lần thử lại trung thực dùng lại đúng thân. Không có lệnh một người để xóa dòng state. Xóa một dòng `security_audit` là `security_audit_erase`, hai nhân sự, thuộc Bảo mật 6. Diễn tập cấu hình không phục hồi mảnh khóa.

## 5. Còn nợ

Chưa chọn engine production. Adapter này không phải nghiệm thu TSS. Policy compose đang tạm dừng. Diễn tập mất cụm và khôi phục mảnh là Bảo mật 6. `SimSigner` còn trong test giai đoạn C, không còn trên đường chạy của process `signer`.
