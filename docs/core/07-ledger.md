# 07. Sổ cái

Sổ cái là sự thật về số dư. Sổ lệnh chỉ khóa và giải phóng số dư thông qua bút toán. Không hàm nào được cộng trừ số dư ngoài sổ cái.

Schema giai đoạn A, trigger cân và truy vấn bất biến nằm ở [spec giai đoạn A](../spec/01-giai-doan-a.md). Tài liệu này là quy tắc nghiệp vụ.

## 1. Hiện trạng

Bảng `balances` có `amount` và `open_interest`, khóa chính là địa chỉ ví và token. `open_interest` là phần đang khóa cho lệnh mở. Phí cộng vào user `system`. Các hàm `add_balance`, `subtract_balance`, `lock_balance`, `unlock_balance` sửa thẳng bảng này, và không luôn nằm trong cùng một commit với lệnh và giao dịch.

Đích giai đoạn A xóa các hàm đó và xóa bảng `balances` sau khi đã sinh bút toán mở sổ. Bảng `balance_projections` thay chỗ để engine đọc nhanh. Chỉ giao dịch sổ cái được ghi bảng này.

## 2. Đơn vị

Mọi số tiền, khối lượng, phí và thuế là số nguyên không âm, `u128` trong Rust và `NUMERIC(39,0)` trong PostgreSQL. VND có `decimals = 0`. Cấm số thực trên đường ghi sổ.

Làm tròn của phép chia là làm tròn về không, tức phép chia nguyên. Quy tắc lát cuối của một lệnh mua nằm ở mục 5, để bụi làm tròn không kẹt trong số dư khóa.

## 3. Các sổ

| Mã                     | Chủ                               | Khi nào có                                                                                                                 |
| ---------------------- | --------------------------------- | -------------------------------------------------------------------------------------------------------------------------- |
| `client_available`     | Một tài khoản                     | A. Tiền được đặt lệnh hoặc rút                                                                                             |
| `client_locked`        | Một tài khoản                     | A. Đang giữ cho lệnh mở hoặc, từ giai đoạn C, cho lệnh rút                                                                 |
| `fee`                  | Không chủ, theo sổ                | A. Phí đã thu                                                                                                              |
| `opening`              | Không chủ, theo sổ                | A. Đối ứng số dư đầu và faucet của bản thử. Không có API cho khách                                                         |
| `suspense`             | Theo khoản chưa khớp              | C. Nạp đã thấy nhưng chưa đủ xác nhận hoặc chưa khớp chủ                                                                   |
| `client_custody`       | Theo tài sản đang nằm ở ví lưu ký | C                                                                                                                          |
| `house`                | Sổ tự doanh                       | E. Vốn nhà cái, tách khỏi khách. Bút toán, hạn mức và đối soát hai quỹ nằm ở [spec giai đoạn E](../spec/05-giai-doan-e.md) |
| `tax`                  | Không chủ, theo sổ                | B. Thuế đã khấu trừ, chưa nộp                                                                                              |
| `withdrawal_broadcast` | Theo lệnh rút đã phát             | C. Đã lên mạng, chờ đủ xác nhận                                                                                            |

Một mã chỉ được ghi sau khi migration của giai đoạn đó thêm giá trị. Không ghi tạm vào `opening` để thay cho sổ chưa có.

## 4. Bút toán

Mỗi lệnh đã chấp nhận có một `tx_id`. Trong một `tx_id`, với từng token, tổng nợ bằng tổng có. Mỗi dòng chỉ có một phía khác không.

Trigger kiểm tra ở cuối giao dịch. Ứng dụng không coi là thành công nếu trigger từ chối.

Dòng có số lượng bằng không thì không ghi.

### 4.1 Nhận lệnh vào sổ

| Nợ                           | Có                        | Số lượng       |
| ---------------------------- | ------------------------- | -------------- |
| `client_available` của khách | `client_locked` của khách | Phần phải khóa |

Mua khóa đồng báo giá. Bán khóa đồng cơ sở.

### 4.2 Một lát khớp

Gọi `pay` là giá trị lát khớp theo công thức ở spec engine. `release` là phần khóa của lát này. Với lệnh mua, `release` lớn hơn hoặc bằng `pay`. Với lệnh bán, `release` bằng khối lượng khớp.

Token cơ sở, từ người bán sang người mua, phí người mua tách sang sổ phí:

| Nợ                            | Có                               | Số lượng                          |
| ----------------------------- | -------------------------------- | --------------------------------- |
| `client_locked` của người bán | `client_available` của người mua | Khối lượng khớp trừ phí người mua |
| `client_locked` của người bán | `fee`                            | Phí người mua                     |

Token báo giá:

| Nợ                            | Có                               | Số lượng                |
| ----------------------------- | -------------------------------- | ----------------------- |
| `client_locked` của người mua | `client_available` của người mua | `release - pay`         |
| `client_locked` của người mua | `client_available` của người bán | `pay` trừ phí người bán |
| `client_locked` của người mua | `fee`                            | Phí người bán           |

### 4.3 Hủy hoặc phần market không khớp

| Nợ                        | Có                           | Số lượng                   |
| ------------------------- | ---------------------------- | -------------------------- |
| `client_locked` của khách | `client_available` của khách | Phần khóa còn lại của lệnh |

### 4.4 Mở sổ và faucet thử

