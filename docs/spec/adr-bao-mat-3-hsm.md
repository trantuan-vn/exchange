# ADR — Bảo mật 3: ranh giới HSM

**Ngày:** 09/12/2026
**Sổ:** Việt Nam
**Đọc cùng:** [09](09-lenh-bao-mat-vault-mpc.md) mục Bảo mật 3, [kiến trúc](kien-truc-vault-kms-hsm-mpc-cex.md) mục 5.5 và 6, [Bảo mật 2](adr-bao-mat-2-envelope.md), [runbook](../core/12-runbook-ir-dr.md) mục 4.8

## 1. Chưa có thiết bị

Chưa chọn model HSM và chưa gắn thiết bị. Bước này không ghi nhận nghiệm thu production là đã có HSM.

Đã có giao diện `HsmClient` trong `apps/backend`: `wrap`, `unwrap`, `sign`. Không có backup, restore, import, hay tạo partition. Những việc đó là dual control, ghi trong runbook, chưa có UI. Frontend và `src/api` không gọi trait này. Khóa ký rút không đi qua đây. MPC là Bảo mật 4.

## 2. Luồng KMS → HSM

Ứng dụng vẫn gọi crypto service. Crypto service kiểm tra `key_id` rồi mới gọi HSM. Hai key id giữ nguyên từ Bảo mật 2: `pii-field-encryption` và `totp-seed-encryption`. Sổ cái không dùng hai key này.

| Môi trường                                              | Adapter               | Việc của adapter                                                         |
| ------------------------------------------------------- | --------------------- | ------------------------------------------------------------------------ |
| `HSM_ENV=dev`, `test`, `staging` và `HSM_PROVIDER=fake` | Harness trong process | Giữ KEK trong bộ nhớ, zero khi drop. Không đọc và không ghi file khóa    |
| `HSM_ENV=production` và `HSM_PROVIDER=pkcs11`           | PKCS#11               | Không load module, không mở session. Mọi wrap, unwrap, sign trả lỗi đóng |
| `production` với `fake`                                 | Từ chối lúc khởi động | Fake không phải thiết bị production                                      |

Trên sổ `vn`, process cần PII gắn `HsmBoundKms` phía trước Vault Transit. HSM từ chối thì Transit không được gọi, và process không ghi DEK ra đĩa. Bản `0x02` vẫn là ciphertext Transit, nên bản đã ghi từ Bảo mật 2 vẫn mở được khi harness đang sống.

Harness `HsmKms` dùng chính KEK trong `HsmClient` làm khóa bọc duy nhất. Test đi qua đường này. Process vận hành không dùng `HsmKms` để thay Transit, vì harness chết theo process và không phải nơi giữ KEK production.

`HSM_REGION` chỉ nhận `vn`, `vn-han`, `vn-hcm`, `vn-sgn`, `onprem`. Provider khác `fake` và `pkcs11` bị từ chối, gồm SoftHSM, CloudHSM ngoài lãnh thổ, và Turnkey.

## 3. Thứ không được đưa vào process

`HSM_KEY_FILE`, `HSM_TOKEN_DIR`, `HSM_PIN_FILE`, `HSM_PIN`, `PKCS11_PIN` làm `secrets::open` đóng. Pin trong môi trường bị xóa khỏi process và không ghi log. Đường dẫn module kết thúc bằng `.pem`, `.key`, `.der`, `.bin`, hoặc chứa `softhsm`, cũng bị từ chối. Đặt `HSM_MODULE` trỏ tới thư viện PKCS#11 không làm process đọc file đó.

Không có khóa, PIN, hay backup trong git.

## 4. Khi mất HSM

Wrap, unwrap và rotate của crypto service trả lỗi. Không có nhánh ghi khóa ra đĩa ứng dụng rồi tiếp tục. PKCS#11 chưa có thiết bị cũng trả lỗi đó. Rotate khóa nằm trong HSM không phải việc của ứng dụng.

Runbook mục 4.8 là quy trình backup, restore và quorum hai người. Chưa diễn tập restore vì chưa có thiết bị.
