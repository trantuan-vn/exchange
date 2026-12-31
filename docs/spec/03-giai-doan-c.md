# Spec giai đoạn C: nạp rút và lưu ký

Spec con của [00-khung-san-pham.md](00-khung-san-pham.md). Đọc cùng [01-giai-doan-a.md](01-giai-doan-a.md), [02-giai-doan-b.md](02-giai-doan-b.md), [sổ cái](../core/07-ledger.md) và [ví](../core/08-vi-blockchain.md). Giai đoạn này chỉ bắt đầu trên một nhánh đã đóng giai đoạn B: số dư chỉ đổi bằng bút toán, sổ `vn` chỉ có cặp `*/VND`, chỉ tài khoản `approved` đặt được lệnh, phí và thuế đã vào sổ cái.

Giai đoạn này cho một tài khoản đã duyệt nạp và rút tài sản mã hóa qua sổ `suspense`, và nạp và rút VND qua sao kê. Ví nóng ký trong hạn mức. Ví ấm cần hai nhân sự. Ví lạnh không có khóa trên máy chủ. Lệch đối soát thì ngắt rút của đúng tài sản. Chưa nhận tiền thật, chưa nối node mainnet, chưa nối ngân hàng thật, chưa có cổng vận hành trên web.

**Không phải tư vấn pháp lý.** Ngưỡng người thụ hưởng và tỷ giá quy đổi 1.000 USD là tham số. Pháp chế chốt giá trị trước khi nhận tiền thật. Phần mềm không ghi sẵn một tỷ giá.

Khi công thức đối soát ở mục 5.5 khác tổng cộng trong spec ví, làm theo mục 5.5. Spec giai đoạn này thắng cho đến khi giai đoạn đóng.

## 1. Xong khi

Bảy diễn tập `WAL-1` đến `WAL-7` trong [kế hoạch kiểm thử](../core/11-ke-hoach-kiem-thu.md) cùng xanh, trên sổ `vn`, với chain giả và sao kê giả. Cả bảy dùng số nguyên. Bộ test giai đoạn A và B vẫn xanh.

1. `WAL-1`. Nạp đủ xác nhận: hết `suspense` của khoản đó, `client_available` tăng đúng số tiền trên chain, khách đặt được lệnh bằng số vừa ghi có.
2. `WAL-2`. Cùng khoản khi chưa đủ xác nhận: tiền nằm ở `suspense`, đặt lệnh bằng số đó bị `INSUFFICIENT_BALANCE`, không có lệnh, không có `engine_events`.
3. `WAL-3`. Sao kê đúng số tiền nhưng sai mã tham chiếu, sai tên chủ, hoặc sai số tài khoản: `bank_client` tăng, `suspense` tăng, `client_available` không tăng. Memo sai trên chain cũng vậy.
4. `WAL-4`. Nạp đã ghi có rồi rơi khỏi chuỗi: có bút toán đảo, projection không âm. Phần khách không còn đủ thì sinh `shortfall` và tài khoản sang `restricted`.
5. `WAL-5`. Đối soát lệch quá ngưỡng: ký rút bị từ chối, không có hàng chữ ký, không có hash.
6. `WAL-6`. Ký lần thứ hai cùng một yêu cầu đã có hash thì trả lại đúng hash đó, không có hash thứ hai.
7. `WAL-7`. Với từng tài sản chain, số dư các địa chỉ lưu ký bằng `client_custody`. Với VND, số dư tài khoản ngân hàng tiền khách bằng `bank_client`. Chênh lệch bằng 0 với dung sai mặc định.

Thêm các cổng ra vì khung đã ghi vào việc của giai đoạn này:

- Ba tầng ví tồn tại trong dữ liệu. Signer từ chối ký khách từ ví lạnh và từ chối ký khi thiếu hạn mức nóng. Rút trên hạn mức nóng không có đủ hai nhân sự thì không có chữ ký.
- Thiếu họ tên, địa chỉ hoặc địa chỉ ví của người thụ hưởng khi bắt buộc thì không khóa số dư.
- Nhà đầu tư nước ngoài nạp và rút VND chỉ qua đúng một tài khoản chuyên dùng.
- Tài khoản ngân hàng `client`, `fee_tax` và `house` là ba dòng khác nhau trước khi bật cổng VND.
- Ảnh Docker của API, lệnh build hiện tại trong `apps/backend/Dockerfile`, không bật `hot-signer` và không bật `test-tools`.
- `MON-9`, `ISO-5` và các bất biến sổ cái của giai đoạn A và B vẫn nằm trong `just drill-restore`.

## 2. Ngoài giai đoạn này

| Việc                                                                     | Giai đoạn nhận                                                                                       |
| ------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------- |
| Cổng vận hành trên web, đăng nhập nhân sự, màn hai người duyệt           | D. Quy tắc hai người của ví ấm nằm ở database trong giai đoạn này                                    |
| Hai người duyệt đổi biểu phí, giám sát, báo cáo tháng, trang công bố     | D                                                                                                    |
| Cho `restricted` đặt lệnh đóng vị thế, hủy hàng loạt khi ngắt thị trường | D                                                                                                    |
| Buổi ký lạnh, HSM, chuyển mảnh khóa                                      | Trước E. Giai đoạn này chỉ từ chối ký                                                                |
| Nối RPC Bitcoin hoặc EVM, nối API ngân hàng hoặc Napas                   | Trước khi tài sản đó `trading` trên sổ vận hành. Giai đoạn này có trait và chain giả                 |
| Khóa API tách quyền đọc, giao dịch, rút                                  | Sau giai đoạn này. Rút dùng phiên hoặc chữ ký lệnh như đặt lệnh. Không gắn quyền rút vào token phiên |
| Quét phí và thuế từ tài khoản tiền khách sang tài khoản phí              | D, có hai người. Giai đoạn này chỉ mở ba tài khoản, số dư phí vẫn nằm trong tài khoản tiền khách     |
| Gom bụi sang ví sàn, tự chuyển nóng sang lạnh                            | Có bảng chuyển nội bộ, không có tiến trình tự chuyển                                                 |
| `ioc`, `fok`, `post_only`, lệnh dừng                                     | Sau A, trước E. Không phải cổng đóng của giai đoạn này                                               |
| Khách hàng nội bộ tự doanh, bot `house_bot`                              | E                                                                                                    |
| Giá đánh dấu lấy từ sổ lệnh hoặc từ sàn khác                             | Cấm cho ngưỡng người thụ hưởng. Giá là một dòng nhân sự chèn                                         |
| Nhận tiền thật                                                           | E, sau giấy phép, tài khoản ngân hàng tách biệt, cấp độ 4 và diễn tập phục hồi                       |

Faucet của bản `test-tools` vẫn cấp số dư cho token không có chính sách lưu ký. Token đã có chính sách chain hoặc chính sách VND thì faucet trả `CUSTODY_ASSET` và không ghi bút toán. Diễn tập lưu ký không dùng faucet để tạo số dư của tài sản đang diễn tập.

## 3. Chỗ giai đoạn này phải bịt

Repo đang chạy chưa có nạp, rút, ví, sao kê hay đối soát. `apps/backend/src/api/rest/mod.rs` không có route chuyển tiền. `config.toml` tạo `BTC`, `BP`, `USDC` và các cặp crypto/crypto cho sổ thử. Những token đó không được nhận chính sách lưu ký của sổ `vn` chỉ vì chúng có trong file.

Giai đoạn A và B để lại các điểm sau. Chúng là đối tượng phải bị thay khi đụng nạp rút.

| Việc sau giai đoạn B                                               | Hệ quả nếu để nguyên                                             |
| ------------------------------------------------------------------ | ---------------------------------------------------------------- |
| `client_locked` chỉ là phần khóa của lệnh mở                       | Rút và đặt lệnh cùng một số dư không bị bất biến bắt             |
| Chưa có `suspense`, `client_custody`, `withdrawal_broadcast`       | Nạp ghi thẳng vào khả dụng, hoặc không có chỗ để treo            |
| Engine không biết hạn mức rút                                      | Đúng như kiến trúc. Cổng rút không được gọi matcher để trừ số dư |
| `dedicated_account_ref` là chuỗi hồ sơ, chưa đối soát sao kê       | Nhà đầu tư nước ngoài nạp từ tài khoản bất kỳ vẫn được ghi có    |
| `tax_lots.original_cost_quote` khác null và chỉ mở bằng `trade_id` | Nạp của tổ chức Việt Nam không có lô, hoặc bị bịa giá vốn        |
| Faucet cộng `client_available` mà không có tài sản đối ứng         | Bật đối soát lên token đó thì mọi lần faucet đều thành lệch      |

`apps/backend/src/engine/` không được thêm client chain, parser sao kê, hay khóa ví. Engine giữ việc khớp. Khóa projection dùng chung nằm ở lớp sổ cái mà cả engine và cổng rút đều gọi.

## 4. Quyết định đã chốt

