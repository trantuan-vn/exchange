# Bật nạp rút BTC trên cổng nhân sự

Hướng dẫn này dành cho sổ Việt Nam local. Làm đúng bốn bước trên trang **Tài sản**:

1. Chèn chính sách với các số lab
2. Thêm nguồn chain `alpha` và `beta`
3. Thêm ba địa chỉ nóng, lạnh, treasury
4. Bật lưu ký

Sau bước 4, khách hết lỗi `CUSTODY_DISABLED` khi mở nạp BTC. Stack Compose local chưa chạy `custodyd`, nên khoản nạp chain vẫn chưa được cộng số dư.

## 1. Trước khi bắt đầu

| Việc | Giá trị |
| --- | --- |
| Cổng nhân sự | http://127.0.0.1:3001 |
| Trang làm việc | **Tài sản** (`/assets`) |
| Tài sản | `BTC` |
| Số lẻ BTC | 8, nên `1 BTC = 100.000.000 atoms` |

Cần hai nhân sự khác nhau, cả hai đều được duyệt:

| Tên trên cổng | Địa chỉ ký local |
| --- | --- |
| Nhân sự một | `0x8d9d30a53a55723ef844cf60d8f497cc03411452` |
| Nhân sự hai | `0x95e2a5aad1cbff216b494117e304e37ddc4e3847` |

Cả hai đang giữ vai `market` và `reconciliation`.

1. Mở trình duyệt có ví, ví dụ MetaMask.
2. Chọn đúng địa chỉ của người đang đăng nhập.
3. Vào http://127.0.0.1:3001
4. Bấm **Ký và vào**.
5. Mở menu **Tài sản**.
6. Bấm dòng `BTC`.

Người đang đăng nhập là **Chỗ 1**. Mỗi lần chèn chính sách, thêm nguồn, hoặc thêm địa chỉ, chọn người còn lại ở **Chỗ 2**. Hai chỗ phải là hai người khác nhau.

Lý do bắt buộc, tối đa 200 ký tự, không chứa 9 chữ số liền nhau. Ví dụ: `Mo nap rut BTC lab`.

Khi thành công, góc màn hình hiện **Đã ghi.**

VND không đi đường này. VND mở bằng tài khoản ngân hàng sàn rồi **Bật nạp rút VND**. BP làm lại đủ bốn bước trên dòng `BP`.

## 2. Chèn chính sách

Giữ nguyên các ô form mặc định. Đó là bộ số lab:

| Ô trên form | Số điền | Nghĩa |
| --- | --- | --- |
| Xác nhận ghi có | `3` | Đủ 3 khối thì cộng số dư nạp |
| Xác nhận cuối | `6` | Đủ 6 khối thì khoản được chốt |
| Bụi (atoms) | `0` | Không bỏ khoản nhỏ |
| Rút tối thiểu (atoms) | `1` | Rút được từ 1 atom |
| Phí mạng (atoms) | `10` | Phí mạng dự kiến |
| Nóng mỗi lần | `1000000` | `0,01 BTC` |
| Nóng mỗi ngày | `3000000` | `0,03 BTC` |
| Ấm mỗi lần | `10000000` | `0,1 BTC` |
| Ấm mỗi ngày | `20000000` | `0,2 BTC` |
| Tài khoản mỗi lần | `1000000000` | `10 BTC` |
| Tài khoản mỗi ngày | `1000000000` | `10 BTC` |
| Mẫu địa chỉ | `^sim1[0-9a-f]{32}$` | Địa chỉ local dạng `sim1` + 32 ký tự hex |

1. Để tick **Dòng mở sổ**. Bỏ tick thì chính sách chưa hiệu lực ngay, các bước sau sẽ báo thiếu chính sách.
2. Để trống **Bắt buộc memo**. BTC local không dùng memo.
3. Ở khối **Hai người duyệt**, chọn nhân sự còn lại.
4. Ghi lý do, ví dụ `Chen chinh sach BTC lab`.
5. Bấm **Chèn chính sách**.

Kiểm tra: bảng **Lịch sử chính sách · BTC** có một dòng `3` / `6` / `0`. Khối **Lưu ký chain · BTC** hiện mẫu địa chỉ `^sim1[0-9a-f]{32}$`. Dòng **Còn thiếu** vẫn còn nguồn chain, nóng, lạnh, treasury.

## 3. Thêm nguồn chain `alpha` và `beta`

Sàn cần ít nhất hai nguồn. Mỗi tên chỉ gồm chữ, số, `.`, `_`, `-`.

