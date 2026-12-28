# Spec khung: hoàn thiện sàn CEX

Tài liệu này là khung sản phẩm và kỹ thuật để đưa repo hiện tại thành một sàn giao dịch tài sản mã hóa tập trung (CEX), vận hành được trong thí điểm tại Việt Nam và tách được thành pháp nhân quốc tế sau này. Đây là spec để lập kế hoạch và chia việc, chưa phải thiết kế chi tiết từng API.

Bộ đọc theo vai trò nằm ở [12 tài liệu cốt lõi](../core/README.md). Khi bộ đó và spec giai đoạn đang làm lệch nhau, spec giai đoạn thắng cho đến khi giai đoạn đóng.

**Không phải tư vấn pháp lý.** Các ràng buộc dưới đây được rút từ văn bản công khai đến ngày 3/12/2026. Trước khi nộp hồ sơ hoặc nhận tiền thật, bộ phận pháp chế phải đối chiếu bản gốc và ý kiến của Ủy ban Chứng khoán Nhà nước, Bộ Tài chính, Ngân hàng Nhà nước, Bộ Công an.

Văn bản neo:

| Văn bản                                                                                                         | Việc spec bám vào                                                                                                   |
| --------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------- |
| Luật Công nghiệp công nghệ số 71/2025/QH15, hiệu lực 01/01/2026 (văn bản hợp nhất 20/VBHN-VPQH 2026)            | Tài sản mã hóa là tài sản; quản lý gồm phát hành, sở hữu, an ninh mạng, phòng chống rửa tiền, điều kiện kinh doanh  |
| Nghị quyết 05/2025/NQ-CP, hiệu lực 09/09/2025, thí điểm 5 năm, sau đó tiếp tục áp dụng đến khi có luật thay thế | Cấp phép, vốn, nhân sự, quy trình, VND, tách tài sản, lưu trữ, báo cáo                                              |
| Quyết định 96/QĐ-BTC ngày 20/01/2026                                                                            | Thủ tục nộp hồ sơ cấp phép                                                                                          |
| Thông tư 32/2026/TT-BTC, hiệu lực 27/03/2026                                                                    | VAT, TNDN, TNCN trên chuyển nhượng và kinh doanh tài sản mã hóa                                                     |
| Luật Phòng, chống rửa tiền 14/2022/QH15                                                                         | Sàn bị đối xử như tổ chức tài chính; ngưỡng nhận biết khách hàng giao dịch không thường xuyên tương đương 1.000 USD |
| Luật Bảo vệ dữ liệu cá nhân 91/2025/QH15, hiệu lực 01/01/2026, và Nghị định 356/2025/NĐ-CP                      | KYC gồm dữ liệu cơ bản và dữ liệu nhạy cảm                                                                          |
| Luật An ninh mạng 116/2025/QH15, hiệu lực 01/07/2026, cùng pháp luật an toàn thông tin mạng                     | Hệ thống phải đạt cấp độ 4 trước khi vận hành (NQ 05, Điều 8 khoản 7)                                               |

## 1. Sản phẩm đích

Sản phẩm đích là sàn giao dịch giao ngay (spot) có sổ lệnh trung tâm, lưu ký, nạp rút tiền đồng và tài sản mã hóa, định danh khách hàng, giám sát giao dịch, thuế và báo cáo quản lý nhà nước.

Một mã nguồn, nhiều sổ sách. Sổ Việt Nam và sổ nước ngoài không dùng chung số dư, không dùng chung hàng chờ rút, không khớp lệnh chéo.

Phạm vi giấy phép Việt Nam theo NQ 05, Điều 3 khoản 3, gồm bốn việc. Spec xếp ưu tiên như sau:

1. Tổ chức thị trường giao dịch: bắt buộc cho phiên bản vận hành.
2. Lưu ký tài sản mã hóa: bắt buộc, vì sàn giữ tài sản khách hàng.
3. Tự doanh: có, nhưng là sổ riêng, phục vụ tạo thanh khoản, có kiểm soát xung đột lợi ích.
4. Nền tảng phát hành tài sản mã hóa: giai đoạn sau. Tài sản phát hành mới chỉ chào bán cho nhà đầu tư nước ngoài và chỉ được giao dịch giữa nhà đầu tư nước ngoài.

Phái sinh, đòn bẩy, cho vay ký quỹ và sản phẩm cấu trúc nằm ngoài thí điểm Việt Nam. Chúng chỉ được mở ở pháp nhân nước ngoài khi giấy phép sở tại cho phép.

## 2. Hiện trạng repo và khoảng trống

Repo đã có lõi của một sàn giao ngay nội bộ:

| Đã có                                                                        | Chỗ trong repo                          | Giữ lại                                 |
| ---------------------------------------------------------------------------- | --------------------------------------- | --------------------------------------- |
| Sổ lệnh trong bộ nhớ, ưu tiên giá–thời gian, khớp liên tục, khớp một phần    | `apps/backend/src/engine/`              | Có. Đây là lõi                          |
| Khóa số dư trước khi vào sổ (`amount` và `open_interest`)                    | PostgreSQL `balances`, `engine/mod.rs`  | Có. Đổi thành bút toán sổ cái           |
| Lệnh limit, market; hủy một lệnh; hủy hết                                    | `models/domain.rs`, `api/rest/trade.rs` | Có. Bổ sung loại lệnh                   |
| Chống tự khớp: người mua và người bán phải khác nhau                         | ràng buộc `trades`                      | Có. Nâng thành luật tự doanh            |
| Thị trường, token, tick, lot, min size, phí maker/taker theo bps             | migration `20251020040857_init.sql`     | Có. Gắn thêm `venue` và diện nhà đầu tư |
| Nến OHLCV trên ClickHouse                                                    | `db/ch/`                                | Có                                      |
| REST + WebSocket + SDK Rust/TypeScript                                       | `api/`, `packages/sdk-*`                | Có. Thêm lớp danh tính và phân quyền    |
| Giao diện giao dịch, TradingView, đăng nhập WebAuthn/passkey (không Turnkey) | `apps/frontend/`                        | Có, sau lớp KYC                         |
| Bot phản chiếu sổ Hyperliquid và khung bot                                   | `apps/bots/`                            | Có, chuyển sang sổ tự doanh             |

