# 15. Checklist chuyển giao

| Trường    | Giá trị    |
| --------- | ---------- |
| Mã        | HO-EX-HO   |
| Phiên bản | 1.0        |
| Ngày      | 28/12/2026 |

Dùng checklist này khi bàn giao cho đội phát triển mới. Ô trống nghĩa là chưa xong. Không đánh dấu “xong” nếu chưa chạy được trên máy người nhận.

## 1. Hồ sơ và quyền

| #   | Việc                                                             | Xong |
| --- | ---------------------------------------------------------------- | ---- |
| 1.1 | Người nhận có quyền đọc repo                                     | ☐    |
| 1.2 | Người nhận có quyền CI / registry nếu sẽ triển khai              | ☐    |
| 1.3 | Đã chỉ [docs/handover/README.md](README.md) làm lối vào          | ☐    |
| 1.4 | Đã nói rõ thứ tự thắng tài liệu ở [00](00-kiem-soat-tai-lieu.md) | ☐    |
| 1.5 | Secret, unseal, token không gửi qua chat công khai               | ☐    |
| 1.6 | `.env` local được tạo trên máy người nhận, không lấy từ git      | ☐    |

## 2. Dựng được hệ thống

| #   | Việc                                                          | Xong |
| --- | ------------------------------------------------------------- | ---- |
| 2.1 | Cài Rust 1.90, Bun, Docker, Just, uv                          | ☐    |
| 2.2 | `just compose-internal-up` lên đủ cổng 3000, 3001, 8888, 8002 | ☐    |
| 2.3 | Khách tạo passkey trên `http://localhost:3000`                | ☐    |
| 2.4 | Cấp số thử, đặt và hủy lệnh `BTC/USDC`                        | ☐    |
| 2.5 | Bootstrap staff, vào `http://127.0.0.1:3001`                  | ☐    |
| 2.6 | Dừng stack thử, `just compose-vn-up`                          | ☐    |
| 2.7 | Sổ `vn` không có faucet; KYC bật; bot không mirror            | ☐    |
| 2.8 | `just test` chạy được trên máy có database                    | ☐    |

## 3. Hiểu nghiệp vụ

| #   | Việc                                                                  | Xong |
| --- | --------------------------------------------------------------------- | ---- |
| 3.1 | Giải thích được hai sổ và vì sao không chuyển số dư nội bộ            | ☐    |
| 3.2 | Giải thích được sổ cái là sự thật về số dư                            | ☐    |
| 3.3 | Giải thích được cửa đặt lệnh trước nhật ký `received`                 | ☐    |
| 3.4 | Giải thích được rút: API khóa, ops duyệt, signer ký, custodyd phát    | ☐    |
| 3.5 | Biết việc nào local cố ý không chạy (`custodyd`, `fiatd`, MPC paused) | ☐    |
| 3.6 | Biết sổ `vn` không đòn bẩy, không cặp USDC, không faucet              | ☐    |

## 4. Hiểu mã

| #   | Việc                                                      | Xong |
| --- | --------------------------------------------------------- | ---- |
| 4.1 | Chỉ được `apps/backend/src/engine`, `ledger`, `api`       | ☐    |
| 4.2 | Biết `just types` bắt buộc khi đổi hợp đồng               | ☐    |
| 4.3 | Biết migration nằm ở `apps/backend/src/db/pg/migrations/` | ☐    |
| 4.4 | Biết frontend khách và admin là hai app, hai phiên        | ☐    |
| 4.5 | Biết vai `all` trên Compose và vai tách trên overlay prod | ☐    |

## 5. Vận hành và khoảng trống

| #   | Việc                                                       | Xong |
| --- | ---------------------------------------------------------- | ---- |
| 5.1 | Đã đọc [khoảng trống](14-khoang-trong-rui-ro.md)           | ☐    |
| 5.2 | Đã đọc runbook sự cố                                       | ☐    |
| 5.3 | Chủ dự án xác nhận môi trường nào được phép nhận tiền thật | ☐    |
| 5.4 | Điền danh bạ dưới đây                                      | ☐    |

## 6. Danh bạ bàn giao

Điền khi bàn giao. Không commit bản có số điện thoại cá nhân nếu repo sẽ công khai.

| Vai                       | Người | Kênh |
| ------------------------- | ----- | ---- |
| Chủ sản phẩm              |       |      |
| Trưởng kỹ thuật phía giao |       |      |
| Trưởng kỹ thuật phía nhận |       |      |
| Trực kỹ thuật             |       |      |
| Đối soát                  |       |      |
| Pháp chế                  |       |      |
| Chủ Vault / unseal        |       |      |
| Người giữ mảnh MPC        |       |      |
| Hạ tầng / Kubernetes      |       |      |

## 7. Biên bản

| Trường                    | Giá trị                             |
| ------------------------- | ----------------------------------- |
| Ngày bàn giao             |                                     |
| Phiên bản mã (commit)     |                                     |
| Môi trường đã demo        | ☐ internal local ☐ vn local ☐ khác: |
| Việc còn mở đã thống nhất |                                     |
| Chữ ký bên giao           |                                     |
| Chữ ký bên nhận           |                                     |

Khi các mục 2 và 3 đã xong, đội mới có thể bắt đầu sửa mã. Khi mục 5.3 chưa được xác nhận, đội mới chỉ làm việc trên môi trường thử.
