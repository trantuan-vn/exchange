# 12 tài liệu cốt lõi

Bộ này là bản đọc theo vai trò để xây sàn giao dịch tập trung trên repo hiện tại. Khung sản phẩm và spec làm việc vẫn là nguồn chi tiết khi triển khai:

- [Khung sản phẩm](../spec/00-khung-san-pham.md)
- [Spec giai đoạn A](../spec/01-giai-doan-a.md)
- [Spec giai đoạn B](../spec/02-giai-doan-b.md)
- [Spec giai đoạn C](../spec/03-giai-doan-c.md)
- [Spec giai đoạn D](../spec/04-giai-doan-d.md)
- [Spec giai đoạn E](../spec/05-giai-doan-e.md)
- [Spec giai đoạn F](../spec/06-giai-doan-f.md)
- [Spec giao diện khách và cổng vận hành](../spec/07-giao-dien.md)
- [Spec lệnh lập trình](../spec/08-lenh-lap-trinh.md)
- [Spec lệnh bảo mật Vault/KMS/HSM/MPC](../spec/09-lenh-bao-mat-vault-mpc.md)
- [Spec thứ tự lệnh sau giai đoạn 2](../spec/10-thu-tu-lenh.md)
- [Spec lệnh lập trình giai đoạn E và F](../spec/11-lenh-giai-doan-e-f.md)
- [Kiến trúc Vault + KMS + HSM + MPC](../spec/kien-truc-vault-kms-hsm-mpc-cex.md)

Khi tài liệu cốt lõi và spec giai đoạn lệch nhau ở việc đang làm, spec giai đoạn thắng cho đến khi giai đoạn đó đóng. Sau khi đóng, cập nhật tài liệu cốt lõi cho khớp.

**Không phải tư vấn pháp lý.** Các ràng buộc pháp lý được rút từ văn bản công khai đã neo trong khung sản phẩm, chốt đến ngày 3/12/2026. Pháp chế đối chiếu bản gốc trước khi nộp hồ sơ hoặc nhận tiền thật.

| #   | Tài liệu                                                       | Dùng khi                                                |
| --- | -------------------------------------------------------------- | ------------------------------------------------------- |
| 01  | [BRD và phân tích pháp lý / giấy phép](01-brd-phap-ly.md)      | Quyết định làm gì, ở sổ nào, có được vận hành không     |
| 02  | [Chính sách KYC/AML](02-chinh-sach-kyc-aml.md)                 | Định danh, sàng lọc, báo cáo giao dịch đáng ngờ         |
| 03  | [SRS/PRD](03-srs-prd.md)                                       | Yêu cầu chức năng và phi chức năng, gắn giai đoạn       |
| 04  | [Kiến trúc hệ thống](04-kien-truc-he-thong.md)                 | Thành phần và đường nối                                 |
| 05  | [Kiến trúc bảo mật và mô hình đe dọa](05-kien-truc-bao-mat.md) | Biên tin cậy, khóa, ví nóng/ấm/lạnh                     |
| 06  | [Matching engine](06-matching-engine.md)                       | Khớp lệnh, loại lệnh, phục hồi                          |
| 07  | [Sổ cái](07-ledger.md)                                         | Bút toán kép, đối soát, số dư                           |
| 08  | [Ví và tích hợp blockchain](08-vi-blockchain.md)               | Nạp, rút, node, xác nhận, reorg                         |
| 09  | [Quản trị rủi ro](09-quan-tri-rui-ro.md)                       | Giám sát, ngắt, hạn mức; không đòn bẩy trên sổ Việt Nam |
| 10  | [API REST và WebSocket](10-api.md)                             | Hợp đồng hiện tại và hợp đồng đích                      |
| 11  | [Kế hoạch kiểm thử](11-ke-hoach-kiem-thu.md)                   | Tiền, tải, phát lại engine                              |
| 12  | [Runbook, ứng phó sự cố, khôi phục](12-runbook-ir-dr.md)       | Trực, ngắt, công bố, phục hồi                           |

## Trạng thái repo khi viết bộ này

Đã có sổ lệnh trong bộ nhớ, khớp giá–thời gian, lệnh limit và market, khóa số dư trên PostgreSQL, REST, WebSocket, nến ClickHouse, frontend và bot. Chưa có sổ cái kép, định danh pháp lý, nạp rút, ví, ngân hàng, giám sát và cấp độ 4. `POST /api/drip` và faucet trong `/api/admin` còn đúc số dư; bản vận hành không được đăng ký hai đường này.
