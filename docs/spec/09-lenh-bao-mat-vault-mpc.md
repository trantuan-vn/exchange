# Spec lệnh lập trình bảo mật Vault / KMS / HSM / MPC

Spec con để lập trình theo [kiến trúc Vault + KMS + HSM + MPC](kien-truc-vault-kms-hsm-mpc-cex.md). Đọc cùng [khung sản phẩm](00-khung-san-pham.md), [kiến trúc bảo mật](../core/05-kien-truc-bao-mat.md), [kiến trúc hệ thống](../core/04-kien-truc-he-thong.md) và [spec giai đoạn C](03-giai-doan-c.md) khi đụng ký rút.

Đây là **đường bảo mật song song** với [spec lệnh sản phẩm](08-lenh-lap-trinh.md). Không thay giai đoạn A–F. Không mở nạp tiền thật. Không nới luật sổ Việt Nam. Sau khi giai đoạn 2 của spec 08 đóng, làm theo hàng đợi ở [10 thứ tự lệnh](10-thu-tu-lenh.md).

Ra lệnh bằng câu `Làm bảo mật 1`, `Làm bảo mật 2`, và tiếp tục. Một tin nhắn một bước. Bước trước chưa xong thì không làm bước sau. Giữ test của giai đoạn sản phẩm đã đóng.

## 1. Quyết định cứng khi lập trình

1. Sổ Việt Nam **không** thêm phụ thuộc Turnkey, `@turnkey/*`, hoặc custody/wallet SaaS ngoài lãnh thổ.
2. Key share, audit ký, metadata ví custody và bản sao phục hồi liên quan **nằm trong lãnh thổ Việt Nam**.
3. Ứng dụng nghiệp vụ (`backend` nhận lệnh, frontend khách) **không** giữ private key ký rút và **không** gọi trực tiếp MPC node.
4. `signer` / cụm MPC là tiến trình riêng; API chỉ tạo yêu cầu đã qua policy.
5. Không commit secrets, recovery material, key share, hoặc cấu hình unseal vào git.
6. Khi kiến trúc tham chiếu và spec giai đoạn C lệch nhau về bút toán hoặc trạng thái rút, **spec giai đoạn C thắng** cho đến khi giai đoạn C đóng. Đường bảo mật này thay lớp giữ khóa và auth, không đổi công thức sổ cái.

## 2. Bảng lệnh

| Lệnh      | Làm                                                                        | Đọc                                                                       |
| --------- | -------------------------------------------------------------------------- | ------------------------------------------------------------------------- |
| Bảo mật 0 | Kiểm kê secrets/khóa, chốt biên tin cậy, ghi nợ Turnkey                    | Kiến trúc mục 1, 2, 8, 16; [05 bảo mật](../core/05-kien-truc-bao-mat.md)  |
| Bảo mật 1 | Nền tảng secrets: Vault (hoặc tương đương), workload identity, quét secret | Kiến trúc mục 4, 9, 10                                                    |
| Bảo mật 2 | KMS + envelope encryption cho dữ liệu nhạy cảm                             | Kiến trúc mục 5, 8; giai đoạn B phần PII                                  |
| Bảo mật 3 | Tích hợp HSM / ranh giới phần cứng cho KEK và material nhạy cảm            | Kiến trúc mục 5.5, 6                                                      |
| Bảo mật 4 | Cụm MPC self-hosted tại VN + nối `signer`/rút; gỡ đường ký SaaS            | Kiến trúc mục 7, 9.3; giai đoạn C mục signer                              |
| Bảo mật 5 | Gỡ Turnkey trên frontend; WebAuthn/passkey + phiên máy chủ                 | Kiến trúc mục 7.6; [07 giao diện](07-giao-dien.md); giai đoạn A phiên     |
| Bảo mật 6 | Audit bất biến, HA/DR onshore, pause rút, diễn tập, nghiệm thu             | Kiến trúc mục 11, 12, 13, 15.1; [12 runbook](../core/12-runbook-ir-dr.md) |

