# Spec giai đoạn E: vận hành thí điểm

Spec con của [00-khung-san-pham.md](00-khung-san-pham.md). Đọc cùng [01-giai-doan-a.md](01-giai-doan-a.md), [02-giai-doan-b.md](02-giai-doan-b.md), [03-giai-doan-c.md](03-giai-doan-c.md), [04-giai-doan-d.md](04-giai-doan-d.md), [sổ cái](../core/07-ledger.md), [quản trị rủi ro](../core/09-quan-tri-rui-ro.md) và [runbook](../core/12-runbook-ir-dr.md). Giai đoạn này chỉ bắt đầu trên một nhánh đã đóng giai đoạn D: cổng vận hành, sáu mẫu giám sát, gói báo cáo tháng và cửa công bố 24 giờ đã có. Nhận khách thật nằm trong giai đoạn này, sau khi `pilot_arm` thành công, và chỉ từng tài sản một.

Lập trình giai đoạn này không chờ giấy phép. `Làm giai đoạn 4` viết đủ cổng và chứng minh bằng `PILOT-DAY` trên fixture, theo [11 lệnh E/F](11-lenh-giai-doan-e-f.md). Máy vận hành chỉ mở thí điểm khi pháp chế đưa ref thật.

Giai đoạn này ghi nhận các cổng pháp lý và kỹ thuật mà phần mềm không được tự điền, mở sổ nhà cái bằng vốn riêng, gắn bot tạo thanh khoản vào đúng khách nội bộ đó, chốt đối soát ngày, ghi việc đã gửi báo cáo tháng, và diễn tập một sự cố công nghệ ra bản công bố. Chưa phát hành tài sản mã hóa mới. Chưa có lệnh dừng. Chưa có sổ nước ngoài.

**Không phải tư vấn pháp lý.** Giấy phép, số văn bản thẩm định cấp độ 4 và thư ngân hàng là dữ liệu pháp chế đưa vào. Phần mềm từ chối mở thí điểm khi thiếu, và không có câu chữ nào tự nhận là đã được cấp phép hay đã đạt cấp độ 4.

Khi mục nào dưới đây khác tài liệu cốt lõi ở đúng việc của giai đoạn này, làm theo spec này cho đến khi giai đoạn đóng.

## 1. Xong khi

`PILOT-DAY` trong mục 17 xanh trên sổ `vn`, với chain giả và sao kê giả, chỉ khi binary test đang bật `test-tools`. Bộ test giai đoạn A, B, C và D vẫn xanh. `DAY-1`, `WAL-4`, `WAL-5`, `WAL-7` và `SWP-D` giữ nguyên kỳ vọng tiền.

`PILOT-DAY` là một ngày thí điểm thu nhỏ, tuần tự:

1. Hai nhân sự ghi một bộ tham chiếu đủ mục 5. Trên binary test, bộ này được đánh dấu fixture. `pilot_arm` bật `pilot_open`. Mọi thị trường đang `trading` hoặc `post_only` chuyển `halt`. Mọi `credits_enabled` tắt.
2. `house_open` tạo đúng một tài khoản `kind = house`, trạng thái `approved`, và bật `house_enabled`. Biểu phí và luật khớp không đổi.
3. Sao kê tài khoản ngân hàng `purpose = house` ghi có VND vào sổ `house`. Không có dòng nào tăng `client_available` của tài khoản này, và không có dòng nào tăng `opening`.
4. `asset_go_live` đưa đúng một thị trường `*/VND` sang `trading`, sau khi đủ sáu mục sẵn sàng của mục 6. Thị trường thứ hai trong cùng ngày trả `PREVIOUS_ASSET_OPEN`.
5. Một khách cá nhân đã duyệt nạp VND và nạp tài sản cơ sở. Khách bán cho nhà cái. Có một bút toán thuế và một dòng sao kê của khách, đúng giai đoạn B. Nhà cái không bị khấu trừ 0,1% và có một lô giá vốn. Phí nhà cái trả dùng đúng biểu đang hiệu lực.
6. `daily_close` của ngày đó sạch cho VND, cho tài sản vừa mở, cho sổ khách và cho sổ nhà cái. `pool_owed` khác không vẫn sạch nếu khớp lại từ các lát khớp trừ các lần quét đã chốt.
7. `regulatory_report_build` rồi `filing_record` với `as_of` nằm trong ngày 10 của tháng sau. `on_time = true`. Tệp báo cáo có khóa `house` và không có số định danh của khách.
8. Một sự cố diễn tập mức S2, `customer_impact = true`, `drill = true`, trên thị trường đã `halt` và không còn lệnh khách. Bản công bố `drill = true` được xuất bản trước mốc 24 giờ. Người thứ hai đưa thị trường về `trading`. Cổng công khai trả bản đó với cờ diễn tập.

Thêm các cổng ra vì khung đã ghi vào việc của giai đoạn này:

- `GATE-1`. Thiếu một tham chiếu ở mục 5 thì `pilot_arm` trả `PILOT_BLOCKED` và `pilot_open` vẫn false. Không có biến môi trường nào đặt các tham chiếu này.
- `HOUSE-1`. Lệnh nhà cái đi cùng hàng với khách, `source = house_bot` do máy chủ gán. Vượt hạn mức thì không khóa. Một lát khớp không làm `client_available` của khách khác bị sửa ngoài phần đối ứng của chính lát đó.
- `MIRROR-1`. Tiến trình bot với `VENUE_ID=vn` và mục `orderbook_mirror`, `trade_mirror`, `lmsr` hoặc `synthetic_trader` đang bật thì thoát `MIRROR_FORBIDDEN` trước khi mở socket ra ngoài.
- `FILE-1`. Thiếu một trong ba mã cơ quan, hoặc hash không phải bản báo cáo mới nhất của tháng, thì không có dòng `on_time`.
- `DRILL-1`. Công bố sau mốc 24 giờ thì `book_resume` và cạnh mở lại thị trường trả `DISCLOSURE_LATE`. Diễn tập khi còn lệnh khách đang mở trả `DRILL_UNSAFE` và không tạo sự cố.

`MINT-1` giữ nguyên: binary không feature, và `main` với `VENUE_ID=vn` dưới `test-tools`, đều không phục vụ faucet. `opening` của `vn` không tăng trong `PILOT-DAY`.

## 2. Ngoài giai đoạn này

| Việc                                                          | Giai đoạn nhận                                                                                                  |
| ------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------- |
| Pháp nhân nước ngoài, đồng thanh toán không phải VND          | F                                                                                                               |
| Phát hành tài sản mã hóa mới, `issuance_enabled = true`       | Dự án riêng sau E. Hàm đặt cờ vẫn trả `ISSUANCE_DISABLED`                                                       |
| Lệnh dừng và lệnh algo                                        | Dự án riêng sau E. Cần một tín hiệu giá ngoài vòng khớp                                                         |
| `ioc`, `fok`, `post_only` theo nghĩa loại lệnh                | Trước E. Không thêm loại lệnh trong migration của giai đoạn này                                                 |
| Khóa API tách quyền đọc, giao dịch, rút                       | Sau khi phiên khách đã ổn. Bot nhà cái dùng chữ ký của tài khoản nhà cái, không dùng khóa API                   |
| Ứng dụng di động riêng                                        | Ngoài khung đến hết giai đoạn này. Web hiện tại là kênh khách                                                   |
| Nối sổ Hyperliquid hoặc sàn khác thành lệnh trên sổ Việt Nam  | Không làm. Bot phản chiếu chỉ sống ở sổ `internal` hoặc, sau này, ở sổ nước ngoài nếu giấy phép sở tại cho phép |
| Tự gửi email cho Bộ Tài chính, Ngân hàng Nhà nước, Bộ Công an | Không có route. Phần mềm chỉ ghi mã văn bản pháp chế đã gửi                                                     |
| Mẫu tờ khai thuế và vốn 10.000 tỷ đồng                        | Ngoài phần mềm, đúng mục 11 của khung                                                                           |

`DAY-1` không gọi `pilot_arm`. Tiền của ngày giả lập giai đoạn D vẫn vào bằng `sim_observe` và sao kê giả, trên sổ chưa `pilot_open`.

## 3. Chỗ giai đoạn này phải bịt