1. **Chain và ngân hàng là nguồn sự kiện.** Số dư khách chỉ đổi khi sổ cái ghi. Ghi có khi các nguồn đã thống nhất và đủ xác nhận, hoặc khi sao kê khớp đủ ba yếu tố. Mempool không ghi sổ.
2. **Một tiến trình API, ba tiến trình sát.** `backend` nhận lệnh và khóa số dư rút. `custodyd` đọc khối, phát giao dịch đã ký, đối soát chain. `fiatd` đọc sao kê và đối soát VND. `signer` là tiến trình duy nhất ký nóng. Bốn tiến trình dùng một database của một sổ, không đọc database sổ kia.
3. **API không ký.** Mã ký nóng chỉ được biên dịch với feature `hot-signer`, và feature đó chỉ bật cho binary `signer`. Ảnh API giữ lệnh build không feature trong `apps/backend/Dockerfile`.
4. **Chain đóng giai đoạn là chain giả.** Trait `ChainSource` và `ChainBroadcast` có một implementation `sim`, bật bằng `test-tools`. Không có URL mainnet trong repo. Adapter RPC là việc khi một tài sản cụ thể được chọn, không phải cổng đóng.
5. **Đối soát chain dùng số dư tại độ sâu chốt**, không dùng đầu chuỗi. Vì vậy phát giao dịch chưa đủ xác nhận không làm lệch đối soát.
6. **Phí mạng do sàn chịu**, lấy từ số dư đã nạp vào địa chỉ `treasury` của cùng tài sản. Không trừ vào số khách nhận. Không ghi dòng phí mạng khi phí bằng không.
7. **Dung sai đối soát mặc định bằng 0.** Khoản chưa hạch toán phải là một dòng sổ, không phải một biên độ giấu lệch. Đổi dung sai là dòng chính sách mới.
8. **Ngắt rút là dòng trong database**, do đối soát hoặc CLI ghi. Biến môi trường không bật và không tắt ngắt. Đối soát không tự gỡ ngắt.
9. **Ví ấm cần hai `staff_members` khác nhau** ngay trong giai đoạn này, qua hàm database. Website để duyệt là giai đoạn D. Một người không được điền cả hai chỗ. Nhân sự có `subject_account_id` trỏ vào tài khoản rút thì không được duyệt, mã `SELF_APPROVAL`.
10. **Ví lạnh không ký.** Yêu cầu vượt hạn mức ấm chuyển `needs_cold`. Signer trả `COLD_REQUIRED` và không ghi chữ ký.
11. **Không có tỷ giá mặc định.** Thiếu dòng tỷ giá hoặc thiếu giá đánh dấu thì mọi lệnh rút đều bắt buộc đủ người thụ hưởng. Có đủ cả hai và giá trị quy đổi nhỏ hơn ngưỡng thì được bỏ người thụ hưởng. Ngưỡng USD mặc định là 100.000 cent, tức 1.000 USD, để pháp chế đổi bằng một dòng mới.
12. **Giá để quy ngưỡng không lấy từ sổ lệnh và không lấy từ bot.** Bot phản chiếu Hyperliquid không phải nguồn nạp và không phải nguồn giá của cửa này.
13. **Faucet không đụng tài sản đã mở lưu ký hoặc đã mở cổng VND.**
14. **Sổ `internal` dùng cùng mã rút và nạp** khi test gắn chính sách. Sổ `internal` không bắt buộc VND. Sổ `vn` từ chối chính sách chain cho token `VND` và từ chối cổng ngân hàng cho token khác `VND`.
15. **Địa chỉ nạp không dùng chung.** Mỗi địa chỉ thuộc một tài khoản, một tài sản, một sổ. Memo sai thì không ghi có, kể cả khi địa chỉ đã chỉ đúng tài khoản.

## 5. Sổ cái

### 5.1 Mã sổ mới

Migration đầu chỉ thêm giá trị enum. Migration sau mới ghi các giá trị đó. Cùng cách với `tax` ở giai đoạn B.

| Mã                     | Chiều tăng | Chủ                    | Token      | Việc                                                                   |
| ---------------------- | ---------- | ---------------------- | ---------- | ---------------------------------------------------------------------- |
| `suspense`             | có         | `account_id` hoặc null | Mọi token  | Đã thấy tiền, chưa được tiêu                                           |
| `client_custody`       | nợ         | không chủ              | Khác `VND` | Tài sản đang nằm ở địa chỉ lưu ký, theo số dư tại độ sâu chốt          |
| `withdrawal_broadcast` | có         | `account_id`           | Khác `VND` | Rút đã có hash, chưa đủ xác nhận chốt                                  |
| `operating_float`      | có         | không chủ              | Mọi token  | Tiền sàn đã nạp vào địa chỉ `treasury` để trả phí mạng hoặc để nằm chờ |
| `shortfall`            | nợ         | `account_id`           | Mọi token  | Khách còn nợ sàn sau reorg, vì số khả dụng không đủ để đảo             |
| `network_fee`          | nợ         | không chủ              | Khác `VND` | Phí mạng đã trả từ ví lưu ký                                           |
| `bank_client`          | nợ         | không chủ              | Chỉ `VND`  | Tiền nằm ở tài khoản ngân hàng mục đích `client`                       |

`opening`, `fee`, `tax`, `client_available`, `client_locked` giữ nguyên nghĩa. `house` vẫn chưa có. Không ghi phí mạng vào `opening` hoặc `fee`.

`client_custody` tăng bằng nợ, giảm bằng có. Các sổ khách tăng bằng có, giảm bằng nợ, đúng hướng giai đoạn A. Trigger cân từng `(tx_id, token_ticker)` giữ nguyên: tổng nợ bằng tổng có.

Dòng số lượng bằng không không ghi.

### 5.2 Bút toán chain

**Thấy giao dịch trên khối, các nguồn đã thống nhất, chưa ghi có**

| Nợ               | Có         | Số lượng      | `business_code` |
| ---------------- | ---------- | ------------- | --------------- |
| `client_custody` | `suspense` | Số trên chain | `deposit_seen`  |

Chủ của `suspense` là tài khoản của địa chỉ nếu memo đúng hoặc tài sản không yêu cầu memo. Sai memo, địa chỉ lạ, hoặc dưới ngưỡng bụi: chủ là null. Cả hai trường hợp đều ghi cặp bút toán này. Khách không tiêu được `suspense`.

**Đủ xác nhận, tài khoản `approved`, chủ đã biết, không phải bụi, cửa ghi có đang mở**

| Nợ                      | Có                         | Số lượng        | `business_code`  |
| ----------------------- | -------------------------- | --------------- | ---------------- |
| `suspense` của đúng chủ | `client_available` của chủ | Đúng số đã treo | `deposit_credit` |

`client_custody` không đổi ở bước này. Tiền vẫn nằm trên chain.

**Nạp vào địa chỉ `treasury`, đủ xác nhận, các nguồn thống nhất**

| Nợ               | Có                | Số lượng      | `business_code`   |
| ---------------- | ----------------- | ------------- | ----------------- |
| `client_custody` | `operating_float` | Số trên chain | `treasury_credit` |

Địa chỉ `treasury` không bao giờ ghi có cho khách.

**Khóa một lệnh rút**

| Nợ                 | Có              | Số lượng    | `business_code`   |
| ------------------ | --------------- | ----------- | ----------------- |
| `client_available` | `client_locked` | Số tiền rút | `withdrawal_lock` |

**Hủy trước khi ký, hoặc sàng lọc từ chối**

| Nợ              | Có                 | Số lượng        | `business_code`      |
| --------------- | ------------------ | --------------- | -------------------- |
| `client_locked` | `client_available` | Đúng số đã khóa | `withdrawal_release` |

**Đã phát lên mạng và đã lưu hash**

| Nợ              | Có                     | Số lượng    | `business_code`        |
| --------------- | ---------------------- | ----------- | ---------------------- |
| `client_locked` | `withdrawal_broadcast` | Số tiền rút | `withdrawal_broadcast` |

`client_custody` chưa giảm. Số dư tại độ sâu chốt vẫn còn khoản này.

**Đủ xác nhận chốt**

Phí mạng gọi là `gas`. `gas = 0` thì không ghi hai dòng phí mạng.

| Nợ                     | Có               | Số lượng    | `business_code`    |
| ---------------------- | ---------------- | ----------- | ------------------ |
| `withdrawal_broadcast` | `client_custody` | Số tiền rút | `withdrawal_final` |
| `network_fee`          | `client_custody` | `gas`       | `network_fee`      |

Khách nhận trên chain đúng số đã yêu cầu. `gas` không trừ vào số đó.

**Giao dịch rút rơi khỏi chuỗi trước khi chốt**

| Nợ                     | Có              | Số lượng    | `business_code`   |
| ---------------------- | --------------- | ----------- | ----------------- |
| `withdrawal_broadcast` | `client_locked` | Số tiền rút | `withdrawal_dead` |

Số khóa trở lại. Không trả về khả dụng ở bước này.

**Reorg làm mất nạp còn đang `suspense`**

| Nợ         | Có               | Số lượng   | `business_code`   |
| ---------- | ---------------- | ---------- | ----------------- |
| `suspense` | `client_custody` | Số đã treo | `deposit_reverse` |

**Reorg làm mất nạp đã ghi có**

Gọi `have` là `client_available` của đúng tài khoản và đúng token tại thời điểm đảo, trong cùng giao dịch, sau khi đã khóa dòng projection.

| Nợ                 | Có               | Số lượng                     | `business_code`   |
| ------------------ | ---------------- | ---------------------------- | ----------------- |
| `client_available` | `client_custody` | `min(have, amount)`          | `deposit_reverse` |
| `shortfall`        | `client_custody` | `amount - min(have, amount)` | `shortfall_open`  |

Dòng nào bằng không thì bỏ. Không lấy từ `client_locked` của lệnh mở hoặc của lệnh rút. Không làm âm projection.

Nếu `shortfall` của khoản này khác không, hoặc khách đang khóa một phần của cùng token, cùng giao dịch gọi `apply_account_status` sang `restricted` với nhân sự `system` của đúng sổ. Lý do cố định `deposit_reorg_shortfall`. Hàm này được phép đi từ `approved` sang `restricted` cho nhân sự `system`. Nhân sự `system` không được duyệt lên `approved`.

Nạp xuất hiện lại ở độ sâu chốt, các nguồn thống nhất về cùng hash cũ: bút toán đảo chiều, `business_code` là `deposit_restore` và `shortfall_close`. Trả lại `client_available` đúng phần đã lấy. Có vào `shortfall` đúng phần đã mở. Không tự đưa tài khoản về `approved`.

### 5.3 Bút toán VND

VND không đi qua `client_custody` và không đi qua `withdrawal_broadcast`.

**Một dòng sao kê tiền vào đã được import**

| Nợ            | Có         | Số lượng       | `business_code` |
| ------------- | ---------- | -------------- | --------------- |
| `bank_client` | `suspense` | Số trên sao kê | `fiat_seen`     |

Chủ `suspense` là null cho đến khi khớp.

**Khớp tên, số tài khoản và mã tham chiếu, tài khoản `approved`, cửa ghi có đang mở**

Có thể nằm cùng `tx_id` với `fiat_seen` nếu ba yếu tố khớp ngay. Vẫn ghi đủ hai cặp. Hai cặp cân với nhau và phần `suspense` của khoản đó về không.

| Nợ         | Có                 | Số lượng        | `business_code` |
| ---------- | ------------------ | --------------- | --------------- |
| `suspense` | `client_available` | Đúng số đã treo | `fiat_credit`   |

Thiếu một trong ba yếu tố: dừng ở `fiat_seen`. Khớp tự động không ghi có. Hai nhân sự `reconciliation` khác nhau được khớp lại khi số tài khoản và tên chủ đã chỉ đúng một khách `approved`, hoặc hoàn trả về số đối ứng. Mã nội dung sai được bỏ qua khi khớp lại.