Khoảng trống chặn việc nhận tiền thật:

- Người dùng là một địa chỉ ví. API đọc lệnh và số dư nhận `user_address` không kiểm tra chữ ký. Chưa có một tài khoản pháp lý cho một sàn.
- Số dư là hai cột số, chưa phải sổ cái kép. Chưa tách tiền khách, tiền sàn, phí, thuế, tài sản đang chuyển.
- `drip` và `admin` faucet mint số dư. Không được có trên bản vận hành.
- Chưa có nạp, rút, ví nóng/ấm/lạnh, đối soát on-chain.
- Chưa có VND, tài khoản ngân hàng, đối soát tài khoản chuyên dùng của nhà đầu tư nước ngoài.
- Chưa có KYC, phân loại nhà đầu tư, sàng lọc cấm vận, giám sát giao dịch, nhật ký bất biến, lưu trữ 10 năm tại Việt Nam.
- Matching engine xử lý tuần tự một luồng, chưa có write-ahead log. README đã ghi nhận các việc này: WAL, khớp đồng thời nhiều thị trường, đo lường, sao lưu, ưu tiên hủy lệnh và ưu tiên kênh tạo thanh khoản.
- Chưa có công bố phí, thông báo đổi phí trước 30 ngày, báo cáo tháng cho Bộ Tài chính, Ngân hàng Nhà nước và Bộ Công an.

## 3. Ràng buộc thiết kế từ thí điểm Việt Nam

Những điều sau là luật sản phẩm của sổ Việt Nam. Vi phạm một điều là không được đưa bản đó vào vận hành.

**Đồng thanh toán là VND.** Chào bán, phát hành, giao dịch và thanh toán tài sản mã hóa thực hiện bằng đồng Việt Nam (NQ 05, Điều 4 khoản 7). Cặp giao dịch trên sổ Việt Nam là `TAI_SAN/VND`. USDT, USDC và các cặp crypto/crypto không phải cặp niêm yết của sổ này. Stablecoin nếu được đưa vào giao dịch thì là tài sản cơ sở, mua bán bằng VND, và phải được báo cáo khi lựa chọn niêm yết.

**Một khách hàng, một tài khoản tại sàn này.** Khách được mở tài khoản ở nhiều tổ chức được cấp phép, nhưng tại mỗi tổ chức chỉ một tài khoản (Điều 16).

**Tách tài sản.** Tiền và tài sản mã hóa của khách tách khỏi tài sản của sàn, kể cả sổ tự doanh (Điều 15 khoản 2 điểm a).

**Định danh trước khi giao dịch.** Sàn xác minh danh tính người mở tài khoản. Giao dịch không thường xuyên từ mức tương đương 1.000 USD vẫn phải nhận biết khách hàng. Theo dõi liên tục và báo cáo giao dịch đáng ngờ như tổ chức tài chính.

**Hai lớp tài sản.** Tài sản mã hóa sàn lựa chọn để đưa vào giao dịch (BTC và các tài sản đã tồn tại) khác với tài sản do tổ chức Việt Nam phát hành trên nền tảng của sàn. Tài sản phát hành mới chỉ bán và chỉ khớp giữa nhà đầu tư nước ngoài (Điều 6). Nhà đầu tư trong nước được lưu ký, mua, bán tài sản mã hóa họ đang nắm (Điều 7). Bộ máy khớp lệnh phải biết diện nhà đầu tư của từng thị trường.

**Phí chỉ thu theo biểu giá đã công bố.** Đổi biểu giá phải báo khách ít nhất 30 ngày trước. Không phát sinh khoản thu ngoài biểu giá (Điều 15 khoản 2 điểm e).

**Lưu trữ tại Việt Nam ít nhất 10 năm** (Điều 15 khoản 2 điểm l): lịch sử giao dịch; người khởi tạo và người thụ hưởng gồm tối thiểu họ tên, địa chỉ, địa chỉ ví; lịch sử thiết bị hoặc địa chỉ IP; thông tin thiết bị; hồ sơ mở tài khoản; tài khoản ngân hàng liên kết.

**Báo cáo.** Ngày 10 hàng tháng: tình hình thị trường tháng trước gửi Bộ Tài chính, Ngân hàng Nhà nước, Bộ Công an. Riêng đợt phát hành cũng báo cùng kỳ. Niêm yết hoặc rút một tài sản phải báo ba cơ quan này. Sự cố công nghệ ảnh hưởng giao dịch của khách phải công bố trong 24 giờ. Sửa quy trình Điều 8 khoản 6 chỉ ban hành sau khi có ý kiến Bộ Tài chính; một phần quy trình phải đăng trên website.

