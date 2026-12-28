# Spec giai đoạn F: pháp nhân nước ngoài

Spec con của [00-khung-san-pham.md](00-khung-san-pham.md). Đọc cùng [01-giai-doan-a.md](01-giai-doan-a.md) đến [05-giai-doan-e.md](05-giai-doan-e.md), [BRD](../core/01-brd-phap-ly.md), [KYC/AML](../core/02-chinh-sach-kyc-aml.md), [kiến trúc](../core/04-kien-truc-he-thong.md), [bảo mật](../core/05-kien-truc-bao-mat.md) và [kế hoạch kiểm thử](../core/11-ke-hoach-kiem-thu.md). Giai đoạn này chỉ bắt đầu trên một nhánh đã đóng giai đoạn E theo test: `PILOT-DAY` xanh, đã có sổ nhà cái, đối soát ngày và cửa công bố trên binary `test-tools`. Không chờ giấy phép thật và không chờ `pilot_open` trên máy vận hành. Cách lập trình và cấu hình sau nằm ở [11 lệnh E/F](11-lenh-giai-doan-e-f.md).

Giai đoạn này thêm một sổ của pháp nhân nước ngoài, cùng mã nguồn, khác database, khác khóa, khác vùng. Sổ đó có đồng thanh toán do hồ sơ giấy phép ghi, chính sách lưu trú của chính nó, và chương trình tạo thanh khoản của chính nó. Sổ Việt Nam giữ nguyên cặp `*/VND`, thuế Thông tư 32, cổng `pilot_arm` và lệnh cấm bot phản chiếu.

**Không phải tư vấn pháp lý.** Phần mềm không chọn quốc gia, không điền số giấy phép và không kết luận một vùng máy chủ là đúng lãnh thổ. Pháp chế nước sở tại đưa các tham chiếu. Thiếu tham chiếu thì sổ đó không mở nhận tiền thật.

Khi mục nào dưới đây khác tài liệu cốt lõi ở đúng việc của giai đoạn này, làm theo spec này cho đến khi giai đoạn đóng.

## 1. Xong khi

`ISO-6` trong mục 16 xanh, trên hai database đã niêm phong. Bộ test giai đoạn A đến E vẫn xanh. `MKT-2`, `ISO-5`, `MINT-1`, `MIRROR-1`, `GATE-1` và `PILOT-DAY` giữ nguyên kỳ vọng trên sổ `vn`.

`ISO-6` chứng minh một khách không mang số dư, khóa API hay phiên của sổ này sang sổ kia:

1. `ISO-6A`, một Postgres chưa niêm phong, có cả dòng `vn` và dòng `intl`. Hai trạng thái ứng dụng trong cùng test, `VENUE_ID` khác nhau. Phiên, khóa API, chữ ký lệnh và phiên nhân sự của `vn` gọi đặt lệnh trên trạng thái `intl` thì bị từ chối. Projection của cả hai sổ không đổi. Không có hàng `engine_events` mới ở sổ bị gọi.
2. `ISO-6B`, hai Postgres, mỗi cái niêm phong một sổ. Token của sổ này không có hàng hash ở sổ kia, và lời gọi bị từ chối. `venues` của mỗi database có đúng một dòng. `ledger_entries` của `intl` không có `venue_id = vn`, và chiều ngược lại cũng vậy.

Thêm các cổng ra vì khung đã ghi chúng vào việc của giai đoạn này:

- `SPLIT-1`. `main` của một sổ đã cấp phép thoát `VENUE_UNSEALED` khi database còn một `venues.id` khác `VENUE_ID`. Có biến môi trường dạng `DATABASE_URL_*` thứ hai thì thoát `EXTRA_DATABASE` trước khi mở kết nối.
- `QUOTE-F`. Thị trường trên `intl` có quote khác hồ sơ thì `QUOTE_NOT_PROFILE`. Thị trường `BTC/USDC` trên `vn` vẫn `QUOTE_NOT_VND`. Công thức `quote_amount` của giai đoạn A không đổi.
- `TAX-F`. Một lệnh bán của `foreign_individual` trên `intl` có `tax_amount = 0` và không có dòng `tax`. Cùng loại chủ thể trên `vn` vẫn có đúng một dòng khấu trừ 0,1%.
- `RES-1`. `DATA_REGION` hoặc `BACKUP_REGION` lệch dòng đã niêm phong thì tiến trình thoát trước khi nghe cổng. Thư mục `KYC_STORE` mang dấu sổ khác thì thoát `STORE_VENUE`.
- `XFER-1`. Không có bút toán chuyển sổ. Gói hồ sơ chỉ ra đời sau một dòng đồng ý, không chứa số dư, phiên hay khóa API. Nhập gói tạo hồ sơ `draft`, số dư đích vẫn bằng không.
- `LIQ-F`. Bot phản chiếu với `VENUE_ID=vn` vẫn chết trước socket, đúng `MIRROR-1`. Cùng bot với `VENUE_ID=intl` mà chưa có giấy phép tham chiếu cũng chết. LMSR và `synthetic_trader` chết trên cả hai sổ đã cấp phép.
- `LEV-1`. Body có `leverage`, `margin`, `reduce_only` hoặc `stop_price` trả `PRODUCT_OUT_OF_SCOPE` trước `received`, trên cả `vn` và `intl`.

`MINT-1` giữ nguyên trên `vn`. Faucet trong tiến trình test được phép ghi `opening` của đúng sổ mà test đang gọi. `opening` của sổ kia không tăng.

## 2. Ngoài giai đoạn này

| Việc                                                                            | Giai đoạn nhận                                                                                         |
| ------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------ |
| Đổi cặp, thuế, diện nhà đầu tư, báo cáo tháng hoặc cổng `pilot_arm` của sổ `vn` | Không làm. Những cửa đó đã đóng ở B, D và E                                                            |
| Phái sinh, đòn bẩy, vay ký quỹ, giá thanh lý                                    | Dự án riêng của đúng pháp nhân, sau khi giấy phép sở tại cho phép. Không thêm cờ trên engine giao ngay |
| Phát hành tài sản mã hóa mới                                                    | Dự án riêng sau E. `issuance_enabled` vẫn không bật được                                               |
| Lệnh dừng và lệnh algo                                                          | Dự án riêng sau E. Khóa `stop_price` trong body là từ chối, chưa phải bộ theo dõi giá                  |
| `ioc`, `fok`, `post_only` nếu giai đoạn trước E chưa làm                        | Việc của giai đoạn đó. Migration giai đoạn này không thêm loại lệnh                                    |
| Ứng dụng di động riêng                                                          | Ngoài khung                                                                                            |
| Nối sổ lệnh `vn` với sổ `intl`, hoặc với Hyperliquid, thành một sổ khớp         | Không làm. Cùng một hash on-chain được mỗi sổ ghi một chân của chính sổ đó                             |
| Chọn quốc gia, viết điều lệ và xin giấy phép sở tại                             | Pháp chế. Phần mềm nhận chuỗi tham chiếu                                                               |
| Mẫu báo cáo của cơ quan sở tại                                                  | Pháp chế. Gói `local-v1` chỉ là tệp nội bộ để khỏi gọi nhầm gói Việt Nam                               |

Sổ thử `internal` giữ hành vi giai đoạn A: chưa niêm phong, vẫn nhận `exchange.session.v1`, vẫn tạo được cặp quote khác `VND`. `just backend` tiếp tục chạy sổ này với `test-tools`.

## 3. Chỗ giai đoạn này phải bịt

Code hôm nay và các spec A–E còn những đường sau. Chúng là đối tượng phải bị thay khi làm giai đoạn này.