**Rút VND** dùng `withdrawal_lock` và `withdrawal_release` như mục 5.2. Khi ngân hàng báo đã chi đúng số, đúng mã tham chiếu:

| Nợ              | Có            | Số lượng   | `business_code` |
| --------------- | ------------- | ---------- | --------------- |
| `client_locked` | `bank_client` | Số đã khóa | `fiat_settle`   |

Báo từ chối hoặc số tiền không khớp: giữ khóa, ghi `fiat_exceptions`, không ghi `fiat_settle`. Giải phóng là `withdrawal_release`, chỉ từ CLI `fiat_release`, sau khi không có dòng sao kê `settled` của cùng mã.

### 5.4 Khóa projection

`balance_projections` thêm cột `withdrawing`, `NUMERIC(39,0)`, không âm, mặc định 0.

| Cột           | Bằng                                              |
| ------------- | ------------------------------------------------- |
| `available`   | Có trừ nợ của `client_available`                  |
| `locked`      | Có trừ nợ của `client_locked`                     |
| `withdrawing` | Có trừ nợ của `withdrawal_broadcast` của đúng chủ |

Mọi giao dịch sổ cái đụng một projection phải `SELECT ... FOR UPDATE` dòng `(account_id, token_ticker)` đó trước khi đọc số dư. Nhiều dòng thì khóa theo thứ tự `account_id` rồi `token_ticker`. Engine đặt lệnh và cổng rút dùng cùng một hàm. Hai giao dịch không còn cùng đọc một số khả dụng rồi cùng khóa.

Bất biến `client_locked`, thay cho bất biến chỉ tính lệnh của giai đoạn A:

```text
client_locked(account, token)
  = tổng reserve còn lại của lệnh pending và partially_filled
  + tổng amount của withdrawal_requests
    có status thuộc requested, awaiting_approval, needs_liquidity,
    approved, signed, dead
```

`broadcast` và `final` không nằm trong tổng này. `cancelled` và `rejected` cũng không. `withdrawing` bằng tổng các yêu cầu `broadcast` của đúng chủ và đúng token.

Đặt lệnh và rút VND cùng trừ `client_available` của `VND`. Khóa của lệnh mua và khóa của lệnh rút VND cộng vào cùng một `client_locked`.

### 5.5 Đối soát và ngắt

Với từng token có chính sách chain, `chain_balance` là tổng số dư các địa chỉ `hot`, `warm`, `cold`, `treasury` của token đó, tính trên khối còn hiệu lực tại `confirmations_final`. Nguồn đang dùng phải thống nhất về số này. Chưa thống nhất thì không lấy số của nguồn nào, và lần đối soát là bẩn với lý do `sources_disagree`.

```text
chain_gap = chain_balance - net_debit(client_custody)
claim_gap = net_credit(client_available + client_locked + suspense + withdrawal_broadcast)
            - net_debit(client_custody)
```

`chain_gap` có trị tuyệt đối lớn hơn `recon_tolerance_atoms` thì bẩn. `claim_gap` lớn hơn 0 thì bẩn, không áp dung sai. `shortfall` khác 0 thì bẩn.

Với VND, khi cổng đã bật:

```text
bank_gap  = tổng các dòng sao kê của tài khoản purpose = client - net_debit(bank_client)
claim_gap = net_credit(client_available + client_locked + suspense của VND)
            - net_debit(bank_client)
```

Cùng quy tắc bẩn. `reported_balance` nếu dòng import có thì phải bằng tổng các dòng. Lệch là bẩn, lý do `statement_balance`.

Mỗi lần chạy ghi một hàng `reconciliations`, kể cả khi sạch. Hàng bẩn ghi kèm cờ ngắt trong cùng giao dịch: `withdrawals_enabled = false` và `credits_enabled = false` trên `asset_controls` của đúng token. Quan sát khối và `deposit_seen` hoặc `fiat_seen` vẫn chạy, để sổ tài sản theo kịp chain và sao kê. Bước `deposit_credit`, `fiat_credit`, ký và phát thì dừng.

Gỡ ngắt là hàm `halt_clear(token, actor_staff_id)`. Hàm đòi hàng đối soát mới nhất của token đó là sạch, mới hơn hàng đã bật ngắt, và `actor` không phải nhân sự `system`. Hàm không tự chạy ở cuối tick. Thiếu một điều kiện thì trả `RECON_HALT` và giữ cờ.

Trước mỗi lần signer nhận một yêu cầu, phải có hàng đối soát sạch của đúng token, mới hơn lúc tạo yêu cầu, và không cũ hơn `recon_max_age`. Mặc định `recon_max_age` là 1 giờ. Không có hàng như vậy thì signer trả `RECON_HALT` và không ghi chữ ký.

Ngắt một token không đổi `markets.status` và không xóa lệnh mở. `halt` của thị trường không chặn rút. `withdraw_only` không chặn rút. Cờ `asset_controls` là cửa rút.

Dòng lệnh chuyển giữa các địa chỉ lưu ký của cùng tài sản không đổi các sổ khách và không đổi tổng `client_custody`. Chúng chỉ ghi `wallet_transfers`. Đích phải là một địa chỉ lưu ký cùng sổ, cùng tài sản. Đích khác là một lệnh rút, đi qua cửa khách.

### 5.6 Sổ giá vốn khi nạp

Chỉ `vn_organization`, chỉ token khác `VND`, chỉ lúc `deposit_credit` thành công.

Thêm vào `tax_lots`: `source` là `trade` hoặc `deposit`, `opened_by_deposit_id` nullable. `opened_by_trade_id` được phép null. Đúng một trong hai cột mở lô khác null. `original_cost_quote` và `cost_remaining` được phép null khi `source = deposit`. Không điền giá khớp nội bộ để có số.

`size_remaining` bằng số vừa ghi có. Phí nạp bằng không nên không trừ phí.

Ràng buộc giai đoạn B `(open_lot_id IS NULL) = (cost_quote IS NULL)` trên `tax_lot_disposals` đổi thành: `open_lot_id` null thì `cost_quote` null. Lô nạp có giá vốn null khi bị tiêu thì disposal trỏ tới lô đó và `cost_quote` null. Phần bán không có lô vẫn để `open_lot_id` null như giai đoạn B.

Cá nhân và tổ chức nước ngoài không sinh lô vì nạp. Nạp VND không sinh lô. Faucet không sinh lô.

## 6. Tài sản, ví, nguồn khối

### 6.1 Chính sách tài sản

`asset_policies` chỉ chèn. Dòng hiệu lực là dòng có `effective_at` lớn nhất không vượt quá thời điểm xét. Đổi số xác nhận, hạn mức hoặc ngưỡng bụi là dòng mới. Khoản đã `credited` hoặc `final` giữ số đã ghi.

| Cột                               | Ý nghĩa                                                                       |
| --------------------------------- | ----------------------------------------------------------------------------- |
| `confirmations_credit`            | Đủ thì được xét ghi có. Khoản đang `suspense` dùng số của dòng đang hiệu lực  |
| `confirmations_final`             | Độ sâu đối soát và độ sâu đóng lệnh rút. Không nhỏ hơn `confirmations_credit` |
| `dust_atoms`                      | Nhỏ hơn thì chủ `suspense` là null, lý do `dust`, không ghi có                |
| `min_withdrawal_atoms`            | Nhỏ hơn thì từ chối trước khi khóa                                            |
| `gas_atoms`                       | Phí mạng dự kiến, do sàn trả                                                  |
| `hot_per_tx`, `hot_daily`         | Trần ký nóng                                                                  |
| `warm_per_tx`, `warm_daily`       | Trần ví ấm. Lớn hơn trần ấm thì `needs_cold`                                  |
| `account_per_tx`, `account_daily` | Trần một tài khoản                                                            |
| `recon_tolerance_atoms`           | Mặc định 0                                                                    |
| `recon_max_age`                   | Mặc định 1 giờ                                                                |
| `requires_memo`                   | Đúng thì memo lệch mẫu là chưa khớp chủ                                       |
| `address_pattern`                 | Regex đích rút. Chain giả dùng `^sim1[0-9a-f]{32}$`                           |
| `min_sources`                     | Mặc định 2                                                                    |

Dòng mở sổ của một tài sản được phép hiệu lực ngay, cùng kiểu `opening` của biểu phí. Dòng sau đổi `dust_atoms` hoặc `min_withdrawal_atoms` so với dòng hiệu lực ngay trước phải cách `announced_at` ít nhất 30 ngày. Đổi số xác nhận và đổi hạn mức là tham số rủi ro, hiệu lực theo `effective_at` đã ghi, không chờ 30 ngày. Trigger `asset_policies_notice` so với dòng trước vì một `CHECK` trên một hàng không thấy dòng trước.

`GET /api/transfers/policy` trả các trường khách cần để gửi tiền: `dust_atoms`, `min_withdrawal_atoms`, `confirmations_credit`, `confirmations_final`, và câu cố định là phí mạng do sàn chịu. Không trả hạn mức nóng, ấm, lạnh.

`init_exchange` không chèn `asset_policies`. `config.toml` không được thêm khóa ví.

Giá trị khởi điểm để rủi ro xem, khi nào chèn chính sách cho tài sản thật, nằm ở spec ví: Bitcoin 3 rồi 6, EVM 12 rồi 64. Migration không chèn sẵn các số đó cho mainnet.

### 6.2 Ví

`custody_addresses.tier` là `hot`, `warm`, `cold` hoặc `treasury`.

| Tầng       | Ai ký                            | Giai đoạn này làm gì                                                  |
| ---------- | -------------------------------- | --------------------------------------------------------------------- |
| `hot`      | Binary `signer` trong hạn mức    | Ký lệnh rút khách và lệnh chuyển từ nóng sang một địa chỉ lưu ký khác |
| `warm`     | Cùng binary, sau hai người duyệt | Không ký nếu thiếu một chữ ký duyệt                                   |
| `cold`     | Không tiến trình nào             | Tính vào đối soát. Signer trả `COLD_REQUIRED`                         |
| `treasury` | Không rút cho khách              | Chỉ nhận `treasury_credit`                                            |