| Việc sau giai đoạn D                                                       | Hệ quả nếu để nguyên                                                                                 |
| -------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------- |
| `house_enabled` bị check chặn mọi hàng                                     | Không có đường vốn nhà cái nào đúng spec                                                             |
| `source = house_bot` bị bỏ                                                 | Bot không tách được khỏi lệnh khách trên báo cáo                                                     |
| `apps/bots` phản chiếu Hyperliquid bằng `user_address` trong `config.toml` | Giá và độ sâu sàn khác thành lệnh, không có vốn nằm trên sổ `house`                                  |
| `apps/bots/src/markets/bp_usdc/lmsr_market_maker.rs` tính giá bằng `f64`   | Lọt số thực vào đường tiền nếu bot này trỏ vào sổ `vn`                                               |
| Báo cáo tháng dừng ở một file JSON                                         | Đúng hạn là việc của người, hệ thống không biết đã gửi hay chưa                                      |
| Công bố 24 giờ chỉ được diễn trong `DAY-1`                                 | Chưa có cửa diễn tập trên sổ đã mở mà không đội lốt sự cố thật                                       |
| Đối soát giai đoạn C cộng mọi claim khách vào một quỹ                      | Lát khớp với nhà cái làm `claim_gap` dương và ngắt rút khách, hoặc làm lệch bị nuốt                  |
| Niêm yết giai đoạn D mở `trading` khi có đủ công văn                       | Sổ đã cấp phép vẫn mở được tài sản chưa có sáu mục rủi ro và chưa có lần đối soát tiền của chính sàn |

`apps/backend/src/engine/` vẫn không gọi ngân hàng, không gọi chain, không đọc hàng rút. Engine chỉ chọn mã sổ `house` hoặc `client_*` theo `accounts.kind` đã nạp cùng lệnh. Matcher không có nhánh ưu tiên nhà cái.

`apps/frontend/` không có màn hình nhà cái. Cổng nhân sự `apps/ops` thêm các màn ở mục 16. Bot là một tiến trình thứ ba, không giữ Bearer nhân sự.

## 4. Quyết định đã chốt

1. **Nhận khách thật là việc của giai đoạn này.** Không có giai đoạn phần mềm nào sau E mới được mở nạp trên sổ Việt Nam. Giai đoạn F là pháp nhân khác, database khác.
2. **`pilot_open` không bật bằng biến môi trường và không bật bằng cách sửa cột.** Role `exchange_app` và `exchange_ops` không có `UPDATE` trên `venue_controls`. Hàm `pilot_arm` là đường duy nhất bật cờ.
3. **Tham chiếu giấy phép, thẩm định, kiểm thử xâm nhập, nhật ký tập trung, phân vùng, cụm khóa lạnh và thư ngân hàng không nằm trong git.** Hai người ghi bằng `authorization_record`. Migration không chứa số văn bản.
4. **Check `NOT house_enabled` bị gỡ. Check `NOT issuance_enabled` giữ nguyên.** Gỡ nhằm đúng constraint có biểu thức `NOT house_enabled`.
5. **Một sổ, một tài khoản nhà cái.** `kind = house`, party là tổ chức Việt Nam của chính pháp nhân vận hành, `investor_class = domestic`. Không đứng trên thị trường `foreign_only`.
6. **Vốn nhà cái không đi qua `opening` và không đi qua `client_available`.** VND vào từ sao kê `purpose = house`. Tài sản mã hóa vào từ địa chỉ `custody_addresses.book = house`.
7. **Cùng luật khớp.** Cùng hàng, cùng giá–thời gian, cùng trần market, cùng biểu phí, cùng cấm tự khớp và cấm cùng chủ sở hữu hưởng lợi. Hạn mức nhà cái từ chối lệnh, không chen hàng.
8. **Phí nhà cái không được suất riêng.** Lệnh nhà cái lưu `fee_schedule_id` như lệnh khách. Tổ chức Việt Nam không bị khấu trừ 0,1%; lát bán ghi lô giá vốn. Nạp vốn không bịa giá mua: lô mở với `original_cost_quote` null, đúng cách nạp của giai đoạn C.
9. **Lệch quỹ giữa khách và nhà cái là một số phải giải thích, không phải một lệch bẩn.** `pool_owed` tính từ lát khớp. Quét đưa số đó về không. `claim_gap` dương sau khi đã cộng trừ `pool_owed` vẫn ngắt rút đúng tài sản, đúng phía.
10. **Âm do phí và thuế còn nằm ở ngân hàng của người mua thì chưa bẩn.** Cùng quy tắc `claim_gap > 0` của giai đoạn C. Phí VND do nhà cái đứng ở phía mua thì quét từ ngân hàng `house`, không quét từ ngân hàng `client`.
11. **Bot phản chiếu và bot LMSR không có chế độ “chỉ đọc” trên sổ `vn`.** Chúng thoát. Bot tạo thanh khoản của sổ này không mở kết nối Hyperliquid.
12. **Diễn tập không được gắn cờ sự cố thật.** `drill = true` hiện trên cổng công khai. Cửa 24 giờ vẫn áp dụng. Diễn tập không hủy lệnh khách và không ngắt cả sổ.
13. **Hạn gửi báo cáo là hết ngày 10 theo `Asia/Ho_Chi_Minh`.** Trễ thì chặn `asset_go_live` của tháng sau, không tự `halt` thị trường đang chạy. Cửa 30 ngày của biểu phí vẫn là UTC.
14. **Sổ `opening` trên `vn` không tăng trong `PILOT-DAY`.** Không thêm trigger cấm `opening`, vì lý do giai đoạn D đã ghi: trigger đó làm đổ test đang mint số dư thử.
15. **Chain giả không được đưa vào `asset_go_live` của binary không feature.** `network = sim` chỉ qua được hàm khi biên dịch `test-tools`. Không có biến môi trường nới điều này.

## 5. Cổng mở thí điểm

### 5.1 Những thứ phải có trước `pilot_arm`

Hàm đọc, không tự điền. Thiếu một dòng thì trả `PILOT_BLOCKED` kèm danh sách mã thiếu, không ghi `pilot_open`.

| Mã thiếu           | Điều kiện đủ                                                                                                            |
| ------------------ | ----------------------------------------------------------------------------------------------------------------------- |
| `license`          | `license_ref` dài từ 4 đến 128 ký tự, `license_granted_on` không sau ngày gọi hàm                                       |
| `assessment`       | `assessment_ref` dài từ 4 đến 128                                                                                       |
| `pentest`          | `pentest_ref` cùng khuôn                                                                                                |
| `logs`             | `log_sink_ref` cùng khuôn                                                                                               |
| `network`          | `network_ref` cùng khuôn                                                                                                |
| `cold_key`         | `cold_key_ref` cùng khuôn                                                                                               |
| `bank_letter`      | `bank_attestation_ref` cùng khuôn                                                                                       |
| `banks`            | `venue_bank_accounts` có đủ `client`, `fee_tax`, `house`, ba HMAC khác nhau                                             |
| `restore_drill`    | một `drill_runs` kind `restore`, `outcome = passed`, `rpo_seconds <= 300`, `read_door_seconds <= 14400`                 |
| `hot_wallet_drill` | một `drill_runs` kind `hot_wallet`, `outcome = passed`, có `retired_address` và `replacement_address` khác nhau         |
| `procedure`        | bản `issued` mới nhất của mã `house` có hash trùng tệp `docs/ops/quy-trinh/tu-doanh.md`, và tệp chứa đúng câu ở mục 5.4 |

`authorization_record(actor_a, actor_b, ...)` cần một `legal` và một `engineering`, khác nhau, cùng sổ, không phải `system`. Ghi đè là dòng mới. Dòng cũ giữ. Hàm dùng dòng mới nhất. Cột ref không nhận chuỗi `null`, `test`, `fixture`, `TODO`. Trên binary `test-tools`, một dòng được phép `test_fixture = true` và được phép các chuỗi đó khi chúng có tiền tố `fixture:`. Binary không feature bỏ qua mọi dòng `test_fixture = true` và trả `PILOT_BLOCKED` như khi chưa ghi.

Phần mềm không đo lại thời gian phục hồi. Hai người ký vào số đã đo ở buổi diễn tập. `rpo_seconds` là số giây giao dịch đã commit mà bản sao chưa thấy. `read_door_seconds` là số giây đến lúc bản phục hồi đọc được. Ngưỡng lấy từ runbook: 5 phút và 4 giờ.

Diễn tập ví nóng mà hàm chấp nhận là diễn tập đã ghi nhận địa chỉ nóng cũ hết quyền ký và địa chỉ mới đã nằm trong `custody_addresses`. Giai đoạn này không ký lạnh trên mainnet từ test. `DRILL-HOT` chạy trên chain giả và ghi dòng `passed` với `test_fixture = true`.

`license_granted_on` hiện trên cổng vận hành kèm số ngày đã trôi. Phần mềm không chặn `pilot_arm` ở ngày thứ 31. Việc “vận hành trong 30 ngày kể từ khi được cấp” là hạn của pháp nhân, chưa phải một mã lỗi.

### 5.2 `pilot_arm`

`pilot_arm(actor_a, actor_b)` cần một `legal` và một `reconciliation`, khác nhau. Cùng giao dịch, khi đủ mục 5.1:

- `venue_controls.pilot_open = true`, `pilot_opened_at = now()`
- mọi thị trường `trading` hoặc `post_only` của sổ sang `halt`, lý do `pilot_arm`
- mọi `asset_controls.credits_enabled` của sổ sang false
- một dòng `audit_log` action `pilot_armed`, không kèm ref đầy đủ nếu ref dài hơn 32 ký tự; `detail` chỉ có danh sách mã đã đủ

Gọi lần hai khi đã mở trả cùng trạng thái, không halt thêm, không ghi đè `pilot_opened_at`.

`pilot_open` không có hàm tắt. Muốn dừng giao dịch thì dùng `book_halt` của giai đoạn D. Tắt cờ để “làm lại từ đầu” không phải một thao tác vận hành.

Trên sổ chưa `pilot_open`, `apply_market_status` giữ nguyên giai đoạn D, để `DAY-1` vẫn đưa được thị trường vào `trading` trong ngày giả lập. Sau `pilot_arm`, cạnh `pending_notice` sang `trading` của hàm đó trả `USE_GO_LIVE` và không đổi trạng thái.

### 5.3 Gói hồ sơ sau khi đã ghi ref

`licensing_pack` của giai đoạn D, khi chưa có `authorization_record`, giữ nguyên `PACK-1`: các ref null, không có câu `đạt cấp độ 4`.

Khi đã có dòng, gói ghi các ref của dòng mới nhất và `test_fixture`. Gói vẫn không chứa câu `đạt cấp độ 4`. Có ref không phải là một câu kết luận do phần mềm viết thêm.

### 5.4 Quy trình tự doanh

`docs/ops/quy-trinh/tu-doanh.md` thay nội dung “sổ nhà cái chưa mở”. Tệp phải có đúng câu:

```text
Vốn nhà cái vào bằng sao kê tài khoản mục đích house hoặc bằng nạp vào địa chỉ lưu ký book = house. Không có bút toán từ client_available sang house.
```

Sửa quy trình đã `issued` là dòng `procedure_versions` mới, hai `legal`, có `mof_opinion_ref`, đúng giai đoạn D. `just procedures-check` lệch hash thì thoát khác 0. `pilot_arm` gọi cùng kiểm tra đó.

Điểm đ vẫn không đăng website. `GET /api/procedures/house` vẫn 404.

## 6. Mở từng tài sản

`asset_go_live(market_id, actor_a, actor_b)` cần hai `market` khác nhau. `pilot_open` đang false thì `PILOT_CLOSED`. `house_enabled` đang false thì `HOUSE_CLOSED`. Thị trường không thuộc sổ, hoặc quote không phải `VND`, thì `QUOTE_NOT_VND`.

### 6.1 Sáu mục sẵn sàng

Cả sáu phải đúng tại thời điểm gọi. Thiếu thì `ASSET_NOT_READY` kèm mã mục, trạng thái thị trường không đổi.

| Mã              | Đủ khi                                                                                                                                                                                                                                                                                  |
| --------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `confirmations` | Dòng `asset_policies` đang hiệu lực của token cơ sở có `confirmations_final` lớn hơn hoặc bằng `confirmations_credit`, và lớn hơn hoặc bằng sàn của họ mạng: Bitcoin 6, EVM 64. `network = sim` chỉ đủ khi hàm chạy trong binary `test-tools`. `network = other` luôn `NETWORK_UNKNOWN` |
| `limits`        | Cùng dòng chính sách có `hot_per_tx`, `hot_daily`, `warm_per_tx`, `warm_daily`, `account_per_tx`, `account_daily` đều lớn hơn 0, và `warm_per_tx` lớn hơn hoặc bằng `hot_per_tx`                                                                                                        |
| `price_band`    | Có `circuit_breakers` đang hiệu lực của đúng thị trường, và một dòng `market_risk` đang hiệu lực ghi `max_slippage_bps` từ 1 đến 10000. Không lấy mặc định 500 của sổ thử nếu chưa có dòng này                                                                                          |
| `recon`         | `recon_tolerance_atoms` của dòng chính sách đã ghi, kể cả giá trị 0                                                                                                                                                                                                                     |
| `surveillance`  | Có `surveillance_parameters` đang hiệu lực của sổ, gồm ngưỡng `house_dominance`                                                                                                                                                                                                         |
| `proving`       | Một `treasury_credit` của đúng token, `book = client`, số lượng lớn hơn 0, và một hàng đối soát sạch của token đó mới hơn khoản này. Với VND: một dòng sao kê `purpose = client` và một dòng `purpose = house`, mỗi dòng ít nhất 1, và hàng đối soát VND mới nhất sạch                  |

`market_risk` chỉ chèn. Dòng hiệu lực là dòng có `effective_at` lớn nhất không vượt quá lúc xét. Hai `market` không cần ký dòng này; một `market` chèn là đủ, vì cửa hai người nằm ở `asset_go_live`.

Họ mạng nằm ở `asset_policies.network`, thêm cột, không suy từ tên ticker. Migration không chèn chính sách `BTC`.

### 6.2 Lần lượt

`asset_go_live` lấy khóa hàng `venue_controls` của sổ.

Nếu tồn tại một `go_live_events` của cùng sổ, khác token cơ sở, và chưa có hàng `reconciliations` sạch của token đó với `created_at` lớn hơn `go_live_events.created_at`, hàm trả `PREVIOUS_ASSET_OPEN`.

Tài sản đầu tiên không có dòng trước nên không vướng cửa này. Hai tài sản được cùng ở `trading` sau khi tài sản trước đã có ít nhất một lần đối soát sạch. Không có trần số tài sản trong code.

Cùng giao dịch khi đủ cửa: chèn `go_live_events`, gọi đúng đường niêm yết của giai đoạn D (`listing_filings` đủ ba cơ quan, công bố `listing` đã `published`), đưa `status` sang `trading`, bật `credits_enabled` của token cơ sở và của `VND` nếu VND đang tắt. Không bật `withdrawals_enabled` nếu đối soát hiện tại bẩn. Tắt rút vẫn là việc của giai đoạn C.

`delisted` không gọi được hàm này. Muốn niêm yết lại là một thị trường mới, một gói báo cáo mới.

### 6.3 Báo cáo trễ chặn lần mở sau

Nếu `pilot_open` đã đúng vào bất kỳ thời điểm nào của một tháng lịch `Asia/Ho_Chi_Minh`, và tại `as_of` đã sang ngày 11 của tháng sau mà chưa có `regulatory_filings.on_time` của tháng đó, thì `asset_go_live` trả `FILING_OVERDUE`. Thị trường đã `trading` không bị đưa vào `halt` vì lỗi này.

Tháng mà `pilot_arm` xảy ra chưa đến hạn, nên tài sản đầu tiên không bị chính hạn của tháng đó chặn.

## 7. Sổ nhà cái

### 7.1 Tài khoản

`house_open(actor_a, actor_b, signing_address)` cần một `legal` và một `market`, khác nhau. `pilot_open` đang false thì `PILOT_CLOSED`. Đã có một tài khoản `kind = house` trên sổ thì `HOUSE_EXISTS`, không tạo tài khoản thứ hai.

Cùng giao dịch:

- Tạo `accounts` với `kind = house`, `signing_address` đưa vào, trạng thái `approved`, `investor_class = domestic`.
- Tạo party `vn_organization`. HMAC số đăng ký theo quy tắc tổ chức của giai đoạn B. Trùng một khách đã mở trên cùng sổ thì `DUPLICATE_IDENTITY` và rollback cả tài khoản.
- Ghi sàng lọc `clear` và đơn nội bộ `channel = internal`. Không có route khách nộp hồ sơ cho tài khoản này.
- `account_match_keys` là HMAC của pháp nhân, để luật chủ sở hữu hưởng lợi của giai đoạn B áp dụng nếu một khách khai trùng chủ.
- `venue_controls.house_enabled = true`.
- `audit_log` action `house_opened`. `detail` có `account_id`, không có số đăng ký.

`signing_address` trùng địa chỉ ký của một nhân sự hoặc của một khách thì trigger giai đoạn D từ chối. `POST /api/session` với địa chỉ này không tạo tài khoản khách mới: địa chỉ đã có tài khoản thì chỉ mở phiên của chính tài khoản nhà cái, và phiên đó vẫn là phiên khách, không phải phiên nhân sự.

Nhà cái không có `close_only`. Không chuyển `kind` sau khi tạo. Đóng sổ nhà cái là `suspended` bằng hai `legal`, khi không còn lệnh mở và không còn `pool_owed` khác không. Hàm trả `HOUSE_BUSY` nếu còn. Suspend không đụng số dư khách.

### 7.2 Mã sổ mới

Migration đầu chỉ thêm giá trị enum. Migration sau mới ghi.

