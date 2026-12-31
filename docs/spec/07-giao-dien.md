# Spec giao diện: lập trình theo đợt

Spec này chốt cách kênh khách và cổng nhân sự trông và vận hành. Nghiệp vụ, số dư và HTTP vẫn thuộc [khung sản phẩm](00-khung-san-pham.md). Thứ tự làm theo mục 9 của khung và spec giai đoạn tương ứng. Spec này không thêm loại lệnh, không mở đòn bẩy trên sổ Việt Nam, không đổi sổ cái.

Lập trình từ đợt 1 trở đi. Một đợt xong là một sản phẩm dùng được. Chưa có API của đợt sau thì dừng, không vẽ form giả và không dựng `apps/frontend_admin` cho có. Ra lệnh lập trình theo [spec lệnh](08-lenh-lap-trinh.md). Giai đoạn 1 của spec đó là đợt 1 và đợt 2 ở đây. Gỡ Turnkey và đăng nhập WebAuthn/passkey theo [09 lệnh bảo mật](09-lenh-bao-mat-vault-mpc.md) bước Bảo mật 5; không nhúng lại SDK ví SaaS ngoài lãnh thổ.

## 1. Thứ tự

| Đợt | Bắt đầu khi                                                                        | Làm                                                                   | Chưa được làm                                       |
| --- | ---------------------------------------------------------------------------------- | --------------------------------------------------------------------- | --------------------------------------------------- |
| 1   | Ngay, trên API đang chạy                                                           | Vỏ kênh khách, trang chủ, màn giao dịch, lệnh, số dư                  | Thuế trên phiếu, trang phí, nạp rút, công bố, admin |
| 2   | Giai đoạn B đã có `GET /api/kyc/application`, `GET /api/fees`, `POST /api/preview` | Trạng thái tài khoản, phí, thuế, nhãn cặp và tài khoản                | Nạp rút, công bố, admin                             |
| 3   | Giai đoạn C đã có nạp, rút, liên kết ngân hàng                                     | Thay câu giữ chỗ ở `/wallet` bằng form thật                           | Công bố, admin                                      |
| 4   | Giai đoạn D đã có route công khai ở mục 18.1 của spec giai đoạn D, trừ phí         | Công bố, quy trình, kiến thức, khiếu nại, footer                      | Admin                                               |
| 5   | Giai đoạn C đã đóng và `POST /ops/session` nhận chữ ký nhân sự                     | `apps/frontend_admin`, từng màn sau khi route `/ops` của màn đó đã có | —                                                   |

Đợt 2 là giai đoạn B, không phải C hay D. Đợt 4 và đợt 5 mới đụng giai đoạn D. Đợt 5 không thay cho đợt 1: cổng nhân sự chưa có thì kênh khách vẫn làm trước.

**Tên thư mục.** Kênh khách giữ `apps/frontend`. Cổng nhân sự, chỉ tạo ở đợt 5, là `apps/frontend_admin`. Giai đoạn D gọi cùng ứng dụng đó là `apps/ops`. Hợp đồng HTTP vẫn là cổng `/ops` trên `OPS_ADDR`. Không nhét admin vào một route của kênh khách.

## 2. Luật giữ suốt các đợt

1. **Một việc một chỗ.** Giao dịch, ví, hồ sơ, khiếu nại là các trang. Phiếu lệnh chỉ đặt lệnh.
2. **Số là nội dung.** Giá và tiền dùng `tabular-nums`, căn phải, cùng số chữ số thập phân của thị trường. Màu chỉ dành cho hướng giá và trạng thái nguy hiểm.
3. **Trạng thái là một câu tiếng Việt** ngay chỗ người sắp bấm. Mã API để cạnh câu, không thay câu.
4. **Chuyển động 120–160ms, một lần.** Không pulse vô hạn, không scale logo, không nền chuyển động. `prefers-reduced-motion` thì đổi màu tức thì, không nháy.
5. **Toast chỉ cho việc vừa xong hoặc lỗi vừa xảy ra.** Trạng thái kéo dài nằm trên trang.
6. **Mỗi app một base URL.** Kênh khách không gọi `/ops`. Admin không gọi `/api/trade`, `/api/drip`, `/api/admin`. Hai app không gửi Bearer của nhau.
7. **Faucet** chỉ khi `NEXT_PUBLIC_TEST_TOOLS=1`, nằm cuối menu tài khoản, có câu “Không có trên bản vận hành”. Mọi build của admin đều không có faucet.
8. **Số định danh và ảnh giấy tờ** không vào bảng, toast, URL, tiêu đề tab. Bearer và secret API không vào toast hay query string.