| Việc hiện có                                                                                                     | Chỗ                                          | Hệ quả nếu để nguyên                                                                            |
| ---------------------------------------------------------------------------------------------------------------- | -------------------------------------------- | ----------------------------------------------------------------------------------------------- |
| Một database migration vừa có `internal` vừa có `vn`                                                             | spec A và B, bảng `venues`                   | Sổ đã cấp phép vẫn đọc được dòng sổ kia nếu quên `WHERE venue_id`                               |
| Thông điệp `exchange.session.v1` và `exchange.command.v1` không có mã sổ                                         | spec A, mục 8.2 và 8.3                       | Cùng một chữ ký địa chỉ mở được phiên ở sổ nào còn giữ địa chỉ đó                               |
| `sessions.token_hash` unique toàn bảng, tra theo hash                                                            | spec A                                       | Hash chép sang database kia, hoặc còn chung database, là đủ để nhận phiên                       |
| Khóa API chưa có bảng                                                                                            | khung mục 9, `ISO-6` trong kế hoạch kiểm thử | Cổng ra của giai đoạn này không có vật để từ chối                                               |
| `apps/bots/src/config.rs` nhận `user_address` cho `orderbook_mirror`, `trade_mirror`, `lmsr`, `synthetic_trader` | `apps/bots`                                  | Bot tự khai danh tính, không gắn tài khoản nhà cái của đúng sổ                                  |
| `lmsr_market_maker.rs` tính giá bằng `f64`                                                                       | `apps/bots/src/markets/bp_usdc/`             | Số thực lọt vào đường tiền nếu mục này trỏ vào sổ đã cấp phép                                   |
| `house_open` tạo party `vn_organization`, diện `domestic`                                                        | spec E, mục 7.1                              | Pháp nhân nước ngoài bị ghi thành tổ chức Việt Nam và đi vào đường thuế Thông tư 32             |
| `regulatory_report_build` luôn có khóa cơ quan Việt Nam                                                          | spec D và E                                  | Sổ nước ngoài xuất nhầm gói gửi Bộ Tài chính                                                    |
| `bank_house` chỉ dành cho `VND` bằng tên token                                                                   | spec E, mục 7.2                              | Sổ báo giá crypto không có chỗ từ chối một bút toán ngân hàng, hoặc bị buộc phải đẻ token `VND` |
| Một `DATABASE_URL` là quy ước vận hành, chưa phải cửa của `main`                                                 | spec D chỉ cấm faucet bằng biến môi trường   | Thêm một URL thứ hai là đủ để một tiến trình cầm hai sổ                                         |

`apps/backend/src/engine/` vẫn không gọi KYC, không gọi ngân hàng, không gọi chain, không mở database thứ hai. Engine không nhận `venue_id` trong body lệnh. Mã sổ là mã của tiến trình, đã gắn vào lệnh từ lúc ghi `received`.

## 4. Quyết định đã chốt

1. **Một database đã niêm phong, một sổ.** Sổ `vn` và sổ `intl` không nằm chung một Postgres khi `main` chạy. Test `ISO-6A` cố tình dùng database chưa niêm phong để bắt lỗi quên lọc `venue_id`. Bản chạy thật không có cấu hình đó.
2. **`intl` là mã sổ của fixture kiểm thử, không phải một quốc gia.** Hồ sơ niêm phong mang quote, loại tiền, vùng và số năm lưu. Pháp nhân thật dùng một `venues.id` khác, một database khác, cùng hàm niêm phong. Migration không `INSERT` sẵn sổ này.
3. **Sổ Việt Nam không đổi luật sản phẩm.** Trigger quote `VND`, khấu trừ 0,1%, sổ giá vốn tổ chức Việt Nam, `investor_scope`, `pilot_arm`, `MINT-1` và `MIRROR-1` giữ nguyên hành vi quan sát được. Việc thêm mã sổ vào thông điệp ký là cửa từ chối chiều ngược, không phải cửa nới.
4. **Phiên và chữ ký lệnh của sổ đã cấp phép là bản v2, có `venue_id`.** Sổ `internal` vẫn nhận bản v1 để bộ test giai đoạn A không phải ký lại. `vn` và `intl` từ chối bản v1.
5. **Cùng một địa chỉ ví được có một tài khoản trên mỗi sổ.** Unique vẫn là `(venue_id, signing_address)`. Hai tài khoản đó khác `account_id`, khác số dư, khác khóa API. Không có khóa định danh toàn cục giữa hai database.
6. **Không có bút toán xuyên sổ.** Không có `business_code` `venue_transfer`. Muốn chuyển tài sản thì rút khỏi sổ nguồn và nạp vào sổ đích. Cùng một hash on-chain có thể là chân rút của sổ này và chân nạp của sổ kia. Mỗi sổ chỉ ghi chân của mình.
7. **Hồ sơ định danh chỉ sang sổ kia khi khách đã ghi đồng ý trên sổ nguồn.** Gói không chứa sổ cái, phiên, khóa API, hàng rút. Sổ đích tạo hoặc gắn vào tài khoản `draft` và vẫn phải sàng lọc. Đồng ý không làm số dư chạy theo.
8. **Thuế Thông tư 32 chỉ chạy khi `regime = vn`.** Sổ `licensed_foreign` không đọc suất 0,1% và không ghi `tax_lots` theo luật Việt Nam. Suất thuế của sổ đó, nếu pháp chế sở tại đã chốt, là một dòng `tax_policies`. Không có dòng thì `tax_amount = 0`.
9. **`investor_scope = foreign_only` là luật phát hành của sổ Việt Nam.** Tạo thị trường với giá trị đó trên `licensed_foreign` bị từ chối. Khách sổ nước ngoài dùng `foreign_individual` hoặc `foreign_organization`. `vn_individual` và `vn_organization` trên sổ đó bị từ chối, để khỏi đi vào đường thuế và diện nhà đầu tư của Nghị quyết 05.
10. **Quote của sổ nước ngoài là dữ liệu niêm phong, tính bằng số nguyên.** Fixture dùng token `USDC`, `decimals = 6`. Đó là dữ liệu test, chưa phải quyết định niêm yết của một giấy phép thật. `price` vẫn là số đơn vị nhỏ nhất của đồng báo giá cho một đơn vị nguyên của tài sản cơ sở.
11. **Bot phản chiếu chỉ được đặt lệnh nhà cái, và chỉ sau một giấy phép tham chiếu của đúng sổ.** Không có chế độ biến độ sâu Hyperliquid thành lệnh khách. LMSR và trader giả dùng `f64` không được bật trên sổ đã cấp phép.
12. **Đòn bẩy không có cột và không có cờ.** Body mang các khóa của mục `LEV-1` bị từ chối trên mọi sổ. Một spec thanh lý sau này là binary khác, không phải một nhánh trong `MatchingEngine`.
13. **Phần mềm không đo vị trí địa lý của máy chủ.** `DATA_REGION` phải trùng chuỗi đã niêm phong. Lệch thì không nghe cổng. Chuỗi `vn` trên sổ Việt Nam là điều kiện đã có từ khung, không phải một chứng thư mới do code tự cấp.
14. **Khóa API ra đời ở giai đoạn này vì `ISO-6` cần một vật để từ chối.** Quyền rút tắt mặc định. Bot nhà cái vẫn ký lệnh bằng khóa của tài khoản nhà cái, không dùng khóa API, đúng giai đoạn E.

## 5. Hai triển khai

```text
Một mã nguồn
├── Postgres + KYC_STORE + ClickHouse của sổ vn
│     DATA_REGION=vn
│     quote VND, regime vn
│     khóa ví và khóa PII riêng
└── Postgres + KYC_STORE + ClickHouse của sổ intl
      DATA_REGION bằng chuỗi hồ sơ
      quote bằng chuỗi hồ sơ
      khóa ví và khóa PII khác bộ của vn
```