| Nợ        | Có                 | Số lượng                            |
| --------- | ------------------ | ----------------------------------- |
| `opening` | `client_available` | Phần khả dụng                       |
| `opening` | `client_locked`    | Phần đang khóa cho lệnh mở còn sống |

Faucet chỉ tồn tại trong bản `test-tools`. Bản vận hành không có bút toán này từ một route.

### 4.5 Thuế, từ giai đoạn B

Với cá nhân và tổ chức nước ngoài, trên lệnh bán: nợ phần nhận được của người bán, có sổ `tax`, bằng số thuế đã làm tròn theo quy tắc được chốt. Tổ chức Việt Nam không đi qua bút toán này. Lệnh bán của họ ghi một lô giá vốn để lập báo cáo thu nhập. Hình bút toán, làm tròn và dòng sao kê nằm ở [spec giai đoạn B](../spec/02-giai-doan-b.md).

### 4.6 Nạp, rút, từ giai đoạn C

Nạp chain hoặc ngân hàng ghi có `suspense` trước. Đủ xác nhận và khớp chủ thì chuyển sang `client_available`. Rút chuyển `client_available` sang `client_locked`, rồi sang `withdrawal_broadcast` khi đã phát, rồi đóng khi đủ xác nhận. Chi tiết trạng thái nằm ở [spec ví](08-vi-blockchain.md).

## 5. Phần khóa của lệnh mua nhiều lát

Lát không phải lát cuối giải phóng `floor(giá giới hạn * khối lượng lát / 10^decimals cơ sở)`. Lát cuối giải phóng đúng phần `client_locked` còn lại của lệnh. `pay` của mọi lát, kể cả lát cuối, vẫn tính theo giá khớp.

Nhờ vậy tổng làm tròn không để lại bụi khóa sau khi lệnh đã xong.

## 6. Bất biến

Sau mỗi commit và sau mỗi lần phục hồi, với mọi tài khoản và mọi token:

```text
client_locked
  = tổng phần khóa còn lại của lệnh pending và partially_filled

client_available
  = tổng có trừ tổng nợ của sổ client_available

client_locked
  = tổng có trừ tổng nợ của sổ client_locked
```

Từ giai đoạn C thêm:

```text
tổng sổ khách theo từng tài sản
  = tổng số dư ví lưu ký trừ phí mạng đang treo
  trong biên độ đã đặt

tổng VND sổ khách
  = số dư tài khoản ngân hàng tiền khách
  trong biên độ đã đặt
```

Lệch nhóm on-chain hoặc ngân hàng thì ngắt rút của riêng tài sản hoặc riêng đồng đó. Lệch nhóm lệnh và sổ cái thì engine thoát, không nhận lệnh, không tự bịa bút toán cho khớp.

## 7. Bất biến của bản ghi

- `ledger_entries` chỉ được chèn. Role ứng dụng không cập nhật và không xóa.
- `engine_events` và `audit_log` cùng quy tắc đó.
- Một `command_id` chỉ có một kết cục, `committed` hoặc `rejected`.
- Sửa số dư là một bút toán đảo có mã nghiệp vụ và người duyệt, không phải một câu `UPDATE` vào dòng cũ.
- `opening` không được dùng để chỉnh lệch vận hành.

## 8. Đối soát

| Việc                                                         | Tần suất khi đã vận hành                       | Khóa khi lệch                                              |
| ------------------------------------------------------------ | ---------------------------------------------- | ---------------------------------------------------------- |
| Nợ bằng có theo từng giao dịch và từng token                 | Mỗi commit, bằng trigger                       | Rollback giao dịch đó                                      |
| Projection bằng sổ cái                                       | Mỗi commit và mỗi lần khởi động engine         | Engine không nhận lệnh                                     |
| Khóa bằng phần còn của lệnh mở                               | Mỗi commit và mỗi lần khởi động                | Engine không nhận lệnh                                     |
| Sổ khách bằng ví                                             | Ít nhất mỗi giờ, và trước khi ký một lô rút    | Ngắt rút tài sản                                           |
| Sổ VND bằng ngân hàng                                        | Theo từng lần nhận sao kê, và ít nhất mỗi ngày | Ngắt rút VND                                               |
| Phí đã thu bằng tổng phí trên giao dịch                      | Mỗi ngày                                       | Không ngắt giao dịch; mở hồ sơ cho đến khi giải thích được |
| Thuế đã khấu trừ bằng tổng trên lệnh bán thuộc diện khấu trừ | Mỗi ngày                                       | Cùng cách với phí                                          |

Đối soát ghi kết quả. Kết quả bằng không vẫn ghi, để chứng minh đã chạy.

## 9. Chuyển dữ liệu cũ

Với mỗi hàng `balances` không phải `system`: tạo tài khoản venue `internal` nếu chưa có, ghi bút toán mở sổ, gắn lệnh và giao dịch sang tài khoản. Nếu số đang khóa không đủ so với lệnh mở, migration dừng và in từng cặp lệch. Không tự thêm bút toán cho đủ.

Số dư của `system` chuyển vào sổ `fee` với đối ứng `opening`. User `system` hết vai trò số dư.

## 10. Đọc số dư

Khách đọc `available` và `locked` từ projection của chính mình. Không còn `amount` và `open_interest` trên API đích.

Báo cáo quản trị đọc từ sổ cái. Projection lệch thì báo cáo vẫn lấy sổ cái và coi projection là lỗi vận hành.