Việc spec này không nhận: đổi API, ứng dụng iOS và Android, tên thương mại, đòn bẩy trên sổ Việt Nam, màn tự doanh, passkey nhân sự. Chỗ gắn wordmark để trống đến khi có tên; trước đó chữ là “Sàn giao dịch”.

### 2.1 Màu, chữ, mật độ

Bản tối là bản giao. Khai báo token trong `apps/frontend` ở đợt 1. Đợt 5 khai báo lại trong `apps/frontend_admin`, không import CSS của kênh khách.

| Token       | Khách                   | Admin      | Dùng cho                                    |
| ----------- | ----------------------- | ---------- | ------------------------------------------- |
| `canvas`    | `#101412`               | `#0E1110`  | Nền trang                                   |
| `surface`   | `#171C19`               | `#151917`  | Thẻ, cột                                    |
| `surface-2` | `#1E2521`               | `#1C221F`  | Hàng hover, input                           |
| `line`      | `rgb(255 255 255 / 8%)` | cùng       | Viền 1px                                    |
| `text`      | `#E8EEE9`               | cùng       | Chữ chính                                   |
| `text-dim`  | `#8E9992`               | cùng       | Nhãn. Không dùng cho giá                    |
| `brand`     | `#D6B25E`               | cùng       | Wordmark, focus, liên kết. Không tô nút Mua |
| `up`        | `#3DDC97`               | khi có giá | Giá tăng, chiều mua                         |
| `down`      | `#E36A62`               | khi có giá | Giá giảm, chiều bán                         |
| `warn`      | `#E0B15A`               | cùng       | Chờ duyệt, hạn sắp tới                      |
| `danger`    | `#E36A62`               | cùng       | Ngắt, từ chối, lệch                         |
| `ok`        | `#3DDC97`               | cùng       | Đã duyệt, đã khớp, đối soát sạch            |

Nút Mua nền `up` chữ `#06281A`. Nút Bán nền `down` chữ `#2A0C0A`. Nút trung tính nền `surface-2`. Nút phá hủy của admin, từ đợt 5, viền `danger` và chỉ đặc màu sau khi đã nhập xác nhận.

Chữ: Geist và Geist Mono, thêm subset `latin-ext`. Giá cuối 20–24px mono semibold. Số trong bảng 12–13px mono. Nhãn phiếu 12px. Tiêu đề trang 20px. Nội dung 14px, line-height 1.5. Đơn vị đứng sau số, màu `text-dim`.

Khách: thang 4px, phiếu padding 16px, hàng sổ lệnh cao 22px, bo góc thẻ 8px và input 6px, không đổ bóng. Admin: hàng bảng cao 36px, padding ô 8px 12px.

Đổi giá thì nền hàng nháy `up` hoặc `down` ở 12% opacity trong 150ms.

## 3. Hiện trạng đợt 1 phải gỡ

Kênh khách đang là một route, `apps/frontend/src/app/page.tsx`.

| Chỗ                                                              | Việc ở đợt 1                                                                                                   |
| ---------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------- |
| `globals.css`: dither, scanline, viền `!important`               | Xóa `body::before`, `body::after`, `dither-strong`, quy tắc `*[class*="border"]`                               |
| Nền đen, tím, `--primary` tím                                    | Đổi sang token mục 2.1. `--primary` chỉ còn cho focus và liên kết, trỏ `brand`. Mua và bán dùng `up` và `down` |
| `layout.tsx`: `lang="en"`, font thiếu `latin-ext`, title `*`     | `lang="vi"`, title “Sàn giao dịch”                                                                             |
| `MarketHeader`: logo mở GitHub, `*` pulse, faucet cạnh đăng nhập | Thay bằng thanh mục 4.1                                                                                        |
| Lưới cao cố định 500px và 600px                                  | Thay bằng khung mục 4.4                                                                                        |
| `KycForm` và `FaucetDialog` trong `TradePanel`                   | Form sang `/account`. Faucet theo luật mục 2                                                                   |

## 4. Đợt 1. Vỏ kênh khách

API đang có là đủ: thị trường, sổ lệnh, đồ thị, đặt lệnh, hủy, số dư, lệnh và khớp của tôi. Giữ ước tính phí đang chạy trong `OrderSummary`. Chưa gọi `POST /api/preview` và chưa tắt nút gửi theo trạng thái hồ sơ. Việc đó là đợt 2.

### 4.1 Thanh trên

Cao 48px, dính khi cuộn, nền `canvas`, viền dưới `line`.

Trái: wordmark, bấm về `/`. Giữa, từ 768px: Thị trường, Giao dịch, Ví, Lệnh. Phải: tìm cặp, rồi chip tài khoản.