| Mã              | Chiều tăng | Chủ               | Token      | Việc                                            |
| --------------- | ---------- | ----------------- | ---------- | ----------------------------------------------- |
| `house`         | có         | tài khoản nhà cái | Mọi token  | Vốn được đặt lệnh hoặc rút                      |
| `house_locked`  | có         | tài khoản nhà cái | Mọi token  | Đang khóa cho lệnh mở hoặc lệnh rút của nhà cái |
| `house_custody` | nợ         | không chủ         | Khác `VND` | Tài sản nằm ở địa chỉ `book = house`            |
| `bank_house`    | nợ         | không chủ         | Chỉ `VND`  | Tiền nằm ở ngân hàng `purpose = house`          |

`client_available` của tài khoản nhà cái phải luôn bằng không. `house` của một tài khoản `kind = customer` phải luôn bằng không. Cả hai là bất biến ở mục 17.

`balance_projections` không thêm cột. Với tài khoản nhà cái, `available` là số dư sổ `house`, `locked` là số dư sổ `house_locked`. Khách giữ nguyên.

### 7.3 Vốn vào

**VND.** Sao kê đúng tài khoản `purpose = house`, đúng số tiền. Chưa gắn được nội dung thì vẫn vào `suspense` chủ null, giống tiền khách chưa khớp, và không sang `house`.

Khớp được mã tham chiếu do `house_open` cấp một lần, hoặc khớp đúng HMAC tài khoản ngân hàng của chính pháp nhân đã ghi trong đơn nội bộ:

| Nợ           | Có                            | Số lượng        | `business_code` |
| ------------ | ----------------------------- | --------------- | --------------- |
| `bank_house` | `suspense`                    | Số trên sao kê  | `house_seen`    |
| `suspense`   | `house` của tài khoản nhà cái | Đúng số đã treo | `house_credit`  |

Dòng sao kê của `purpose = client` không bao giờ gọi `house_credit`. Hàm trả `POOL_MISMATCH` nếu ai đó trỏ mã này vào tài khoản khách.

**Tài sản mã hóa.** Địa chỉ `book = house` không gắn `account_id` khách. Nạp đủ xác nhận, các nguồn thống nhất:

| Nợ              | Có                            | Số lượng        | `business_code` |
| --------------- | ----------------------------- | --------------- | --------------- |
| `house_custody` | `suspense`                    | Số trên chain   | `house_seen`    |
| `suspense`      | `house` của tài khoản nhà cái | Đúng số đã treo | `house_credit`  |

Địa chỉ nạp khách (`book = client` và có `account_id`) không ghi có vào `house`. Địa chỉ nhà cái không ghi có vào `client_available`.

`house_credit` của token cơ sở mở một `tax_lots` với `original_cost_quote` null, `source = deposit`. Không ghi một giá vốn do bot tự khai.

### 7.4 Khóa cho lệnh và cho rút

Đặt lệnh của tài khoản nhà cái, trong cùng giao dịch với phần còn lại của lát khớp:

| Nợ      | Có             | Số lượng                   | `business_code` |
| ------- | -------------- | -------------------------- | --------------- |
| `house` | `house_locked` | `reserve` theo giai đoạn A | `house_lock`    |

Hủy hoặc phần market không khớp: `house_locked` sang `house`, mã `house_unlock`.

Rút của nhà cái dùng cùng máy trạng thái giai đoạn C, nhưng khóa trên `house` / `house_locked`. Đích rút phải nằm trong `house_beneficiaries`, hai người `legal` và `reconciliation` đã chèn, và không trùng địa chỉ lưu ký `book = client`, không trùng địa chỉ nạp khách. Sai: `HOUSE_TO_CLIENT`, không khóa. Chiều ngược lại, khách rút vào địa chỉ `book = house`: `CLIENT_TO_HOUSE`, không khóa.

Người thụ hưởng của lệnh rút nhà cái là pháp nhân vận hành. Thiếu họ tên pháp nhân, địa chỉ và địa chỉ ví trên ngưỡng thì không phát, đúng giai đoạn C.

### 7.5 Lát khớp

Số `pay`, `release`, phí và thuế giữ công thức giai đoạn A và B. Chỉ đổi mã sổ của phía có `kind = house`: chỗ lẽ ra ghi `client_available` thì ghi `house`, chỗ lẽ ra ghi `client_locked` thì ghi `house_locked`. Phí vẫn sang `fee`. Thuế của người bán là cá nhân hoặc tổ chức nước ngoài vẫn sang `tax`. Người bán là nhà cái thì không sang `tax`, ghi lô giá vốn.

Một giao dịch sổ cái không được vừa nợ một sổ `client_available` hoặc `client_locked` của khách A, vừa có `house` của nhà cái, trừ khi `tx_id` đó gắn với đúng một hàng `trades` mà một trong hai bên là nhà cái và bên kia là A. Trigger hoãn kiểm tra điều này. Vi phạm thì rollback, mã `POOL_MISMATCH`. Không có hàm “chuyển vốn” giữa hai phía ngoài lát khớp và ngoài quét mục 10.

Ví dụ một lát, `pay = 10000`, `seller_fee = 10`, thuế người bán cá nhân `tax = 10`, `fill_size = 5`, `buyer_fee = 1`. Nhà cái mua:

- Nhà cái trả 10000 VND từ `house_locked`.
- Khách nhận 9980 VND vào `client_available`. Phí 10 và thuế 10 nằm ở sổ `fee` và `tax`, tiền vẫn ở ngân hàng `house` cho đến lần quét.
- Nhà cái nhận 4 đơn vị cơ sở vào `house`. 1 đơn vị phí người mua nằm ở sổ `fee`, vẫn nằm trên ví khách cho đến lần quét cơ sở.

Nhà cái bán thì thuế bằng 0. Khách trả 10000 VND. Nhà cái nhận 9990 VND vào `house`. Phí 10 nằm ở ngân hàng `client`.

### 7.6 Hạn mức

`house_limits` chỉ chèn. Dòng hiệu lực theo `(venue_id, token_ticker)` là dòng `effective_at` mới nhất không vượt quá lúc xét. Hai người, một `market` và một `reconciliation`. Thiếu dòng của đúng token thì lệnh nhà cái trên token đó bị `HOUSE_LIMIT`, không ghi `received`.

| Cột                 | Việc                                                                                                                  |
| ------------------- | --------------------------------------------------------------------------------------------------------------------- |
| `orders_per_second` | Trần số lệnh đặt đã nhận trong một giây đồng hồ của tiến trình. Vượt thì HTTP 429, mã `HOUSE_LIMIT`, trước `received` |
| `max_atoms`         | Trần `house + house_locked` của token sau khi khóa lệnh mới. Vượt thì `HOUSE_LIMIT`, không khóa                       |

Trần kiểm trong giao dịch sổ cái, sau `SELECT FOR UPDATE` hàng projection của tài khoản nhà cái. Hủy không bị trần tốc độ này chặn: hủy nhà cái vẫn đi trước đặt mới của chính tài khoản đó, đúng giai đoạn A, và không vượt lên trước lệnh của khách khác.

Khách không đọc được `house_limits`. Cổng vận hành đọc được.

## 8. Bot

### 8.1 Những bot hiện có

`apps/bots/src/main.rs` hôm nay khởi động `OrderbookMirrorBot`, `TradeMirrorBot`, `LmsrMarketMakerBot` và `SyntheticTraderBot` từ `apps/bots/config.toml`, với `user_address` tự khai.

Trước khi mở socket tới sàn hoặc tới Hyperliquid, tiến trình đọc `VENUE_ID` và `GET /api/venue`. Một trong hai là `vn`, hoặc hai bên khác nhau: thoát mã khác 0, `MIRROR_FORBIDDEN` hoặc `VENUE_MISMATCH`, không đặt lệnh. Cả bốn bot trên đều bị cửa này chặn khi mục cấu hình của chúng `enabled = true`. Muốn chạy chúng thì `VENUE_ID=internal` và tiến trình sàn cũng là sổ `internal`.

Bot LMSR giữ `f64` trong file hiện tại cho sổ thử. Không đưa kiểu đó sang module nhà cái. Không “sửa cho chạy được trên VND” bằng cách làm tròn lúc gửi.

`config.toml` của bot không có khóa `ops_token`, `ops_url`, `database_url`. Có khóa lạ thuộc nhóm đó thì tiến trình thoát `CONFIG_FORBIDDEN` trước khi đọc tiếp. Đây là chặn trong code, không phải một lời dặn vận hành.

### 8.2 Bot nhà cái

Module mới `apps/bots/src/house/quoter.rs`, mục cấu hình `house` trong `config.toml`. Tiến trình chỉ chạy module này khi `VENUE_ID=vn`, `GET /api/venue` trả `pilot_open = true` và `house_enabled = true`, và thị trường cấu hình có quote `VND`. Sai: thoát `HOUSE_CLOSED` hoặc `QUOTE_NOT_VND`.