**Thuế, theo Thông tư 32/2026.** Chuyển nhượng và kinh doanh tài sản mã hóa không chịu VAT. Cá nhân, cư trú hay không cư trú, nộp TNCN 0,1% trên giá chuyển nhượng từng lần. Tổ chức nước ngoài nộp TNDN 0,1% trên doanh thu chuyển nhượng từng lần. Tổ chức Việt Nam nộp TNDN 20% trên thu nhập (giá bán trừ giá mua và chi phí hợp lệ), không theo thuế suất 0,1%. Doanh thu dịch vụ của chính sàn chịu TNDN 20%. Thời điểm ghi nhận doanh thu chiếu theo chuyển nhượng chứng khoán. Thông tư không mô tả mẫu khấu trừ; NQ 05 vẫn giao sàn thu, nộp thuế. Spec chọn khấu trừ tại lệnh bán đối với cá nhân và tổ chức nước ngoài, và chỉ ghi nhận giá vốn đối với tổ chức Việt Nam. Khoản này cần pháp chế chốt trước khi phát hành bản tính thuế.

**Vốn, sở hữu, nhân sự, cấp độ 4** là điều kiện cấp phép (Điều 8), không phải tính năng phần mềm, nhưng là cổng ra của giai đoạn vận hành: vốn điều lệ đã góp tối thiểu 10.000 tỷ đồng bằng VND; tối thiểu 65% vốn do tổ chức góp, trong đó trên 35% do ít nhất hai tổ chức thuộc nhóm ngân hàng thương mại, chứng khoán, quản lý quỹ, bảo hiểm hoặc công nghệ; nhà đầu tư nước ngoài không quá 49% vốn; tổng giám đốc, giám đốc công nghệ và định biên nhân sự an toàn thông tin cùng chứng chỉ hành nghề chứng khoán đúng điều kiện; hệ thống đạt cấp độ 4 trước khi khai thác. Hồ sơ cấp phép nộp theo Quyết định 96/QĐ-BTC. Sau khi được cấp, phải vận hành trong 30 ngày, trừ bất khả kháng.

**Nhà đầu tư nước ngoài** mua bán bằng một tài khoản chuyên dùng VND tại một ngân hàng được phép (Điều 13). Mọi lệnh chuyển tiền ghi mục đích. Sàn đối soát số tiền vào ra với ngân hàng; ngân hàng là bên báo cáo quý về tài khoản chuyên dùng.

**Bên thứ ba không gỡ trách nhiệm của sàn** khi sự cố hoặc tranh chấp xảy ra (Điều 15 khoản 2 điểm p). Ngân hàng, hãng KYC, cloud và bot tạo thanh khoản đều là bên xử lý hoặc bên hỗ trợ. Hợp đồng và kiến trúc phải cho phép sàn giải trình, xuất dữ liệu và bồi thường khi mất tài sản do hệ thống mất an toàn. Sổ Việt Nam không dùng Turnkey hay SaaS custody/wallet ngoài lãnh thổ; chi tiết ở [kiến trúc Vault/KMS/HSM/MPC](kien-truc-vault-kms-hsm-mpc-cex.md).

## 4. Nguyên tắc thiết kế

1. **Sổ cái là sự thật về số dư.** Sổ lệnh chỉ khóa và giải phóng số dư thông qua bút toán. Không component nào được cộng trừ `balances` ngoài sổ cái.
2. **Khớp lệnh thuần.** Engine nhận lệnh đã qua định danh, hạn mức, diện nhà đầu tư và bước giá. Engine không gọi KYC, ngân hàng hay chain.
3. **VND và số lượng tài sản là số nguyên.** Giữ `u128` theo đơn vị nhỏ nhất như schema hiện tại. VND có `decimals = 0`. Cấm số thực cho tiền, khối lượng, phí, thuế.
4. **Một sổ, một đồng thanh toán, một miền dữ liệu.** Sổ Việt Nam cư trú tại Việt Nam. Pháp nhân nước ngoài là triển khai riêng, cùng mã nguồn, khác khóa, khác cơ sở dữ liệu, khác vùng.
5. **Mọi hành động đổi số dư hoặc đổi quyền đều có nhật ký bất biến:** ai, lúc nào, từ thiết bị nào, trước và sau, mã nghiệp vụ.
6. **Tự doanh không được ưu tiên vô hình.** Lệnh của sổ nhà cái đi cùng cổng với khách, có hạn mức, và không được thấy hàng chờ rút hay danh tính khách. Chống tự khớp giữ nguyên và áp thêm cho các tài khoản thuộc cùng một chủ sở hữu.
7. **Cờ vận hành tắt faucet.** `drip` và faucet trong `admin` chỉ tồn tại sau cờ biên dịch của môi trường thử. Bản sản xuất không đăng ký hai route này.
8. **Phí là dữ liệu, không phải hằng số.** Biểu phí có hiệu lực theo thời điểm, đã công bố, có lịch sử. Lệnh lưu `fee_schedule_id` tại thời điểm khớp.
9. **Sự cố phải dừng được từng phần.** Ngắt một tài sản, một chiều rút, hoặc cả sổ mà không xóa sổ lệnh đang mở. Lệnh mở được hủy hàng loạt và trả số dư khóa.
10. **Quốc tế là thêm một sổ, không phải nới luật sổ Việt Nam.** Khi một thị trường cần USDT hoặc đòn bẩy, việc đó thuộc pháp nhân khác.

## 5. Pháp nhân và sổ sách

```text
Mã nguồn exchange
├── Sổ VN   pháp nhân Việt Nam, được Bộ Tài chính cấp phép
│           đồng thanh toán VND, dữ liệu tại Việt Nam, cấp độ 4
└── Sổ INTL mỗi pháp nhân một giấy phép sở tại
            đồng thanh toán theo giấy phép đó
            không đọc số dư và hàng chờ của sổ VN
```

Khách có thể có hồ sơ định danh dùng lại (cùng hãng KYC, cùng bộ hồ sơ nếu khách đồng ý chuyển dữ liệu). Số dư không dùng lại. Muốn đưa tài sản từ sổ này sang sổ kia, khách rút khỏi sổ nguồn và nạp vào sổ đích. Không có bút toán nội bộ xuyên pháp nhân trong phiên bản này.