Tìm cặp bằng ô hoặc `⌘K` / `Ctrl+K`. Enter vào `/trade/{id}`. Không có cặp thì câu “Không có cặp này”.

Chip đợt 1 chỉ có hai trạng thái. Chưa phiên: nút “Đăng nhập”, luồng WebAuthn/passkey (không Turnkey). Đã phiên: tên hiển thị rút gọn, menu Ví, Hồ sơ, Thoát. Mục “Cấp số thử” chỉ khi cờ thử bật.

Chưa có mục Thêm. Phí, Công bố và Hỗ trợ chưa có trang.

### 4.2 Điều hướng nhỏ

Dưới 768px, thanh trên còn wordmark, tìm kiếm và chip. Đáy màn hình bốn mục: Thị trường, Giao dịch, Ví, Tài khoản. Cao 56px cộng `safe-area-inset-bottom`. Mục đang mở dùng chữ `text` và gạch `brand` 2px.

### 4.3 Route được tạo

| Đường             | Việc trong đợt này                                                                                                            |
| ----------------- | ----------------------------------------------------------------------------------------------------------------------------- |
| `/`               | Trang chủ mục 4.4                                                                                                             |
| `/markets`        | Cùng bảng, thêm ô lọc                                                                                                         |
| `/trade/[market]` | Màn giao dịch mục 4.5                                                                                                         |
| `/orders`         | Cùng dữ liệu panel dưới, thành một trang                                                                                      |
| `/wallet`         | Số dư khả dụng, đang khóa, tổng. Câu “Nạp và rút sẽ mở khi cổng tiền được bật.” Không input, không QR, không số tài khoản giả |
| `/account`        | Chuyển `KycForm.tsx` vào đây. Phiếu lệnh không còn import form này                                                            |

`/fees`, `/disclosures`, `/procedures`, `/learn`, `/support` chưa tạo. `not-found` viết lại bằng tiếng Việt và một đường về `/`.

Trang chủ không phải màn đặt lệnh. Phần đầu: một câu sàn giao dịch tài sản mã hóa bằng VND, cặp ưu tiên `BTC/VND` khi có, giá cuối, nút “Giao dịch”. Bên dưới là bảng cặp: mã, giá, và những cột API đang trả. Bấm một hàng mở `/trade/[market]`. Dưới 768px mỗi hàng thành hai dòng, không kéo ngang.

### 4.4 Màn giao dịch

Đường `/trade/[market]`. Cao `100dvh` trừ thanh trên. Không đặt `h-[600px]`.

Từ 1280px:

```text
[ Ticker 40px                                              ]
[ Đồ thị, phần còn lại | Sổ lệnh 300px | Phiếu 360px      ]
[ Lệnh và số dư, cao 280px, kéo được 200–480px            ]
```

Kéo được biên giữa đồ thị và sổ, và biên trên của panel dưới. Nhớ trong `localStorage` của kênh khách. Menu ticker có “Đặt lại bố cục”. Từ 1024px đến 1279px, sổ lệnh thành tab trên đồ thị, phiếu vẫn cột phải.

Ticker một hàng: mã `BTC/VND` mở tìm cặp, giá cuối, các số API đang trả. Giá đổi thì nháy theo mục 2.1. Nếu `getFees` đã trả `upcoming`, giữ một dòng “Từ ngày …: maker … bps, taker … bps”. Không suy phí từ bài viết.

Sổ lệnh giữ component hiện có, đổi vỏ. Giá và khối lượng căn phải. Thanh độ sâu là `up` hoặc `down` ở 10% opacity. Bấm một hàng điền giá limit qua `usePriceSelection`. Tab “Khớp” trong cùng cột là giao dịch công khai. “Khớp của tôi” nằm ở panel dưới.

TradingView giữ. Nền trùng `canvas`, nến dùng `up` và `down`. `useOrderLines` giữ. Không phủ dither lên iframe.

Phiếu, từ trên xuống:

1. Limit / Market. Chưa có `ioc`, `fok`, `post_only` thì không vẽ nút.
2. Mua / Bán. Đổi chiều không xóa giá đã gõ.
3. “Khả dụng” của đúng chiều. Số dư không phải nút faucet.
4. Giá khi limit. Market ẩn ô giá và ghi “Khớp với giá đang có trên sổ, trong trần lệch.”
5. Khối lượng, mốc 25, 50, 75, 100 phần trăm số dư chiều đó.
6. Khối xem trước đang có trong `OrderSummary`: tổng và phí. Chưa có dòng thuế.
7. Nút “Mua BTC” hoặc “Bán BTC”. Đã đăng nhập thì vẫn gửi lệnh như hiện tại.