Hai tiến trình không khai báo URL của nhau. Biến được đọc: `VENUE_ID`, `DATA_REGION`, `BACKUP_REGION`, `DATABASE_URL`, `KYC_STORE`, `CLICKHOUSE_DATABASE`, `PII_KEY`, `PII_HMAC_KEY`, và `OPS_ADDR` như giai đoạn D.

`CLICKHOUSE_DATABASE` của sổ đã cấp phép phải bằng `exchange_` nối với `VENUE_ID`. Lệch thì thoát `CH_VENUE`. Kiểm tra này đọc chuỗi, không cần ClickHouse đang sống. Nến vẫn không phải nguồn số dư.

Mọi tên biến bắt đầu bằng `DATABASE_URL` mà không phải đúng `DATABASE_URL` làm `main` thoát `EXTRA_DATABASE` trước khi gọi pool. `internal` không áp cửa này, để testcontainers giữ tên biến của harness.

`OPS_ADDR` của mọi sổ đã niêm phong phải là loopback, cùng quy tắc giai đoạn D vốn chỉ viết cho `vn`. Sai thì thoát. Cổng vận hành của sổ này không chấp nhận Bearer nhân sự của sổ kia.

`GET /api/venue` trả thêm `regime`, `quote_ticker`, `quote_kind`, `data_region`. Không trả số giấy phép, không trả số dư, không trả hạn mức, không trả đường dẫn kho hồ sơ.

## 6. Niêm phong

Migration của giai đoạn này không tạo sổ `intl`. Nó gắn hồ sơ lên hai dòng đã có:

| `venues.id` | `regime`   | Quote                                            | `data_region` | `retention_years` |
| ----------- | ---------- | ------------------------------------------------ | ------------- | ----------------- |
| `internal`  | `internal` | null                                             | null          | null              |
| `vn`        | `vn`       | `VND`, `quote_kind = fiat`, `quote_decimals = 0` | `vn`          | 10                |

`venue_seal(target_id, actor_a, actor_b, profile)` là `SECURITY DEFINER`. Hai nhân sự `legal` và `engineering`, khác nhau, cùng sổ đang xét. Role `exchange_app` không có `UPDATE` trên các cột hồ sơ.

**Niêm phong `vn`.** Profile không được gửi lên. Hàm xóa dòng `venues` khác `vn` khi các dòng đó có không tài khoản, không bút toán, không thị trường, không nhân sự. Còn một dòng thì `VENUE_DIRTY`, không xóa gì. Xong thì `sealed_at` được ghi. Gọi lại khi đã niêm phong trả cùng trạng thái.

**Niêm phong một sổ mới.** `target_id` khớp `^[a-z][a-z0-9_]{1,15}$`, khác `internal`, `vn`, `null`, `test`. Database chưa có `sealed_at` trên dòng nào. Hàm chèn dòng `regime = licensed_foreign` với profile, rồi xóa `internal` và `vn` nếu hai dòng đó sạch theo cùng tiêu chí trên. Không sạch thì `VENUE_DIRTY` và dòng mới bị rollback.

Profile bắt buộc:

| Cột               | Ràng buộc                                                                                              |
| ----------------- | ------------------------------------------------------------------------------------------------------ |
| `quote_ticker`    | Token đã có trong `tokens`. `decimals` của token bằng `quote_decimals` gửi kèm. `decimals` từ 0 đến 18 |
| `quote_kind`      | `crypto` hoặc `fiat`                                                                                   |
| `data_region`     | 2 đến 32 ký tự, không phải chuỗi rỗng. Fixture của test là `fixture-intl`                              |
| `retention_years` | Số nguyên từ 1 đến 100                                                                                 |

Fixture `ISO-6` niêm phong `intl` với `USDC`, `decimals = 6`, `quote_kind = crypto`, `data_region = fixture-intl`, `retention_years = 7`. Bảy năm là số của fixture để khỏi chép hạn 10 năm của Nghị quyết 05 sang một sổ khác. Pháp chế sở tại đặt số thật lúc niêm phong database thật.

Sau `sealed_at`, đổi `regime`, quote, vùng hoặc số năm là việc trigger từ chối. Đổi `tokens.decimals` của đúng ticker báo giá cũng bị từ chối.

`main` gọi `reject_unsealed()`. `VENUE_ID` là `internal` thì hàm không làm gì. `VENUE_ID` khác thì database phải có đúng một dòng `venues`, dòng đó trùng `VENUE_ID`, và `sealed_at` khác null. Sai: thoát mã khác 0, `VENUE_UNSEALED`, chưa mở socket. Test gọi cùng hàm này, theo cách `reject_vn_test_tools()` của giai đoạn D.

Sổ `vn` đã có dữ liệu khách không được niêm phong thành `intl`. Hàm không có đường “chuyển dữ liệu rồi xóa”.

## 7. Phiên, chữ ký lệnh, khóa API

### 7.1 Thông điệp

Sổ `internal` giữ nguyên `exchange.session.v1` và `exchange.command.v1`.

Sổ `regime` khác `internal` chỉ nhận bản sau. UTF-8, xuống dòng `\n`.

```text
exchange.session.v2
{venue_id}
{signing_address viết thường}
{nonce}
{issued_at_unix_ms}
```

```text
exchange.command.v2
{venue_id}
{signing_address viết thường}
{command_id}
{issued_at_unix_ms}
{nonce}
{sha256 hex của payload chuẩn}
```

```text
exchange.ops-session.v2
{venue_id}
{signing_address viết thường}
{nonce}
{issued_at_unix_ms}
```

`venue_id` trong thông điệp khác `VENUE_ID` của tiến trình: HTTP 401, mã `VENUE_MISMATCH`, không tạo tài khoản, không ghi `received`. Bản v1 gửi lên sổ đã cấp phép: HTTP 401, mã `SESSION_VERSION`. Chữ ký sai trên bản v2 đúng sổ: vẫn `BAD_SIGNATURE`.

Cửa sổ 60 giây, nonce một lần, token phiên 32 byte, hạn 12 giờ, lưu `sha256`. Những quy tắc đó giữ nguyên giai đoạn A. `sessions` và `staff_sessions` thêm `venue_id`, phải trùng sổ của tài khoản hoặc của nhân sự. Tra cứu hash thấy dòng khác sổ: `VENUE_MISMATCH`, không cấp quyền. Hash không có trong database: `UNAUTHENTICATED`. Hai mã này cố ý khác nhau trong test; cả hai đều không có bút toán.

WebSocket `auth` dùng cùng token. Sai sổ thì `{ "type": "error", "code": "VENUE_MISMATCH" }` và không thêm kênh riêng.

Bộ test giai đoạn B trở đi, khi chạy trên `vn`, ký bản v2. Bộ test giai đoạn A trên `internal` không đổi.

### 7.2 Khóa API

`POST /api/keys` cần Bearer phiên v2 của chính khách. Body có `label`, `can_read`, `can_trade`. `can_withdraw` trong body bị bỏ qua và lưu `false`. Gửi kèm một trường bắt buộc phải true mà cả hai quyền kia đều false: HTTP 400, `KEY_EMPTY`.

Bí mật trả một lần, dạng `exk.` + `venue_id` + `.` + 64 ký tự hex. Bảng lưu `sha256` của cả chuỗi, kèm `prefix` là 8 ký tự đầu của phần hex. Log, audit và OpenAPI example không chứa bí mật.

Khách gửi khóa bằng header `X-Api-Key`. Phần `venue_id` trong chuỗi khác sổ của tiến trình: `VENUE_MISMATCH`, không tra hash, không ghi log phần hex. Hash không có hoặc đã `revoked_at`: `UNAUTHENTICATED`.