Sổ tự doanh của mỗi pháp nhân là một khách hàng nội bộ, KYC nội bộ, hạn mức riêng, báo cáo xung đột lợi ích riêng. Bot trong `apps/bots` chỉ được gắn vào khách hàng nội bộ đó.

## 6. Kiến trúc đích

Các khối mới bọc quanh engine hiện có. Tên khối là biên trách nhiệm, chưa bắt buộc là crate riêng trong giai đoạn đầu.

```text
Kênh
  Web, ứng dụng, API key, bot tự doanh, cổng vận hành
        │
Định danh và phiên          Phân quyền        Cổng vào lệnh
  KYC, thiết bị, IP           RBAC             bước giá, hạn mức,
                                                diện nhà đầu tư, thuế suất
        │
Hàng đợi lệnh  ──────────►  Matching engine (giữ nguyên thuật toán)
        │                      │ sự kiện khớp, hủy, khóa số dư
        ▼                      ▼
Sổ cái kép  ◄────────────  Thực thi
  khách | nhà cái | phí | thuế | đang chuyển
        │
Lưu ký on-chain          Cổng VND              Thuế và báo cáo
  ví nóng, ấm, lạnh        ngân hàng, Napas,     khấu trừ, tờ khai, gói tháng
  chữ ký, đối soát         tài khoản chuyên dùng
        │
Giám sát giao dịch       Nhật ký               Công bố
  rửa, thao túng           10 năm, Việt Nam      phí, quy trình, sự cố 24 giờ
```

Luồng đặt lệnh, bám `MatchingEngine::handle_place_order` hiện tại:

1. Cổng vào kiểm tra phiên, trạng thái tài khoản, diện nhà đầu tư của thị trường, bước giá, lô, trần sàn, hạn mức rút và hạn mức vị thế trong ngày.
2. Engine kiểm tra lại cấu hình thị trường, tính số cần khóa, khóa số dư, khớp, ghi lệnh và giao dịch, rồi phát sự kiện số dư. Điểm khác hôm nay: “khóa số dư” là bút toán `available → locked`, và mỗi giao dịch sinh thêm bút toán phí và bút toán thuế.
3. WebSocket phát sổ lệnh, giao dịch, nến và số dư cho phiên đã đăng ký. Kênh riêng tư chỉ phát cho chủ tài khoản.

Phục hồi sau sự cố dùng write-ahead log ghi trước khi sửa sổ lệnh trong bộ nhớ. Khi khởi động, engine nạp lại lệnh còn mở từ sổ cái rồi phát lại log chưa chốt. Snapshot định kỳ là tối ưu, không phải nguồn sự thật.

Biên process khi sổ đạt hàng triệu tài khoản nằm ở [spec scale Kubernetes](12-scale-k8s.md). Thuật toán khớp và thứ tự commit không đổi. Spec đó thắng về số replica, chỗ đặt WebSocket, và process nào được sửa sổ nhớ.

## 7. Miền nghiệp vụ

### 7.1 Định danh

Thực thể gốc là `Account`, không phải địa chỉ ví.

- Cá nhân Việt Nam: họ tên, ngày sinh, quốc tịch, địa chỉ, số định danh, điện thoại, ảnh thẻ căn cước, đối chiếu khuôn mặt. Ảnh thẻ và sinh trắc là dữ liệu nhạy cảm theo Nghị định 356/2025.
- Cá nhân nước ngoài: hộ chiếu, quốc tịch, địa chỉ, khai báo cư trú thuế, tài khoản chuyên dùng.
- Tổ chức: giấy đăng ký, người đại diện, chủ sở hữu hưởng lợi, nghị quyết ủy quyền giao dịch.
- Trạng thái: `draft`, `in_review`, `approved`, `restricted`, `suspended`, `closed`. Chỉ `approved` được đặt lệnh, nạp và rút.
- Một tài khoản có nhiều địa chỉ nạp, nhiều khóa API, nhiều thiết bị. Mọi địa chỉ đều truy vết về một chủ.
- Đăng nhập dùng WebAuthn/passkey (hoặc khóa thiết bị tương đương) làm yếu tố giữ khóa, cộng thêm phiên máy chủ. Không nhúng Turnkey hay ví SaaS ngoài lãnh thổ. Chữ ký trên lệnh vẫn dùng được với API, nhưng `user_address` trong body không còn là danh tính.

Sàng lọc: danh sách cấm vận, người có ảnh hưởng chính trị, nguồn quốc gia rủi ro, tại lúc mở tài khoản và định kỳ. Kết quả sàng lọc là bản ghi, không ghi đè.

### 7.2 Sổ cái

Mỗi bút toán có nợ, có có, tổng bằng không, gắn `venue_id` và mã nghiệp vụ.

Các sổ:

| Sổ                     | Nội dung                                                                        |
| ---------------------- | ------------------------------------------------------------------------------- |
| `client_available`     | Khách được đặt lệnh hoặc rút                                                    |
| `client_locked`        | Đang khóa cho lệnh mở hoặc lệnh rút                                             |
| `client_custody`       | Tài sản đã ghi có và đang nằm ở ví lưu ký                                       |
| `suspense`             | Nạp đã thấy trên chain hoặc ngân hàng, chưa đủ xác nhận hoặc chưa khớp nội dung |
| `house`                | Tự doanh và vốn lưu ký vận hành của sàn                                         |
| `fee`                  | Phí đã thu, theo biểu giá                                                       |
| `tax`                  | Thuế đã khấu trừ, chưa nộp                                                      |
| `withdrawal_broadcast` | Đã ký và phát lên mạng, chờ xác nhận đủ                                         |