Chưa đăng nhập, nút là “Đăng nhập để đặt lệnh”. Lỗi hiện trên nút, bằng tiếng Việt. Gửi xong thì một dòng “Đã vào sổ”, xóa ô khối lượng, giữ chiều và loại lệnh.

Dưới 1024px không xếp ba khối 500px. Tab Đồ thị, Sổ, Đặt lệnh. Mặc định là Đặt lệnh. Nút gửi dính đáy vùng tab, phía trên thanh 56px. “Lệnh” mở sheet cao 80% với tab Lệnh mở, Lịch sử, Số dư.

Panel dưới: Lệnh mở, Lịch sử lệnh, Khớp của tôi, Số dư. Hủy một lệnh trên hàng. “Hủy tất cả” có câu xác nhận đếm số lệnh. Cột lệnh mở có chữ Mua hoặc Bán, kèm màu. Tab trống có một câu và một việc tiếp, ví dụ “Chưa có lệnh mở”.

Phím, khi không đứng trong ô nhập: `B` / `S` chọn chiều, `L` / `M` chọn loại, `/` tìm cặp, `Esc` đóng tìm kiếm hoặc xác nhận hủy. Menu ticker có hàng “Phím tắt”.

### 4.5 Xong đợt 1

Xem trên trình duyệt ở 1280px và 390px.

| Mã    | Việc phải thấy                                                                                 |
| ----- | ---------------------------------------------------------------------------------------------- |
| UI-1  | Không còn dither, scanline, `*` nhấp nháy                                                      |
| UI-2  | 390px: ba tab, nút gửi không bị thanh đáy che                                                  |
| UI-3  | 1280px: đồ thị, sổ và phiếu cùng một khung, không cuộn cả trang để tới nút Mua                 |
| UI-4  | Bấm một mức giá trên sổ điền vào ô giá limit                                                   |
| UI-7  | Build không `NEXT_PUBLIC_TEST_TOOLS`: không chữ faucet, không gọi `/api/drip`                  |
| UI-13 | `/wallet` không có form nạp hay rút. `/account` chứa form hồ sơ. Phiếu lệnh không chứa form đó |
| UI-14 | Không có route `/fees`, `/disclosures`, `/support`, và không có thư mục `apps/frontend_admin`  |

## 5. Đợt 2. Hồ sơ, phí, thuế

Chỉ bắt đầu khi giai đoạn B phục vụ ba route: `GET /api/kyc/application`, `GET /api/fees`, `POST /api/preview`. Preview là nguồn số khách nhìn thấy. `useOrderEstimate.ts` không còn nhân giá bằng số thực. Trong lúc chờ preview, khối ước tính ghi “Đang tính” và nút gửi tắt. Không thế bằng phép nhân tạm.

### 5.1 Chip và phiếu

Chip tài khoản đổi theo trạng thái hồ sơ:

| Trạng thái            | Chip                    | Bấm vào                |
| --------------------- | ----------------------- | ---------------------- |
| Chưa phiên            | “Đăng nhập”             | WebAuthn / passkey     |
| `draft`               | “Mở hồ sơ”              | `/account`             |
| `in_review`           | “Đang xét duyệt”        | `/account`             |
| `approved`            | Tên rút gọn             | Menu: Ví, Hồ sơ, Thoát |
| `restricted`          | “Bị hạn chế” màu `warn` | `/account`             |
| `suspended`, `closed` | Câu tương ứng           | `/account`             |

Phiếu vẫn hiện để đọc giá. Nút gửi đổi như sau. Đây là lúc UI-5 bắt đầu có hiệu lực.

| Trạng thái                         | Nút                     | Câu dưới nút                                                           |
| ---------------------------------- | ----------------------- | ---------------------------------------------------------------------- |
| Chưa đăng nhập                     | “Đăng nhập để đặt lệnh” | —                                                                      |
| `draft`                            | “Mở hồ sơ để giao dịch” | Dẫn `/account`                                                         |
| `in_review`                        | Tắt, “Đang xét duyệt”   | “Bạn sẽ đặt được lệnh khi hồ sơ được duyệt.”                           |
| `restricted` không cờ đóng vị thế  | Tắt                     | “Tài khoản đang bị hạn chế.”                                           |
| `restricted` có cờ đóng vị thế     | Bán bật, Mua tắt        | “Chỉ bán để đóng phần đang có.”                                        |
| Thị trường không `trading`         | Tắt                     | Câu theo trạng thái, ví dụ “Thị trường đang ngắt, chưa nhận lệnh mới.” |
| `foreign_only` và khách trong nước | Tắt                     | “Cặp này chỉ dành cho nhà đầu tư nước ngoài.”                          |