Một tài sản muốn bật `credits_enabled` phải có ít nhất một địa chỉ vận hành `hot`, một `cold`, một `treasury`, và ít nhất `min_sources` nguồn. Thiếu thì hàm bật trả `CUSTODY_INCOMPLETE` và không có ghi có.

Tỷ lệ số dư giữa các tầng là hệ quả của các lệnh chuyển nội bộ, không phải hằng số trong code. Giai đoạn này không có tiến trình giữ một tỷ lệ.

Địa chỉ nạp của khách có `account_id` và không trùng địa chỉ vận hành. Địa chỉ `warm`, `cold`, `treasury` có `account_id` null. Địa chỉ vận hành `hot` cũng có `account_id` null.

### 6.3 Nguồn khối

`chain_observations` chỉ chèn. Khóa duy nhất `(source_id, tx_hash, output_index)`.

Hai nguồn thống nhất khi có ít nhất `min_sources` dòng cùng `tx_hash`, cùng `output_index`, cùng tài sản, cùng địa chỉ, cùng số tiền, cùng `block_hash`. Số xác nhận của một nguồn là `tip_height - tx_height + 1` của nguồn đó. Số dùng để xét là số nhỏ nhất trong các nguồn đã thống nhất.

Một nguồn thì không ghi `deposit_seen`. Hai nguồn lệch `block_hash` tại chiều cao của giao dịch thì khoản ở trạng thái `review`, không bút toán, và lần đối soát kế là bẩn với `sources_disagree`.

`custodyd` mỗi vòng: nhập quan sát, ghi `deposit_seen` khi đã thống nhất, ghi có nếu cửa đang mở, xử lý reorg, phát các yêu cầu đã có chữ ký mà cửa rút đang mở, đóng các yêu cầu đủ xác nhận chốt, rồi ghi một hàng đối soát. Vòng này không ký.

Chain giả trong test ghi quan sát bằng hàm `custody::sim_observe`, chỉ biên dịch với `test-tools`. Không có route HTTP công khai nào nhận một số dư rồi ghi có.

## 7. Nạp tài sản mã hóa

Trạng thái `chain_transfers`:

```text
review ── nguồn thống nhất ──► seen ── đủ xác nhận và được ghi có ──► credited
                                  │
                                  ├── dust hoặc sai memo hoặc không có chủ ──► held
                                  └── reorg trước ghi có ──► reversed

credited ── reorg ──► reversed
```

`held` vẫn có bút toán `deposit_seen` với chủ null. Không có đường tự động từ `held` sang `credited` trong giai đoạn này.

Khách `approved` gọi `POST /api/deposits/address` với `token`. Máy chủ cấp một địa chỉ mới thuộc tài khoản đó, hoặc trả địa chỉ đang hoạt động nếu khách xin lại cùng token. Địa chỉ sinh bởi chain giả là `sim1` cộng 32 ký tự hex, lấy từ SHA-256 của `venue_id`, `account_id`, `token` và chỉ số tăng. Địa chỉ này không phải địa chỉ mainnet.

Tiền tới địa chỉ đó đi theo mục 5.2. Trạng thái tài khoản xét tại lúc ghi có, không phải tại lúc cấp địa chỉ.

| Trạng thái lúc xét ghi có                                 | Kết quả                                |
| --------------------------------------------------------- | -------------------------------------- |
| `approved`                                                | `deposit_credit`                       |
| `draft`, `in_review`, `restricted`, `suspended`, `closed` | Ở lại `seen` hoặc `held`, không ghi có |

Khi tài khoản về `approved` và cửa ghi có đang mở, vòng sau ghi có các khoản `seen` còn đủ xác nhận. Khoản `held` không được hưởng bước này.

Khách đọc được các khoản của mình: trạng thái, số tiền, số xác nhận hiện tại, hash. Không đọc được khoản của tài khoản khác.

## 8. Rút tài sản mã hóa

### 8.1 Trạng thái

```text
requested ── trong hạn mức nóng, đã sàng lọc, đối soát sạch ──► approved
requested ── trên hạn mức nóng, trong hạn mức ấm ──► awaiting_approval ── đủ hai người ──► approved
requested ── nóng không đủ số trên ví ──► needs_liquidity
approved ── signer ──► signed ── phát ──► broadcast ── đủ xác nhận chốt ──► final
broadcast ── rơi khỏi chuỗi ──► dead
```

Khách hủy được khi trạng thái còn `requested`, `awaiting_approval`, `needs_liquidity` hoặc `approved`. Hủy đưa về `cancelled` và ghi `withdrawal_release`. Đã `signed` thì không hủy.

Sàng lọc `hit_sanctions` đưa `requested` sang `rejected` và ghi `withdrawal_release` trong cùng giao dịch.

`needs_cold` là trạng thái dừng. Không có cạnh sang `approved` trong giai đoạn này.

`dead` giữ `client_locked`. Khách không hủy được một yêu cầu đã từng `signed`. Phát lại chỉ sau khi cả hai nguồn không còn hash cũ tại độ sâu chốt, và hai nhân sự gọi `withdrawal_rebroadcast`. Lần phát lại là một `withdrawal_attempts` mới, trỏ về cùng `withdrawal_requests.id`. Sổ cái không khóa thêm một lần nữa. Nếu hash cũ vẫn được một nguồn thấy, hàm từ chối với `PREVIOUS_ATTEMPT_LIVE`.

### 8.2 Cửa trước khi khóa

Thứ tự. Sai ở bước 1 đến 7 thì không ghi `withdrawal_requests` và không bút toán.

1. Phiên hoặc chữ ký lệnh, đúng sổ, đúng chủ. `command_id` trùng và cùng thân thì trả lại yêu cầu cũ. Cùng `command_id` khác thân: `COMMAND_CONFLICT`.
2. Tài khoản `approved`. Khác: `ACCOUNT_NOT_APPROVED`.
3. Token có chính sách đang hiệu lực và `withdrawals_enabled`. Thiếu chính sách: `CUSTODY_DISABLED`. Đang ngắt: `RECON_HALT`.
4. Số tiền là chuỗi nguyên, lớn hơn hoặc bằng `min_withdrawal_atoms`, nhỏ hơn hoặc bằng trần một lệnh của tài khoản.
5. Đích khớp `address_pattern`. Sai: `ADDRESS_INVALID`.
6. Người thụ hưởng đủ theo mục 11, nếu bắt buộc. Thiếu: `BENEFICIARY_REQUIRED`.
7. Trần ngày của tài khoản, tính theo ngày UTC của `requested_at`, gồm mọi yêu cầu chưa `cancelled` và chưa `rejected`. Vượt: `LIMIT_EXCEEDED`.
8. Trong một giao dịch, khóa projection, kiểm `available`, ghi `withdrawal_lock`, chèn yêu cầu trạng thái `requested`. Thiếu số dư: `INSUFFICIENT_BALANCE`, không chèn yêu cầu.

Sàng lọc địa chỉ chạy sau khi đã khóa, để hai lệnh song song không cùng tiêu một số khả dụng trong lúc chờ. Chưa có dòng sàng lọc: yêu cầu ở lại `requested` và signer không nhận. CLI `address_screen` chỉ chèn, cùng kiểu `screening_record` của giai đoạn B.

Hết các bước trên, nếu số tiền nằm trong hạn mức nóng và địa chỉ `hot` còn đủ số tiền cộng `gas_atoms`, trạng thái sang `approved` với `tier = hot`. Thiếu số trên địa chỉ `hot`: `needs_liquidity`, không tự lấy tiền ví lạnh. Trong hạn mức ấm: `awaiting_approval`, `tier = warm`. Trên hạn mức ấm: `needs_cold`.

### 8.3 Ký và phát

Signer chỉ nhận yêu cầu `approved` mà `tier` là `hot` hoặc `warm`. Với `warm`, hai cột người duyệt phải khác null và khác nhau. Signer xây thân giao dịch một lần từ `attempt_id`, đích, số tiền, `gas_atoms` và nonce đã ghi trên attempt. Lần gọi sau thấy hàng chữ ký thì trả lại đúng hàng đó, không ký thân khác.

`custodyd` phát thân đã ký qua `ChainBroadcast`. Chain giả lưu hash là SHA-256 của thân. Hash ghi xong mới commit bút toán `withdrawal_broadcast`. Chết sau khi phát nhưng trước commit thì vòng sau thấy chưa có bút toán, thấy chain giả đã có hash, và ghi nốt bút toán với đúng hash đó. Không phát một thân thứ hai.

Một yêu cầu chỉ có một attempt ở `signed` hoặc `broadcast`. Nonce của attempt chỉ tăng khi tạo attempt mới.

Hàm hủy và signer cùng khóa dòng yêu cầu. Một trong hai commit. Bên kia nhận `WITHDRAWAL_SIGNED` hoặc thấy `cancelled` và không ký.

### 8.4 Chuyển nội bộ

`wallet_transfers` trừ số dư một địa chỉ lưu ký và cộng địa chỉ lưu ký khác. Hai nhân sự duyệt trước khi signer nóng được ký, kể cả khi số tiền nhỏ. Không bút toán khách. Đối soát trước và sau phải ra cùng `chain_balance` sau khi giao dịch đủ xác nhận chốt. Test `SWP-1` chứng minh `client_available` không đổi.

Signer từ chối đích không thuộc `custody_addresses` của cùng tài sản và cùng sổ.

## 9. Reorg

Chain giả tạo reorg bằng `custody::sim_reorg(source, height, new_block_hash)`. Một nguồn đổi hash thì các khoản từ chiều cao đó trở lên thành `review` và đối soát bẩn. Cả hai nguồn cùng bỏ một giao dịch đã từng thống nhất thì áp mục 5.2.

Rút đã `final` rồi cả hai nguồn bỏ giao dịch: coi như chưa chốt. Bút toán đảo `withdrawal_final` và `network_fee`, yêu cầu về `dead`, tắt `withdrawals_enabled` của tài sản. Không trừ thêm khách. Mở lại chỉ qua `halt_clear` sau đối soát sạch, rồi mới `withdrawal_rebroadcast` nếu còn phải trả.

Trong lúc `claim_gap` dương, vòng ghi có khách vẫn tắt. Tiền mới vào địa chỉ khách vẫn `deposit_seen` để `client_custody` theo kịp chain.

## 10. Cổng VND

### 10.1 Tài khoản của sàn