Khóa ký nằm ở đường dẫn `signing_key_path`. Đường dẫn nằm trong worktree của repo thì thoát `KEY_IN_TREE`, không đọc file. File không commit. Tiến trình không in khóa.

Bot đặt và hủy bằng cùng `POST /api/trade` như một khách ký API. Không có header riêng, không có route `/api/house`. Máy chủ thấy `accounts.kind = house` thì gán `source = house_bot`. Body gửi `source` vẫn bị bỏ. Kèm Bearer phiên của một khách khác: `HOUSE_SESSION`, không ghi `received`.

Cách đặt, toàn số nguyên:

- Đọc lệnh công khai và giao dịch công khai của đúng một `market_id`. Không đăng ký kênh riêng của tài khoản khác.
- Chưa có giao dịch nào trên thị trường thì không đặt. Không lấy giá từ nguồn khác để lấp chỗ trống.
- Giá mua = `floor(last * (10000 - spread_bps) / 10000)`, giá bán = `ceil(last * (10000 + spread_bps) / 10000)`, rồi làm tròn về tick. `spread_bps` từ 1 đến 10000 trong cấu hình.
- Nếu giá mua không còn thấp hơn giá bán tốt nhất đang nằm trên sổ thì bỏ phía mua ở vòng đó. Chiều bán làm tương tự. Không ăn thanh khoản chỉ để giữ spread.
- Khối lượng mỗi lệnh là `size_atoms` trong cấu hình, và vẫn chịu `max_atoms`.
- Vòng sau hủy các lệnh còn mở của chính nó rồi đặt lại. Hủy đi trước đặt, vì cùng tài khoản.
- `house_enabled` tắt, thị trường không còn `trading`, hoặc sàn trả `HOUSE_LIMIT`: dừng đặt, giữ hủy. Không giảm spread và không tăng khối lượng để “chữa”.

`spread_bps` và `size_atoms` không phải hạn mức rủi ro. Hạn mức rủi ro là `house_limits`. Bot cấu hình rộng hơn hạn mức thì lệnh bị từ chối, đúng mục 7.6.

## 9. Đối soát ngày

### 9.1 `pool_owed`

Mỗi lát khớp có đúng một bên là nhà cái cộng một số vào `pool_positions` của từng token, trong cùng giao dịch. Hai khách với nhau, hoặc một lệnh không khớp, thì cộng không.

Gọi `quote_credit_house` là VND ghi có vào `house` và `house_locked` trong giao dịch của lát, `quote_debit_house` là VND ghi nợ hai sổ đó. `base_credit_house` và `base_debit_house` làm tương tự với token cơ sở.

```text
quote_delta = quote_credit_house - quote_debit_house
              + (seller_fee + tax nếu người mua là nhà cái, ngược lại 0)

base_delta  = base_credit_house - base_debit_house
              + (buyer_fee nếu người bán là nhà cái, ngược lại 0)
```

`pool_owed` của token cộng `delta`. Dương nghĩa là quỹ khách đang giữ token thuộc sổ nhà cái. Âm nghĩa là quỹ nhà cái đang giữ token thuộc khách, phí hoặc thuế.

Với ví dụ mục 7.5, nhà cái mua: `quote_delta = -9980`, `base_delta = 4`.

Quét đã chốt trừ đúng số đã chuyển theo chiều của nó. Bất biến: `pool_owed` bằng tổng delta các lát trừ tổng các `book_settle` và `house_settle` đã `posted`. Lệch thì `daily_close` bẩn, lý do `pool_mismatch`.

### 9.2 Công thức hai phía

Sổ khách, đã có từ giai đoạn C, cộng thêm `pool_owed`. `pool_owed` dương làm claim khách giảm so với công thức cũ, vì một phần tài sản trên ví khách là của nhà cái.

```text
client_claim_gap(token) =
    net_credit(client_available + client_locked + suspense + withdrawal_broadcast)
    - net_debit(client_custody hoặc bank_client)
    + pool_owed(token)
```

Với VND thì dùng `bank_client` và không cộng `withdrawal_broadcast` của chain. Với token chain thì dùng `client_custody`. `suspense` của khoản nhà cái không nằm trong tổng khách.

```text
house_claim_gap(token) =
    net_credit(house + house_locked + suspense của tài khoản nhà cái)
    - net_debit(house_custody hoặc bank_house)
    - pool_owed(token)
```

`chain_gap` của khách chỉ đếm địa chỉ `book = client`. `chain_gap` của nhà cái chỉ đếm `book = house`. Mỗi phía một hàng `reconciliations`, thêm cột `book`.

`claim_gap > 0` sau công thức này là bẩn, không dung sai. Âm do phí hoặc thuế chưa quét thì chưa bẩn, đúng giai đoạn C. `chain_gap` và `bank_gap` dùng `recon_tolerance_atoms` như giai đoạn C.

Bẩn phía khách ngắt rút và ghi có của khách, không ngắt đặt lệnh nhà cái. Bẩn phía nhà cái tắt `house_enabled` về mặt đặt lệnh mới: hàm đặt trả `HOUSE_HALTED`, lệnh khách vẫn đặt được. Cờ `venue_controls.house_enabled` không tự tắt, để vốn còn đọc được; một cột `house_trading_halted` trên `venue_controls` bật trong cùng giao dịch với hàng đối soát bẩn. Gỡ bằng `house_halt_clear`, hai `reconciliation`, chỉ khi hàng đối soát nhà cái mới nhất sạch và mới hơn lần ngắt. Một người không tự kết luận sạch rồi tự mở.

### 9.3 Quét giữa hai quỹ

`pool_sweep(token, amount, direction, actor_a, actor_b)` với `direction` là `to_house` hoặc `to_client`. Hai `reconciliation`. `amount` là số nguyên lớn hơn 0.

`to_house` chỉ được khi `pool_owed >= amount`. `to_client` chỉ được khi `pool_owed <= -amount`. Vượt: `POOL_EXCEEDS`, không tạo yêu cầu. Phần đang `in_flight` của cùng token bị trừ trước khi so sánh, để hai lần quét không chuyển quá số đang nợ.

**VND.** Yêu cầu nằm `awaiting_bank` cho đến khi có hai dòng sao kê cùng `reference`: một dòng âm và một dòng dương đúng `amount`, đứng ở hai tài khoản `client` và `house` theo đúng chiều. Khi đủ:

| Chiều       | Nợ            | Có            | `business_code` |
| ----------- | ------------- | ------------- | --------------- |
| `to_house`  | `bank_house`  | `bank_client` | `house_settle`  |
| `to_client` | `bank_client` | `bank_house`  | `house_settle`  |

Rồi `pool_owed` trừ `amount` nếu `to_house`, cộng `amount` nếu `to_client`. `client_available` và `house` không có trong bút toán này. Gọi lại khi đã `posted` trả cùng `tx_id`.

**Token chain.** Tạo một chuyển nội bộ giữa một địa chỉ `book = client` và một địa chỉ `book = house`, cùng máy ký của giai đoạn C, cùng hạn mức nóng hoặc ấm. Khi đủ `confirmations_final`, cùng giao dịch với lần đối soát đó:

| Chiều       | Nợ               | Có               | `business_code` |
| ----------- | ---------------- | ---------------- | --------------- |
| `to_house`  | `house_custody`  | `client_custody` | `book_settle`   |
| `to_client` | `client_custody` | `house_custody`  | `book_settle`   |

Trước xác nhận chốt, số trên chain có thể đã đổi trong khi sổ chưa đổi. Lần đối soát giờ đó được phép bẩn và được phép ngắt rút. Không nới dung sai để che cửa sổ này. `PILOT-DAY` dùng một lần `sim_observe` chốt ngay, nên hàng đóng ngày phải sạch.

Chưa có hai dòng sao kê, hoặc chưa đủ xác nhận, thì không có hàm để nhân sự tự ghi `posted`.

### 9.4 Phí và thuế theo quỹ của người mua

`sweep_request` thêm `pool`, giá trị `client` hoặc `house`, mặc định `client` để lời gọi giai đoạn D không đổi.

Phí VND và thuế VND của một lát nằm ở ngân hàng của người mua, vì người mua là bên trả `pay`.

```text
unswept_fee(pool) = phí VND của các lát có người mua thuộc pool
                    - net đã quét kind = fee, cùng pool
unswept_tax(pool) = thuế VND của các lát có người mua thuộc pool
                    - net đã quét kind = tax, cùng pool
```

`SWP-D` là người mua khách, `pool = client`, số giữ nguyên. Lát nhà cái đứng phía mua mà quét `pool = client` quá phần phí của người mua khách thì `SWEEP_EXCEEDS`. Quét `pool = house` đọc hai dòng sao kê ở `house` và `fee_tax`.

