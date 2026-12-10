# ADR — Bảo mật 5: passkey thay Turnkey

**Ngày:** 09/12/2026
**Sổ:** Việt Nam
**Đọc cùng:** [09 lệnh bảo mật](09-lenh-bao-mat-vault-mpc.md) mục Bảo mật 5, [07 giao diện](07-giao-dien.md), [kiến trúc](kien-truc-vault-kms-hsm-mpc-cex.md) mục 7.6

`apps/frontend` không còn `@turnkey/*`. Đăng nhập khách là WebAuthn/passkey, rồi bearer phiên như giai đoạn A. Đường `POST /api/session` chữ ký EIP-191 giữ cho API. Khóa ký của đường đó ở trên thiết bị khách. Máy chủ không gửi payload đi ký hộ.

## 1. Đăng ký và đăng nhập

1. `POST /api/passkey/register/options` hoặc `POST /api/passkey/login/options` phát challenge 32 byte. Server chỉ lưu SHA-256 của challenge, sống 5 phút, dùng một lần.
2. Trình duyệt tạo hoặc dùng passkey. Attestation chấp nhận `fmt = none`. Server không gọi nhà cung cấp chứng thực.
3. Đăng ký lưu `credential_id` và public key P-256 (SEC1, 65 byte, byte đầu `0x04`) gắn `accounts.id`. Không có cột private key.
4. Assertion kiểm origin, rpIdHash, cờ user-present, chữ ký ES256 trên `authenticatorData || SHA-256(clientDataJSON)`. Counter giảm khi counter cũ đã lớn hơn 0 thì từ chối.
5. Phiên do `issue_session`: token ngẫu nhiên, cột `sessions.token_hash` là SHA-256, `expires_at` là hạn tuyệt đối 12 giờ. `DELETE /api/session` xóa hàng đó.

Tài khoản passkey có `signing_address` dạng `passkey:` cộng hex user handle. Đó không phải địa chỉ Ethereum. Recover EIP-191 không thể ra chuỗi này.

`PASSKEY_RP_ID`, `PASSKEY_RP_NAME`, `PASSKEY_ORIGIN` là tên công khai. Mặc định local là `localhost` và `http://localhost:3000`. Không phải secret.

Mất thiết bị là việc khôi phục theo KYC. Server không giữ seed để cấp lại.

## 2. Đã gỡ

`@turnkey/react-wallet-kit`, `TurnkeyProvider`, `useTurnkey`, CSS của kit, ba biến `NEXT_PUBLIC_ORGANIZATION_ID`, `NEXT_PUBLIC_AUTH_PROXY_CONFIG_ID`, `NEXT_PUBLIC_WALLETCONNECT_PROJECT_ID`, và ngoại lệ Docker đưa `apps/frontend/.env` vào context build.

Chip chưa phiên là nút “Đăng nhập”, với hai việc: đăng nhập bằng passkey đã có, hoặc tạo passkey mới. Đã phiên: tên hiển thị rút gọn, hoặc “Tài khoản” khi chưa có tên hồ sơ.

## 3. Còn nợ

Bảo mật 4 đã chuyển process `signer` sang cụm MPC onshore. `SimSigner` chỉ còn trong test chính sách giai đoạn C. Diễn tập cấu hình onshore nằm ở Bảo mật 6 và không cần Turnkey để phục hồi đăng nhập. Giai đoạn 4 chưa mở. Cổng nhân sự đã có từ giai đoạn 3 và không nhúng SDK ví khách.