`balances` hiện tại được thay bằng số dư suy ra từ sổ cái. `open_interest` hôm nay chính là `client_locked`. Giữ một bảng số dư vật hóa để engine đọc nhanh, cập nhật trong cùng giao dịch với bút toán.

Phí maker/taker tính bằng bps như `markets.maker_fee_bps`. Thuế TNCN và thuế tổ chức nước ngoài tính trên giá trị khớp của bên bán, bằng VND, làm tròn theo quy tắc pháp chế chốt (đề xuất: làm tròn lên đến đồng). Tổ chức Việt Nam không bị khấu trừ 0,1%; mỗi lệnh bán của họ ghi lô giá vốn để xuất báo cáo thu nhập.

### 7.3 Thị trường và niêm yết

`markets` bổ sung:

- `venue_id`
- `quote_ticker` của sổ Việt Nam cố định `VND`
- `investor_scope`: `any_verified` hoặc `foreign_only`
- `status`: `pending_notice`, `trading`, `post_only`, `halt`, `withdraw_only`, `delisted`
- biên độ giá, trần khối lượng lệnh, hệ số xác nhận nạp, hạn mức rút theo tài sản
- `listing_notice_id` trỏ tới gói đã gửi Bộ Tài chính, Bộ Công an, Ngân hàng Nhà nước

Quy trình niêm yết một tài sản đã tồn tại: thẩm định pháp lý và kỹ thuật, quyết định nội bộ, gửi báo cáo ba cơ quan, công bố trên website, rồi mới `trading`. Rút niêm yết đi qua `withdraw_only` để khách rút hết, không xóa số dư.

Quy trình phát hành mới, khi làm: tổ chức phát hành là doanh nghiệp Việt Nam; tài sản dựa trên tài sản thực, không dựa trên chứng khoán hay tiền pháp định; cáo bạch đăng trên website sàn và website tổ chức phát hành ít nhất 15 ngày; người mua chỉ là nhà đầu tư nước ngoài; thị trường sinh ra có `investor_scope = foreign_only`.

### 7.4 Lệnh

Giữ `limit` và `market`. Thêm, theo thứ tự làm:

| Loại        | Hành vi                                                  |
| ----------- | -------------------------------------------------------- |
| `ioc`       | Khớp phần có thể, hủy phần còn                           |
| `fok`       | Khớp hết hoặc hủy hết, không để lại lệnh trên sổ         |
| `post_only` | Vào sổ như maker; nếu ăn được thanh khoản thì bị từ chối |

Lệnh dừng và lệnh algo nằm sau, vì cần một thành phần theo dõi giá ngoài vòng khớp. Mỗi lệnh lưu `time_in_force`, `fee_schedule_id`, `account_id`, `source` (`ui`, `api`, `house_bot`), `device_id`, `ip`.

Thêm trần lệch giá thị trường cho lệnh market, để một sổ mỏng không ăn hết độ sâu. Thêm bộ ngắt theo tài sản khi giá lệch quá biên độ trong một cửa sổ thời gian: thị trường chuyển `halt`, lệnh mới bị từ chối, lệnh mở giữ nguyên cho đến khi vận hành quyết định.

Ưu tiên xử lý hủy trước đặt mới trên cùng một tài khoản, đúng mục trong README. Kênh bot tự doanh có hạn mức tốc độ riêng, không có đường tắt vào sổ lệnh.

### 7.5 Lưu ký và nạp rút tài sản mã hóa

Sàn giữ khóa. Mô hình ví:

- Ví nóng: ký tự động, hạn mức ngày thấp, đủ cho rút nhỏ.
- Ví ấm: ký với phê duyệt của bộ phận vận hành, hạn mức cao hơn.
- Ví lạnh: đa chữ ký, ngoài quy trình rút thường, dùng để phần lớn tài sản khách.

Tỷ lệ nóng/ấm/lạnh là tham số rủi ro, không hard-code. Khóa lạnh không nằm trên máy chủ ứng dụng.

Nạp: địa chỉ gắn với một tài khoản; sự kiện chain vào `suspense`; đủ xác nhận thì bút toán sang `client_available`; dưới ngưỡng bụi thì gom theo quy tắc đã công bố. Rút: khóa số dư, kiểm tra hạn mức, sàng lọc địa chỉ đích, hàng chờ, ký, phát, đủ xác nhận thì đóng bút toán. Travel-rule nội bộ: mỗi lệnh rút lưu người khởi tạo và người thụ hưởng với họ tên, địa chỉ, địa chỉ ví. Thiếu dữ liệu thụ hưởng thì không phát giao dịch trên ngưỡng pháp chế đặt (mặc định bằng ngưỡng 1.000 USD của luật phòng chống rửa tiền, quy ra VND theo tỷ giá đã ghi).

Đối soát ít nhất mỗi giờ: tổng sổ cái khách theo từng tài sản bằng tổng số dư các ví trừ phí mạng đang treo. Lệch quá ngưỡng thì ngắt rút tài sản đó.

### 7.6 Cổng VND

Khách Việt Nam liên kết tài khoản thanh toán đứng tên chính mình. Nhà đầu tư nước ngoài chỉ nạp và rút qua đúng một tài khoản chuyên dùng. Nội dung chuyển khoản có mã tham chiếu sàn cấp.

Luồng tiền vào: sao kê ngân hàng vào `suspense`; khớp được tên chủ tài khoản, số tài khoản và mã tham chiếu thì ghi có VND. Không khớp thì nằm ở hàng tra soát, không ghi có. Tiền ra: khóa VND, tạo lệnh chi, nhận trạng thái ngân hàng, rồi mới giảm `client_locked`.