| Nợ             | Có            | Pool     |
| -------------- | ------------- | -------- |
| `bank_fee_tax` | `bank_client` | `client` |
| `bank_fee_tax` | `bank_house`  | `house`  |

Phí thu bằng tài sản cơ sở vẫn nằm trong ví, không qua lệnh quét VND này.

### 9.5 Đóng ngày

`daily_close(book_date)` với `book_date` là một ngày lịch `Asia/Ho_Chi_Minh`. Hàm đọc sổ và chèn một hàng `daily_closes` cho VND, cho từng token có `asset_policies`, và cho cả hai `book` nếu `house_enabled`. Chạy lại cùng ngày khi các gap không đổi thì không chèn. Gap đổi thì chèn phiên bản mới.

Hàng sạch khi đồng thời: `chain_gap` và `bank_gap` trong dung sai, `claim_gap <= 0`, `pool_owed` khớp công thức mục 9.1, không có `shortfall` khác không. `pool_owed` khác không không làm bẩn.

Ngày thiếu một hàng, hoặc hàng mới nhất bẩn, thì chưa đạt cổng đóng của giai đoạn. Metric `daily_close_clean{book_date}` bằng 1 chỉ khi mọi hàng mới nhất của ngày đó sạch.

Đối soát giờ của giai đoạn C vẫn chạy. Đóng ngày không thay việc ngắt rút khi lệch giữa giờ.

## 10. Báo cáo tháng đã gửi

`regulatory_report_build` giữ mọi khóa giai đoạn D. Thêm:

- `house.enabled`, số lát có một bên là nhà cái, tổng `quote_amount` của các lát đó, tổng phí nhà cái đã trả theo token, tổng phí khách đã trả trên các lát đó, `pool_owed` cuối kỳ theo token, tồn `house` và `house_locked` cuối kỳ theo token. Không có `account_id` khách, không có tên, không có số giấy tờ.
- `filings`: các dòng `regulatory_filings` của đúng tháng, có thể rỗng lúc vừa build.
- `daily_closes`: số ngày trong tháng và số ngày mà hàng mới nhất sạch.

`issuance` vẫn là mảng rỗng.

`filing_record(month, report_id, mof_ref, mps_ref, sbv_ref, actor_a, actor_b, as_of)` cần một `legal` và một `compliance`. `report_id` phải là bản `regulatory_reports` mới nhất của tháng. Hash ghi vào dòng filing bằng hash của bản đó. Không phải bản mới nhất: `FILING_STALE`, không chèn. Thiếu một ref hoặc ref ngắn hơn 4 ký tự: `FILING_INCOMPLETE`.

`on_time` đúng khi `as_of` còn trước 00:00 ngày 11 của tháng sau, lịch `Asia/Ho_Chi_Minh`. Ghi sau mốc vẫn chèn, `on_time = false`. Không có route gửi thư. Ba ref là số văn bản pháp chế đã gửi ở ngoài hệ thống.

Đến ngày 11 mà tháng đã mở thí điểm chưa có bản `on_time`, tiến trình ghi một sự cố `S3`, `customer_impact = false`, `drill = false`, lý do `filing_overdue`, nếu chưa có sự cố mở cùng lý do. Sự cố này không đòi công bố. Metric `regulatory_filing_overdue` bằng 1. `asset_go_live` trả `FILING_OVERDUE` cho đến khi có bản `on_time`.

## 11. Diễn tập và công bố

`incidents.drill` mặc định false. `disclosures` thêm `drill`, phải trùng cờ của sự cố khi `kind = incident`. Lệch thì check từ chối.

`incident_open` với `drill = true` chỉ nhận mức `S2` hoặc `S3`, một thị trường, và thị trường đó đang `halt`. Còn lệnh `pending` hoặc `partially_filled` của một tài khoản `kind = customer` trên thị trường đó: `DRILL_UNSAFE`, không chèn sự cố. Diễn tập không gọi `book_halt`. Người trực muốn ngắt cả sổ thì mở sự cố thật, `drill = false`, bằng đúng hàm giai đoạn D.

Cửa 24 giờ của giai đoạn D áp dụng cho diễn tập có `customer_impact = true` y như sự cố thật. `published_at` so với `opened_at` của hàng sự cố, không so với đồng hồ của người gọi. Bản công bố diễn tập có tiêu đề bắt đầu bằng `Diễn tập:`. Hàm từ chối nếu thiếu tiền tố, mã `DRILL_LABEL`.

`GET /api/disclosures` trả thêm `drill`. Trang khách xếp bản `drill = true` dưới mục diễn tập, không xếp chung với sự cố đang ảnh hưởng khách.

`DRILL-HOT` trên chain giả, trước `pilot_arm` của test:

1. Ngắt ký nóng của một tài sản thử.
2. Ghi địa chỉ nóng cũ `retired`, hết quyền trong `signer`.
3. Thêm địa chỉ nóng mới, đối soát sạch.
4. `drill_record` hai người, một `engineering` và một `reconciliation`, kind `hot_wallet`, `outcome = passed`.

Buổi diễn tập này là điều kiện mục 5.1, không phải cổng đóng ở cuối ngày. Cổng đóng ở cuối ngày là `DRILL-1`: công bố diễn tập trong 24 giờ trên thị trường đã mở.

Sự cố thật không được ghi `drill = true` để khỏi công bố trên mục sự cố. Hai người `legal` mới ghi được `drill = true`. Một `market` đơn lẻ mở sự cố thì cờ này false.

## 12. Giám sát nhà cái

Thêm mẫu `house_dominance`, chỉ chạy khi `house_enabled`. Trong cửa sổ `window_seconds` của dòng tham số đang hiệu lực, nếu phần `quote_amount` của các lát có một bên là nhà cái, nhân 10000, chia cho tổng `quote_amount` của thị trường, lớn hơn hoặc bằng `house_share_bps`, thì chèn một cảnh báo. Mẫu không đổi trạng thái tài khoản, không khóa số dư, không tắt nhà cái.

Dòng tham số mở đầu trong test: `house_share_bps = 10000`, `window_seconds = 3600`. Một lát duy nhất giữa nhà cái và khách đạt ngưỡng và tạo đúng một cảnh báo. Lặp vòng quét không thêm hàng, cùng cách sáu mẫu giai đoạn D. Tuân thủ đổi ngưỡng bằng dòng mới.

Báo cáo tháng đếm mẫu này như các mẫu khác. Khách không nhận tên mẫu.

Xung đột lợi ích của chính lát khớp là nội dung khóa `house` trong báo cáo tháng, không phải một bảng thứ hai. Pháp chế đọc số đó cùng gói đã `filing_record`.

## 13. Schema

Một file migration thêm giá trị enum. File sau mới ghi giá trị đó.

```sql
ALTER TYPE ledger_account ADD VALUE 'house';
ALTER TYPE ledger_account ADD VALUE 'house_locked';
ALTER TYPE ledger_account ADD VALUE 'house_custody';
ALTER TYPE ledger_account ADD VALUE 'bank_house';
```

Constraint `NOT house_enabled` tạo ở giai đoạn D không có tên cố định. Migration tìm trong `pg_constraint` của bảng `venue_controls` đúng biểu thức `NOT house_enabled` và xóa constraint đó. Không xóa constraint `NOT issuance_enabled`.

