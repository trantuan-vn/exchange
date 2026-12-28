# 12. Vận hành và sự cố

| Trường         | Giá trị                                                      |
| -------------- | ------------------------------------------------------------ |
| Mã             | HO-EX-OPS                                                    |
| Phiên bản      | 1.0                                                          |
| Ngày           | 28/12/2026                                                   |
| Runbook đầy đủ | [docs/core/12-runbook-ir-dr.md](../core/12-runbook-ir-dr.md) |
| Quy trình chữ  | [docs/ops](../ops/cap-do-4.md)                               |

Tài liệu này là lối vào cho đội mới. Khi có sự cố thật, làm theo runbook và quy trình, không chỉ theo trang này.

## 1. Ai làm gì khi lệch

| Vai                 | Việc                                              |
| ------------------- | ------------------------------------------------- |
| Trực kỹ thuật       | Xác định mức, ngắt phần cần ngắt, giữ log         |
| Trực vận hành       | Trạng thái thị trường, hàng rút, thông báo nội bộ |
| Đối soát            | Chạy bất biến sổ cái, ví, ngân hàng               |
| Tuân thủ            | Hạn chế tài khoản. Không sửa số dư                |
| Pháp chế            | Công bố và thông báo cơ quan                      |
| Người giữ mảnh khóa | Chỉ vào khi sự cố đụng khóa                       |

Một người không vừa kết luận sổ sạch vừa tắt ngắt rút.

## 2. Mức sự cố

| Mức | Ví dụ                                                | Việc ngay                                           |
| --- | ---------------------------------------------------- | --------------------------------------------------- |
| S1  | Lệch sổ cái, nghi mất khóa, rút khi đối soát đã lệch | Ngắt cả sổ hoặc ngắt rút toàn bộ. Gọi người thứ hai |
| S2  | Một tài sản lệch ví, một thị trường giá vỡ biên      | Ngắt đúng tài sản hoặc đúng thị trường              |
| S3  | Nến chậm, metric mất, node lệch nhưng chưa ghi có    | Giữ giao dịch nếu đối soát còn sạch                 |
| S4  | Lỗi giao diện không đụng lệnh và số dư               | Sửa theo quy trình thay đổi thường                  |

S1 và S2 ảnh hưởng giao dịch của khách: đồng hồ công bố 24 giờ bắt đầu từ lúc xác nhận khách bị ảnh hưởng.

## 3. Thứ tự ngắt khi chưa rõ tiền

1. Ngắt rút.
2. Ngắt đặt lệnh mới.
3. Giữ lệnh mở.
4. Chạy đối soát.
5. Chỉ hủy hàng loạt khi hai người quyết định và sổ đang ngắt.

Phần mềm: `/ops/book/halt`, đổi trạng thái thị trường, ngắt rút theo tài sản. Lệnh mở không bị xóa chỉ vì ngắt.

## 4. Việc trực hàng ngày trên cổng

- Màn Hôm nay: hàng KYC, rút, khiếu nại, cảnh báo.
- Đối soát cuối ngày: `/ops/daily-close`, `/ops/reconciliation`.
- Rút ấm: đủ hai người.
- Biểu phí: đề xuất và duyệt tách người.
- Sự cố: mở incident, ghi chú, công bố nếu pháp chế yêu cầu.

## 5. Local khác vận hành

| Việc                 | Local Compose      | Overlay prod                   |
| -------------------- | ------------------ | ------------------------------ |
| `custodyd` / `fiatd` | Không chạy         | Có Deployment                  |
| MPC                  | Paused             | Theo policy môi trường         |
| Vault                | File, TLS tắt      | HA, trong lãnh thổ với sổ `vn` |
| HSM                  | Giả / patch lab    | Bắt buộc trước tiền thật       |
| Faucet               | Có trên `internal` | Không                          |

Đừng kết luận “rút không chạy” trên local là lỗi sản xuất khi process phát sóng chưa được bật.

## 6. Phục hồi

- Process backend chết: khởi động lại. Engine phục hồi lệnh mở từ `engine_events` và lệnh còn mở, không từ ảnh sổ nhớ.
- Mất ClickHouse: dựng lại nến từ PostgreSQL. Giao dịch đã commit giữ nguyên.
- Mất Postgres: dừng nhận lệnh. Phục hồi từ bản sao lưu. Không mở sổ khi chưa đối soát.
- Mất Vault: workload không lấy được secret. Không nhét mật khẩu dài hạn vào image để “chạy tạm” trên vận hành.
- Mất một participant MPC: còn hai thì ký được. Mất hai thì dừng ký, không tìm đường khóa nóng.

Diễn tập phục hồi PostgreSQL và diễn tập mất ví nóng là việc phải làm trước tiền thật. Runbook mô tả cách làm.

## 7. Công bố

Sự cố công nghệ ảnh hưởng giao dịch của khách có bản công bố. Mẫu do pháp chế giữ. Người trực không tự đăng nội dung chưa duyệt.

Kênh khách: `/disclosures`. Cổng nhân sự: màn công bố.

## 8. Nhật ký cần giữ khi sự cố

- Log process backend, signer, custodyd, fiatd.
- `engine_events` quanh thời điểm lệch.
- `ledger_entries` của `tx_id` liên quan.
- Phiếu duyệt ops.
- Không dump PII ra ticket công khai.

## 9. Liên hệ nội bộ

Repo không chứa danh bạ trực. Khi nhận bàn giao, điền người trực, người đối soát, người giữ mảnh, pháp chế vào checklist [15](15-checklist-chuyen-giao.md). Để trống các ô đó thì chưa được nhận tiền thật.