Lần 1:

1. Ô **Tên nguồn**: `alpha`
2. Chọn người còn lại ở Chỗ 2
3. Lý do: `Them nguon alpha BTC`
4. Bấm **Thêm nguồn**

Lần 2:

1. Ô **Tên nguồn**: `beta`
2. Chọn người còn lại ở Chỗ 2
3. Lý do: `Them nguon beta BTC`
4. Bấm **Thêm nguồn**

Kiểm tra: bảng **Nguồn chain** có `alpha` và `beta`. Dòng **Còn thiếu** không còn `nguồn chain`.

## 4. Thêm ba địa chỉ nóng, lạnh, treasury

Đây là địa chỉ vận hành của sàn. Khách không nhận các địa chỉ này. Mỗi địa chỉ chỉ dùng một lần trên cùng tài sản, và phải khớp mẫu `sim1` + 32 ký tự hex.

Tầng **ấm** không bắt buộc để bật lưu ký. Lab này chỉ cần nóng, lạnh, treasury.

| Tầng trên form | Địa chỉ điền |
| --- | --- |
| nóng | `sim1aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa` |
| lạnh | `sim1bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb` |
| treasury | `sim1cccccccccccccccccccccccccccccccc` |

Làm ba lần, mỗi lần một tầng:

1. Chọn **Tầng**
2. Dán **Địa chỉ** đúng dòng trong bảng
3. Chọn người còn lại ở Chỗ 2
4. Ghi lý do, ví dụ `Them dia chi nong BTC`
5. Bấm **Thêm địa chỉ**

Kiểm tra: bảng **Địa chỉ vận hành** có đủ ba dòng nóng, lạnh, treasury. Màn hình hiện **Đủ điều kiện bật.** Nút **Bật lưu ký** sáng lên.

## 5. Bật lưu ký

Bước này cần vai `reconciliation`. Một người ghi, không chọn Chỗ 2.

1. Ô **Lý do**: `Bat luu ky BTC lab`
2. Bấm **Bật lưu ký**

Kiểm tra trên cổng nhân sự:

- Khối lưu ký hiện **Nạp và rút tài sản này đang mở.**
- Bảng tài sản: cột **Nạp** và **Rút** của `BTC` chuyển **mở**

Kiểm tra phía khách:

1. Mở http://localhost:3000/wallet
2. Chọn BTC, mở nạp
3. Hết thông báo `Tài sản này chưa mở nạp và rút. CUSTODY_DISABLED`

Nếu vẫn còn `CUSTODY_DISABLED`, quay lại trang **Tài sản**, bấm `BTC`, đọc dòng **Còn thiếu**.

## 6. Thứ tự không được đảo

Địa chỉ vận hành chỉ chèn được sau khi chính sách đã hiệu lực. Nút **Bật lưu ký** chỉ sáng khi đủ cả năm mục: chính sách, đủ nguồn, nóng, lạnh, treasury.

Làm đúng thứ tự:

**Chèn chính sách → thêm `alpha` → thêm `beta` → thêm nóng → thêm lạnh → thêm treasury → Bật lưu ký**

## 7. Lỗi thường gặp

| Hiện trên màn hình | Việc cần làm |
| --- | --- |
| `Không có quyền vào cổng này.` | Đổi đúng địa chỉ ví của nhân sự, rồi ký lại |
| Nút ghi bị tắt, dòng **Chưa được duyệt trong 24 giờ đầu.** | Dùng Nhân sự một hoặc Nhân sự hai |
| `SELF_APPROVAL` | Chỗ 2 phải là người khác Chỗ 1 |
| `Cần một lý do.` | Điền lý do trước khi bấm |
| `CUSTODY_DISABLED` khi thêm địa chỉ | Chèn chính sách trước, và giữ tick **Dòng mở sổ** |
| `ADDRESS_INVALID` | Dán đúng địa chỉ `sim1` + 32 ký tự hex trong bảng |
| `COMMAND_CONFLICT` | Tên nguồn hoặc địa chỉ đó đã có trên BTC |
| `CUSTODY_INCOMPLETE` | Còn thiếu nguồn hoặc một trong ba tầng nóng, lạnh, treasury |
| `RECON_HALT` | Cửa đang ngắt. Gỡ ngắt ở trang **Đối soát** sau khi sổ sạch |
| Khách vẫn thấy `CUSTODY_DISABLED` | Chưa bấm **Bật lưu ký**, hoặc chính sách chưa hiệu lực |
