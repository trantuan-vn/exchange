# Phương án hệ thống trước thẩm định

Tài liệu này mô tả các vùng của hệ thống để chuẩn bị hồ sơ. Đây không phải biên bản thẩm định và không ghi kết quả thẩm định.

## Các vùng

- Web khách: `apps/frontend`, cổng dev 3000.
- Web vận hành: `apps/frontend_admin`, cổng dev 3001, gọi `OPS_ADDR`.
- Cổng công khai của API và cổng vận hành tách process listener. Sổ `vn` chỉ nghe `OPS_ADDR` trên loopback.
- `signer`, `custodyd`, `fiatd`.
- PostgreSQL.
- `KYC_STORE` cho hồ sơ đã niêm phong.
- `DISCLOSURE_STORE` khi pháp chế yêu cầu bản lưu ngoài cơ sở dữ liệu.
- Cổng metric, gồm số cảnh báo đang mở và đồng hồ hạn công bố.

## Đã có trong repo ở cuối giai đoạn này

- Hai người trên hồ sơ, biểu phí, ngắt sổ, hủy lệnh mở, quét phí và thuế VND.
- Mười quy trình điểm a đến k nằm trong `docs/ops/quy-trinh`.
- Công bố, sự cố và khiếu nại có nhật ký chèn.
- Báo cáo tháng và mười nhóm dữ liệu lưu xuất ra thư mục ngoài worktree.

## Còn trống trước khi khai thác

- Số văn bản thẩm định của Bộ Công an.
- Phạm vi và số văn bản kiểm thử xâm nhập.
- Nhật ký tập trung ngoài stdout của tiến trình.
- Phân vùng mạng của môi trường thật.
- HSM hoặc cụm khóa lạnh.
- Diễn tập mất ví nóng.

`gaps.json` để các mục trên là null. Phần mềm không có cờ để tự điền.