Cờ đóng vị thế chỉ hiện khi API đã trả cờ đó. Chưa có thì hàng `restricted` dùng câu hạn chế chung.

Khối xem trước thêm tiền phí và, với lệnh bán, tiền thuế từ `tax_amount`. Cá nhân và tổ chức nước ngoài: “Thuế khấu trừ 0,1%”. `tax_treatment = cost_basis`: “Không khấu trừ tại lệnh. Giá vốn được ghi để quyết toán.”

Ticker thêm chip trạng thái thị trường bằng lời Việt: Đang giao dịch, Chỉ đặt maker, Tạm ngắt, Chỉ rút, Chờ niêm yết, Đã hủy niêm yết. Cặp `foreign_only` có nhãn “Nhà đầu tư nước ngoài” trên bảng và trên ticker. Khi `halt`, một dải trên đồ thị nói “Thị trường đang ngắt. Lệnh mở vẫn còn trên sổ.” Đồ thị vẫn xem được.

Menu “Thêm” xuất hiện, mới có một mục Phí.

### 5.2 Trang phí và trang tài khoản

`/fees` đọc `GET /api/fees`. Bảng maker, taker, ngày hiệu lực, theo cặp. Khối riêng cho biểu đã công bố chưa tới ngày. Không hard-code bps.

`/account` xếp thẻ:

1. **Trạng thái.** Một câu, mã để phụ, mốc thời gian nếu API trả.
2. **Hồ sơ.** Các `party_kind` giai đoạn B đã nhận. Gửi xong thì form chỉ đọc và chip thành “Đang xét duyệt”. Ảnh đã nộp xem ở dạng che bớt số. Không nút tải file gốc.
3. **Thiết bị.** Danh sách thiết bị API đã ghi, nút đóng phiên khác nếu route đóng phiên đã có.

Chưa có thẻ ngân hàng, chưa có khóa API. Khóa API làm khi route PRD-U7 có: ba quyền đọc, giao dịch, rút; rút mặc định tắt; secret hiện một lần. Không làm thẻ đó trong đợt 2 nếu route chưa có.

### 5.3 Xong đợt 2

| Mã    | Việc phải thấy                                                                                       |
| ----- | ---------------------------------------------------------------------------------------------------- |
| UI-5  | Chưa `approved`: phiếu không có form giấy tờ, nút dẫn `/account` hoặc tắt đúng bảng mục 5.1          |
| UI-6  | Lệnh bán hiện thuế khi preview trả về. Preview chưa về thì nút gửi tắt, không hiện số tự tính        |
| UI-15 | `/fees` khớp `GET /api/fees`, gồm biểu `upcoming`. Tắt preview trên trình duyệt thì không còn số phí |

## 6. Đợt 3. Nạp và rút

Chỉ bắt đầu khi giai đoạn C đã có nạp VND, nạp tài sản mã hóa, rút, và liên kết ngân hàng. Thay câu giữ chỗ ở `/wallet`. Giữ nguyên bảng số dư của đợt 1.

`/wallet` có ba vùng: số dư, nạp và rút, lịch sử chuyển. VND đứng đầu. Tổng quy đổi VND chỉ khi có giá khớp gần nhất của cặp `TAI_SAN/VND`. Không ước bằng đồng khác.

Nạp và rút là hai tab của một tài sản đã chọn.

**Nạp VND.** Tên tài khoản nhận, số tài khoản, ngân hàng, nội dung đúng mã tham chiếu, nút sao chép từng trường. Câu “Chỉ ghi có khi tên chủ tài khoản, số tài khoản và nội dung khớp.” Nhà đầu tư nước ngoài thêm câu tài khoản chuyên dùng. Không có nút “tôi đã chuyển”.

**Nạp tài sản mã hóa.** Địa chỉ, mạng, số xác nhận, QR. Cảnh báo sai mạng là một câu màu `warn` đặt trên địa chỉ.

**Rút.** Số lượng, đích đã liên kết, người thụ hưởng khi API đòi họ tên và địa chỉ. Xem trước phí mạng, số thực nhận, hạn mức ngày còn lại. Nút tắt khi đích chưa sàng lọc xong hoặc khi rút của tài sản đang ngắt. Mỗi yêu cầu là một dòng thời gian: đã khóa, chờ duyệt, đã phát, đủ xác nhận, hoàn tất, hoặc từ chối và đã mở khóa. Không hiện tên nhân sự đã duyệt.

`/account` thêm thẻ ngân hàng. Khách trong nước liên kết tài khoản đứng tên mình. Khách nước ngoài có đúng một tài khoản chuyên dùng; form không cho thêm tài khoản thứ hai.

