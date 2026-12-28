# 04. Hướng dẫn nhân sự — cổng vận hành

| Trường        | Giá trị                     |
| ------------- | --------------------------- |
| Mã            | HO-EX-UG-NS                 |
| Phiên bản     | 1.0                         |
| Ngày          | 28/12/2026                  |
| Ứng dụng      | `apps/frontend_admin`       |
| Địa chỉ local | http://127.0.0.1:3001       |
| API           | http://127.0.0.1:8002/ops/… |

Cổng này chỉ dành cho nhân sự. Không dùng phiên khách. Không gọi `/api/trade`. Quy trình bằng chữ nằm ở [docs/ops](../ops/cap-do-4.md). Tài liệu này mô tả cách dùng phần mềm.

## 1. Điều kiện vào cổng

1. Stack đang chạy. Cổng `3001` chỉ có khi Compose đang chạy.
2. Đã bootstrap ít nhất hai nhân sự trên Postgres của đúng sổ.
3. Trình duyệt mở `http://127.0.0.1:3001`.
4. Có ví hoặc công cụ ký đúng địa chỉ đã gắn.

Sổ thử:

```bash
docker exec -i exchange-internal-postgres psql -U postgres -d exchange <<'SQL'
SELECT * FROM staff_bootstrap(
  'internal',
  'Nhân sự một',
  '0x1111111111111111111111111111111111111111',
  ARRAY['kyc', 'withdrawals', 'market', 'reconciliation', 'compliance', 'engineering', 'legal', 'support'],
  'Nhân sự hai',
  '0x2222222222222222222222222222222222222222',
  ARRAY['legal']
);
SQL
```

Sổ `vn`: đổi container thành `exchange-vn-postgres` và `venue` thành `vn`.

Hai địa chỉ trên là địa chỉ mẫu local. Môi trường thật dùng địa chỉ do pháp chế cấp, không dùng lại mẫu này.

## 2. Đăng nhập và thoát

1. Mở cổng nhân sự.
2. Bấm **Ký và vào**.
3. Ký bằng một trong hai địa chỉ đã bootstrap.
4. Phiên nằm trong `sessionStorage` khóa `ops.session`. Đóng tab là hết phiên trên máy đó.
5. **Thoát** gọi `DELETE /ops/session`.

Phiên hết hạn thì trang đưa về đăng nhập. Màn Hôm nay làm mới khoảng 15 giây.

## 3. Vai trò

| Vai              | Việc trên cổng                                  |
| ---------------- | ----------------------------------------------- |
| `kyc`            | Hàng chờ hồ sơ, xem, duyệt, từ chối             |
| `withdrawals`    | Hàng chờ rút, duyệt                             |
| `market`         | Thị trường, tài sản, biểu phí, nhà cái          |
| `reconciliation` | Đối soát, tài sản, nhà cái, rủi ro              |
| `compliance`     | Giám sát, thống kê, rủi ro                      |
| `support`        | Khiếu nại, thống kê, rủi ro                     |
| `legal`          | Công bố, nhân sự, báo cáo, thị trường, thí điểm |
| `engineering`    | Màn kỹ thuật. Không vào trang tài khoản khách   |

Một người có thể giữ nhiều vai. Việc hai người không được cùng một người làm cả hai phía.

## 4. Màn Hôm nay

Màn đầu sau đăng nhập. Hiện hàng chờ theo vai, dải rủi ro, việc cần xử lý. Mở từng hàng để vào đúng màn.

Không bỏ qua dải rủi ro khi có lệch đối soát hoặc ngắt đang mở.

## 5. KYC

1. Mở **KYC**.
2. Lọc hàng chờ.
3. Mở hồ sơ. Ảnh giấy tờ chỉ xem trên cổng nhân sự.
4. Duyệt hoặc từ chối, ghi lý do khi từ chối.
5. Không duyệt hồ sơ của chính mình.

Sau khi duyệt, tài khoản chuyển `approved` và được đặt lệnh mới nếu các cửa khác đã mở.

Tài khoản mở từ KYC, cảnh báo hoặc rút tại `/accounts/[id]`.

## 6. Thị trường, tài sản, phí

**Tài sản**: tạo token, chính sách nạp rút, đưa tài sản vào giao dịch khi đủ điều kiện.

**Thị trường**: tạo cặp, xem chi tiết, đổi trạng thái.

