# Tài liệu chuyển giao

Bộ này dành cho đội phát triển mới. Đọc xong, đội có thể dựng môi trường, hiểu nghiệp vụ, sửa mã, kiểm thử và vận hành sàn mà không cần người bàn giao ngồi cạnh.

Ngày lập: **28/12/2026**. Phiên bản bộ: **1.0**. Ngôn ngữ: tiếng Việt.

Đây là tài liệu **as-built**: mô tả hệ thống đang có trong cây mã, Compose local và manifest triển khai. Spec giai đoạn và 12 tài liệu cốt lõi vẫn là nguồn khi đang làm một giai đoạn. Khi bộ chuyển giao và spec giai đoạn lệch ở việc đang làm, spec giai đoạn thắng cho đến khi giai đoạn đó đóng.

**Không phải tư vấn pháp lý.** Văn bản neo nằm ở [khung sản phẩm](../spec/00-khung-san-pham.md). Pháp chế đối chiếu bản gốc trước khi nộp hồ sơ hoặc nhận tiền thật.

## Đọc theo vai trò

| Vai trò                     | Đọc trước                                                                                          | Rồi đọc                                                                                                           |
| --------------------------- | -------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------- |
| Quản lý dự án, chủ sản phẩm | [00 Kiểm soát tài liệu](00-kiem-soat-tai-lieu.md), [01 URD](01-urd.md)                             | [14 Khoảng trống](14-khoang-trong-rui-ro.md), [15 Checklist](15-checklist-chuyen-giao.md)                         |
| Phân tích nghiệp vụ         | [01 URD](01-urd.md), [02 SRS](02-srs.md)                                                           | [03 Hướng dẫn khách](03-huong-dan-nguoi-dung.md), [04 Hướng dẫn nhân sự](04-huong-dan-nhan-su.md)                 |
| Lập trình viên mới          | [05 Hướng dẫn lập trình](05-huong-dan-lap-trinh-vien.md), [06 Kiến trúc](06-kien-truc-he-thong.md) | [07 Dữ liệu](07-mo-hinh-du-lieu.md), [08 API](08-api-va-tich-hop.md), [11 Kiểm thử](11-kiem-thu-va-chat-luong.md) |
| Nhân sự vận hành            | [04 Hướng dẫn nhân sự](04-huong-dan-nhan-su.md), [12 Vận hành](12-van-hanh-va-su-co.md)            | [docs/ops](../ops/cap-do-4.md)                                                                                    |
| Khách hàng, hỗ trợ          | [03 Hướng dẫn khách](03-huong-dan-nguoi-dung.md)                                                   | Trang `/learn`, `/fees`, `/procedures` trên giao diện                                                             |
| An toàn thông tin           | [09 Bảo mật](09-bao-mat.md)                                                                        | [docs/core/05](../core/05-kien-truc-bao-mat.md), [ADR bảo mật](../spec/adr-bao-mat-0-kiem-ke.md)                  |
| DevOps                      | [10 Triển khai](10-trien-khai-va-moi-truong.md)                                                    | [deploy/README.md](../../deploy/README.md)                                                                        |

## Mục lục bộ chuyển giao