`venue_bank_accounts.purpose` là `client`, `fee_tax` hoặc `house`. Mỗi sổ một dòng cho mỗi purpose. Ba `account_hmac` khác nhau. Bật cổng VND khi thiếu một trong ba thì `FIAT_INCOMPLETE`.

Số tài khoản lưu dạng seal AES-256-GCM bằng `PII_KEY`, cùng khuôn với hồ sơ giai đoạn B. HMAC để đối soát, không để log. Giai đoạn này không chuyển tiền từ `client` sang `fee_tax`. Phí và thuế VND vẫn là sổ `fee` và `tax` trong sổ cái, trong khi tiền nằm ở ngân hàng `client`. `bank_gap` vì vậy vẫn bằng không sau một lệnh bán có phí: phí làm giảm số khách và tăng sổ `fee`, `bank_client` không giảm.

### 10.2 Tài khoản của khách

`client_bank_accounts` chỉ chèn. Số tài khoản chuẩn hóa bằng cách giữ lại chữ số. Tên chuẩn hóa bằng Unicode NFC, bỏ dấu, chữ hoa ASCII, gộp khoảng trắng.

Khách trong nước, trạng thái `approved`, `POST /api/fiat/bank-accounts` với số tài khoản 6 đến 20 chữ số và tên chủ. HMAC tên phải trùng HMAC tên trên hồ sơ đã duyệt. Khác: `BANK_NAME_MISMATCH`, không ghi dòng. Được nhiều tài khoản, mỗi số một dòng trên một sổ.

Khách nước ngoài không dùng route đó để thêm tài khoản thứ hai. Một dòng duy nhất, `kind = dedicated`. Số là `dedicated_account_ref` của hồ sơ đã duyệt sau khi chuẩn hóa chữ số. Chuỗi hồ sơ không phải 6 đến 20 chữ số: không tạo dòng, rút và ghi có VND trả `DEDICATED_ACCOUNT_INVALID`. Đổi số là hồ sơ mới ở giai đoạn B, không phải `UPDATE` dòng cũ.

Mã tham chiếu cấp một lần cho mỗi tài khoản, dạng `EX` cộng 10 ký tự Crockford, không gồm `I`, `L`, `O`, `U`. Khách đọc lại bằng `GET /api/fiat/reference`. Mã không hết hạn. Nội dung chuyển khoản phải chứa đúng mã này.

### 10.3 Sao kê

`fiatd` nhận các dòng từ trait `BankFeed`. Implementation đóng giai đoạn là `scripted`: test gọi `fiat::sim_statement`. Dòng có khóa duy nhất `(venue_bank_account_id, bank_ref)`. Gặp lại cùng khóa thì bỏ qua, không ghi sổ lần hai.

Khớp ghi có khi cùng lúc:

- Dòng thuộc tài khoản ngân hàng `purpose = client` của đúng sổ.
- HMAC số tài khoản đối ứng trùng một `client_bank_accounts` của sổ.
- HMAC tên đối ứng trùng tên đã lưu trên dòng liên kết đó.
- Nội dung chứa mã tham chiếu của đúng tài khoản khách đang liên kết.
- Với `kind = dedicated`, dòng liên kết đó đúng là dòng chuyên dùng của khách.
- Tài khoản khách đang `approved` và `credits_enabled` của `VND` đang bật.

Thiếu một yếu tố: ở lại `suspense`, trạng thái dòng sao kê là `unmatched`. Đây là diễn tập nạp sai nội dung. Khiếu nại của khách được rà trên hàng này. Hai người `reconciliation` khớp lại nếu tên và số đã khớp, hoặc hoàn trả. Hỗ trợ giải thích rồi đóng vụ. Không cộng số dư tay ngoài hai cửa đó.

Rút VND tạo `payment_instructions`: số tiền, mã tham chiếu, HMAC tài khoản đích, mục đích chuyển. `purpose` từ 1 đến 140 ký tự, bắt buộc. Thiếu: `PURPOSE_REQUIRED`, không khóa. Đích của khách nước ngoài phải là đúng tài khoản chuyên dùng. Đích của khách trong nước phải là một tài khoản đã liên kết đúng tên mình.

Test chèn một dòng sao kê phản hồi `settled` hoặc `rejected`. Không có client Napas trong giai đoạn này.

Mọi lệnh chi lưu mục đích. Log không in số tài khoản đầy đủ.

## 11. Người thụ hưởng

`compliance_parameters` chỉ chèn. Migration ghi một dòng cho sổ `vn`: `travel_rule_usd_cents = 100000`. Không ghi dòng tỷ giá.

`fx_rates` chỉ chèn. Cặp `USDVND`. `vnd_per_usd_numerator` và `vnd_per_usd_denominator` là số nguyên dương. Giá trị một đô la bằng tử chia mẫu. Phép chia làm tròn lên khi quy ngưỡng.

Ngưỡng VND của một dòng tỷ giá đang hiệu lực:

```text
threshold_vnd = ceil(travel_rule_usd_cents * vnd_per_usd_numerator / (100 * vnd_per_usd_denominator))
```

`price_marks` chỉ chèn. Mỗi dòng là giá VND của một atom token: tử và mẫu nguyên dương. CLI `price_mark_insert` và `fx_rate_insert`. Không có tiến trình nào tự chèn hai bảng này từ sổ lệnh.

Giá trị lệnh rút token khác `VND`:

```text
value_vnd = ceil(amount_atoms * mark_numerator / mark_denominator)
```

Rút `VND` thì `value_vnd` là chính số tiền.

Bắt buộc người thụ hưởng khi không có tỷ giá đang hiệu lực, hoặc không có giá đánh dấu đang hiệu lực, hoặc `value_vnd` lớn hơn hoặc bằng `threshold_vnd`. Nhỏ hơn ngưỡng thì được bỏ. Bằng ngưỡng thì bắt buộc.

Người khởi tạo luôn lưu, lấy từ hồ sơ đã duyệt tại thời điểm yêu cầu: họ tên, địa chỉ, và địa chỉ ví đích hoặc số tài khoản đích. Bản lưu là `seal` bằng `PII_KEY`. Sửa hồ sơ sau đó không sửa bản này.

Người thụ hưởng, khi bắt buộc:

| Kênh  | Trường                                                                    |
| ----- | ------------------------------------------------------------------------- |
| Chain | `full_name`, `address`, `wallet_address` trùng địa chỉ đích               |
| VND   | `full_name`, `address`, `account_number` trùng tài khoản đích đã liên kết |

Thiếu trường hoặc đích không trùng: `BENEFICIARY_REQUIRED`, trước bút toán khóa. Không có đường bổ sung sau khi đã `signed`.

`audit_log` của lệnh rút ghi `withdrawal_id`, trạng thái, và cờ đã lưu người thụ hưởng. Không ghi tên, không ghi số tài khoản, không ghi số giấy tờ.

## 12. Phê duyệt và hạn mức

Hàm `approve_withdrawal(withdrawal_id, actor_staff_id)` ghi một trong hai chỗ duyệt còn trống. Cùng một `actor` gọi lần hai: `SELF_APPROVAL`, không ghi đè chỗ kia. Actor có `subject_account_id` bằng tài khoản rút: `SELF_APPROVAL`. Đủ hai người và trạng thái đang `awaiting_approval` thì sang `approved`.

CLI, không đưa vào OpenAPI, cùng kiểu giai đoạn B:

- `withdrawal_approve --actor --withdrawal`
- `withdrawal_rebroadcast --actor-a --actor-b --withdrawal`
- `address_screen --actor --address --asset --list --version --outcome`
- `asset_policy_insert`
- `halt_clear --actor --token`
- `price_mark_insert`, `fx_rate_insert`
- `fiat_release --actor --withdrawal`

`withdrawal_rebroadcast` đòi hai actor khác nhau ngay trên một lệnh, vì đây là phát lại một giao dịch đã từng lên mạng.

Hạn mức ngày nóng là tổng các yêu cầu `tier = hot` đã từng vào `signed` trong ngày UTC, kể cả yêu cầu sau đó `dead`. Phát lại tính thêm một lần vào ngày của lần phát lại. Vượt hạn mức thì signer không nhận. Yêu cầu về `awaiting_approval` nếu còn trong trần ấm. Khóa khách giữ nguyên, không bút toán mới.

Nhân sự `system` do migration tạo, `display_name = system`, mỗi sổ một dòng, `subject_account_id` null. Dùng cho `restricted` sau reorg và cho hàng ngắt do đối soát. Không dùng để duyệt rút.

## 13. Tiến trình và khóa

| Binary     | Feature                    | Việc                                                                     | Không làm                             |
| ---------- | -------------------------- | ------------------------------------------------------------------------ | ------------------------------------- |
| `backend`  | không feature trên ảnh API | Khóa rút, hủy rút, cấp địa chỉ, đọc sao kê của chính chủ                 | Ký, phát chain, ghi có từ quan sát    |
| `custodyd` | không `hot-signer`         | Quan sát, `deposit_seen`, ghi có, reorg, phát thân đã ký, đối soát, ngắt | Khớp lệnh, ký                         |
| `fiatd`    | không `hot-signer`         | Sao kê, khớp VND, `fiat_settle`, đối soát VND                            | Ký chain                              |
| `signer`   | `hot-signer`               | Ký các yêu cầu `approved` trong hạn mức                                  | Sửa `client_available`, giữ khóa lạnh |

`Cargo.toml` thêm `hot-signer` cạnh `test-tools`. `default` vẫn rỗng. `test-tools` không kéo theo `hot-signer`.

Chain giả và `SimSigner` chỉ có khi cả hai feature cùng bật, để test gọi `sign_ready` rồi `custody::tick` trong tiến trình test. Bản `cargo test -p backend --features test-tools` không có hàm ký. Bản không feature nào không đăng ký route giả.

`apps/backend/Dockerfile` giữ:

```text
cargo build --release --bin backend --bin init_exchange
```

Không thêm `--features`. Không copy binary `signer` vào ảnh đó. Binary `signer` chỉ build khi chủ đích chọn `--bin signer --features hot-signer`.

`HOT_KEY_FILE` chỉ được đọc trong `src/bin/signer.rs`. Đường dẫn nằm trong worktree git thì tiến trình thoát. File khóa không commit. Chain giả không đọc biến này. Test không cần một khóa secp256k1 thật: `SimSigner` ghi thân `sim:` cộng `attempt_id` và hash SHA-256.

