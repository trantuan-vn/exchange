# 13. Thuật ngữ

| Trường    | Giá trị    |
| --------- | ---------- |
| Mã        | HO-EX-GLO  |
| Phiên bản | 1.0        |
| Ngày      | 28/12/2026 |

| Thuật ngữ              | Nghĩa trong dự án này                                                           |
| ---------------------- | ------------------------------------------------------------------------------- |
| Sổ / venue             | Một triển khai tách database và khóa. Giá trị đang chạy local: `internal`, `vn` |
| Sổ thử                 | Sổ `internal`. Có faucet, KYC tắt, cặp USDC                                     |
| Sổ Việt Nam            | Sổ `vn`. VND, KYC, không faucet, MPC                                            |
| Sổ lệnh                | Tập lệnh chờ khớp của một thị trường, ưu tiên giá rồi thời gian                 |
| Matching engine        | Thành phần khớp lệnh. Không gọi KYC, ngân hàng, chain                           |
| Sổ nhớ                 | Bản sổ lệnh trong bộ nhớ process. Không phải nguồn phục hồi                     |
| Sổ cái                 | Tập bút toán kép. Sự thật về số dư                                              |
| Hình chiếu số dư       | Bảng đọc nhanh, cập nhật cùng transaction với bút toán                          |
| Đơn vị nhỏ nhất / atom | Số nguyên nhỏ nhất của một token. VND có `decimals = 0` nên 1 atom = 1 đồng     |
| Tick                   | Bước giá nhỏ nhất của thị trường                                                |
| Lot                    | Bước khối lượng nhỏ nhất                                                        |
| Maker                  | Lệnh nằm chờ trên sổ                                                            |
| Taker                  | Lệnh ăn thanh khoản đang nằm                                                    |
| bps                    | Điểm cơ bản. Phí = `amount * bps / 10000`, làm tròn về không                    |
| Passkey                | Khóa WebAuthn trên thiết bị khách. Cách đăng nhập chính                         |
| Phiên                  | Token Bearer sau khi đăng nhập                                                  |
| Khóa API               | Credential máy gọi REST, có quyền tách                                          |
| `command_id`           | Mã idempotent của một lệnh đặt hoặc hủy                                         |
| KYC                    | Định danh khách. Bật trên sổ `vn`                                               |
| `KYC_STORE`            | Thư mục byte hồ sơ. Postgres chỉ giữ metadata                                   |
| PII                    | Dữ liệu định danh cá nhân. Mã hóa, không đưa vào URL                            |
| Nạp                    | Đưa tài sản vào sàn. Ghi có khi đủ điều kiện                                    |
| Rút                    | Đưa tài sản ra khỏi sàn. Khóa số dư trước, ký và phát sau                       |
| Rút nóng / ấm          | Tầng duyệt theo chính sách tài sản. Ấm cần hai nhân sự                          |
| MPC                    | Ký ngưỡng nhiều bên. Cụm local 2-of-3                                           |
| Signer                 | Process nhờ MPC ký yêu cầu đã duyệt. Không phát sóng                            |
| `custodyd`             | Process nhìn chain, ghi có nạp, phát giao dịch đã ký                            |
| `fiatd`                | Process đọc sao kê VND và khớp mã tham chiếu                                    |
| Vault                  | Kho secret. Workload đọc bằng token, không dùng root                            |
| Faucet / drip          | Cấp số thử. Chỉ bản `test-tools`                                                |
| `test-tools`           | Feature biên dịch môi trường thử                                                |
| Cổng ops               | API nhân sự `/ops`, tách khỏi API khách                                         |
| Vai process            | Cách chạy binary `backend`: `all`, `edge-api`, `sequencer`, …                   |
| Nhà cái / house        | Sổ tự doanh nội bộ, tách vốn khách                                              |
| Bot nhà cái            | `apps/bots`. Gọi REST như khách nội bộ                                          |
| Bot khách              | Lưới và DCA trên tài khoản khách, `/api/bots`                                   |
| Mirror                 | Bot lấy sổ ngoài (Hyperliquid) làm căn cứ lệnh. Cấm trên sổ `vn` khi đang bật   |
| Niêm phong sổ          | Cửa vận hành: đúng vùng, không database thừa                                    |
| `pending_notice`       | Thị trường đã tạo, chưa nhận lệnh mới                                           |
| Đối soát               | So sổ cái với ví và ngân hàng                                                   |
| Ngắt / halt            | Dừng khớp mới, giữ lệnh mở                                                      |
| URD                    | Yêu cầu người dùng                                                              |
| SRS                    | Đặc tả yêu cầu phần mềm                                                         |
| As-built               | Mô tả hệ thống đang có, không phải kiến trúc đích cũ                            |