| Quyền          | Được                                                                                 |
| -------------- | ------------------------------------------------------------------------------------ |
| `can_read`     | Số dư, lệnh, giao dịch, sao kê của đúng tài khoản                                    |
| `can_trade`    | Đặt và hủy. Vẫn đi qua toàn bộ cửa hạn mức, diện nhà đầu tư và trạng thái `approved` |
| `can_withdraw` | Tạo lệnh rút. Tắt cho đến khi khách gọi đường riêng                                  |

`POST /api/keys/{id}/withdraw` cần Bearer phiên, không nhận khóa API, và một chữ ký `exchange.command.v2` của thông điệp cố định `api-key-withdraw` cộng `key_id`. Hàm `api_key_set_withdraw` bật cờ. Role ứng dụng không có `UPDATE` trên `api_keys`. `DELETE /api/keys/{id}` ghi `revoked_at` qua hàm, không xóa dòng.

Có cả Bearer lẫn khóa API thì cả hai phải ra cùng `account_id`. Lệch: `FORBIDDEN`. Khóa của khách thường không đặt được lệnh `source = house_bot`. Máy chủ vẫn tự gán `source` theo `accounts.kind`, đúng giai đoạn E.

Khóa API không mở được cổng `/ops`.

### 7.3 Số dư

Đặt lệnh chỉ khóa projection của `account_id` vừa xác thực, trong database của tiến trình. Không có câu lệnh nào cộng số dư của một `account_id` không nằm trong Postgres này: khóa ngoại đã chặn. `ISO-6A` thêm một assert ở tầng handler: số dòng `ledger_entries` của các tài khoản thuộc sổ kia đứng yên.

`GET /api/user` và kênh WebSocket riêng không nhận `venue_id` trong body. Gửi trường đó: `FORBIDDEN`, không trả số dư.

## 8. Đồng thanh toán và thuế

### 8.1 Thị trường

Trigger `markets_vn_quote` của giai đoạn B giữ nguyên chữ: sổ `vn` chỉ quote `VND`, không lấy `VND` làm tài sản cơ sở, và token `VND` phải `decimals = 0`.

Trigger mới `markets_profile_quote`, chỉ khi `regime = licensed_foreign`:

- `quote_ticker` của thị trường khác `venues.quote_ticker` thì từ chối. API trả `QUOTE_NOT_PROFILE`.
- `base_ticker` trùng quote thì từ chối, `INVALID_PARAMETER`.
- `investor_scope = foreign_only` thì từ chối, `SCOPE_VN_ONLY`.
- `status` lúc tạo vẫn là `pending_notice` nếu hàm tạo thị trường của giai đoạn D đang chạy. Sổ chưa `pilot_open` không vào `trading` bằng đường tắt.

Sổ `internal` không dính trigger mới.

Công thức giai đoạn A giữ nguyên, làm tròn về không:

```text
quote_amount = price_atoms * size_atoms / 10^base_decimals
```

`price_atoms` nằm ở đơn vị nhỏ nhất của token báo giá. Với fixture `USDC` sáu số lẻ, giá `1` nghĩa là một micropart, không phải một USDC. Phí vẫn `amount * bps / 10000`, làm tròn về không. Không đưa `f64` vào đường này.

### 8.2 Thuế

Hàm khấu trừ đọc `venues.regime` trước.

- `vn`: đúng giai đoạn B. Cá nhân và tổ chức nước ngoài bị khấu trừ. Tổ chức Việt Nam ghi lô giá vốn, không bị khấu trừ 0,1%. Dòng `tax_policies` của `vn` không được chèn. Trigger trả `TAX_REGIME`.
- `licensed_foreign`: không gọi suất 0,1%, không ghi `tax_lots`. Có dòng `tax_policies` hiệu lực thì `tax_amount = ceil(pay * bps / 10000)` trên đơn vị nhỏ nhất của quote, một dòng `tax` nếu số đó khác không. Chưa có dòng thì `tax_amount = 0` và không ghi `tax`.
- `internal`: không khấu trừ, như giai đoạn A.

`tax_policies` chỉ chèn. Dòng hiệu lực là `effective_at` mới nhất không vượt quá lúc khớp. `bps` từ 0 đến 10000. Hai người, một `legal` và một `reconciliation`. Bảng này không sửa các lệnh đã khớp.

`TAX-F` dùng một lệnh bán nhỏ trên cả hai sổ trong `ISO-6A`, nơi cả hai regime cùng tồn tại, để thấy cùng một hàm trả hai kết quả.

### 8.3 Tiền vào ra của đồng báo giá

`quote_kind = crypto`: đồng báo giá đi đường chain của giai đoạn C, sổ `suspense` rồi `client_available`, địa chỉ gắn một tài khoản. Không tạo `venue_bank_accounts`. `foreign_arm` không đòi thư ngân hàng Việt Nam.

`quote_kind = fiat`: tiền vào ra dùng lại máy khớp sao kê của giai đoạn C, với HMAC tài khoản và mã tham chiếu. Không có tài khoản chuyên dùng theo Điều 13 Nghị quyết 05, không có báo cáo Ngân hàng Nhà nước. `foreign_arm` đòi `fiat_rail_ref` dài từ 4 đến 128. Fixture `ISO-6` là `crypto`, nên đường fiat không phải cổng đóng của giai đoạn. Hàm fiat gọi trên sổ `crypto` trả `REGIME_RAIL`.

Trigger `bank_rail_token`: bút toán `bank_client`, `bank_house`, `bank_fee_tax` chỉ sống khi `quote_kind = fiat` và token đúng `quote_ticker`. Trên `vn` tập token đó vẫn chỉ có `VND`.

Đối soát ngày của giai đoạn E vẫn chạy trong từng database. Phía quote của một sổ `crypto` dùng công thức ví, không dùng công thức ngân hàng. `pool_owed` giữ công thức giai đoạn E, với token báo giá của hồ sơ đứng ở chỗ `VND` từng đứng.

## 9. Lưu trú

`reject_residency()` chạy trong `main` ngay sau `reject_unsealed()`, trước khi nghe cổng.

| Cửa                       | Đủ khi                                                                                                                                                          |
| ------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `DATA_REGION`             | Bằng `venues.data_region` của dòng đã niêm phong. `vn` chỉ chấp nhận `vn`                                                                                       |
| `BACKUP_REGION`           | Bằng cùng chuỗi đó. Thiếu biến cũng là lệch                                                                                                                     |
| `KYC_STORE`               | File `{KYC_STORE}/.venue` chứa đúng `VENUE_ID`. Thư mục trống thì tiến trình ghi file này một lần, mode `0600`. File khác sổ: thoát `STORE_VENUE`, không ghi đè |
| `CLICKHOUSE_DATABASE`     | Bằng `exchange_` + `VENUE_ID`                                                                                                                                   |
| `PII_KEY`, `PII_HMAC_KEY` | Vẫn bắt buộc trên mọi sổ khác `internal`, đúng giai đoạn B. Hai sổ không dùng chung giá trị. Phần mềm không có chỗ dán khóa của sổ kia                          |

Không có lời gọi mạng để hỏi vùng của nhà cung cấp đám mây. `region_attestation_ref` ở mục 12 là chuỗi pháp chế đã đối chiếu hợp đồng vùng, cùng kiểu tham chiếu giai đoạn E không tự biến thành câu “đã đạt”.

`retention_years` không kích hoạt một job xóa trong giai đoạn này. Cột tồn tại để job sau này không lấy số 10 của sổ `vn` áp lên mọi `venue_id`. Nhóm dữ liệu 10 năm của Điều 15 khoản 2 điểm l tiếp tục áp vào dòng `regime = vn`.

