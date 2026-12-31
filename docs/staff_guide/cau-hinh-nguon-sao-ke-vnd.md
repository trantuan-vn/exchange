# Cấu hình nguồn sao kê VND

Hướng dẫn này dành cho sổ Việt Nam. `fiatd` đọc sao kê theo đúng một nguồn nhân sự chọn: gọi API ngân hàng, đọc file, hoặc nối Napas. Đổi nguồn là ghi một dòng mới. Khi có ngân hàng thật, chỉ cần đổi URL và token.

## 1. Trước khi bắt đầu

| Việc                | Giá trị                 |
| ------------------- | ----------------------- |
| Cổng nhân sự        | http://127.0.0.1:3001   |
| Trang làm việc      | **Tài sản** (`/assets`) |
| Ngân hàng giả local | http://127.0.0.1:9093   |
| Token ngân hàng giả | `local-mock-bank`       |

Cần hai nhân sự khác nhau, cả hai có vai `reconciliation`.

Trên stack local, `just compose-vn-up` chạy `fiatd` và `mock-bank`. Ngân hàng giả nói cả ba cách đọc.

Khai đủ ba tài khoản sàn rồi **Bật cổng VND** trước khi thử nạp.

## 2. Chọn nguồn trên cổng nhân sự

1. Mở **Tài sản**.
2. Ở khung **Nguồn sao kê VND**, chọn một cách:
   - **Gọi API ngân hàng**: URL `http://mock-bank:9093`, token `local-mock-bank`
   - **Đọc file sao kê**: vào `/data/fiat/inbox`, lệnh chi `/data/fiat/outbox`, đã đọc `/data/fiat/done`
   - **Nối Napas**: cùng URL ngân hàng giả, mã thành viên `MOCK`, token `local-mock-bank`
3. Ghi lý do, bấm **Ghi nguồn sao kê**. Việc chờ người thứ hai. Đăng xuất, đăng nhập nhân sự `reconciliation` khác, mở lại **Tài sản**, bấm **Xác nhận chỗ thứ hai**.

`fiatd` đọc dòng mới nhất trong khoảng 5 giây.

## 3. Thử nạp bằng ngân hàng giả

1. Khách liên kết tài khoản đứng tên đúng hồ sơ. Trên trang ngân hàng giả, mở đúng số đó với đúng tên KYC. Tài khoản mẫu `0123456789` / `NGUYEN VAN A` chỉ dùng khi hồ sơ khách khớp tên đó.
2. Khách lấy mã `EX…` trên trang ví.
3. Mở http://127.0.0.1:9093, chuyển tiền vào sàn với nội dung chứa mã đó.
4. Đợi vài giây. Số dư VND của khách tăng nếu tên, số tài khoản và mã khớp.

Khi chọn đọc file, ngân hàng giả cũng ghi từng dòng vào `/data/fiat/inbox`. `fiatd` đọc file rồi chuyển sang thư mục đã đọc.

## 4. Thử rút

Khách gửi yêu cầu rút VND. `fiatd` gửi lệnh chi sang nguồn đang chọn. Ngân hàng giả ghi dòng tiền ra với mã `WD…`. Lần đọc sao kê sau chuyển lệnh sang **Hoàn tất**.

## 5. Nối ngân hàng thật

Giữ nguyên cách đọc đã chọn. Đổi **URL gốc** và **Token hoặc khóa** sang thông tin ngân hàng hoặc Napas. Hợp đồng dòng sao kê:

- `bank_ref`, `amount` (dương là tiền vào), `narrative`
- `counterparty_account`, `counterparty_name`
- `reported_balance`, `outcome` (`settled` hoặc `rejected` khi chi)

API ngân hàng: `GET /v1/accounts/{purpose}/statements` và `POST /v1/payouts`.

Napas: `POST /napas/v2/statement` và `POST /napas/v2/payment`.

File: JSON `{ "purpose": "client", "lines": [ ... ] }` hoặc CSV cùng các cột.