Sàn không tự giữ tiền gửi thanh toán ngoài tài khoản tách biệt tại ngân hàng được phép. Tài khoản nhận tiền khách và tài khoản phí, thuế, vốn nhà cái là các tài khoản khác nhau.

### 7.7 Giám sát, khiếu nại, công bố

Giám sát thời gian gần thực, tối thiểu các mẫu: tự khớp gián tiếp qua nhiều tài khoản, đặt và hủy dày một phía, đẩy giá bằng lệnh nhỏ, rút ngay sau khi nạp từ nguồn rủi ro, nhiều tài khoản cùng thiết bị hoặc cùng chủ hưởng lợi. Cảnh báo tạo hồ sơ; hồ sơ có thể hạn chế rút hoặc chuyển tài khoản sang `restricted` mà không xóa lịch sử.

Khiếu nại có mã, thời hạn, người xử lý, kết quả. Quy trình này thuộc nhóm phải đăng website (Điều 8 khoản 6 điểm k).

Website công bố: biểu phí, các quy trình Điều 8 được yêu cầu đăng, báo cáo tài chính đã kiểm toán hoặc soát xét đúng hạn, thông tin bất thường trong 24 giờ, trang kiến thức cơ bản về tài sản mã hóa. Quảng cáo không được nói khác nội dung đã công bố.

### 7.8 Vận hành nội bộ

Cổng vận hành tách khỏi ứng dụng khách, đăng nhập nhân sự, phân quyền theo việc: duyệt KYC, duyệt rút, niêm yết, ngắt thị trường, xử lý khiếu nại, đọc nhật ký. Mọi hành động nhạy cảm cần hai người với rút trên ngưỡng và với thay đổi biểu phí. Nhân sự không xem đầy đủ số định danh và ảnh căn cước nếu vai trò của họ không cần; xem thì bị ghi nhật ký.

## 8. Thay đổi dữ liệu so với schema hiện tại

Giữ `tokens`, `markets`, `orders`, `trades`, đơn vị `NUMERIC(39,0)`, và ClickHouse cho nến. Thêm nhóm bảng sau, tên logic:

- `venues`, `accounts`, `parties`, `beneficial_owners`
- `kyc_cases`, `kyc_documents` (tệp để ở kho mã hóa, bảng chỉ giữ tham chiếu và hash)
- `devices`, `sessions`, `api_keys`
- `ledger_entries`, `balance_projections`
- `fee_schedules`, `tax_lots`, `tax_withholdings`
- `deposit_addresses`, `chain_transfers`, `fiat_transfers`, `bank_accounts`
- `withdrawal_requests`
- `surveillance_alerts`, `complaints`, `disclosures`, `regulatory_reports`
- `audit_log` chỉ chèn, không cập nhật

`users.address` trở thành địa chỉ nạp hoặc khóa ký, tham chiếu `accounts`. `orders.user_address` chuyển thành `account_id`. Đọc API cũ có thể còn trong một kỳ chuyển tiếp của môi trường thử, rồi bỏ.

`trades` bổ sung `quote_amount`, `maker_fee`, `taker_fee`, `tax_amount`, `fee_schedule_id`. Ràng buộc người mua khác người bán giữ nguyên, và mở rộng ở tầng ứng dụng: hai tài khoản cùng `beneficial_owner` không được khớp với nhau.

## 9. Thứ tự lập trình

Mỗi giai đoạn xong khi tiêu chí đầu ra đạt, không theo lịch cố định. Làm lần lượt A, B, C, D, E, rồi F. Trong một giai đoạn, làm việc backend trước. Đợt giao diện của giai đoạn đó làm sau, khi route ghi ở đợt đã phục vụ. Bố cục màn hình nằm ở [spec giao diện](07-giao-dien.md).

Đợt 1 là ngoại lệ về thời điểm: vỏ kênh khách làm song song với giai đoạn A và B, trên API giao dịch đang chạy. Đợt này không chờ C hay D, không đổi sổ cái, không tạo `apps/frontend_admin`. Nếu giai đoạn A đang đổi phiên, đợt 1 giữ luồng đăng nhập của spec giai đoạn A.

Khóa API với quyền tách đọc, giao dịch, rút làm khi route khóa API có. Rút qua API tắt mặc định. Bảng khóa chưa có trong schema hiện tại. Không gắn việc này vào giai đoạn B cho đủ trang. SDK công khai giữ kiểu sinh từ OpenAPI. Route faucet không nằm trong spec công khai của bản vận hành.

### Giai đoạn A. Sổ lệnh đủ tin để giữ tiền nội bộ

Chi tiết API, migration và vận hành: [01-giai-doan-a.md](01-giai-doan-a.md).

Việc: write-ahead log và phục hồi; bút toán kép thay khóa số dư trực tiếp; `account_id`; chữ ký hoặc phiên trên cả API đọc lẫn API ghi; tắt route faucet khỏi cấu hình sản xuất; trần lệnh market; ưu tiên hủy; chỉ số độ trễ và độ sâu; sao lưu PostgreSQL đã thử phục hồi.

Giao diện đợt 1, song song, trên `apps/frontend`: trang chủ, màn giao dịch, lệnh của tôi, số dư khả dụng và đang khóa. Trang ví chỉ hiện số dư. Đợt này không phải cổng ra của giai đoạn A.

Xong khi: kiểm thử hiện có vẫn xanh, cộng thêm kịch bản giết tiến trình giữa lúc khớp và sau phục hồi số dư cùng sổ lệnh không lệch; hai khách không đọc được dữ liệu của nhau.