Sao lưu `pg_dump` của sổ này không được nạp vào database đã niêm phong của sổ kia. `venue_seal` trên database đã có `sealed_at` của một mã khác với dữ liệu vừa nạp sẽ thấy tài khoản của mã lạ và trả `VENUE_DIRTY`. Đó là cửa chặn việc phục hồi nhầm vùng.

## 10. Hồ sơ dùng lại

### 10.1 Loại chủ thể

Trên `licensed_foreign`, nộp hồ sơ với `vn_individual` hoặc `vn_organization` trả `REGIME_PARTY`, không ghi party.

`foreign_individual` và `foreign_organization` được nộp. Trên sổ này hai loại đó không có nghĩa “không cư trú theo Thông tư 32” và không kích hoạt khấu trừ. Trường bắt buộc của fixture, chèn vào `kyc_requirements` lúc niêm phong:

| Loại                   | Trường                                                                                     | Tài liệu                     |
| ---------------------- | ------------------------------------------------------------------------------------------ | ---------------------------- |
| `foreign_individual`   | `full_name`, `date_of_birth`, `nationality`, `address`, `passport_number`                  | `passport`                   |
| `foreign_organization` | `legal_name`, `registration_number`, `address`, `representative_name`, `representative_id` | `registration`, `resolution` |

Không có `dedicated_account_ref`, không có số định danh 12 chữ số. HMAC giấy tờ vẫn theo quy tắc giai đoạn B, và unique vẫn là `(venue_id, id_hmac)` trong database này. Trùng một người đã mở trên sổ kia không nhìn thấy, vì đó là database khác. Trùng trong cùng sổ vẫn `DUPLICATE_IDENTITY`.

Sàng lọc `clear` vẫn là điều kiện duyệt. Ảnh vẫn nằm ở `KYC_STORE` của đúng sổ, mã hóa bằng `PII_KEY` của sổ đó.

`house_open` trên `licensed_foreign` tạo party `foreign_organization` của chính pháp nhân vận hành, không tạo `vn_organization`, không ghi `investor_class = domestic`. Hàm của sổ `vn` giữ nguyên giai đoạn E. Gọi nhầm kind thì `REGIME_PARTY` và rollback cả tài khoản nhà cái.

### 10.2 Đồng ý và gói

`POST /api/kyc/export-consent` cần Bearer của khách trên sổ nguồn. Body có `destination_venue` và `statement_sha256`. `destination_venue` khác mã sổ nguồn, không tham chiếu khóa ngoại. Hàm chèn `data_transfer_consents`. Gọi lại cùng đích khi dòng chưa thu hồi trả cùng `consent_id`.

`POST /api/kyc/export` cần Bearer và `consent_id` còn hiệu lực của chính tài khoản, cộng một `transit_key` 32 byte hex. Thiếu đồng ý: `CONSENT_REQUIRED`, không tạo file.

Gói là byte mã hóa bằng AES-256-GCM, khóa là `transit_key`, cùng khuôn phiên bản của `kyc/crypto.rs`. Bên trong chỉ có: `source_venue`, `export_id`, `party_kind`, các attribute đã là bản seal của sổ nguồn, danh sách tài liệu gồm kind và hai hash, và `statement_sha256`. Không có `account_id` số dư, không có lệnh, không có khóa, không có ảnh plaintext. Bảng `kyc_exports` lưu hash của gói. Byte gói trả một lần trong lời gọi, không ghi vào PostgreSQL.

`transit_key` không vào `audit_log`, không vào đĩa.

`POST /api/kyc/import` trên sổ đích cần Bearer của một tài khoản `draft` đã mở bằng phiên v2 của sổ đích. Body là gói và `transit_key`. Hàm giải mã, kiểm tra `destination` ghi trong lời gọi trùng `VENUE_ID`, đối chiếu HMAC giấy tờ với party đang gắn hoặc sẽ gắn. Lệch: `PACKAGE_IDENTITY`, không ghi.

Đủ thì chèn attribute và bản ghi tài liệu theo hash, chèn `kyc_imports`, trạng thái tài khoản vẫn `draft`. Không chép `sessions`, không chép `api_keys`, không chép `ledger_entries`. Duyệt vẫn đi qua sàng lọc và `apply_account_status` của sổ đích. Ảnh giấy tờ không nằm trong gói, nên khách tải lại ảnh lên `KYC_STORE` của sổ đích trước khi được duyệt. Gói chỉ khỏi khai báo lại các trường chữ.

Thu hồi đồng ý ghi `revoked_at` và chặn lần export sau. Gói đã phát không bị xóa từ sổ đích bằng một lời gọi từ sổ nguồn, vì sổ nguồn không có đường nối. Khách muốn ngừng dùng hồ sơ ở đích thì đóng tài khoản đích theo trạng thái đã có.

Không có route nhân sự kéo hồ sơ khách từ database kia.

## 11. Thanh khoản riêng

### 11.1 Giấy phép tham chiếu

`liquidity_permits` chỉ chèn. Dòng hiệu lực của một sổ là dòng `effective_at` mới nhất.

| `mode`               | Ý nghĩa                                                                                         |
| -------------------- | ----------------------------------------------------------------------------------------------- |
| `house_only`         | Chỉ bot nhà cái đọc giá từ các lệnh đã khớp trên chính sổ. Đây là mặc định sau `house_open`     |
| `external_reference` | Bot phản chiếu được phép mở socket ra Hyperliquid, và chỉ đặt lệnh của tài khoản `kind = house` |

Trigger từ chối `external_reference` khi `regime = vn`. API trả `MIRROR_FORBIDDEN`. Sổ Việt Nam không có dòng nào hợp lệ ngoài `house_only`.

Trên `licensed_foreign`, hai người `legal` và `market` chèn `external_reference` kèm `license_clause_ref`. Thiếu dòng này, bot phản chiếu thoát trước socket.

### 11.2 Bot

Cửa giai đoạn E trên `apps/bots` giữ nguyên với `vn` và với LMSR. Giai đoạn này thêm nhánh `intl`.

Trước khi mở socket, tiến trình đọc `VENUE_ID` và `GET /api/venue`. Lệch nhau: `VENUE_MISMATCH`.

| Mục `config.toml`                  | `internal`               | `vn`                              | `licensed_foreign`                                                                                                              |
| ---------------------------------- | ------------------------ | --------------------------------- | ------------------------------------------------------------------------------------------------------------------------------- |
| `orderbook_mirror`, `trade_mirror` | Được, như môi trường thử | Thoát `MIRROR_FORBIDDEN`          | Thoát `MIRROR_FORBIDDEN` khi mode hiệu lực khác `external_reference`. Khi được phép: chỉ ký bằng `signing_key_path` của nhà cái |
| `lmsr`, `synthetic_trader`         | Được                     | Thoát `MIRROR_FORBIDDEN`          | Thoát `MIRROR_FORBIDDEN`                                                                                                        |
| `house` quoter                     | Không chạy               | Như giai đoạn E, quote phải `VND` | Chạy khi `pilot_open`, `house_enabled`, và quote của thị trường bằng `quote_ticker` của hồ sơ                                   |

Mục mirror đang `enabled` mà còn khóa `user_address`: thoát `CONFIG_FORBIDDEN` trên mọi `regime` khác `internal`. Đường tự khai địa chỉ không còn trên sổ đã cấp phép. Khóa ký nằm ngoài worktree, đúng `KEY_IN_TREE` của giai đoạn E. File cấu hình vẫn cấm `ops_token`, `ops_url`, `database_url`.

Quoter không hard-code `VND` một lần nữa. Nó đọc `quote_ticker` từ `GET /api/venue`. Sổ `vn` trả `VND`; thị trường khác quote thì `QUOTE_NOT_VND` như cũ. Sổ `intl` trả ticker hồ sơ; lệch thì `QUOTE_NOT_PROFILE`. Công thức giá `spread_bps` của giai đoạn E giữ nguyên, toàn số nguyên, và không nhận giá từ Hyperliquid để lấp một thị trường chưa có lệnh khớp.