### 6.1 Xong đợt 3

| Mã    | Việc phải thấy                                                                     |
| ----- | ---------------------------------------------------------------------------------- |
| UI-16 | Nạp VND hiện đúng tài khoản và nội dung tham chiếu API trả, không có nút tự ghi có |
| UI-17 | Rút khi API báo ngắt thì nút tắt và có câu. Khách không thấy tên người duyệt       |
| UI-18 | Khách nước ngoài không thêm được tài khoản ngân hàng thứ hai                       |

## 7. Đợt 4. Trang công khai của giai đoạn D

Chỉ bắt đầu khi các route khách ở mục 18.1 spec giai đoạn D đã phục vụ, trừ `GET /api/fees` vì trang phí đã có từ đợt 2. Đọc đúng những route đó. Không lấy số phí từ một bài viết.

| Đường                               | Việc                                                                                     |
| ----------------------------------- | ---------------------------------------------------------------------------------------- |
| `/disclosures`, `/disclosures/[id]` | Danh sách ngày, loại, tiêu đề. Trang chi tiết là bản đã xuất bản. Sự cố có mốc thời gian |
| `/procedures/[code]`                | Chỉ năm mã được đăng. Mã route trả 404 thì không có liên kết                             |
| `/learn`                            | Bài `kind = knowledge`, không trộn với sự cố                                             |
| `/support`                          | Mở khiếu nại: chủ đề và nội dung, không trường số giấy tờ. Sau khi gửi, hiện mã vụ       |
| `/support/[id]`                     | Trạng thái, hạn, kết quả. Vụ không phải của mình là 404, câu “Không tìm thấy vụ này”     |

Menu Thêm thêm Công bố và Hỗ trợ. Footer mọi trang khách, 12px `text-dim`: Phí, Công bố, Quy trình, Kiến thức, Hỗ trợ, và một câu sàn không cam kết lợi nhuận. Footer không có faucet, không có liên kết GitHub của repo.

### 7.1 Xong đợt 4

| Mã    | Việc phải thấy                                                                                  |
| ----- | ----------------------------------------------------------------------------------------------- |
| UI-19 | Footer không có liên kết tới mã quy trình mà `GET /api/procedures/{code}` trả 404               |
| UI-20 | Gửi khiếu nại xong thấy mã vụ. Mở mã của người khác thì câu không tìm thấy, không thấy nội dung |

## 8. Đợt 5. Cổng nhân sự

Chỉ bắt đầu khi giai đoạn C đã đóng và `POST /ops/session` nhận chữ ký nhân sự. Tạo `apps/frontend_admin`, Next.js, cổng dev 3001, `OPS_BASE_URL` trỏ `OPS_ADDR`, `lang="vi"`. Không import `apps/frontend`. Không nhúng SDK ví SaaS của khách (Turnkey đã loại trừ).

Làm từng mục dưới theo đúng thứ tự. Route của mục đó chưa có thì dừng ở mục trước. Giao diện một mục xong không đợi đủ mười màn mới giao.

Thứ tự này bám mục 21 của spec giai đoạn D: phiên trước, rồi hồ sơ và biểu phí, rồi thị trường, rồi giám sát, rồi khiếu nại và công bố, rồi báo cáo.

### 8.1 Khung và phiên

Màn đăng nhập một cột, rộng 420px. Wordmark, câu “Cổng nhân sự”, nút “Ký và vào”. Ký `personal_sign`, miền `ops-session`. Sai địa chỉ hoặc chưa là nhân sự: “Không có quyền vào cổng này.” Không gợi ý địa chỉ nào tồn tại.

Header 48px khi đã vào: sổ `vn`, tên, chip vai trò, thời gian phiên còn lại, Thoát. Dưới 30 phút thì đồng hồ màu `warn`. Hết 8 giờ thì xóa token, về đăng nhập, câu “Phiên đã hết hạn. Đăng nhập lại.” Không gia hạn ngầm. Mất mạng hoặc 401 cũng xóa token. Số liệu hồ sơ không giữ trong bộ nhớ sau khi rời phiên.

Nhân sự còn trong `staff_cool_off_seconds` vào được cổng. Mọi nút duyệt tắt, câu “Chưa được duyệt trong 24 giờ đầu.”

Thanh trái 232px. Mục không thuộc vai trò thì không vẽ. Gõ URL thì trang “Bạn không có vai trò này”, không gọi API chi tiết.