### Giai đoạn B. Định danh, phí, thuế trên sổ VND

Chi tiết API, migration và vận hành: [02-giai-doan-b.md](02-giai-doan-b.md).

Việc: hồ sơ tài khoản và trạng thái duyệt; thị trường `*/VND`; `investor_scope`; biểu phí có ngày hiệu lực và thông báo 30 ngày; khấu trừ 0,1% trên lệnh bán của cá nhân và tổ chức nước ngoài; sổ giá vốn cho tổ chức Việt Nam; nhật ký thiết bị và IP; dữ liệu nhạy cảm mã hóa.

Giao diện đợt 2, sau `GET /api/kyc/application`, `GET /api/fees` và `POST /api/preview`: trạng thái hồ sơ, phí và thuế trên phiếu bán, trang biểu phí.

Xong khi: một cá nhân chưa duyệt không đặt được lệnh; một cặp không phải VND không tạo được trên sổ Việt Nam; tài sản `foreign_only` từ chối khách trong nước; mỗi lệnh bán ra đúng một bút toán thuế và một dòng trên sao kê.

### Giai đoạn C. Nạp rút và lưu ký

Chi tiết API, migration và vận hành: [03-giai-doan-c.md](03-giai-doan-c.md).

Việc: ví nóng, ấm, lạnh; nạp chain qua `suspense`; rút có phê duyệt và hạn mức; cổng ngân hàng và tài khoản chuyên dùng; đối soát; ngắt rút khi lệch; biểu mẫu người thụ hưởng.

Giao diện đợt 3, sau route nạp rút: form nạp và rút VND, nạp và rút tài sản mã hóa, liên kết ngân hàng, lịch sử từng yêu cầu. Thay câu giữ chỗ ở trang ví. Chưa tạo cổng nhân sự.

Xong khi: diễn tập nạp, rút, nạp sai nội dung, rút khi đối soát lệch. Tổng sổ cái bằng tổng ví và bằng số dư ngân hàng khách trong biên độ đã đặt.

### Giai đoạn D. Giám sát, vận hành, hồ sơ cấp phép

Chi tiết API, migration và vận hành: [04-giai-doan-d.md](04-giai-doan-d.md).

Việc: cổng vận hành hai người duyệt; cảnh báo giám sát tối thiểu; quy trình Điều 8 khoản 6 viết thành tài liệu vận hành và thành trạng thái trong hệ thống; gói báo cáo tháng; trang công bố; phương án cấp độ 4 và gói thẩm định Bộ Công an; tắt toàn bộ công cụ mint số dư.

Giao diện đợt 4, sau route công khai của từng trang: công bố, quy trình được đăng, kiến thức, khiếu nại.

Giao diện đợt 5, sau khi giai đoạn C đã đóng và `POST /ops/session` nhận phiên nhân sự: `apps/frontend_admin`. Từng màn làm sau route `/ops` của màn đó, theo thứ tự trong spec giao diện: phiên, hồ sơ và biểu phí, thị trường, hàng rút và đối soát, cảnh báo, khiếu nại và công bố, nhân sự và báo cáo. Hai đợt này không kéo về giai đoạn B hay C.

Xong khi: chạy được một ngày giao dịch giả lập từ mở tài khoản đến rút, rồi xuất được gói báo cáo tháng và nhật ký 10 nhóm dữ liệu phải lưu. Đây là mốc có thể đưa vào hồ sơ kỹ thuật của giấy phép, chưa phải mốc nhận khách thật.

### Giai đoạn E. Vận hành thí điểm

Chi tiết API, migration và vận hành: [05-giai-doan-e.md](05-giai-doan-e.md).

Chỉ bắt đầu sau giấy phép, tài khoản ngân hàng tách biệt, thẩm định cấp độ 4 và diễn tập phục hồi. Mở lần lượt từng tài sản. Bot tự doanh chạy bằng vốn nhà cái có hạn mức, trên cùng luật khớp với khách.

Xong khi: đối soát ngày không lệch; báo cáo tháng gửi đúng hạn; một cuộc diễn tập sự cố công nghệ tạo được bản công bố trong 24 giờ.

### Giai đoạn F. Pháp nhân nước ngoài

Chi tiết API, migration và vận hành: [06-giai-doan-f.md](06-giai-doan-f.md).

Việc: tách triển khai, đồng thanh toán theo giấy phép sở tại, chính sách lưu trú theo nước đó, chương trình tạo thanh khoản riêng. Sổ Việt Nam không đổi luật để phục vụ sổ này.

Xong khi: một khách không thể dùng số dư, khóa API hay phiên của sổ này để đặt lệnh trên sổ kia.

Phát hành tài sản mã hóa mới và các loại lệnh dừng chỉ được xếp sau giai đoạn E, thành dự án riêng, vì mỗi cái kéo theo cáo bạch hoặc thành phần giá mới.

## 10. Phi chức năng