Bot phản chiếu, khi đã được phép, biến mức giá bên ngoài thành lệnh nhà cái trong hạn mức `house_limits` của database này. Hết vốn thì lệnh bị `HOUSE_LIMIT` hoặc thiếu số dư. Không có đường mint phần thiếu. Lệnh đó không được ghi sang database của `vn`.

`house_limits` của hai sổ không dùng chung dòng. Chép một file cấu hình bot từ máy `vn` sang máy `intl` mà quên đổi `VENUE_ID` thì tiến trình chết ở cửa `GET /api/venue`.

## 12. Cổng mở sổ nước ngoài

`foreign_arm(actor_a, actor_b)` cần một `legal` và một `engineering`. `regime` không phải `licensed_foreign`: `REGIME_GATE`, không ghi. Gọi `pilot_arm` trên sổ này cũng `REGIME_GATE`. Gọi `foreign_arm` trên `vn`: `REGIME_GATE`, và `pilot_open` của `vn` không đổi.

Hàm đọc dòng `foreign_authorizations` mới nhất. Thiếu một ô thì `FOREIGN_BLOCKED` kèm mã ô, `pilot_open` vẫn false.

| Mã thiếu   | Đủ khi                                                                        |
| ---------- | ----------------------------------------------------------------------------- |
| `license`  | `license_ref` dài 4 đến 128                                                   |
| `region`   | `region_attestation_ref` cùng khuôn                                           |
| `cold_key` | `cold_key_ref` cùng khuôn                                                     |
| `pentest`  | `pentest_ref` cùng khuôn                                                      |
| `logs`     | `log_sink_ref` cùng khuôn                                                     |
| `rail`     | `quote_kind = crypto`, hoặc `quote_kind = fiat` và `fiat_rail_ref` cùng khuôn |
| `profile`  | Dòng `venues` đã niêm phong, quote token còn `decimals` đúng `quote_decimals` |
| `kyc`      | Có `kyc_requirements` của đúng sổ cho cả hai loại chủ thể mục 10.1            |

Cùng giao dịch khi đủ: `pilot_open = true`, `pilot_opened_at = now()` nếu đang null, mọi thị trường `trading` hoặc `post_only` của sổ này sang `halt`. Không có mã cơ quan Việt Nam trong `audit_log.detail`. Detail chỉ liệt kê các mã ô đã đủ.

Dòng `test_fixture = true` chỉ có giá trị trong binary `test-tools`, và ref được phép mang tiền tố `fixture:`. Binary không feature bỏ qua dòng đó và trả `FOREIGN_BLOCKED`.

`regulatory_report_build` trên `licensed_foreign` trả `REGIME_REPORT` và không ghi `regulatory_reports`. `local_report_build(month)` ghi một bản: `venue_id`, `month`, số lệnh khớp, tổng `quote_amount`, số lát có nhà cái, hash. Khóa JSON không có `mof`, `mps`, `sbv`, `dedicated_account`, không có số giấy tờ. Đây không phải tờ khai của nước sở tại.

`credits_enabled` của một tài sản trên sổ này chỉ bật sau `foreign_arm` và sau một lần đối soát sạch của chính token đó, cùng tinh thần `asset_go_live` nhưng bỏ sáu cửa nào gắn Bộ Tài chính, Ngân hàng Nhà nước hoặc `network` tối thiểu chỉ vì luật Việt Nam. Số xác nhận vẫn lấy từ `asset_policies` của database này. `network = sim` chỉ qua được trong `test-tools`.

## 13. Schema

Một file migration, timestamp sau migration cuối của giai đoạn E. Không sửa các file migration đã có.

```sql
CREATE TYPE venue_regime AS ENUM ('internal', 'vn', 'licensed_foreign');
CREATE TYPE quote_kind AS ENUM ('crypto', 'fiat');

ALTER TABLE venues
    ADD COLUMN regime venue_regime NOT NULL DEFAULT 'internal',
    ADD COLUMN quote_ticker TEXT,
    ADD COLUMN quote_kind quote_kind,
    ADD COLUMN quote_decimals INT,
    ADD COLUMN data_region TEXT,
    ADD COLUMN retention_years INT,
    ADD COLUMN sealed_at TIMESTAMPTZ;

UPDATE venues
SET regime = 'vn',
    quote_ticker = 'VND',
    quote_kind = 'fiat',
    quote_decimals = 0,
    data_region = 'vn',
    retention_years = 10
WHERE id = 'vn';

ALTER TABLE venues
    ADD CONSTRAINT venues_vn_profile CHECK (
        regime <> 'vn'
        OR (
            quote_ticker = 'VND'
            AND quote_kind = 'fiat'
            AND quote_decimals = 0
            AND data_region = 'vn'
            AND retention_years = 10
        )
    ),
    ADD CONSTRAINT venues_foreign_profile CHECK (
        regime <> 'licensed_foreign'
        OR (
            quote_ticker IS NOT NULL
            AND quote_kind IS NOT NULL
            AND quote_decimals BETWEEN 0 AND 18
            AND data_region IS NOT NULL
            AND char_length(data_region) BETWEEN 2 AND 32
            AND retention_years BETWEEN 1 AND 100
        )
    );

ALTER TABLE sessions
    ADD COLUMN venue_id TEXT REFERENCES venues (id);

UPDATE sessions AS s
SET venue_id = a.venue_id
FROM accounts AS a
WHERE a.id = s.account_id;

ALTER TABLE sessions
    ALTER COLUMN venue_id SET NOT NULL;

ALTER TABLE staff_sessions
    ADD COLUMN venue_id TEXT REFERENCES venues (id);

UPDATE staff_sessions AS s
SET venue_id = m.venue_id
FROM staff_members AS m
WHERE m.id = s.staff_id;

ALTER TABLE staff_sessions
    ALTER COLUMN venue_id SET NOT NULL;

CREATE TABLE api_keys (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    account_id UUID NOT NULL REFERENCES accounts (id),
    label TEXT NOT NULL CHECK (char_length(label) BETWEEN 1 AND 64),
    key_hash BYTEA NOT NULL UNIQUE,
    prefix TEXT NOT NULL CHECK (char_length(prefix) = 8),
    can_read BOOLEAN NOT NULL,
    can_trade BOOLEAN NOT NULL,
    can_withdraw BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    revoked_at TIMESTAMPTZ,
    CHECK (can_read OR can_trade OR can_withdraw)
);

CREATE TABLE tax_policies (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    bps INT NOT NULL CHECK (bps BETWEEN 0 AND 10000),
    effective_at TIMESTAMPTZ NOT NULL,
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID NOT NULL REFERENCES staff_members (id),
    CHECK (actor_a <> actor_b),
    UNIQUE (venue_id, effective_at)
);

CREATE TABLE kyc_requirements (
    venue_id TEXT NOT NULL REFERENCES venues (id),
    party_kind TEXT NOT NULL,
    required_fields TEXT[] NOT NULL,
    required_documents TEXT[] NOT NULL,
    PRIMARY KEY (venue_id, party_kind)
);

CREATE TABLE data_transfer_consents (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    account_id UUID NOT NULL REFERENCES accounts (id),
    destination_venue TEXT NOT NULL CHECK (destination_venue <> venue_id),
    statement_sha256 BYTEA NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    revoked_at TIMESTAMPTZ
);

CREATE TABLE kyc_exports (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    consent_id UUID NOT NULL REFERENCES data_transfer_consents (id),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    account_id UUID NOT NULL REFERENCES accounts (id),
    package_sha256 BYTEA NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE kyc_imports (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    account_id UUID NOT NULL REFERENCES accounts (id),
    source_venue TEXT NOT NULL,
    source_export_id UUID NOT NULL,
    package_sha256 BYTEA NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (venue_id, source_venue, source_export_id)
);

CREATE TABLE liquidity_permits (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    mode TEXT NOT NULL CHECK (mode IN ('house_only', 'external_reference')),
    license_clause_ref TEXT NOT NULL CHECK (char_length(license_clause_ref) BETWEEN 4 AND 128),
    effective_at TIMESTAMPTZ NOT NULL,
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID NOT NULL REFERENCES staff_members (id),
    CHECK (actor_a <> actor_b)
);

CREATE TABLE foreign_authorizations (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    license_ref TEXT NOT NULL,
    region_attestation_ref TEXT NOT NULL,
    cold_key_ref TEXT NOT NULL,
    pentest_ref TEXT NOT NULL,
    log_sink_ref TEXT NOT NULL,
    fiat_rail_ref TEXT,
    test_fixture BOOLEAN NOT NULL DEFAULT FALSE,
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID NOT NULL REFERENCES staff_members (id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (actor_a <> actor_b),
    CHECK (char_length(license_ref) BETWEEN 4 AND 128),
    CHECK (char_length(region_attestation_ref) BETWEEN 4 AND 128),
    CHECK (char_length(cold_key_ref) BETWEEN 4 AND 128),
    CHECK (char_length(pentest_ref) BETWEEN 4 AND 128),
    CHECK (char_length(log_sink_ref) BETWEEN 4 AND 128),
    CHECK (fiat_rail_ref IS NULL OR char_length(fiat_rail_ref) BETWEEN 4 AND 128)
);
```