Role database, cùng hướng giai đoạn A:

- `exchange_app` được `INSERT` sổ cái cho `withdrawal_lock` và `withdrawal_release`, và được chèn yêu cầu rút. Không `UPDATE` sổ cái.
- `exchange_custody` được `INSERT` sổ cái cho các `business_code` chain còn lại, được chèn quan sát và hàng đối soát, được ghi ngắt tự động.
- `exchange_fiat` tương tự cho các mã VND.
- `exchange_signer` chỉ `INSERT` vào `withdrawal_signatures`. Không `INSERT` vào `ledger_entries`.

Môi trường thử một role superuser vẫn chạy test. Diễn tập `just drill-restore` dùng các role trên cho tiến trình tương ứng. Bốn role đều không có `UPDATE` và `DELETE` trên `ledger_entries`, `audit_log`, `chain_observations`, `bank_statement_lines`, `reconciliations`.

Log của bốn tiến trình không có token phiên, thân chữ ký còn hiệu lực, số tài khoản, tên người thụ hưởng, hay nội dung `HOT_KEY_FILE`. Metric không có nhãn `account_id`.

`GET /metrics` thêm:

| Chỉ số                      | Kiểu  | Nhãn              |
| --------------------------- | ----- | ----------------- |
| `custody_chain_gap_atoms`   | gauge | `token`           |
| `custody_claim_gap_atoms`   | gauge | `token`           |
| `custody_withdrawals`       | gauge | `token`, `status` |
| `custody_source_tip_height` | gauge | `token`, `source` |
| `fiat_unmatched_count`      | gauge | không nhãn        |

Gauge cập nhật sau mỗi vòng đối soát. Chưa đặt ngưỡng cảnh báo cho người trực. Ngắt là cờ trong database, không phải luật trên metric.

## 14. Schema

Hai file migration sau migration giai đoạn B. File đầu:

```sql
ALTER TYPE ledger_account ADD VALUE 'suspense';
ALTER TYPE ledger_account ADD VALUE 'client_custody';
ALTER TYPE ledger_account ADD VALUE 'withdrawal_broadcast';
ALTER TYPE ledger_account ADD VALUE 'operating_float';
ALTER TYPE ledger_account ADD VALUE 'shortfall';
ALTER TYPE ledger_account ADD VALUE 'network_fee';
ALTER TYPE ledger_account ADD VALUE 'bank_client';
```

File sau tạo bảng. `ledger_entries` nới kiểm tra chủ:

```text
client_available, client_locked, withdrawal_broadcast, shortfall
  thì owner_account_id khác null
suspense
  thì được null
client_custody, operating_float, network_fee, bank_client, fee, tax, opening
  thì owner_account_id null
client_custody, withdrawal_broadcast, network_fee
  thì token khác VND
bank_client
  thì token là VND
```

`balance_projections.withdrawing` như mục 5.4. `ledger_entries` thêm `chain_transfer_id`, `withdrawal_id`, `statement_line_id`, cả ba nullable. Một dòng có nhiều nhất một trong các tham chiếu `trade_id`, `chain_transfer_id`, `withdrawal_id`, `statement_line_id`.

```sql
CREATE TYPE wallet_tier AS ENUM ('hot', 'warm', 'cold', 'treasury');
CREATE TYPE chain_transfer_status AS ENUM (
    'review', 'seen', 'held', 'credited', 'reversed'
);
CREATE TYPE withdrawal_status AS ENUM (
    'requested', 'awaiting_approval', 'needs_liquidity', 'needs_cold',
    'approved', 'signed', 'broadcast', 'final', 'dead', 'cancelled', 'rejected'
);
CREATE TYPE bank_purpose AS ENUM ('client', 'fee_tax', 'house');

CREATE TABLE asset_policies (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    confirmations_credit INT NOT NULL CHECK (confirmations_credit > 0),
    confirmations_final INT NOT NULL,
    dust_atoms NUMERIC(39, 0) NOT NULL CHECK (dust_atoms >= 0),
    min_withdrawal_atoms NUMERIC(39, 0) NOT NULL CHECK (min_withdrawal_atoms > 0),
    gas_atoms NUMERIC(39, 0) NOT NULL CHECK (gas_atoms >= 0),
    hot_per_tx NUMERIC(39, 0) NOT NULL CHECK (hot_per_tx > 0),
    hot_daily NUMERIC(39, 0) NOT NULL CHECK (hot_daily >= hot_per_tx),
    warm_per_tx NUMERIC(39, 0) NOT NULL CHECK (warm_per_tx >= hot_per_tx),
    warm_daily NUMERIC(39, 0) NOT NULL CHECK (warm_daily >= warm_per_tx),
    account_per_tx NUMERIC(39, 0) NOT NULL CHECK (account_per_tx > 0),
    account_daily NUMERIC(39, 0) NOT NULL CHECK (account_daily >= account_per_tx),
    recon_tolerance_atoms NUMERIC(39, 0) NOT NULL DEFAULT 0 CHECK (recon_tolerance_atoms >= 0),
    recon_max_age_seconds INT NOT NULL DEFAULT 3600 CHECK (recon_max_age_seconds > 0),
    requires_memo BOOLEAN NOT NULL DEFAULT FALSE,
    address_pattern TEXT NOT NULL,
    min_sources INT NOT NULL DEFAULT 2 CHECK (min_sources >= 2),
    announced_at TIMESTAMPTZ NOT NULL,
    effective_at TIMESTAMPTZ NOT NULL,
    opening BOOLEAN NOT NULL DEFAULT FALSE,
    created_by UUID NOT NULL REFERENCES staff_members (id),
    CHECK (confirmations_final >= confirmations_credit),
    UNIQUE (venue_id, token_ticker, effective_at)
);

CREATE TABLE asset_controls (
    venue_id TEXT NOT NULL REFERENCES venues (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    withdrawals_enabled BOOLEAN NOT NULL,
    credits_enabled BOOLEAN NOT NULL,
    PRIMARY KEY (venue_id, token_ticker)
);

CREATE TABLE halt_events (
    id BIGSERIAL PRIMARY KEY,
    venue_id TEXT NOT NULL REFERENCES venues (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    withdrawals_enabled BOOLEAN NOT NULL,
    credits_enabled BOOLEAN NOT NULL,
    reason TEXT NOT NULL,
    actor_staff_id UUID NOT NULL REFERENCES staff_members (id),
    at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE chain_sources (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    name TEXT NOT NULL,
    UNIQUE (venue_id, token_ticker, name)
);

CREATE TABLE custody_addresses (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    tier wallet_tier NOT NULL,
    address TEXT NOT NULL,
    account_id UUID REFERENCES accounts (id),
    memo TEXT,
    active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (venue_id, token_ticker, address)
);

CREATE TABLE chain_observations (
    id BIGSERIAL PRIMARY KEY,
    source_id UUID NOT NULL REFERENCES chain_sources (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    tx_hash TEXT NOT NULL,
    output_index INT NOT NULL CHECK (output_index >= 0),
    block_hash TEXT NOT NULL,
    block_height INT NOT NULL CHECK (block_height >= 0),
    address TEXT NOT NULL,
    memo TEXT,
    amount NUMERIC(39, 0) NOT NULL CHECK (amount > 0),
    tip_height INT NOT NULL,
    seen_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (source_id, tx_hash, output_index)
);

CREATE TABLE chain_transfers (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    tx_hash TEXT NOT NULL,
    output_index INT NOT NULL,
    account_id UUID REFERENCES accounts (id),
    address TEXT NOT NULL,
    amount NUMERIC(39, 0) NOT NULL CHECK (amount > 0),
    status chain_transfer_status NOT NULL,
    hold_reason TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (venue_id, tx_hash, output_index)
);

CREATE TABLE withdrawal_requests (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    account_id UUID NOT NULL REFERENCES accounts (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    amount NUMERIC(39, 0) NOT NULL CHECK (amount > 0),
    destination TEXT NOT NULL,
    status withdrawal_status NOT NULL,
    tier wallet_tier,
    command_id UUID NOT NULL,
    device_id UUID REFERENCES devices (id),
    client_ip TEXT,
    purpose TEXT,
    approver_a UUID REFERENCES staff_members (id),
    approver_b UUID REFERENCES staff_members (id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (venue_id, command_id),
    CHECK (approver_a IS NULL OR approver_b IS NULL OR approver_a <> approver_b),
    CHECK (tier IS NULL OR tier IN ('hot', 'warm', 'cold'))
);

CREATE TABLE withdrawal_attempts (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    withdrawal_id UUID NOT NULL REFERENCES withdrawal_requests (id),
    nonce BIGINT NOT NULL,
    tx_body BYTEA,
    tx_hash TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (withdrawal_id, nonce),
    UNIQUE (tx_hash)
);

CREATE TABLE withdrawal_signatures (
    attempt_id UUID PRIMARY KEY REFERENCES withdrawal_attempts (id),
    signature BYTEA NOT NULL,
    signed_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE transfer_parties (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    withdrawal_id UUID NOT NULL REFERENCES withdrawal_requests (id),
    role TEXT NOT NULL CHECK (role IN ('originator', 'beneficiary')),
    ciphertext BYTEA NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (withdrawal_id, role)
);

CREATE TABLE address_screenings (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    address TEXT NOT NULL,
    at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    list_name TEXT NOT NULL,
    list_version TEXT NOT NULL,
    outcome screening_outcome NOT NULL,
    decided_by UUID NOT NULL REFERENCES staff_members (id)
);

CREATE TABLE wallet_transfers (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    from_address_id UUID NOT NULL REFERENCES custody_addresses (id),
    to_address_id UUID NOT NULL REFERENCES custody_addresses (id),
    amount NUMERIC(39, 0) NOT NULL CHECK (amount > 0),
    approver_a UUID NOT NULL REFERENCES staff_members (id),
    approver_b UUID NOT NULL REFERENCES staff_members (id),
    tx_hash TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (approver_a <> approver_b),
    CHECK (from_address_id <> to_address_id)
);

CREATE TABLE venue_bank_accounts (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    purpose bank_purpose NOT NULL,
    account_ciphertext BYTEA NOT NULL,
    account_hmac BYTEA NOT NULL,
    UNIQUE (venue_id, purpose),
    UNIQUE (venue_id, account_hmac)
);

CREATE TABLE client_bank_accounts (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    account_id UUID NOT NULL REFERENCES accounts (id),
    kind TEXT NOT NULL CHECK (kind IN ('linked', 'dedicated')),
    account_ciphertext BYTEA NOT NULL,
    account_hmac BYTEA NOT NULL,
    name_hmac BYTEA NOT NULL,
    bank_code TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (venue_id, account_hmac)
);

CREATE UNIQUE INDEX client_bank_one_dedicated
    ON client_bank_accounts (account_id) WHERE kind = 'dedicated';

CREATE TABLE payment_references (
    account_id UUID PRIMARY KEY REFERENCES accounts (id),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    code TEXT NOT NULL,
    UNIQUE (venue_id, code)
);

CREATE TABLE bank_statement_lines (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_bank_account_id UUID NOT NULL REFERENCES venue_bank_accounts (id),
    bank_ref TEXT NOT NULL,
    amount NUMERIC(39, 0) NOT NULL CHECK (amount <> 0),
    narrative TEXT NOT NULL,
    counterparty_account_hmac BYTEA,
    counterparty_name_hmac BYTEA,
    counterparty_account_ciphertext BYTEA,
    counterparty_name_ciphertext BYTEA,
    reported_balance NUMERIC(39, 0),
    status TEXT NOT NULL CHECK (status IN ('imported', 'unmatched', 'credited', 'settled', 'rejected', 'returning', 'returned')),
    imported_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (venue_bank_account_id, bank_ref)
);

CREATE TABLE payment_instructions (
    withdrawal_id UUID PRIMARY KEY REFERENCES withdrawal_requests (id),
    reference_code TEXT NOT NULL,
    purpose TEXT NOT NULL CHECK (char_length(purpose) BETWEEN 1 AND 140),
    destination_account_hmac BYTEA NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE fiat_unmatched_actions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    statement_line_id UUID NOT NULL REFERENCES bank_statement_lines (id),
    kind TEXT NOT NULL CHECK (kind IN ('rematch', 'refund')),
    account_id UUID REFERENCES accounts (id),
    reference_code TEXT,
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID NOT NULL REFERENCES staff_members (id),
    reason TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('posted', 'awaiting_bank', 'returned', 'rejected')),
    rail_ref TEXT,
    submitted_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (actor_a <> actor_b)
);

CREATE TABLE fiat_exceptions (
    id BIGSERIAL PRIMARY KEY,
    withdrawal_id UUID REFERENCES withdrawal_requests (id),
    statement_line_id UUID REFERENCES bank_statement_lines (id),
    reason TEXT NOT NULL,
    at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE reconciliations (
    id BIGSERIAL PRIMARY KEY,
    venue_id TEXT NOT NULL REFERENCES venues (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    chain_or_bank_balance NUMERIC(39, 0) NOT NULL,
    custody_or_bank_net NUMERIC(39, 0) NOT NULL,
    claim_gap NUMERIC(39, 0) NOT NULL,
    clean BOOLEAN NOT NULL,
    reason TEXT,
    at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE compliance_parameters (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    travel_rule_usd_cents INT NOT NULL CHECK (travel_rule_usd_cents > 0),
    effective_at TIMESTAMPTZ NOT NULL,
    UNIQUE (venue_id, effective_at)
);

CREATE TABLE fx_rates (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    pair TEXT NOT NULL CHECK (pair = 'USDVND'),
    vnd_per_usd_numerator NUMERIC(39, 0) NOT NULL CHECK (vnd_per_usd_numerator > 0),
    vnd_per_usd_denominator NUMERIC(39, 0) NOT NULL CHECK (vnd_per_usd_denominator > 0),
    effective_at TIMESTAMPTZ NOT NULL,
    UNIQUE (venue_id, pair, effective_at)
);

CREATE TABLE price_marks (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    vnd_numerator NUMERIC(39, 0) NOT NULL CHECK (vnd_numerator > 0),
    vnd_denominator NUMERIC(39, 0) NOT NULL CHECK (vnd_denominator > 0),
    effective_at TIMESTAMPTZ NOT NULL,
    created_by UUID NOT NULL REFERENCES staff_members (id),
    UNIQUE (venue_id, token_ticker, effective_at)
);
```