| Hạng mục            | Mức khung                                                                                                                                                                                                             |
| ------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Đúng số dư          | Bút toán cân; đối soát ví và ngân hàng tự động; lệch là ngắt rút                                                                                                                                                      |
| Độ bền lệnh         | WAL trước khi xác nhận đã vào sổ; khôi phục được lệnh mở sau khi tiến trình chết                                                                                                                                      |
| Độ trễ khớp         | Đo từ lúc nhận lệnh đã hợp lệ đến lúc ghi nhận khớp. Mục tiêu nội bộ đặt ở giai đoạn làm cứng engine, không cam kết với khách khi chưa có số đo                                                                       |
| Cấp độ 4            | Phân vùng mạng, quản lý khóa, nhật ký tập trung, kiểm thử xâm nhập, quy trình thay đổi, phương án ứng phó sự cố, thẩm định của Bộ Công an trước khi khai thác                                                         |
| Lưu trú             | Mọi dữ liệu sổ Việt Nam, gồm sao lưu và hàng đợi, nằm trên máy chủ tại Việt Nam. Bản sao phục hồi cũng trong lãnh thổ                                                                                                 |
| Lưu giữ             | 10 năm với các nhóm Điều 15 khoản 2 điểm l. Dữ liệu cá nhân khác chỉ giữ đúng mục đích, trừ khi luật buộc giữ lâu hơn                                                                                                 |
| Riêng tư            | Mã hóa dữ liệu nhạy cảm, tách kho ảnh giấy tờ khỏi cơ sở giao dịch, quyền truy cập theo vai trò, thỏa thuận xử lý dữ liệu với mọi bên thứ ba còn lại; không chuyển identity ví/khóa ký sổ VN sang SaaS ngoài lãnh thổ |
| Tiếp tục kinh doanh | Sao lưu kiểm tra phục hồi định kỳ; tắt được từng tài sản; diễn tập mất ví nóng                                                                                                                                        |
| Quan sát            | Chỉ số độ sâu sổ lệnh, độ trễ khớp, hàng rút, lệch đối soát, tỷ lệ cảnh báo, lỗi ngân hàng và chain. Cảnh báo có người trực                                                                                           |
| Bí mật              | Không đưa `.env`, khóa ví, sao kê và hồ sơ KYC vào git hoặc ảnh container                                                                                                                                             |

Yêu cầu hiệu năng trong README (độ trễ, khớp nhiều thị trường, ưu tiên hủy) là việc của giai đoạn làm cứng, trước khi mở nạp tiền thật. Chúng không thay điều kiện đúng số dư và phục hồi.

## 11. Ngoài phạm vi khung này

- Gọi vốn đủ 10.000 tỷ đồng, cơ cấu cổ đông và tuyển đủ nhân sự Điều 8. Spec chỉ ghi đó là cổng pháp lý.
- Mẫu tờ khai thuế chi tiết và tỷ giá quy đổi USD sang VND để áp ngưỡng 1.000 USD. Pháp chế chốt, hệ thống nhận tham số.
- Phái sinh, vay ký quỹ, staking, sao chép lệnh, chương trình môi giới.
- Ứng dụng di động riêng. Web hiện tại là kênh khách cho đến hết giai đoạn E.
- Nối thanh khoản với sàn khác. Bot phản chiếu Hyperliquid chỉ được dùng ở môi trường thử hoặc ở sổ nước ngoài nếu giấy phép sở tại cho phép. Sổ Việt Nam không đưa giá và độ sâu của sàn nước ngoài thành lệnh khách hàng mà không có quyết định niêm yết và vốn tự doanh thật.

## 12. Quyết định cần chốt trước giai đoạn B

1. Pháp chế xác nhận khấu trừ tại lệnh bán là cách thu 0,1%, và cách làm tròn đồng.
2. Phí giao dịch của sàn có chịu VAT hay nằm trọn trong “kinh doanh tài sản mã hóa” không chịu VAT. Engine để thuế suất VAT trên phí là tham số, mặc định theo kết luận này.
3. Ngưỡng thu thập người thụ hưởng khi rút, và nguồn tỷ giá để quy đổi ngưỡng 1.000 USD.
4. Danh sách tài sản đầu tiên xin đưa vào giao dịch, khác với tài sản sẽ phát hành.
5. Ngân hàng đối tác cho tiền khách Việt Nam và cho tài khoản chuyên dùng.
6. HSM hoặc cụm MPC self-hosted tại Việt Nam giữ ví nóng/ấm/lạnh của sàn, và ai giữ mảnh/node (đã loại Turnkey; xem [kiến trúc custody](kien-truc-vault-kms-hsm-mpc-cex.md)).
7. Có dùng nhà cung cấp KYC hay tự xây đối chiếu căn cước. Dù chọn cách nào, dữ liệu gốc vẫn lưu tại Việt Nam và sàn vẫn chịu trách nhiệm.
8. Lịch gỡ SDK Turnkey còn lại trong `apps/frontend` và chuyển hết đăng nhập khách sang WebAuthn/passkey + phiên máy chủ.

## 13. Cách dùng spec này

Khi thêm một tính năng, ghi rõ nó thuộc giai đoạn nào và sổ nào. Tính năng đụng số dư mà không có bút toán, hoặc đụng sổ Việt Nam mà thanh toán không phải VND, là lệch khung. Chi tiết API, schema migration và quy trình vận hành viết thành spec con theo từng giai đoạn, bắt đầu từ giai đoạn A. Giao diện làm theo đợt ghi trong mục 9 của giai đoạn đó. Đợt 1 làm song song từ đầu. Không dồn toàn bộ kênh khách vào giai đoạn D. Ra lệnh lập trình theo [spec lệnh](08-lenh-lap-trinh.md): `Làm giai đoạn 1`, rồi `Làm giai đoạn 2`, và tiếp tục. Giai đoạn 4 và 5 khi chưa có hồ sơ pháp lý làm theo [11 lệnh E/F](11-lenh-giai-doan-e-f.md). Đường Vault / KMS / HSM / MPC, gỡ Turnkey và WebAuthn/passkey theo [kiến trúc custody](kien-truc-vault-kms-hsm-mpc-cex.md) và [spec lệnh bảo mật](09-lenh-bao-mat-vault-mpc.md): `Làm bảo mật 0`, rồi các bước tiếp. Sau giai đoạn 2, hàng đợi trộn hai đường nằm ở [10 thứ tự lệnh](10-thu-tu-lenh.md).