Trigger `tax_policies_regime` từ chối dòng khi `venues.regime = vn`. Trigger `liquidity_permits_vn` từ chối `external_reference` khi `regime = vn`. Trigger `bank_rail_token` nằm trên `ledger_entries`, như mục 8.3. Trigger cấm sửa hồ sơ `venues` sau `sealed_at` nằm trên `venues`.

`kyc_requirements` của `vn` không do migration này bịa lại. Sổ `vn` tiếp tục dùng danh sách trường trong spec giai đoạn B. Bảng mới chỉ bắt buộc với `licensed_foreign`, và `venue_seal` của sổ đó chèn bốn dòng trường và tài liệu của mục 10.1 trong cùng giao dịch.

Role `exchange_app` không có `UPDATE` và không có `DELETE` trên `api_keys`, `tax_policies`, `data_transfer_consents`, `kyc_exports`, `kyc_imports`, `liquidity_permits`, `foreign_authorizations`, `venues`. Mọi đổi trạng thái đi qua hàm `SECURITY DEFINER`.

## 14. HTTP

### 14.1 Cổng công khai

| Việc                | Đường                                                                                          |
| ------------------- | ---------------------------------------------------------------------------------------------- |
| Hồ sơ sổ            | `GET /api/venue` thêm `regime`, `quote_ticker`, `quote_kind`, `data_region`                    |
| Tạo khóa            | `POST /api/keys`                                                                               |
| Liệt kê khóa        | `GET /api/keys` trả `id`, `label`, `prefix`, ba cờ, `created_at`, `revoked_at`. Không trả hash |
| Thu hồi             | `DELETE /api/keys/{id}`                                                                        |
| Bật rút             | `POST /api/keys/{id}/withdraw`                                                                 |
| Đồng ý chuyển hồ sơ | `POST /api/kyc/export-consent`                                                                 |
| Xuất gói            | `POST /api/kyc/export`                                                                         |
| Nhập gói            | `POST /api/kyc/import`                                                                         |

Đặt lệnh, nạp, rút giữ đường cũ. Mã mới trên các đường đó: `VENUE_MISMATCH`, `SESSION_VERSION`, `QUOTE_NOT_PROFILE`, `SCOPE_VN_ONLY`, `REGIME_PARTY`, `PRODUCT_OUT_OF_SCOPE`, `REGIME_RAIL`.

`PRODUCT_OUT_OF_SCOPE` là HTTP 400, trả trước khi ghi `engine_events`. Các mã xác thực là HTTP 401. `REGIME_PARTY` và `SCOPE_VN_ONLY` là HTTP 400.

### 14.2 Cổng vận hành

Thân không nhận `venue_id`. Bearer nhân sự đúng sổ.

| Việc                         | Đường                             |
| ---------------------------- | --------------------------------- |
| Niêm phong                   | `POST /ops/venue/seal`            |
| Ghi tham chiếu sổ nước ngoài | `POST /ops/foreign/authorization` |
| Mở sổ nước ngoài             | `POST /ops/foreign/arm`           |
| Suất thuế sở tại             | `POST /ops/tax/policies`          |
| Giấy phép thanh khoản        | `POST /ops/liquidity/permits`     |
| Gói nội bộ                   | `POST /ops/reports/local`         |

`POST /ops/pilot/arm` trên `licensed_foreign` trả `REGIME_GATE`, HTTP 409. `POST /ops/foreign/arm` trên `vn` cũng vậy. `POST /ops/reports/monthly` trên `licensed_foreign` trả `REGIME_REPORT`.

## 15. Kênh khách và cổng vận hành

Frontend mỗi bản build có một `NEXT_PUBLIC_API_ORIGIN`. Lúc mở phiên, client ký `exchange.session.v2` với `venue_id` lấy từ `GET /api/venue` của đúng origin đó. Origin trả `regime = vn` mà client được build với một mã sổ khác: dừng, không gửi lệnh. Không có màn hình chuyển số dư sang sổ kia. Không có nút “dùng phiên hiện tại để vào sổ còn lại”.

Trang xuất hồ sơ chỉ hiện sau khi khách đã gửi đồng ý, và nói rõ gói không gồm số dư. Ô khóa API không có công tắc rút ở lần tạo. Công tắc rút là một bước sau, có chữ ký lại.

`apps/ops` của sổ `intl` có màn niêm phong, màn `foreign_arm` và màn giấy phép thanh khoản. Màn đó không có ô Bộ Tài chính, Ngân hàng Nhà nước, Bộ Công an. Bản ops của `vn` không gọi `/ops/foreign/*`. Hai frontend không nhúng sẵn Bearer của nhau.

`GET /metrics` thêm `venue_mismatch_total` và `residency_ok`. `residency_ok` bằng 1 khi tiến trình đã qua `reject_residency`. Không nhãn tài khoản, không nhãn khóa API.

## 16. Kiểm thử phải có

**ISO-6A.** Trong một database chưa niêm phong, tạo hai tài khoản cùng `signing_address`, một ở `vn` và một ở `intl`, cả hai `approved`. Faucet mỗi sổ một số khác nhau. Phiên v2 của `vn`, khóa API của `vn`, chữ ký `exchange.command.v2` mang `venue_id = vn`, và Bearer nhân sự của `vn` lần lượt gọi `POST /api/trade` trên app `VENUE_ID=intl`. Cả bốn trả 401. `available` và `locked` của bốn tài khoản, tính cả tài khoản nhà cái nếu đã có, đứng yên. WebSocket `auth` bằng phiên `vn` không nhận `user_balances`.

**ISO-6B.** Hai database sau `venue_seal`. App `intl` nhận đúng token của `ISO-6A` và trả `UNAUTHENTICATED` vì không có hash. `SELECT count(*) FROM venues` trên mỗi database bằng 1. `SELECT count(*) FROM ledger_entries WHERE venue_id <> current` bằng 0, với `current` là mã đã niêm phong. Chèn tay một `ledger_entries.owner_account_id` của sổ kia là việc test không làm được, vì khóa ngoại không có tài khoản đó để trỏ. Test gọi handler đặt lệnh và thấy số dòng sổ cái của database kia không đổi.