Trigger `asset_policies_notice` và trigger chủ địa chỉ là phần của file migration, theo mục 6. `custody_addresses` không nhận `CHECK` chủ trong khối trên vì quy tắc chủ nằm ở trigger: địa chỉ có `account_id` không được là `treasury`, `warm` hoặc `cold`.

`tax_lots` nhận cột như mục 5.6.

Role `exchange_app` không `UPDATE` các bảng chỉ chèn: chính sách, quan sát, sao kê, đối soát, sàng lọc địa chỉ, tham số tuân thủ, tỷ giá, giá đánh dấu, `halt_events`, `transfer_parties`.

## 15. HTTP

Giữ hợp đồng giai đoạn A và B. Thêm các route sau vào OpenAPI của bản mặc định. `just types` sinh lại SDK. Route giả của `test-tools` và CLI nhân sự không nằm trong schema đó.

| Route                               | Xác thực | Việc                                                                                            |
| ----------------------------------- | -------- | ----------------------------------------------------------------------------------------------- |
| `POST /api/deposits/address`        | Chủ      | Cấp hoặc trả địa chỉ nạp của một token                                                          |
| `GET /api/deposits`                 | Chủ      | Các `chain_transfers` có `account_id` của chủ                                                   |
| `POST /api/withdrawals/preview`     | Chủ      | Không ghi sổ. Trả `beneficiary_required`, `value_vnd`, `tier` sẽ áp, `gas_payer = venue`        |
| `POST /api/withdrawals`             | Chủ      | Tạo yêu cầu. Body có `command_id`, `token`, `amount`, `destination`, và người thụ hưởng khi cần |
| `POST /api/withdrawals/{id}/cancel` | Chủ      | Hủy nếu chưa ký                                                                                 |
| `GET /api/withdrawals`              | Chủ      | Yêu cầu của chủ, gồm trạng thái                                                                 |
| `GET /api/fiat/reference`           | Chủ      | Mã tham chiếu VND                                                                               |
| `POST /api/fiat/bank-accounts`      | Chủ      | Liên kết tài khoản trong nước                                                                   |
| `GET /api/fiat/bank-accounts`       | Chủ      | Tài khoản đã liên kết, số tài khoản chỉ còn 4 chữ số cuối                                       |
| `GET /api/transfers/policy?token=`  | Không    | Ngưỡng bụi, rút tối thiểu, số xác nhận. Không có hạn mức nóng                                   |

`POST /api/user` biến thể số dư trả thêm `withdrawing`, là chuỗi nguyên. `available` và `locked` giữ nghĩa cũ.

Mã lỗi mới:

| Mã                          | HTTP |
| --------------------------- | ---- |
| `CUSTODY_DISABLED`          | 503  |
| `CUSTODY_INCOMPLETE`        | 409  |
| `CUSTODY_ASSET`             | 400  |
| `FIAT_DISABLED`             | 503  |
| `FIAT_INCOMPLETE`           | 409  |
| `RECON_HALT`                | 409  |
| `BENEFICIARY_REQUIRED`      | 400  |
| `ADDRESS_INVALID`           | 400  |
| `ADDRESS_BLOCKED`           | 400  |
| `LIMIT_EXCEEDED`            | 400  |
| `PURPOSE_REQUIRED`          | 400  |
| `BANK_NAME_MISMATCH`        | 400  |
| `DEDICATED_ACCOUNT_INVALID` | 400  |
| `WITHDRAWAL_SIGNED`         | 409  |
| `PREVIOUS_ATTEMPT_LIVE`     | 409  |
| `COLD_REQUIRED`             | 409  |
| `NO_VND_PRICE`              | 400  |

`NO_VND_PRICE` chỉ trả trên `preview` để giải thích vì sao người thụ hưởng đang bắt buộc. Lệnh rút thật, khi thiếu giá, đi theo cửa người thụ hưởng. `INSUFFICIENT_BALANCE`, `ACCOUNT_NOT_APPROVED`, `COMMAND_CONFLICT`, `SELF_APPROVAL`, `FORBIDDEN` giữ mã đã có.

`account_id` của người khác trên các route này: HTTP 403, `FORBIDDEN`, không có thân dữ liệu. Hash giao dịch của khách là dữ liệu của khách. Băng công khai không nhận thêm sự kiện nạp rút.

WebSocket: sự kiện số dư riêng thêm `withdrawing`. Thêm thông điệp riêng `transfer` tới đúng phiên đã `auth` của chủ, khi một khoản nạp hoặc một yêu cầu rút của chủ đổi trạng thái. Không có kênh công khai cho thông điệp này.

Bản `test-tools` thêm vào admin, và chỉ khi feature đó bật: `sim_observe`, `sim_reorg`, `sim_statement`. Chúng gọi đúng hàm mà `custodyd` và `fiatd` gọi. Chúng không cộng `client_available`. Bản không feature trả 404 cho các thân đó, cùng test router của giai đoạn A.

## 16. Frontend

Sửa trên ứng dụng giao dịch hiện có, đủ để một khách đã duyệt đi hết cổng đóng trên sổ `vn`.

- `apps/frontend/src/components/bottom-panel/Balances.tsx` đọc `available`, `locked`, `withdrawing` dạng chuỗi nguyên. Số đưa vào ô rút là chuỗi đó, không qua `parseFloat` và không qua `toFixed`.
- Thêm `apps/frontend/src/components/transfers/TransferDialog.tsx`, mở từ bảng số dư. Chiều nạp hiện địa chỉ và danh sách khoản. Chiều rút gọi `preview` rồi mới cho gửi. Khi `beneficiary_required`, thiếu trường thì nút gửi tắt.
- Rút VND nằm trong cùng hộp thoại, với mã tham chiếu và bốn chữ số cuối của tài khoản đã liên kết. Ô mục đích bắt buộc.
- Trạng thái từng yêu cầu hiện trong hộp thoại, cập nhật khi có thông điệp `transfer` hoặc khi tải lại.
- Chưa có trang vận hành, chưa có nút duyệt hai người, chưa hiện hạn mức nóng.

Nút faucet giữ quy tắc giai đoạn A. Token đang có chính sách lưu ký thì nút không gọi drip cho token đó.

## 17. Kiểm thử phải có