```sql
CREATE TYPE account_kind AS ENUM ('customer', 'house');
CREATE TYPE custody_book AS ENUM ('client', 'house');
CREATE TYPE asset_network AS ENUM ('sim', 'bitcoin', 'evm', 'other');

ALTER TABLE accounts
    ADD COLUMN kind account_kind NOT NULL DEFAULT 'customer';

CREATE UNIQUE INDEX accounts_one_house
    ON accounts (venue_id) WHERE kind = 'house';

ALTER TABLE custody_addresses
    ADD COLUMN book custody_book NOT NULL DEFAULT 'client';

ALTER TABLE asset_policies
    ADD COLUMN network asset_network NOT NULL DEFAULT 'sim';

ALTER TABLE venue_controls
    ADD COLUMN pilot_open BOOLEAN NOT NULL DEFAULT FALSE,
    ADD COLUMN pilot_opened_at TIMESTAMPTZ,
    ADD COLUMN house_trading_halted BOOLEAN NOT NULL DEFAULT FALSE;

ALTER TABLE reconciliations
    ADD COLUMN book custody_book NOT NULL DEFAULT 'client';

ALTER TABLE incidents
    ADD COLUMN drill BOOLEAN NOT NULL DEFAULT FALSE;

ALTER TABLE disclosures
    ADD COLUMN drill BOOLEAN NOT NULL DEFAULT FALSE;

ALTER TABLE sweep_requests
    ADD COLUMN pool TEXT NOT NULL DEFAULT 'client'
        CHECK (pool IN ('client', 'house'));

CREATE TABLE operating_authorizations (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    license_ref TEXT NOT NULL,
    license_granted_on DATE NOT NULL,
    assessment_ref TEXT NOT NULL,
    pentest_ref TEXT NOT NULL,
    log_sink_ref TEXT NOT NULL,
    network_ref TEXT NOT NULL,
    cold_key_ref TEXT NOT NULL,
    bank_attestation_ref TEXT NOT NULL,
    test_fixture BOOLEAN NOT NULL DEFAULT FALSE,
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID NOT NULL REFERENCES staff_members (id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (actor_a <> actor_b),
    CHECK (char_length(license_ref) BETWEEN 4 AND 128),
    CHECK (char_length(assessment_ref) BETWEEN 4 AND 128),
    CHECK (char_length(pentest_ref) BETWEEN 4 AND 128),
    CHECK (char_length(log_sink_ref) BETWEEN 4 AND 128),
    CHECK (char_length(network_ref) BETWEEN 4 AND 128),
    CHECK (char_length(cold_key_ref) BETWEEN 4 AND 128),
    CHECK (char_length(bank_attestation_ref) BETWEEN 4 AND 128)
);

CREATE TABLE drill_runs (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    kind TEXT NOT NULL CHECK (kind IN ('restore', 'hot_wallet', 'disclosure')),
    outcome TEXT NOT NULL CHECK (outcome IN ('passed', 'failed')),
    rpo_seconds INT,
    read_door_seconds INT,
    retired_address TEXT,
    replacement_address TEXT,
    test_fixture BOOLEAN NOT NULL DEFAULT FALSE,
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID NOT NULL REFERENCES staff_members (id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (actor_a <> actor_b),
    CHECK (kind <> 'restore' OR (rpo_seconds IS NOT NULL AND read_door_seconds IS NOT NULL)),
    CHECK (kind <> 'hot_wallet' OR (retired_address IS NOT NULL AND replacement_address IS NOT NULL AND retired_address <> replacement_address))
);

CREATE TABLE market_risk (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    market_id TEXT NOT NULL REFERENCES markets (id),
    max_slippage_bps INT NOT NULL CHECK (max_slippage_bps BETWEEN 1 AND 10000),
    effective_at TIMESTAMPTZ NOT NULL,
    created_by UUID NOT NULL REFERENCES staff_members (id),
    UNIQUE (market_id, effective_at)
);

CREATE TABLE go_live_events (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    market_id TEXT NOT NULL REFERENCES markets (id),
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID NOT NULL REFERENCES staff_members (id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (actor_a <> actor_b)
);

CREATE TABLE house_limits (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    orders_per_second INT NOT NULL CHECK (orders_per_second > 0),
    max_atoms NUMERIC(39, 0) NOT NULL CHECK (max_atoms > 0),
    effective_at TIMESTAMPTZ NOT NULL,
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID NOT NULL REFERENCES staff_members (id),
    CHECK (actor_a <> actor_b)
);

CREATE TABLE house_beneficiaries (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    address TEXT NOT NULL,
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID NOT NULL REFERENCES staff_members (id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (venue_id, address),
    CHECK (actor_a <> actor_b)
);

CREATE TABLE pool_positions (
    venue_id TEXT NOT NULL REFERENCES venues (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    owed_to_house NUMERIC(39, 0) NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (venue_id, token_ticker)
);

CREATE TABLE pool_transfers (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    amount NUMERIC(39, 0) NOT NULL CHECK (amount > 0),
    direction TEXT NOT NULL CHECK (direction IN ('to_house', 'to_client')),
    status TEXT NOT NULL CHECK (status IN ('awaiting_bank', 'in_flight', 'posted')),
    reference TEXT NOT NULL UNIQUE,
    tx_id UUID,
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID NOT NULL REFERENCES staff_members (id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (actor_a <> actor_b)
);

CREATE TABLE daily_closes (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    book_date DATE NOT NULL,
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    book custody_book NOT NULL,
    clean BOOLEAN NOT NULL,
    reason TEXT,
    content_sha256 BYTEA NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE regulatory_filings (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    month TEXT NOT NULL,
    report_id UUID NOT NULL REFERENCES regulatory_reports (id),
    content_sha256 BYTEA NOT NULL,
    mof_ref TEXT NOT NULL,
    mps_ref TEXT NOT NULL,
    sbv_ref TEXT NOT NULL,
    as_of TIMESTAMPTZ NOT NULL,
    on_time BOOLEAN NOT NULL,
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID NOT NULL REFERENCES staff_members (id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (actor_a <> actor_b),
    CHECK (char_length(mof_ref) >= 4),
    CHECK (char_length(mps_ref) >= 4),
    CHECK (char_length(sbv_ref) >= 4)
);
```

`surveillance_parameters` nhận thêm `house_share_bps` và dùng lại `window_seconds` đã có. Nếu cửa sổ sáu mẫu giai đoạn D là từng cột riêng thì thêm cặp cột cho mẫu này, không tái dùng ngưỡng của mẫu khác.

Role ứng dụng không `UPDATE` và không `DELETE` trên các bảng chỉ chèn của mục này: `operating_authorizations`, `drill_runs`, `market_risk`, `go_live_events`, `house_limits`, `house_beneficiaries`, `daily_closes`, `regulatory_filings`, `pool_transfers`. `pool_positions` chỉ hàm sổ cái được sửa.

Check chủ trên `ledger_entries` nới thêm: `house` và `house_locked` bắt buộc có `owner_account_id`; `house_custody` và `bank_house` bắt buộc không có chủ. Các mã giai đoạn trước giữ nguyên ràng buộc của chúng.

## 14. HTTP

### 14.1 Cổng công khai

| Việc         | Đường                                                                                                                                  |
| ------------ | -------------------------------------------------------------------------------------------------------------------------------------- |
| Sổ đang chạy | `GET /api/venue` không cần đăng nhập. Trả `venue_id`, `pilot_open`, `house_enabled`. Không trả ref, không trả số dư, không trả hạn mức |
| Công bố      | `GET /api/disclosures` thêm trường `drill`                                                                                             |

Đặt lệnh, nạp, rút giữ đường giai đoạn A và C. Mã mới trên các đường đó: `HOUSE_LIMIT`, `HOUSE_SESSION`, `HOUSE_HALTED`, `HOUSE_TO_CLIENT`, `CLIENT_TO_HOUSE`, `PILOT_CLOSED` khi tài khoản nhà cái đặt trong lúc chưa `pilot_open`.

Khách thường không nhận `PILOT_CLOSED`. Thị trường của họ hoặc chưa `trading`, hoặc đã qua `asset_go_live`.

### 14.2 Cổng vận hành

Tất cả cần Bearer nhân sự đúng sổ. Thân không nhận `venue_id`.

| Việc                | Đường                                   |
| ------------------- | --------------------------------------- |
| Ghi tham chiếu      | `POST /ops/pilot/authorization`         |
| Ghi diễn tập        | `POST /ops/pilot/drills`                |
| Mở thí điểm         | `POST /ops/pilot/arm`                   |
| Mở một tài sản      | `POST /ops/markets/{id}/go-live`        |
| Mở nhà cái          | `POST /ops/house/open`                  |
| Hạn mức             | `POST /ops/house/limits`                |
| Đích rút nhà cái    | `POST /ops/house/beneficiaries`         |
| Gỡ ngắt nhà cái     | `POST /ops/house/halt-clear`            |
| Quét hai quỹ        | `POST /ops/pool/sweeps`                 |
| Đóng ngày           | `POST /ops/recon/daily-close`           |
| Ghi đã gửi báo cáo  | `POST /ops/reports/filings`             |
| Mở diễn tập công bố | `POST /ops/incidents` nhận thêm `drill` |

`POST /ops/reports/monthly` giữ giai đoạn D, chỉ build file. Không gửi.

Mã lỗi của các hàm ở trên trả HTTP 409 khi trạng thái không cho làm, HTTP 403 khi sai vai trò hoặc `SELF_APPROVAL`, HTTP 400 khi thiếu trường. Không trả 200 kèm cờ `ok: false`.

## 15. Frontend và vận hành

`apps/ops` thêm các màn đọc đúng route mục 14.2: trạng thái cổng thí điểm và mã đang thiếu, hàng mở tài sản, hạn mức nhà cái, `pool_owed` theo token, đóng ngày, filing, nút mở diễn tập. Màn thí điểm không có ô nhập số dư.

`apps/frontend` chỉ sửa trang công bố để tách mục diễn tập khi `drill = true`. Không thêm biểu đồ nhà cái, không thêm số tồn kho.