Bảo mật 0 được làm ngay, kể cả khi đang làm giai đoạn sản phẩm 1 của spec 08. Bảo mật 4 giả định giai đoạn C đã có (hoặc đang có) mô hình `signer` tách khỏi API. Bảo mật 5 có thể bắt đầu sau Bảo mật 0; không bắt buộc xong MPC mới gỡ Turnkey phía khách.

## 3. Quan hệ với đường sản phẩm

| Đường sản phẩm (08)   | Việc bảo mật liên quan                                                                                            |
| --------------------- | ----------------------------------------------------------------------------------------------------------------- |
| Giai đoạn 1 (UI)      | Không nhúng lại Turnkey; chỗ đăng nhập để sẵn cho Bảo mật 5                                                       |
| Giai đoạn 2 (C + ví)  | API không ký; `signer` sẵn sàng thay bằng MPC ở Bảo mật 4                                                         |
| Giai đoạn 3 (D + ops) | Cổng nhân sự không dùng SDK ví khách; duyệt ấm/lạnh theo dual control                                             |
| Giai đoạn 4 (E)       | Lập trình và test fixture được làm khi Bảo mật 4–6 đã đóng. Tiền thật vẫn chờ nghiệm thu onshore và hồ sơ pháp lý |
| Giai đoạn 5 (F)       | Key domain và database tách; không chia sẻ cụm MPC sổ VN. Lập trình F không chờ giấy phép sở tại                  |

## 4. Thứ tự làm chi tiết

### Bảo mật 0 -- Kiểm kê và biên

**Xong khi:** Có bảng kiểm kê trong repo (docs hoặc ADR ngắn) liệt kê secrets hiện có, chỗ đang dùng Turnkey, và biên tin cậy; không còn quyết định mơ hồ “tạm dùng SaaS ngoài nước cho sổ VN”.

Thứ tự làm:

1. Liệt kê secrets trong `.env`, `.env.example`, `config*.toml`, CI, và mã cứng (DB, SMTP, RPC, Turnkey, WalletConnect).
2. Phân loại theo kiến trúc mục 8: Vault / KMS / HSM / MPC / IAM / không thuộc.
3. Đánh dấu mọi import `@turnkey/*`, provider Turnkey, biến `NEXT_PUBLIC_ORGANIZATION_ID` / `NEXT_PUBLIC_AUTH_PROXY_CONFIG_ID` là **nợ gỡ** (Bảo mật 5).
4. Ghi rõ: hot/warm/cold của sàn thuộc MPC self-hosted (Bảo mật 4); khóa khách thuộc WebAuthn/passkey (Bảo mật 5).
5. Không triển khai Vault/MPC ở bước này. Không xóa Turnkey ở bước này nếu chưa có đường đăng nhập thay thế đã xanh.

### Bảo mật 1 -- Secrets foundation

**Xong khi:** Workload đọc secrets qua lớp tập trung; không còn mật khẩu/DB URL dài hạn trong mã nguồn; có audit đọc secret ở môi trường dev/staging giả lập.

Thứ tự làm:

1. Chọn backend secrets cho sổ VN trên hạ tầng trong lãnh thổ (Vault hoặc tương đương đã phê duyệt). Không chọn dịch vụ chỉ chạy ngoài VN làm nơi lưu secret sổ VN.
2. Chuẩn hóa path theo kiến trúc mục 4.2 (`kv/cex/...`, `database/roles/...`). Chỉ tạo mount/path; không ghi giá trị thật vào docs.
3. Thêm lớp đọc secret phía `apps/backend` (và binary `signer`/`custodyd` khi có): auth bằng workload identity hoặc token ngắn hạn; mỗi binary một policy.
4. Chuyển cấu hình nhạy cảm khỏi file commit được: `config.toml` chỉ còn non-secret; secret lấy lúc chạy.
5. Bật secret scanning trong CI (đã có thì siết rule cho khóa Turnkey và chuỗi `sk-`/`password`).
6. Test: process khởi động được với secret giả; thiếu policy thì fail đóng; log không in plaintext secret.

