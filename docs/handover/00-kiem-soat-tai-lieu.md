# 00. Kiểm soát tài liệu

| Trường    | Giá trị                                              |
| --------- | ---------------------------------------------------- |
| Tên bộ    | Tài liệu chuyển giao dự án Exchange                  |
| Mã bộ     | HO-EX                                                |
| Phiên bản | 1.0                                                  |
| Ngày lập  | 28/12/2026                                           |
| Phạm vi   | Repo `exchange` tại thời điểm lập                    |
| Đối tượng | Đội phát triển, vận hành và phân tích mới nhận dự án |
| Phân loại | Nội bộ kỹ thuật. Không chứa secret, khóa, mật khẩu   |

## 1. Mục đích

Bộ này giúp đội mới:

1. Hiểu sản phẩm, người dùng và ràng buộc pháp lý của từng sổ.
2. Dựng môi trường và chạy được hai sổ local.
3. Đọc kiến trúc, dữ liệu và API đủ để sửa mã mà không phá bất biến tiền.
4. Biết việc nào đã có, việc nào còn trống trước khi nhận tiền thật.

## 2. Thứ tự thắng khi tài liệu lệch nhau

1. **Mã đang chạy** và schema đã sinh trong `packages/shared/` thắng mọi mô tả chữ khi nói về hành vi hiện tại.
2. **Spec giai đoạn đang mở** trong `docs/spec/` thắng khi đang triển khai giai đoạn đó.
3. **Bộ chuyển giao** (`docs/handover/`) thắng các mục “hiện trạng” cũ trong `docs/core/` khi hai bên mô tả repo khác nhau.
4. **docs/explain/** mô tả cách repo được lắp. Dùng khi sửa Compose, process hoặc đường dữ liệu.
5. **docs/core/** là bản đọc theo vai trò. Dùng cho quy tắc nghiệp vụ, sổ cái, engine, rủi ro. Đối chiếu mã nếu mục “hiện trạng” còn nói `user_address` không xác thực hoặc bảng `balances` sửa tay.
6. **docs/ops/** là quy trình vận hành bằng chữ. Router `/ops` là bề mặt phần mềm, không thay quy trình.

Sau khi một giai đoạn đóng, cập nhật `docs/core` và bộ chuyển giao cho khớp mã.

## 3. Quy ước viết

- Tiền, giá, khối lượng, phí, thuế là **số nguyên** theo đơn vị nhỏ nhất. Trên dây API chúng là chuỗi thập phân. Cấm số thực trên đường này.
- Tên sổ: `internal` (sổ thử), `vn` (sổ Việt Nam).
- Tên vai process: `all`, `edge-api`, `edge-ws`, `sequencer`, `ops`, `strategy`, `surveillance`, `ingest`, `promote`.
- Mã yêu cầu URD giữ tiền tố `URD-`. Mã SRS giữ tiền tố `SRS-` hoặc mã cũ `PRD-` / `NFR-` khi trùng với [docs/core/03-srs-prd.md](../core/03-srs-prd.md).
- Trạng thái yêu cầu: **Đã có** (mã đang bảo vệ), **Một phần** (có đường nhưng Compose local chưa chạy đủ process), **Còn mở** (chưa có trong mã hoặc chưa đủ điều kiện vận hành).

## 4. Những gì bộ này không chứa

- Secret, token Vault, unseal key, mật khẩu database, khóa PII.
- Tư vấn pháp lý hoặc kết luận đã được cấp phép.
- Cam kết độ trễ với khách.
- Hướng dẫn nhận tiền thật khi chưa có giấy phép, tài khoản ngân hàng tách biệt và thẩm định cấp độ 4.

## 5. Cách cập nhật

Khi sửa hành vi khách, nhân sự, API hoặc triển khai:

1. Sửa mã và test trước.
2. Chạy `just types` nếu hợp đồng HTTP hoặc WebSocket đổi.
3. Cập nhật tài liệu chuyển giao bị ảnh hưởng, ghi ngày và mục đổi ở cuối file đó.
4. Không tái sử dụng mã yêu cầu cho việc khác.

## 6. Lịch sử

| Phiên bản | Ngày       | Việc                                               |
| --------- | ---------- | -------------------------------------------------- |
| 1.0       | 28/12/2026 | Lập bộ chuyển giao as-built cho đội phát triển mới |