`GET /metrics` thêm `daily_close_clean`, `regulatory_filing_overdue`, `house_trading_halted`, `pool_owed` theo token. `pool_owed` là gauge nội bộ, cùng địa chỉ metric giai đoạn A, không gắn ra router công khai. Không nhãn tài khoản.

## 16. Bot trong kiểm thử

`MIRROR-1` nằm ở `apps/bots`. Các test tiền nằm ở `apps/backend/tests/`.

Bot nhà cái trong `PILOT-DAY` không bắt buộc phải chạy vòng lặp của tiến trình. Một lệnh ký bằng khóa của tài khoản nhà cái, qua cùng handler `POST /api/trade`, là đủ để chứng minh cổng. Một test `QUOTE-1` gọi riêng hàm tính giá của `quoter.rs`: last bằng 1_000_000, `spread_bps = 100`, tick bằng 1, thì giá mua bằng 990_000 và giá bán bằng 1_010_000, và hàm không nhận một giá ngoài trừ `last` và sổ lệnh công khai.

## 17. Kiểm thử phải có

**PILOT-DAY.** Đúng tám bước ở mục 1. Cuối bước: `opening` không tăng; `client_available` của tài khoản nhà cái bằng 0; `house` của khách bằng 0; một lát khớp làm thuế của khách đúng một dòng; nhà cái có một lô giá vốn và không có `tax_withholdings`; `daily_close` sạch; filing `on_time`; công bố diễn tập có tiền tố `Diễn tập:`.

**GATE-1.** Bỏ `assessment_ref` thì `pilot_arm` trả `PILOT_BLOCKED` và không halt thị trường đang dùng cho test này. Dòng `test_fixture = true` trên binary không feature không được tính. `pilot_arm` đủ bộ thì một thị trường `trading` sẵn có chuyển `halt`.

**ASSET-1.** Đủ sáu mục, tài sản thứ nhất sang `trading` và `credits_enabled` bật. Gọi tiếp tài sản thứ hai trước khi có đối soát sạch của tài sản thứ nhất: `PREVIOUS_ASSET_OPEN`. `network = bitcoin` với `confirmations_final = 5` thì `ASSET_NOT_READY`. Trên binary không feature, `network = sim` thì `SIM_ASSET`.

**HOUSE-1.** Khách đặt trước, nhà cái đặt sau, cùng mức giá có thể khớp. `engine_events` của khách có seq nhỏ hơn nếu khách vào hàng trước. `source` của lệnh nhà cái là `house_bot` dù body gửi `ui`. Body của khách gửi `house_bot` thì cột ghi vẫn là `ui` hoặc `api`. Vượt `max_atoms` thì projection không đổi. Hai lệnh nhà cái trong cùng một giây khi `orders_per_second = 1`: lệnh thứ hai HTTP 429 và không có hàng `received`.

**HOUSE-ISO.** Bearer nhà cái gọi `GET /ops/withdrawals` nhận 401. `GET /api/withdrawals` của nhà cái không chứa lệnh rút của khách. Bearer khách gọi `POST /ops/house/open` nhận 401.

**POOL-1.** Dùng số mục 7.5, nhà cái mua. `pool_owed` VND bằng -9980, cơ sở bằng 4. `client_claim_gap` của cả hai token không dương. `house_claim_gap` không dương. Quét VND 9980 về phía khách khi đã có đủ sao kê: `pool_owed` VND về 0, `client_available` của người bán không đổi ở bước quét. Quét 9981 trả `POOL_EXCEEDS`.

**SWP-E.** Phí 10 VND của lát nhà cái đứng phía mua không làm tăng phần `unswept_fee(client)`. `SWP-D` vẫn quét được 100 từ ngân hàng khách.

**FILE-1.** Filing trỏ vào bản báo cáo không phải bản mới nhất: `FILING_STALE`. Đủ ba ref, `as_of` là 23:00 ngày 10 theo `Asia/Ho_Chi_Minh`: `on_time = true`. `as_of` là 00:30 ngày 11: dòng vẫn có, `on_time = false`, và `asset_go_live` sau đó trả `FILING_OVERDUE` nếu tháng đó đã `pilot_open`.

**DRILL-1.** Còn một lệnh khách `pending`: `DRILL_UNSAFE`, bảng `incidents` không thêm hàng. Hết lệnh khách, công bố trong hạn, người đã mở diễn tập không tự `book_resume` được nếu luật hai người của giai đoạn D đòi người khác. Công bố ghi `published_at` sau `opened_at + 24 hours`: `DISCLOSURE_LATE`. `GET /api/disclosures` của bản diễn tập có `drill = true`.

**MIRROR-1.** `VENUE_ID=vn` và `orderbook_mirror.enabled = true` thì process bot thoát trước kết nối, kể cả khi `EXCHANGE_URL` trỏ vào một cổng đóng. `VENUE_ID=internal` và sàn trả `vn`: `VENUE_MISMATCH`. Mục `house` trỏ `signing_key_path` vào file trong worktree: `KEY_IN_TREE`.

**QUOTE-1.** Đúng số ở mục 16. Sổ lệnh công khai có giá bán tốt nhất bằng giá mua vừa tính thì phía mua không được gửi.

`scripts/postgres/ledger_invariants.sql` thêm các kiểm tra, kết quả rỗng là đạt:

1. Tài khoản `kind = house` có số dư `client_available` hoặc `client_locked` khác không.
2. Tài khoản `kind = customer` có số dư `house` hoặc `house_locked` khác không.
3. `pool_positions.owed_to_house` lệch tổng delta lát khớp trừ các `pool_transfers` đã `posted`.
4. Một `tx_id` có cả sổ khách của người không đứng trong hàng `trades` của tx đó và sổ `house`.
5. Trên sổ `vn` sau `pilot_open`, một thị trường `trading` không có `go_live_events`.
6. `house_enabled` đúng trong khi không có đúng một tài khoản `kind = house`.

`just drill-restore` chạy thêm các kiểm tra này. `DAY-1` không cần `pilot_open`.

## 18. Thứ tự làm

1. Enum sổ, `accounts.kind`, `custody_addresses.book`, gỡ đúng check `house_enabled`, giữ check phát hành. Chưa có hàm bật cờ. Bất biến 1 và 2 đã chạy trên dữ liệu cũ và ra rỗng.
2. `authorization_record`, `drill_runs`, `pilot_arm`. Test `GATE-1`. `DAY-1` chưa gọi các hàm này.
3. `house_open`, nạp VND và nạp chain vào sổ `house`, khóa lệnh. Test phần projection của `HOUSE-1` trước khi cần bot.
4. Lát khớp hai mã sổ và `pool_owed`. Test `POOL-1`, `SWP-E`. Chạy lại `SWP-D`.
5. `asset_go_live` và sáu mục sẵn sàng. Test `ASSET-1`.
6. Hạn mức, gán `source`, chặn bot phản chiếu, hàm giá của quoter. Test `HOUSE-1`, `HOUSE-ISO`, `MIRROR-1`, `QUOTE-1`.
7. `daily_close`, khóa `house` trên báo cáo, `filing_record`, diễn tập. Test `FILE-1`, `DRILL-1`, rồi `PILOT-DAY`.
8. Màn `apps/ops`, mục diễn tập trên web khách, `just types`.

Bước 4 giả định bước 3 đã có một tài khoản nhà cái có số dư. Không ghi `house_credit` từ faucet. Bước 7 giả định `DAY-1` vẫn xanh trước khi nối `PILOT-DAY` vào cùng job.

## 19. Việc cố ý chưa chốt

- Số văn bản giấy phép và thư ngân hàng. Cột nhận chuỗi pháp chế đưa vào. Repo không có giá trị thật để test dùng ngoài tiền tố `fixture:`.
- Nhà cái có được miễn một phần phí tạo thanh khoản hay không. Giai đoạn này thu cùng biểu với khách. Muốn suất riêng là một biểu phí có `account_id`, chưa có cột đó.
- Ngưỡng `house_share_bps` khi đã có khách thật. Dòng 10000 là để test có cảnh báo từ một lát. Tuân thủ hạ ngưỡng bằng dòng mới trước khi coi mẫu này là cửa giám sát vận hành.
- Quét `pool_owed` bao lâu một lần. Hàm có rồi. Chưa có tiến trình tự gọi. Tồn sang ngày sau vẫn sạch nếu đối soát giải thích được.
- Đo lại `rpo_seconds` bằng đồng hồ của phần mềm. Bản ghi là lời xác nhận của hai người sau buổi diễn tập phục hồi. Buổi đó dùng `just drill-restore` và bản sao trong lãnh thổ, đúng runbook.
- Danh sách tài sản đầu tiên xin đưa vào giao dịch. `asset_go_live` không gắn sẵn `BTC`. Pháp chế chốt ticker, họ mạng và số xác nhận bằng một dòng `asset_policies`.