### Bảo mật 2 -- Data encryption (KMS)

**Xong khi:** Trường PII/nhạy cảm đã chọn (ảnh giấy tờ ref, TOTP seed, dữ liệu tương đương) mã hóa bằng envelope encryption; DEK được bọc bởi KEK trong KMS vùng VN hoặc KMS on-prem.

Thứ tự làm:

1. Chốt danh sách cột/object cần mã hóa (bám giai đoạn B và kiến trúc mục 8). Không mã hóa sổ cái số dư bằng cùng khóa PII.
2. Thêm crypto service nội bộ: generate DEK, encrypt/decrypt, wrap/unwrap qua KMS API. Ứng dụng không export KEK.
3. Lưu `key_id` / version cùng ciphertext. Migration đọc được bản cũ plaintext chỉ trong cửa sổ chuyển đổi có kiểm soát, rồi tắt.
4. Test rotation: tạo version mới, ghi mới bằng version mới, đọc cũ bằng version cũ.
5. Từ chối cấu hình KMS region ngoài lãnh thổ cho sổ `vn`.

### Bảo mật 3 -- HSM

**Xong khi:** KEK hoặc material đã chọn đi qua ranh giới HSM (thật hoặc harness kiểm thử có cùng giao diện); có runbook backup/quorum ở docs vận hành, không có khóa trong repo.

Thứ tự làm:

1. Định nghĩa trait/adapter `HsmClient` (PKCS#11 hoặc API nhà cung cấp) dùng cho wrap/sign nội bộ -- không cho frontend gọi.
2. Dev/staging: fake HSM trong process test. Production: HSM đặt/kiểm soát tại VN.
3. Gắn KMS → HSM theo kiến trúc mục 6.3. Dual control cho thao tác quản trị HSM ghi vào runbook, chưa cần UI.
4. Test: mất HSM thì thao tác key fail đóng; không fallback sang ghi khóa ra đĩa ứng dụng.

Nếu chưa có thiết bị HSM, bước này chỉ giao diện + fake + runbook; không bịa “đã đạt HSM” trong nghiệm thu production.

### Bảo mật 4 -- MPC self-hosted và custody ký

**Xong khi:** Đường ký rút nóng của sổ `vn` gọi cụm MPC self-hosted (hoặc adapter MPC với node local trong test); API/`custodyd` không giữ key share; không có client Turnkey phía custody.

Thứ tự làm:

1. Giữ biên giai đoạn C: `backend` khóa rút, `signer` ký, `custodyd` phát. Không nhét MPC vào matching engine.
2. Thay (hoặc bọc) `SimSigner` / hot signer bằng `MpcSigner` client chỉ nói chuyện với coordinator trong mạng riêng.
3. Dựng tối thiểu 3 participant t-of-n với `t ≥ ⌊n/2⌋ + 1` trong docker-compose hoặc script local; storage share trên volume gắn vùng VN (local = giả lập onshore).
4. Policy trước ký: hạn mức nóng/ấm, whitelist, idempotency `withdrawal_id`, pause rút -- bám giai đoạn C. MPC không tin mù dữ liệu từ Wallet.
5. Audit ký: request id, quyết định policy, participant tham gia, thành công/lỗi -- không ghi share, không ghi raw seed.
6. Failover: một node chết, còn đủ `t` thì ký được; dưới `t` thì giữ yêu cầu an toàn, **không** gọi SaaS ngoài nước.
7. Test: `WAL-6`, `LIM-1`, `SIG-LINK` vẫn xanh với feature MPC test; thêm test từ chối khi thiếu quorum.

Engine MPC cụ thể chọn theo mục 16.2 của kiến trúc sau thẩm định; spec lệnh này không khóa tên thương hiệu.

### Bảo mật 5 -- Client auth thay Turnkey

**Xong khi:** `apps/frontend` không phụ thuộc `@turnkey/*` để đăng nhập sổ VN; mở phiên bằng WebAuthn/passkey (hoặc khóa thiết bị đã chốt) + `POST /api/session` / Bearer; ops UI vẫn không nhúng SDK ví khách.

Thứ tự làm:

1. Thiết kế đăng ký/đăng nhập passkey: tạo credential, lưu credential id + pubkey (hoặc handle) gắn `accounts.id`, không lưu private key.
2. Luồng: challenge từ server → WebAuthn assertion → cấp session token như giai đoạn A (hash sha256, TTL tuyệt đối).
3. Đường API ký EIP-191 (nếu còn): khóa do thiết bị khách giữ local; không gửi payload sang vendor ngoài lãnh thổ để ký hộ.
4. Gỡ `TurnkeyProvider`, `useTurnkey`, CSS/package Turnkey khỏi `package.json` khi đường mới xanh.
5. Đổi chip “Đăng nhập” theo [07 giao diện](07-giao-dien.md): WebAuthn/passkey.
6. Cập nhật `.env.example`: xóa hoặc giữ comment legacy đã hết dùng.
7. Test: mở phiên bằng passkey giả lập; từ chối assertion sai; logout thu hồi session; không còn import `@turnkey` trong `apps/frontend/src`.

Khôi phục mất thiết bị: quy trình KYC, không xuất seed từ SaaS.

### Bảo mật 6 -- Resilience và nghiệm thu

**Xong khi:** Đủ tiêu chí mục 15.1 kiến trúc cho môi trường đích đã chọn; có runbook pause rút / mất participant / mất Vault / mất audit; diễn tập khôi phục onshore ghi nhận được.

Thứ tự làm:

1. Pipeline audit: Vault, KMS/HSM, MPC, approval → lưu chỉ-chèn, quyền xóa tách.
2. Cảnh báo: đổi policy, mất participant, audit gián đoạn, spike ký.
3. Runbook: mất Vault quorum; KMS down; HSM lỗi; MPC dưới ngưỡng `t`; nghi xâm phạm custody → pause signing.
4. Diễn tập: restore DB + cấu hình MPC/Vault trên hạ tầng trong lãnh thổ; xác nhận không cần Turnkey để phục hồi đăng nhập/ký.
5. Checklist nghiệm thu 15.1 đánh dấu từng mục; mục nào chưa đạt thì không gọi là xong Bảo mật 6.
6. Không thêm sản phẩm giao dịch mới trong bước này.

## 5. Việc cấm trong mọi bước

- Thêm lại Turnkey “tạm thời” cho sổ `vn`.
- Đặt MPC node, KMS key ring, hoặc backup khóa mặc định ở region ngoài Việt Nam cho sổ `vn`.
- Để frontend gọi thẳng MPC coordinator.
- Log key share, seed, OTP, password, token phiên còn hiệu lực.
- Đổi bút toán sổ cái hoặc nới `hot_per_tx` để “lách” thiếu HSM/MPC.
- Commit file unseal, recovery share, hoặc PKCS#11 pin.

## 6. Tiêu chí bàn giao từng lệnh

Sau mỗi `Làm bảo mật N`, người làm trả lời ngắn:

1. Diff chính (crate/app/file).
2. Test đã chạy và kết quả.
3. Secrets/khóa mới nằm đâu (không dán giá trị).
4. Còn nợ nào chặn bước sau.
5. Xác nhận: không phát sinh phụ thuộc Turnkey/SaaS custody ngoài lãnh thổ.

## 7. Việc cố ý chưa chốt trong spec lệnh này

Các mục kiến trúc 16.2 (DC vs cloud nội địa, model HSM cụ thể, engine MPC cụ thể, RTO/RPO số) do Security/pháp chế/hạ tầng chốt trước hoặc trong Bảo mật 0–4. Spec lệnh chỉ buộc ràng buộc onshore và thứ tự lập trình; không chọn vendor thay họ.