**SPLIT-1.** `reject_unsealed()` với `VENUE_ID=vn` trên database còn dòng `internal` thì lỗi `VENUE_UNSEALED`. Sau khi niêm phong `vn` trên một database sạch, hàm đó im lặng. Hàm boot thấy `DATABASE_URL_INTL` trong môi trường thì lỗi `EXTRA_DATABASE` dù giá trị là chuỗi rỗng.

**QUOTE-F.** `intl` tạo `BTC/USDC` được, tạo `BTC/VND` thì `QUOTE_NOT_PROFILE`. `vn` tạo `BTC/USDC` thì `QUOTE_NOT_VND`. Một khớp trên `intl`: `quote_amount` đúng công thức giai đoạn A với `base_decimals` của BTC fixture, và mọi cột tiền là số nguyên.

**TAX-F.** Bán một lát `pay = 10000` bởi `foreign_individual` trên `vn`: một dòng `tax` đúng quy tắc làm tròn giai đoạn B. Cùng loại chủ thể, cùng `pay`, trên `intl` chưa có `tax_policies`: không có dòng `tax`. Chèn `tax_policies.bps = 0` thì vẫn không có dòng. `bps = 100` thì `tax_amount = 100` vì `ceil(10000 * 100 / 10000)`. Chèn policy cho `vn` bị trigger từ chối.

**RES-1.** Niêm phong `intl` với `fixture-intl`. `DATA_REGION=vn` làm `reject_residency()` lỗi `REGION_MISMATCH`. `BACKUP_REGION` trống cũng lỗi. Ghi `KYC_STORE/.venue` là `vn` rồi chạy app `intl`: `STORE_VENUE`. `CLICKHOUSE_DATABASE=exchange_vn` trên app `intl`: `CH_VENUE`.

**XFER-1.** Export khi chưa có consent: `CONSENT_REQUIRED`, bảng `kyc_exports` không thêm hàng. Export sau consent: JSON giải mã bằng `transit_key` không có khóa `ledger`, `api_keys`, `sessions`, `balances`. Import vào tài khoản `draft` trên database kia: trạng thái vẫn `draft`, `client_available` bằng 0, số dư sổ nguồn đúng bằng số trước export. Import khi HMAC giấy tờ lệch: `PACKAGE_IDENTITY`.

**LIQ-F.** Process bot, không cần sàn thật đang nghe, với `orderbook_mirror.enabled = true`:

- `VENUE_ID=vn`: thoát `MIRROR_FORBIDDEN` trước connect, đúng test giai đoạn E.
- `VENUE_ID=intl` và permit vắng hoặc `house_only`: thoát `MIRROR_FORBIDDEN`.
- `VENUE_ID=intl` và `external_reference`, nhưng mục cấu hình còn `user_address`: thoát `CONFIG_FORBIDDEN`.
- `lmsr.enabled = true` với `VENUE_ID=intl`: thoát `MIRROR_FORBIDDEN`.

Một lệnh nhà cái trên `intl` không làm tăng số dòng `orders` của database `vn`.

**LEV-1.** Body đặt lệnh thêm `leverage: 2` trên mỗi sổ: HTTP 400, `PRODUCT_OUT_OF_SCOPE`, không có `received`. Cột `issuance_enabled` vẫn false và hàm bật cờ vẫn `ISSUANCE_DISABLED`.

**GATE-F.** `pilot_arm` trên `intl` trả `REGIME_GATE`. `foreign_arm` thiếu `region_attestation_ref` trả `FOREIGN_BLOCKED` và `pilot_open` vẫn false. Đủ bộ fixture trong `test-tools` thì `pilot_open` true. Binary không feature bỏ qua dòng `test_fixture`. `regulatory_report_build` trên `intl` trả `REGIME_REPORT`. `local_report_build` ra bản không có ba khóa cơ quan Việt Nam.

`scripts/postgres/ledger_invariants.sql` thêm các kiểm tra, kết quả rỗng là đạt:

1. Trên database có `sealed_at`, số dòng `venues` khác 1.
2. `sessions.venue_id` lệch `accounts.venue_id`.
3. `api_keys.venue_id` lệch `accounts.venue_id`.
4. Một `ledger_entries.venue_id` lệch `accounts.venue_id` của chủ, với các mã sổ có chủ.
5. Bút toán `bank_client`, `bank_house` hoặc `bank_fee_tax` trên sổ `quote_kind = crypto`.
6. Thị trường `licensed_foreign` có `quote_ticker` lệch hồ sơ, hoặc `investor_scope = foreign_only`.
7. Dòng `tax` của một lát trên `licensed_foreign` khi không có `tax_policies` hiệu lực với `bps > 0`.
8. `liquidity_permits.mode = external_reference` trên `regime = vn`.

## 17. Thứ tự làm

1. Cột hồ sơ trên `venues`, backfill `vn` và `internal`, `reject_unsealed`, `reject_residency`. Test `SPLIT-1` và `RES-1` trên database trống. Chưa đụng chữ ký. Bộ test A–E vẫn dùng database chưa niêm phong.
2. Thông điệp v2, cột `venue_id` trên phiên. Đổi test `vn` sang chữ ký v2. `internal` vẫn v1. Test nửa xác thực của `ISO-6A`.
3. `api_keys` và header `X-Api-Key`. Khép `ISO-6A` và `ISO-6B`.
4. Trigger quote, thuế theo regime, `bank_rail_token`. Test `QUOTE-F` và `TAX-F`. Chạy lại một lệnh bán giai đoạn B trên `vn`.
5. `venue_seal`, consent, export, import. Test `XFER-1`.
6. Cửa bot và `liquidity_permits`. Test `LIQ-F`, rồi chạy lại `MIRROR-1`.
7. `foreign_arm`, gói `local-v1`, từ chối đòn bẩy. Test `GATE-F` và `LEV-1`.
8. `GET /api/venue` mở rộng, `just types`, màn ops của sổ nước ngoài, chặn origin lệch trên frontend.

Bước 3 cần hai Postgres trong test. Harness dùng testcontainers, không dùng `main` với `test-tools` và `VENUE_ID=vn`, vì cửa đó đã bị giai đoạn D đóng. Faucet trong tiến trình vẫn là cách cấp số dư của `ISO-6A`.

## 18. Việc cố ý chưa chốt

- Quốc gia, tên pháp nhân và số giấy phép thật. Fixture `intl` và `fixture-intl` không được đem vào database vận hành. Ref vận hành không mang tiền tố `fixture:`.
- Suất thuế sở tại. Bảng nhận một số `bps` khi pháp chế đã chốt. Chưa có dòng thì không thu.
- Mẫu báo cáo cơ quan sở tại. `local-v1` chỉ để sổ này khỏi gọi gói Việt Nam.
- Năm lưu trữ thật. Fixture ghi 7 để số đó khác 10. Pháp chế ghi số của luật sở tại lúc niêm phong.
- Hợp đồng vùng máy chủ. Code so chuỗi `DATA_REGION`. Việc chứng minh máy chủ nằm trong vùng đó là hồ sơ `region_attestation_ref`.
- Danh sách sàn bên ngoài được phép làm nguồn tham chiếu. Giai đoạn này chỉ có một cửa cho Hyperliquid, vì đó là client đang nằm trong `apps/bots`. Thêm một sàn khác là một module mới và một dòng permit mới, không phải một URL tự do trong `config.toml`.
- Spec thanh lý cho sản phẩm có đòn bẩy. Chưa có giấy phép sở tại thì chưa có spec đó, và spec đó không được thêm cờ vào engine giao ngay.
