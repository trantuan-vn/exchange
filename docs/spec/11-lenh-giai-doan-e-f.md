# Spec lệnh lập trình giai đoạn E và F

Hướng dẫn này khóa cách làm [giai đoạn E](05-giai-doan-e.md) và [giai đoạn F](06-giai-doan-f.md) khi hồ sơ pháp lý chưa đủ. Nó không thêm sản phẩm. Tiêu chí “xong khi” của E và F giữ nguyên: test trên fixture, binary `test-tools`.

Đọc cùng [08 lệnh lập trình](08-lenh-lap-trinh.md) và [10 thứ tự lệnh](10-thu-tu-lenh.md). Một tin nhắn một lệnh. `Làm giai đoạn 4` xong mới `Làm giai đoạn 5`.

**Không phải tư vấn pháp lý.** Phần mềm không điền số giấy phép, không kết luận đã cấp phép, không nhận tiền thật chỉ vì code đã xong.

## 1. Ba lớp việc, không trộn

| Lớp              | Khi nào                          | Việc                                                                      | Không làm                                          |
| ---------------- | -------------------------------- | ------------------------------------------------------------------------- | -------------------------------------------------- |
| Lập trình        | Ngay, chưa cần giấy phép         | Viết đủ hàm, cổng, bot, màn ops, phiên, niêm phong, test                  | Mở thí điểm trên máy vận hành                      |
| Kiểm thử         | Ngay sau khi code từng giai đoạn | Chạy test fixture, bấm thử trên binary `test-tools`                       | Coi Docker `vn` không feature là chỗ test thí điểm |
| Cấu hình pháp lý | Khi pháp chế đưa hồ sơ thật      | Ghi ref thật, diễn tập thật, `pilot_arm` / `foreign_arm`, mở từng tài sản | Sửa engine, nới cổng, bịa ref                      |

Mục tiêu: code đủ chức năng trước. Khi có pháp lý, chỉ cấu hình dữ liệu. Không viết lại cửa.

## 2. Lệnh

| Lệnh              | Đóng khi                                                                                  | Được làm khi                                                           |
| ----------------- | ----------------------------------------------------------------------------------------- | ---------------------------------------------------------------------- |
| `Làm giai đoạn 4` | `PILOT-DAY`, `GATE-1`, `HOUSE-1`, `MIRROR-1`, `FILE-1`, `DRILL-1` xanh; test A–D vẫn xanh | Giai đoạn 3 và Bảo mật 4, 5, 6 đã đóng                                 |
| `Làm giai đoạn 5` | `ISO-6` và các cổng F xanh; test A–E vẫn xanh                                             | Giai đoạn 4 đã đóng theo test, chưa cần `pilot_open` trên máy vận hành |

“Đóng giai đoạn 4” nghĩa là bộ test E xanh trên database test. Không nghĩa là sổ Docker `vn` đã giao dịch, không nghĩa là đã có giấy phép.

Làm đúng mục “Thứ tự làm” của spec được trỏ. Giữ phí và thuế trên phiếu từ `POST /api/preview`.

## 3. Lập trình khi chưa có pháp lý

Được làm hết chức năng E rồi F:

- Cổng `authorization_record`, `pilot_arm`, `house_open`, `asset_go_live`, `daily_close`, filing, diễn tập.
- Sổ nhà cái, `pool_owed`, hạn mức, `source = house_bot`.
- Quoter nhà cái. Bot phản chiếu / LMSR / synthetic trader trên sổ đã cấp phép thì thoát.
- F: niêm phong database, phiên v2, `venue_id` trên khóa API đã có từ bot khách, `foreign_arm`, tách sổ `intl`.

Chưa có giấy phép vẫn phải viết **cửa từ chối**. Thiếu ref thì `PILOT_BLOCKED` hoặc `FOREIGN_BLOCKED`. Cửa đó là chức năng, không phải việc để sau.

Khi làm F trên repo hiện tại:

- Postgres local đang có cả `internal` và `vn`. `main` sổ đã cấp phép phải từ chối database chưa niêm phong hoặc còn sổ khác. Sửa compose / `db-init` trong lúc làm F, không để stack `vn` chết rồi dọn sau.
- `api_keys` đã có từ spec bot khách. Gắn `venue_id` vào bảng đó. Không tạo bảng khóa API thứ hai.
- Frontend, SDK, bot khách đổi sang phiên v2 cùng lúc với backend sổ `vn`.

## 4. Kiểm thử thoải mái, đúng chỗ

Test tự do chỉ trên đường test:

| Được                                                 | Chỗ                          |
| ---------------------------------------------------- | ---------------------------- |
| `cargo test` với `test-tools`, chain giả, sao kê giả | `apps/backend/tests/`        |
| Ref `fixture:…` và `test_fixture = true`             | Chỉ binary / router test     |
| `PILOT-DAY`, `ISO-6`, `GATE-1`, `GATE-F`             | Đúng mục kiểm thử của E và F |
| Sổ `internal` + `just backend` (`test-tools`)        | UI và bot thử giai đoạn A    |
| Hai Postgres testcontainers                          | `ISO-6B`                     |

Không dùng các chỗ sau để “test cho đã”:

| Cấm                                                               | Vì sao                                                                  |
| ----------------------------------------------------------------- | ----------------------------------------------------------------------- |
| Docker compose hiện tại, `VENUE_ID=vn`, binary không `test-tools` | Đây là binary vận hành. Fixture bị bỏ. `pilot_arm` phải `PILOT_BLOCKED` |
| `main` với `test-tools` và `VENUE_ID=vn`                          | Giai đoạn D đã bắt tiến trình này thoát                                 |
| Biến môi trường bật `pilot_open` / `house_enabled`                | Spec E cấm                                                              |
| Ghi `fixture:` vào database Docker vận hành                       | Làm bẩn sổ thật; binary không feature vẫn bỏ qua, nhưng dữ liệu đã sai  |
| Mở `BTC/VND` bằng faucet hoặc sửa cột `pilot_open`                | Phá `MINT-1` và cửa hai người                                           |

Muốn bấm tay luồng thí điểm trước khi có giấy phép: dựng harness test hoặc một database test riêng, binary `test-tools`, ref `fixture:`. Không dùng volume Postgres đang chạy cho khách local `vn`.

Sau mỗi lệnh, chạy lại bộ test giai đoạn đã đóng. F không được làm đỏ `PILOT-DAY` hay `DAY-1`.

## 5. Khi có pháp lý: chỉ cấu hình

Không có lệnh `Làm giai đoạn 4b`. Khi hồ sơ đủ, nhân sự làm trên cổng vận hành, binary không feature:

Sổ `vn`:

1. Hai người ghi `authorization_record` với ref thật, không tiền tố `fixture:`.
2. Ghi diễn tập restore và ví nóng đạt, số đo thật.
3. Ban hành `docs/ops/quy-trinh/tu-doanh.md` đúng câu spec E mục 5.4; `just procedures-check` khớp hash.
4. Đủ ba tài khoản ngân hàng `client`, `fee_tax`, `house`.
5. `pilot_arm`.
6. `house_open`, nạp vốn nhà cái đúng đường sao kê / địa chỉ `book = house`.
7. Pháp chế chốt ticker; ghi `asset_policies`, hạn mức, circuit breaker; `asset_go_live` từng thị trường.
8. Chạy quoter nhà cái với khóa ký ngoài worktree.

Sổ nước ngoài, khi có giấy phép sở tại:

1. Database riêng, niêm phong hồ sơ thật: quote, vùng, năm lưu, không dùng `intl` / `fixture-intl` trên máy vận hành.
2. `foreign_arm` với ref thật.
3. `tax_policies` nếu pháp chế đã chốt suất; chưa có dòng thì không thu.
4. Permit thanh khoản nếu được dùng nguồn ngoài; sổ `vn` vẫn cấm phản chiếu.

Nếu pháp chế đổi luật sản phẩm, viết spec mới. Không “cấu hình” bằng cách sửa matching engine.

## 6. Việc cấm

- Trộn `Làm giai đoạn 4` với `Làm giai đoạn 5` trong một tin nhắn.
- Bỏ cửa `PILOT_BLOCKED` / `FOREIGN_BLOCKED` cho dễ demo.
- Coi code E/F xong là được nhận tiền thật.
- Hard-code số giấy phép, quốc gia, hay suất thuế sở tại vào git.
- Đổi bút toán để lách thiếu HSM/MPC hoặc thiếu hồ sơ.
- Bật lại bot `BTC/USDC` trên sổ `vn` để có thanh khoản local.

## 7. Xong phần mềm khi

- Giai đoạn 4 và 5 đóng theo test.
- Máy vận hành `vn` chưa có ref thật thì `pilot_open` vẫn false, thị trường vẫn không `trading` theo cửa E.
- Có hồ sơ thật thì mục 5 chạy được mà không cần sửa code.

Phần lập trình giai đoạn 4 và 5 đã nằm trên nhánh. Lớp này không còn lệnh lập trình. Cấu hình pháp lý vẫn là mục 5 khi có hồ sơ thật.