| Mục                  | Vai trò            | Route app         | Làm ở mục                                  |
| -------------------- | ------------------ | ----------------- | ------------------------------------------ |
| Việc hôm nay         | Mọi vai trò đã vào | `/`               | 8.1, số liệu thêm dần khi màn tương ứng có |
| Hồ sơ khách          | `kyc`              | `/kyc`            | 8.2                                        |
| Thị trường           | `market`           | `/markets`        | 8.3                                        |
| Hàng rút             | `withdrawals`      | `/withdrawals`    | 8.4                                        |
| Đối soát             | `reconciliation`   | `/reconciliation` | 8.4                                        |
| Cảnh báo             | `compliance`       | `/surveillance`   | 8.5                                        |
| Khiếu nại            | `support`          | `/complaints`     | 8.6                                        |
| Quy trình và công bố | `legal`            | `/publications`   | 8.6                                        |
| Nhân sự              | `legal`            | `/staff`          | 8.7                                        |
| Báo cáo              | `legal`            | `/reports`        | 8.7                                        |
| Kỹ thuật             | `engineering`      | `/engineering`    | 8.7                                        |

`/` liệt kê số việc người đó làm được. `engineering` không thấy số hồ sơ và không thấy số cảnh báo. Mỗi số dẫn tới đúng hàng.

### 8.2 Hồ sơ, biểu phí, khối hai người

Làm khối “Hai người duyệt” một lần ở đây, rồi các mục sau dùng lại.

```text
Chỗ 1    đã ghi    tên, vai trò, giờ     khóa
Chỗ 2    trống     “Cần một người khác, vai trò …”
[ Lý do, nếu cửa đòi lý do ]
[ Nút của đúng chỗ mình được đứng ]
```

Người đã đứng chỗ 1 thấy chỗ 2 tắt, câu “Bạn đã đứng chỗ thứ nhất.” Không có nút gộp hai actor. Người thứ hai bấm “Xác nhận chỗ thứ hai”. Xong, việc rời hàng chờ và hiện trong lịch sử với đủ hai tên.

`SELF_APPROVAL`: “Không được duyệt cả hai chỗ.” `ROLE_FORBIDDEN`: “Vai trò của bạn không làm việc này.” `APPROVAL_NEEDS_SECOND`: “Hồ sơ này cần người thứ hai.”

Một cửa một người, như ngắt một thị trường, không dùng khối này. Một nút, một lý do, một tên.

Lý do mọi cửa: bắt buộc, tối đa 200 ký tự, cấm 9 chữ số liên tiếp, đúng `validate_reason`. Ô đếm ký tự. Lỗi hiện trước khi gọi server.

Hàng hồ sơ `in_review`: mã tài khoản rút gọn, loại chủ thể, lúc nộp, cờ sàng lọc bằng chữ Việt (`clear`, `hit_pep`, `inconclusive`, `hit_sanctions`). Không cột số giấy tờ, không tên đầy đủ.

Mở hồ sơ gọi `POST /ops/kyc/view`. Ảnh có watermark tên nhân sự và giờ, là lớp phủ trên trình duyệt. Không nút tải. Đóng trang thì bỏ ảnh. Không đưa ảnh vào state toàn cục.

`hit_sanctions` không có nút lên `approved`. `hit_pep` và `inconclusive` chỉ đi qua hai người `kyc`.

Đề xuất và duyệt biểu phí là hai chỗ `market` trên cùng khối. Người đề xuất không duyệt đề xuất của mình.

### 8.3 Thị trường

Mỗi hàng: cặp, trạng thái, diện nhà đầu tư, người đã đưa vào `halt` nếu đang ngắt. Cạnh trạng thái đúng mục 7.1 spec giai đoạn D.

Ngắt: một `market`, có lý do, nút viền đỏ “Ngắt”. Câu “Lệnh mở giữ nguyên. Khách không đặt thêm được.”

Mở lại: người đã ngắt thấy nút tắt và tên mình. Người `market` khác thấy “Mở lại giao dịch”.

Hủy lệnh mở chỉ khi đang `halt`, qua hai người. Nút đếm số lệnh. Kết quả là một số, không liệt kê khách.

`pending_notice` sang `trading` chỉ bật khi đủ hồ sơ mục 6.4 giai đoạn D. Thiếu mục nào thì liệt kê mục đó. Không có dropdown nhảy trạng thái.

Ngắt cả sổ và mở cờ sổ nằm đầu trang, tách khỏi từng cặp. Câu trên nút mở cờ nói rõ từng thị trường không tự về `trading`.

### 8.4 Hàng rút và đối soát

Hàng rút: mã, tài sản, số lượng, đích rút gọn, ngưỡng, thời điểm, trạng thái. Ngăn duyệt hiện đủ đích và số lượng, gọi `approve_withdrawal`. Không ô sửa số lượng, không ô cộng số dư.