| Trạng thái       | Ý nghĩa với khách                                 |
| ---------------- | ------------------------------------------------- |
| `pending_notice` | Chưa nhận lệnh mới. Mặc định lúc tạo trên sổ `vn` |
| `trading`        | Đặt và khớp bình thường                           |
| `post_only`      | Chỉ nhận lệnh làm maker                           |
| `halt`           | Ngắt. Không khớp mới                              |
| `withdraw_only`  | Chỉ rút, không giao dịch mới                      |
| `delisted`       | Đã hủy niêm yết. Không xóa số dư                  |

Niêm yết hoặc hủy niêm yết đi cùng công bố. Hủy niêm yết đi qua chỉ rút trước.

**Phí**: đề xuất biểu mới. Người thứ hai duyệt. Không sửa phí bằng cách đổi hằng số trong config lúc đang khớp.

## 7. Rút

1. Mở **Rút**.
2. Đọc tài sản, số lượng, địa chỉ, tầng nóng/ấm, sàng lọc.
3. Duyệt hoặc từ chối.
4. Tầng ấm cần hai nhân sự khác nhau. Người thứ hai không phải người thứ nhất.

Cổng chỉ đổi trạng thái duyệt. Cổng không ký, không giữ mảnh MPC.

Trên local, policy MPC đang tạm dừng. Duyệt xong chưa có nghĩa là đã có chữ ký chain.

## 8. Đối soát

Màn **Đối soát** so sổ cái với ví và ngân hàng. Lệch quá ngưỡng thì ngắt rút của tài sản đó. Người đối soát là người được phép nói sổ sạch. Một người không vừa kết luận sổ sạch vừa tự tắt ngắt rút.

## 9. Giám sát và rủi ro

**Giám sát**: cảnh báo mẫu giao dịch. Mở hồ sơ, ghi kết luận.

**Rủi ro**: ngưỡng đang hiệu lực và lịch sử. Đổi ngưỡng là chèn dòng mới, không sửa dòng cũ.

Ngắt sổ, hủy lệnh mở hàng loạt, hạn chế tài khoản chỉ làm khi quy trình cho phép và thường cần người thứ hai.

## 10. Khiếu nại, công bố, báo cáo

- **Khiếu nại**: nhận, gán, trả lời, đóng. Khách theo dõi bằng mã trên web.
- **Công bố**: niêm yết, sự cố, bản tin. Sự cố ảnh hưởng giao dịch của khách có đồng hồ công bố.
- **Báo cáo**: báo cáo tháng, xuất lưu giữ, gói cấp phép.

Nội dung gửi cơ quan do pháp chế duyệt. Phần mềm chỉ xuất gói.

## 11. Nhân sự, nhà cái, thí điểm, sổ nước ngoài

- **Nhân sự**: tạo, gán vai, vô hiệu. Chỉ `legal`.
- **Nhà cái**: chỉ hiện khi `house_enabled`. Vốn nhà cái tách khỏi khách.
- **Thí điểm**: mở hoặc đóng cửa nhận lệnh nhà cái. Cần hai người đúng vai.
- **Sổ nước ngoài**: chỉ hiện khi `venue_id` không phải `vn` và không phải `internal`.

Niêm phong sổ là việc hai người. Sổ đã niêm từ chối database thừa và sai vùng.

## 12. Việc nhân sự không làm trên cổng

- Không cộng trừ số dư tay.
- Không lấy secret API của khách.
- Không đăng nhập cổng này bằng passkey khách.
- Không mở cổng này ra Internet trên bản sổ `vn` local/lab: API ops ở loopback.
- Không dùng tài khoản staff để đặt lệnh khách.

## 13. Lỗi thường gặp

| Hiện tượng                          | Việc cần làm                                               |
| ----------------------------------- | ---------------------------------------------------------- |
| Không vào được `:3001`              | Compose chưa chạy, hoặc chỉ chạy `just frontend`           |
| Ký xong vẫn bị từ chối              | Địa chỉ chưa bootstrap, sai sổ, hoặc nhân sự đã bị vô hiệu |
| Không thấy màn KYC                  | Tài khoản staff thiếu vai `kyc`                            |
| Duyệt rút xong không có tx hash     | Bình thường trên local: MPC paused, `custodyd` không chạy  |
| engineering không mở được tài khoản | Đúng thiết kế                                              |

Khi sự cố tiền hoặc khóa, làm theo [vận hành và sự cố](12-van-hanh-va-su-co.md), không tự “sửa số” trên database.