Giữ bộ giai đoạn A trên `internal` và bộ giai đoạn B trên `vn`. Bộ mới nằm trong `apps/backend/tests/`, dùng Testcontainers. Sổ cái không mock. Chain và ngân hàng là bản giả của mục 6 và mục 10, không phải mock trả số dư sẵn.

Lệnh chạy:

```text
cargo test -p backend --features test-tools,hot-signer
cargo test -p backend --features test-tools
cargo test -p backend
```

Các test ký gắn `#[cfg(all(feature = "test-tools", feature = "hot-signer"))]`. Test router không có signer gắn `#[cfg(not(feature = "hot-signer"))]`.

Mỗi test `vn` tự tạo tài khoản đã duyệt, token cơ sở khác `VND`, chính sách mở sổ, hai `chain_sources`, địa chỉ vận hành `hot`, `cold`, `treasury`, và ba `venue_bank_accounts` khi đụng VND. Bật cửa bằng hàm, không sửa cờ bằng SQL thường.

**WAL-1.** Hai nguồn cùng thấy 100_000_000 atom tới địa chỉ của khách đã duyệt. Trước ngưỡng xác nhận, `suspense` bằng số đó và `available` bằng 0. Sau ngưỡng, `suspense` của khoản về 0, `available` bằng 100_000_000, một lệnh limit khóa đúng số đó.

**WAL-2.** Dừng trước ngưỡng. `POST /api/trade` với khối lượng cần cả số đang treo nhận `INSUFFICIENT_BALANCE`. Không có `engine_events` của `command_id` đó.

**WAL-3.** Sao kê 1_000_000 VND với mã tham chiếu sai. Sao kê khác với đúng mã nhưng HMAC tên khác hồ sơ. Cả hai: `bank_client` tăng, `available` không tăng, trạng thái dòng là `unmatched`. Trên chain, memo sai với `requires_memo`: `chain_transfers.status = held`, `available` không tăng.

**WAL-4.** Ghi có 100, khách còn 30 khả dụng và không có lệnh mở. Reorg cả hai nguồn. `available` về 0, `shortfall` bằng 70, `client_custody` giảm 100, trạng thái tài khoản `restricted`. Projection không âm. Khách đó rút tiếp thì `ACCOUNT_NOT_APPROVED`. Một khách khác không bị đổi số dư.

**WAL-5.** Buộc `chain_balance` lệch `client_custody` một atom, vượt dung sai 0. Hàng đối soát `clean = false`, `withdrawals_enabled = false`. `sign_ready` không thêm hàng `withdrawal_signatures`.

**WAL-6.** Rút nóng đã có `tx_hash`. Gọi ký lại cùng `withdrawal_id`. Vẫn một hàng attempt có hash, hash không đổi, `client_locked` không bị trừ lần thứ hai.

**WAL-7.** Sau một nạp chain đã ghi có và một nạp VND đã khớp, không faucet trên hai token đó: `chain_gap = 0` và `bank_gap = 0`. Một lệnh bán có phí VND vẫn giữ `bank_gap = 0`, vì phí nằm ở sổ `fee` và tiền vẫn ở `bank_client`.

**LIM-1.** Dưới `hot_per_tx` thì signer đưa yêu cầu tới `broadcast` mà không cần nhân sự. Giữa nóng và ấm: thiếu người thứ hai thì không có chữ ký; cùng một nhân sự duyệt hai lần thì `SELF_APPROVAL`; đủ hai người thì ký được. Trên `warm_per_tx`: trạng thái `needs_cold`, signer trả `COLD_REQUIRED`, bảng chữ ký không có dòng.

**BEN-1.** Không chèn `fx_rates`. Rút một atom vẫn `BENEFICIARY_REQUIRED` và `available` không giảm. Chèn tỷ giá và giá đánh dấu sao cho giá trị nhỏ hơn ngưỡng đúng một đơn vị: rút không cần người thụ hưởng và khóa đúng số. Giá trị bằng ngưỡng thì lại bắt buộc.

**FRN-1.** Cá nhân nước ngoài đã duyệt, sao kê từ số tài khoản khác số chuyên dùng, dù đúng mã tham chiếu: không ghi có. Đúng số chuyên dùng, đúng tên, đúng mã: `available` tăng đúng số. Rút VND tới số khác số chuyên dùng bị từ chối trước khóa, `available` không giảm.

**STA-1.** Tài khoản `suspended` có địa chỉ đã cấp từ lúc còn `approved`. Nạp đủ xác nhận nằm ở `seen`, `available` không tăng. Đưa lại `approved` và mở cửa ghi có: vòng sau ghi có đúng một lần.

**SRC-1.** Một nguồn thấy giao dịch, nguồn kia chưa thấy: không có `ledger_entries` của hash đó.

**SRC-2.** Hai nguồn khác `block_hash`: trạng thái `review`, đối soát `sources_disagree`, cửa rút tắt.

**SWP-1.** Chuyển nội bộ từ địa chỉ nóng vận hành sang địa chỉ lạnh, đủ hai người, chain giả xác nhận. `client_available` của mọi tài khoản không đổi. Tổng `chain_balance` sau khi đủ độ sâu chốt bằng trước lúc phát.

**LOT-1.** Tổ chức Việt Nam được ghi có một khoản token cơ sở. Có một `tax_lots.source = deposit`, `original_cost_quote` null, `opened_by_deposit_id` trỏ đúng khoản. Bán hết số đó: một disposal trỏ lô, `cost_quote` null, và ràng buộc disposal không từ chối dòng này.

**ISO-C.** Phiên của B gọi `GET /api/deposits` và `GET /api/withdrawals`. Thân không chứa địa chỉ hay hash của A. B gửi `account_id` của A thì `FORBIDDEN`.

**REC-C.** Commit `withdrawal_lock` xong thì tiến trình API dừng, trước khi ký. Tiến trình mới đọc cùng database: một yêu cầu, `locked` bằng số rút, gửi lại cùng `command_id` không khóa thêm. Hủy trả hết về `available`.

**FAUCET-C.** Token đã có `asset_policies` thì faucet `test-tools` trả `CUSTODY_ASSET` và không thêm dòng sổ. Token không có chính sách vẫn cấp số dư như giai đoạn A.

**SIG-LINK.** Bản không `hot-signer`: router không có route ký, và binary test không gọi được `sign_ready`.

`scripts/postgres/ledger_invariants.sql` thêm các kiểm tra, kết quả rỗng là đạt:

1. `available`, `locked`, `withdrawing` lệch sổ cái.
2. `locked` lệch tổng reserve lệnh cộng các yêu cầu còn giữ khóa, theo mục 5.4.
3. `chain_transfers.status = credited` mà không có đúng một `deposit_credit` của cùng id, hoặc còn `suspense` dương của khoản đã `credited`.
4. Yêu cầu `final` mà tổng có của `withdrawal_final` khác `amount`, hoặc có hai `tx_hash` khác nhau cho cùng một attempt.
5. Có của `shortfall` lớn hơn nợ của `shortfall` theo cùng chủ và cùng token.
6. Lệnh rút `vn` sau migration thiếu `device_id` hoặc `client_ip`.
7. Trên sổ `vn`, `bank_client` khác 0 trong khi chưa đủ ba `venue_bank_accounts`.

`just drill-restore` chạy thêm các kiểm tra này. ClickHouse không nằm trong diễn tập. Nến không phải nguồn số dư và không phải nguồn nạp.

## 18. Thứ tự làm

1. Enum sổ, projection `withdrawing`, `SELECT FOR UPDATE` trên đường khóa của engine và của rút. Sửa bất biến `client_locked`. Chưa cần chain. Test khóa song song: hai giao dịch cùng rút một số dư thì một giao dịch nhận `INSUFFICIENT_BALANCE`.
2. Chính sách, địa chỉ, quan sát, `deposit_seen`, ghi có, bụi, memo, trạng thái tài khoản. Test `WAL-1`, `WAL-2`, `STA-1`, `SRC-1`, `SRC-2`.
3. Rút nóng trên chain giả: khóa, ký, phát, chốt, idempotency hash, hủy trước ký. Test `WAL-6`, `REC-C`, `LIM-1` phần nóng, `SIG-LINK`.
4. Hai người duyệt, `needs_cold`, chuyển nội bộ, đối soát, ngắt, reorg, shortfall. Test `WAL-4`, `WAL-5`, `WAL-7` phần chain, `SWP-1`, `LIM-1` phần ấm và lạnh.
5. Cổng VND, tài khoản chuyên dùng, người thụ hưởng, giá và tỷ giá. Test `WAL-3`, `WAL-7` phần VND, `BEN-1`, `FRN-1`.
6. Sổ giá vốn của nạp, mở rộng `ledger_invariants.sql`, frontend mục 16, `just types`. Test `LOT-1`, `ISO-C`, `FAUCET-C`.

Bước 4 giả định bước 3 đã có một attempt và một hash. Không ký bằng cách ghi thẳng `tx_hash` từ route của khách.

## 19. Việc cố ý chưa chốt

- Ngân hàng đối tác và mẫu file sao kê thật. `BankFeed` nhận dòng đã chuẩn hóa. Nối API là việc riêng, không đổi các bút toán ở mục 5.3.
- Cụm đa chữ ký và người giữ mảnh. Chưa chọn thì mọi yêu cầu `needs_cold` dừng. Không tạm ký lạnh bằng khóa nóng.
- Tỷ giá USDVND và nhà cung cấp giá. Bảng để trống ngoài các dòng test. Pháp chế chốt nguồn trước khi bật rút trên sổ vận hành.
- Danh sách tài sản đầu tiên. Migration không tạo chính sách `BTC`.
- Ngưỡng bụi sẽ gom về đâu. Khoản bụi ở `held` cho đến khi có quy tắc đã công bố và một giai đoạn sau ghi có hoặc trả lại.
- Quét phí VND sang tài khoản `fee_tax`. Ba tài khoản đã tách trên danh nghĩa. Tiền phí vẫn nằm trong ngân hàng tiền khách cho đến lệnh chuyển có hai người.
- Một nhân sự gỡ được ngắt sau đối soát sạch. Người thứ hai trên website là giai đoạn D. Hàm đã cấm nhân sự `system` tự gỡ.
- Địa chỉ thật của Bitcoin hoặc EVM. `address_pattern` của chain giả là cửa đóng giai đoạn. Adapter sau không được nới các bút toán để khớp một ví cụ thể.