| #   | Tài liệu                                                   | Loại       | Dùng khi                                            |
| --- | ---------------------------------------------------------- | ---------- | --------------------------------------------------- |
| 00  | [Kiểm soát tài liệu](00-kiem-soat-tai-lieu.md)             | Quản trị   | Biết bộ nào thắng khi hai tài liệu lệch nhau        |
| 01  | [URD — Yêu cầu người dùng](01-urd.md)                      | Nghiệp vụ  | Hiểu ai dùng hệ thống và họ cần làm gì              |
| 02  | [SRS — Đặc tả yêu cầu phần mềm](02-srs.md)                 | Kỹ thuật   | Biết yêu cầu nào đã có trong mã, yêu cầu nào còn mở |
| 03  | [Hướng dẫn người dùng — khách](03-huong-dan-nguoi-dung.md) | Người dùng | Mở tài khoản, giao dịch, nạp rút, khiếu nại         |
| 04  | [Hướng dẫn nhân sự](04-huong-dan-nhan-su.md)               | Người dùng | Vào cổng vận hành và xử lý hàng chờ                 |
| 05  | [Hướng dẫn lập trình viên](05-huong-dan-lap-trinh-vien.md) | Kỹ thuật   | Dựng máy, sửa mã, sinh type, thêm API               |
| 06  | [Kiến trúc hệ thống](06-kien-truc-he-thong.md)             | Kỹ thuật   | Thành phần, hai sổ, luồng đặt lệnh và rút           |
| 07  | [Mô hình dữ liệu](07-mo-hinh-du-lieu.md)                   | Kỹ thuật   | PostgreSQL, ClickHouse, file ngoài database         |
| 08  | [API và tích hợp](08-api-va-tich-hop.md)                   | Kỹ thuật   | REST, WebSocket, SDK, cổng `/ops`                   |
| 09  | [Bảo mật](09-bao-mat.md)                                   | Kỹ thuật   | Passkey, Vault, MPC, tách cổng, PII                 |
| 10  | [Triển khai và môi trường](10-trien-khai-va-moi-truong.md) | Vận hành   | Local, Railway, Kubernetes                          |
| 11  | [Kiểm thử và chất lượng](11-kiem-thu-va-chat-luong.md)     | Kỹ thuật   | Lệnh test, bất biến tiền, phạm vi bảo vệ            |
| 12  | [Vận hành và sự cố](12-van-hanh-va-su-co.md)               | Vận hành   | Trực, ngắt, đối soát, công bố                       |
| 13  | [Thuật ngữ](13-thuat-ngu.md)                               | Tham chiếu | Từ dùng trong mã và tài liệu                        |
| 14  | [Khoảng trống và rủi ro](14-khoang-trong-rui-ro.md)        | Quản trị   | Việc chưa xong trước khi nhận tiền thật             |
| 15  | [Checklist chuyển giao](15-checklist-chuyen-giao.md)       | Quản trị   | Nghiệm thu việc bàn giao cho đội mới                |

## Bộ tài liệu đã có trong repo

Bộ chuyển giao không thay các bộ dưới đây. Nó chỉ là lối vào.

| Bộ                  | Đường                                     | Việc                                                |
| ------------------- | ----------------------------------------- | --------------------------------------------------- |
| Giải thích repo     | [docs/explain](../explain/README.md)      | Bản đồ thư mục, hai sổ, tiến trình, luồng đang chạy |
| 12 tài liệu cốt lõi | [docs/core](../core/README.md)            | Đọc theo vai trò: pháp lý, KYC, engine, sổ cái, API |
| Spec giai đoạn      | [docs/spec](../spec/00-khung-san-pham.md) | Khung sản phẩm và lệnh lập trình từng giai đoạn     |
| Quy trình vận hành  | [docs/ops](../ops/cap-do-4.md)            | Quy trình bằng chữ, không phải router `/ops`        |
| Triển khai          | [deploy](../../deploy/README.md)          | Local, Railway, Kubernetes                          |
| Lối vào repo        | [README.md](../../README.md)              | Cây thư mục, lệnh Compose, cổng host                |

Một số mục “hiện trạng” trong [docs/core](../core/README.md) được viết khi repo còn thiếu sổ cái, KYC và nạp rút. Khi đọc các mục đó, đối chiếu với bộ chuyển giao và với mã. Hành vi đang chạy nằm ở `apps/` và ở [docs/explain](../explain/README.md).

## Sản phẩm trong một đoạn

Sàn giao dịch tập trung **giao ngay**. Một mã nguồn chạy hai sổ tách biệt: sổ thử `internal` và sổ Việt Nam `vn`. Mỗi sổ có PostgreSQL, ClickHouse, Vault và thư mục dữ liệu riêng. Không có lệnh chuyển số dư từ sổ này sang sổ kia.

Khách đăng nhập bằng passkey, đặt lệnh limit hoặc market trên sổ lệnh trung tâm, xem số dư, nạp rút, dùng bot lưới hoặc DCA, gửi khiếu nại. Nhân sự vào cổng riêng trên loopback, duyệt KYC, duyệt rút, đổi trạng thái thị trường, đối soát và giám sát.

## Lệnh dựng nhanh trên máy dev

```bash
just compose-internal-up   # sổ thử, faucet, bot USDC, data/internal
just compose-vn-up         # sổ Việt Nam, không test-tools, profile mpc, data/vn
```

Hai stack dùng chung cổng host nên mỗi lúc chỉ chạy một stack. Chi tiết ở [hướng dẫn lập trình viên](05-huong-dan-lap-trinh-vien.md).