Đối soát: sổ cái, ví hoặc ngân hàng, chênh, lần ghi, đang ngắt rút hay không. Lệch quá ngưỡng thì dải `danger`. Gỡ ngắt là hai `reconciliation`, chỉ khi hàng đối soát mới nhất sạch và mới hơn lần ngắt. Nút tắt thì nói điều kiện nào chưa đạt.

Khoản nạp VND chưa khớp: mã ngân hàng, số tiền, nội dung, bốn số cuối, tên chủ, trạng thái. Khớp lại hoặc hoàn trả là hai `reconciliation`. Nút khớp lại tắt khi tên hoặc số chưa chỉ đúng một khách. `support` thấy cùng danh sách trên khiếu nại, không có nút chuyển tiền.

Quét phí và thuế VND là việc riêng: số được quét, trạng thái sao kê hai chiều, nút yêu cầu. Không ô nhập số lớn hơn phần đã thu. Hai người khi hàm đòi hai người.

### 8.5 Cảnh báo

Bảng mã, mẫu, thời điểm, đang mở hay đã có disposition. Disposition là dòng mới: kết luận, lý do, nút đóng. Không sửa dòng cũ, không nút xóa. Không có lối nào từ màn này sang một trang khách nhìn thấy tên mẫu.

Cờ đóng vị thế nằm trong ngăn tài khoản, vai trò `compliance`. Câu “Bán để đóng phần đang có vẫn được. Mua và rút không được.”

### 8.6 Khiếu nại, quy trình, công bố

Khiếu nại: chưa nhận, đang xử lý, đã đóng. Nhận việc gọi assign. Nút tắt nếu tên hiển thị của mình nằm trong thân vụ, và nói lý do. Đóng vụ cần kết quả. Không lối sang ảnh giấy tờ hay sang cảnh báo. Khiếu nại nạp VND hiện danh sách khoản chưa khớp để đối chiếu trước khi đóng.

`legal` thấy đủ mười quy trình và trạng thái. Bản chưa `issued` không có nút “xem như khách”. Công bố và sự cố dùng đủ trường giai đoạn D, gồm `customer_impact`.

Sự cố có `customer_impact` mà chưa công bố thì header của người có mục này hiện đồng hồ 24 giờ. Quá hạn thì chữ “Đã quá hạn công bố.” Không có nút gửi email cơ quan.

### 8.7 Nhân sự, báo cáo, kỹ thuật

Tạo nhân sự, cấp và gỡ vai trò: hai `legal`, người được cấp không phải một trong hai. Danh sách vai trò là các dòng sự kiện, mới nhất ở trên. Không dropdown ghi đè.

Báo cáo tháng và xuất mười nhóm là hai nút. Câu trên nút nói đích file nằm ngoài repo. Gói hồ sơ khi `assessment_ref` trống thì ghi “Chưa thẩm định cấp độ 4.” Không câu nào trên UI nói hệ thống đã đạt cấp độ 4.

`engineering` thấy chỉ số và nhật ký kỹ thuật đã được phép. Không bảng khách, không cảnh báo, không ảnh.

### 8.8 Xong đợt 5

| Mã    | Việc phải thấy                                                                      |
| ----- | ----------------------------------------------------------------------------------- |
| UI-8  | Admin ở origin khác, không có menu của kênh khách                                   |
| UI-9  | `support` không thấy mục Hồ sơ. Vào `/kyc` bằng URL thì trang từ chối, không có ảnh |
| UI-10 | Người đã đứng chỗ 1 không bấm được chỗ 2 trên cùng một đề xuất phí                  |
| UI-11 | Lý do 9 chữ số liên tiếp không gửi, lời Việt hiện tại ô                             |
| UI-12 | Hết hạn phiên đưa về đăng nhập và không còn số liệu hàng chờ                        |

Các mã này không thay test `ISO-D`, `DUAL-1` hay `DAY-1`.

## 9. Chưa chốt

- Tên thương mại, wordmark, favicon. Đợt 1 và đợt 5 đều có chỗ gắn. Chưa có tên thì chữ là “Sàn giao dịch”.
- Bản sáng làm mặc định hay chỉ là tùy chọn. Khi làm, đảo `canvas` và `text`, giữ `up`, `down`, `brand`.
- Kéo bố cục màn giao dịch là một phần của đợt 1. Nếu kéo gây lỗi, khóa khung ở mục 4.4 và bỏ tay cầm.
- Watermark ảnh KYC ở đợt 5 là lớp phủ trên trình duyệt. Đốt dấu vào file là việc của API, khi pháp chế đòi.
