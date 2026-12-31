# Khai báo cặp ETH/VND trên cổng nhân sự

Hướng dẫn này dành cho sổ Việt Nam local. Trên cổng nhân sự, một cặp giao dịch được gọi là **thị trường**. ETH có 18 số lẻ nên các ô khối lượng cần những con số rất dài. Các bước giống [hướng dẫn khai báo cặp BTC/VND](khai-bao-cap-btc-vnd.md), khác ở số lẻ và cách quy đổi.

1. Kiểm tra hoặc tạo token `ETH` (mục 3)
2. Tạo cặp `ETH/VND` (mục 4)
3. Rà lại và sửa nếu khai nhầm (mục 5)
4. Đặt biên ngắt giá và trượt giá, không bắt buộc (mục 6)
5. Chuẩn bị biểu phí (mục 7)
6. Ghi hồ sơ niêm yết (mục 8)
7. Mở giao dịch (mục 9)

Nếu chỉ cần khai báo cặp, làm tới mục 5. `just compose-vn-up` đã tạo sẵn `ETH` và `ETH/VND` từ `apps/backend/config.vn.toml`. Khi đó bỏ qua mục 3 và 4, bắt đầu từ mục 5.

## 1. Trước khi bắt đầu

| Việc           | Giá trị                                                                      |
| -------------- | ---------------------------------------------------------------------------- |
| Cổng nhân sự   | http://127.0.0.1:3001                                                        |
| Trang làm việc | **Tài sản** (`/assets`), **Thị trường** (`/markets`), **Biểu phí** (`/fees`) |
| Cặp            | `ETH/VND`                                                                    |
| Số lẻ ETH      | 18, nên `1 ETH = 1.000.000.000.000.000.000 atoms` (1 atom = 1 wei)           |
| Số lẻ VND      | 0, nên `1 atom = 1 đồng`                                                     |

Chạy stack trong thư mục gốc của dự án:

```bash
just compose-vn-up
```

Đăng nhập bằng ví của một nhân sự, ví dụ MetaMask, rồi bấm **Ký và vào**.

Cần hai nhân sự khác nhau. Người đang đăng nhập đứng **Chỗ 1**. Người thứ hai đăng nhập phiên của mình rồi xác nhận. Không chọn người khác trên cùng một phiên.

| Việc                                 | Chỗ 1                 | Chỗ 2                            |
| ------------------------------------ | --------------------- | -------------------------------- |
| Tạo, sửa, gỡ token hoặc cặp nháp     | Pháp chế (`legal`)    | Thị trường (`market`)            |
| Mở giao dịch, đổi tham số sau khi mở | Thị trường (`market`) | Thị trường (`market`)            |
| Chèn biên ngắt giá, trượt giá        | Thị trường (`market`) | Không cần                        |
| Đề xuất biểu phí                     | Thị trường (`market`) | Người khác tự đăng nhập để duyệt |

Nên dùng hai tài khoản có cả hai vai `legal` và `market`. Người chỉ có `legal` không thấy nút **Mở giao dịch** và menu **Biểu phí**.

Lý do bắt buộc, tối đa 200 ký tự, không chứa 9 chữ số liền nhau. Ví dụ: `Khai bao cap ETH/VND lab`. Khi thành công, góc màn hình thường hiện **Đã ghi.**

## 2. Hiểu các con số trước khi điền

Mọi ô số trên form đều nhận số nguyên, không có dấu chấm hay dấu phẩy.

| Ô trên form          | Đơn vị | Nghĩa                                     | Số mẫu             | Giá trị thực |
| -------------------- | ------ | ----------------------------------------- | ------------------ | ------------ |
| Bước giá             | đồng   | Giá của 1 ETH phải là bội số của số này   | `1`                | 1 đồng       |
| Bước khối lượng      | atoms  | Khối lượng lệnh phải là bội số của số này | `1000000000000000` | 0,001 ETH    |
| Khối lượng tối thiểu | atoms  | Lệnh nhỏ nhất được nhận                   | `1000000000000000` | 0,001 ETH    |

Số mẫu lấy từ `apps/backend/config.vn.toml`. Form điền sẵn `1` ở cả ba ô, tức lệnh nhỏ nhất chỉ 1 wei, nên hãy sửa lại hai ô khối lượng.

Cách quy đổi khối lượng: `số điền = số ETH × 10^18`. Nên chép số trong bảng để khỏi đếm nhầm chữ số 0.

| Muốn đặt   | Số điền               | Số chữ số 0 |
| ---------- | --------------------- | ----------- |
| 0,0001 ETH | `100000000000000`     | 14          |
| 0,001 ETH  | `1000000000000000`    | 15          |
| 0,01 ETH   | `10000000000000000`   | 16          |
| 0,1 ETH    | `100000000000000000`  | 17          |
| 1 ETH      | `1000000000000000000` | 18          |

Với số khác, chạy lệnh sau trong terminal. Ví dụ cho 0,0025 ETH, kết quả là `2500000000000000`:

```bash
python3 -c "from decimal import Decimal; print(int(Decimal('0.0025') * 10**18))"
```

Nên chọn **Khối lượng tối thiểu** bằng hoặc là bội số của **Bước khối lượng**. Với `1000000000000000`, lệnh 0,002 ETH hợp lệ còn lệnh 0,0015 ETH bị từ chối. Nếu muốn giá nhảy theo nghìn đồng, đặt **Bước giá** là `1000`.

Phí và biên độ tính bằng **bps**: `1 bps = 0,01%`, `100 bps = 1%`, `500 bps = 5%`.

## 3. Kiểm tra hoặc tạo token ETH

Mở menu **Tài sản**. Nếu bảng đã có dòng `ETH` với **Số lẻ** là `18`, sang mục 4. Nếu số lẻ khác 18, sửa lại theo mục 5.

Nếu chưa có, tìm khung **Tạo token** nằm dưới khung **Tài khoản ngân hàng của sàn** và điền:

| Ô trên form | Điền       | Ghi chú                                                                             |
| ----------- | ---------- | ----------------------------------------------------------------------------------- |
| Mã          | `ETH`      | 2–16 ký tự, chỉ chữ in hoa và số                                                    |
| Số lẻ       | `18`       | Form điền sẵn `8`. Phải đổi thành 18 để sau này bật được nạp rút trên mạng Ethereum |
| Tên         | `Ethereum` | Tên hiển thị                                                                        |

1. Ghi lý do, ví dụ `Tao token ETH lab`.
2. Bấm **Tạo token**. Việc chờ người thứ hai.
3. Đăng xuất, đăng nhập nhân sự `market`, mở lại **Tài sản**, bấm **Xác nhận chỗ thứ hai**.

Kiểm tra: bảng tài sản có dòng `ETH`. Tạo token không sinh ra số dư và chưa bật nạp rút.

## 4. Tạo cặp ETH/VND

Mở menu **Thị trường**. Bỏ qua khung **Ngắt cả sổ** ở đầu trang và cuộn xuống khung **Tạo thị trường**.

| Ô trên form          | Điền               |
| -------------------- | ------------------ |
| Tài sản cơ sở        | `ETH`              |
| Diện nhà đầu tư      | **đã xác minh**    |
| Bước giá             | `1`                |
| Bước khối lượng      | `1000000000000000` |
| Khối lượng tối thiểu | `1000000000000000` |

Chỉ gõ `ETH`, không gõ `/VND`. Form không có ô cho VND vì hệ thống tự ghép.

| Diện nhà đầu tư           | Ai được đặt lệnh                         |
| ------------------------- | ---------------------------------------- |
| **đã xác minh**           | Mọi khách đã được duyệt hồ sơ            |
| **nhà đầu tư nước ngoài** | Chỉ khách nước ngoài đã được duyệt hồ sơ |

1. Ghi lý do, ví dụ `Tao cap ETH/VND lab`.
2. Bấm **Tạo thị trường**. Việc chờ người thứ hai.
3. Đăng xuất, đăng nhập nhân sự `market` khác, mở lại **Thị trường**, bấm **Xác nhận chỗ thứ hai**.

Kiểm tra: bảng cuối trang có `ETH/VND` ở trạng thái **chờ công bố** (`pending_notice`). Khách chưa đặt lệnh được.

## 5. Rà lại và sửa nếu khai nhầm

Bấm vào `ETH/VND` trong bảng để mở trang chi tiết http://127.0.0.1:3001/markets/ETH/VND. Khung đầu trang tóm tắt các thông số hiện tại.

Dùng khung **Sửa hoặc gỡ thị trường** ngay bên dưới:

- **Sửa:** đổi token của cặp, diện nhà đầu tư hoặc ba con số, ghi lý do rồi bấm **Lưu thay đổi**. Người `market` khác đăng nhập xác nhận. Thay đổi có hiệu lực sau chỗ 2.
- **Gỡ:** ghi lý do, gõ `ETH/VND` vào ô **Gõ lại ETH/VND** rồi bấm **Gỡ thị trường**. Người `market` khác đăng nhập xác nhận.

Muốn sửa hoặc gỡ token, mở **Tài sản**, bấm dòng `ETH` và dùng khung **Sửa hoặc gỡ token · ETH**. Cặp `ETH/VND` sẽ đổi mã hoặc bị gỡ theo token. Sau khi đổi số lẻ của token, hãy mở cặp và nhập lại hai ô khối lượng vì hệ thống giữ nguyên số cũ.

Chỉ sửa hoặc gỡ được khi cặp còn là bản nháp. Khung này bị khóa ngay khi cặp có thông báo niêm yết, có đề xuất phí riêng hoặc đã mở giao dịch. Token bị khóa ngay khi có chính sách nạp rút. Vì vậy hãy chốt các thông số ở bước này trước khi làm tiếp.

## 6. Biên ngắt giá và trượt giá (không bắt buộc)

Hai mục này nằm ở khung cuối trang chi tiết. Khung đó không có ô lý do riêng. Khi thí điểm chưa bật, có thể bỏ qua cả mục này.

1. Ghi lý do vào ô **Lý do** ở khung phía trên, khung có nút **Mở giao dịch**.
2. Ở ô **Hiệu lực**, chọn thời điểm sau hiện tại ít nhất một phút. Giờ điền sẵn đã trôi qua nên sẽ báo `EFFECTIVE_IN_PAST`.
3. Điền số và bấm nút tương ứng.

| Mục                | Ô          | Số mẫu | Nghĩa                                     |
| ------------------ | ---------- | ------ | ----------------------------------------- |
| Chèn biên ngắt giá | Ô bên trái | `500`  | Biên độ 5%. Nhận từ 1 đến 10000 bps       |
| Chèn biên ngắt giá | Ô bên phải | `60`   | Khoảng thời gian theo dõi, tính bằng giây |
| Chèn trượt giá     | Ô duy nhất | `500`  | 5%. Nhận từ 1 đến 10000 bps               |

Hai ô của **Chèn biên ngắt giá** không có nhãn. Với số mẫu, nếu giá khớp cuối lệch từ 5% trở lên so với giá khớp đầu trong 60 giây gần nhất, cặp tự chuyển sang **ngắt**. Chưa chèn thì cặp không tự ngắt.

Kiểm tra: đợi qua giờ hiệu lực rồi tải lại trang. Dòng **Biên ngắt giá** hiện `500 bps / 60s`.

Lưu ý: số nhập ở **Chèn trượt giá** được lưu và hiện trên cổng nhân sự, nhưng bộ khớp lệnh hiện vẫn dùng mức 500 bps gắn với cặp lúc tạo.

## 7. Chuẩn bị biểu phí

Sổ Việt Nam từ chối mọi lệnh khi chưa có biểu phí đang hiệu lực, kể cả khi cặp đã mở giao dịch. Xem dòng **Biểu phí đang hiệu lực** trên trang chi tiết. Ba số ở đó lần lượt là maker, taker và VAT, tính bằng bps. Nếu đã có số, sang mục 8.

| Ô               | Nghĩa                        | Số mẫu      |
| --------------- | ---------------------------- | ----------- |
| Phí maker (bps) | Phí của lệnh nằm chờ trên sổ | `5` (0,05%) |
| Phí taker (bps) | Phí của lệnh khớp ngay       | `10` (0,1%) |
| VAT (bps)       | Thuế tính trên tiền phí      | `0`         |

### Biểu phí đầu tiên trên máy local

Biểu phí tạo trên cổng phải chờ 30 ngày. Để thử ngay, tạo một biểu phí mở sổ dùng chung cho mọi cặp. Mỗi sổ chỉ có một biểu như vậy. Nếu đã tạo khi làm theo hướng dẫn BTC/VND thì bỏ qua lệnh này. Thay `Nhân sự một` nếu tài khoản của bạn có tên khác.

```bash
docker exec -i exchange-vn-postgres psql -U postgres -d exchange -v ON_ERROR_STOP=1 <<'SQL'
SELECT fee_schedule_insert('vn', NULL, 5, 10, 0, now(), now(), true, id)
FROM staff_members
WHERE venue_id = 'vn' AND display_name = 'Nhân sự một';
SQL
```

Lệnh trả về một mã là thành công. Nếu trả về `(0 rows)`, tên nhân sự chưa đúng. Lỗi `fee_schedules_one_opening` nghĩa là biểu mở sổ đã có.

Kiểm tra: tải lại trang chi tiết, **Biểu phí đang hiệu lực** hiện `5/10/0`.

### Đổi phí hoặc đặt phí riêng trên cổng

1. Mở menu **Biểu phí**.
2. Ở ô **Cặp, để trống nếu cả sổ**, gõ `ETH/VND` để đặt phí riêng, hoặc để trống để áp cho mọi cặp.
3. Điền ba mức phí. **Hiệu lực** phải sau **Công bố** ít nhất 30 ngày.
4. Bấm **Đề xuất biểu phí**.
5. Bấm **Thoát**, đăng nhập bằng nhân sự còn lại, mở **Biểu phí** và bấm **Duyệt biểu phí**.

Biểu riêng của cặp được ưu tiên hơn biểu chung. Đề xuất phí riêng sẽ khóa khung sửa, gỡ của cặp.

## 8. Ghi hồ sơ niêm yết

Nút **Mở giao dịch** bị tắt khi trang chi tiết còn dòng **Hồ sơ niêm yết còn thiếu**.

| Mã còn thiếu         | Cần có                                             |
| -------------------- | -------------------------------------------------- |
| `listing_notice`     | Thông báo niêm yết của cặp                         |
| `mof`                | Báo cáo gửi Bộ Tài chính                           |
| `mps`                | Báo cáo gửi Bộ Công an                             |
| `sbv`                | Báo cáo gửi Ngân hàng Nhà nước                     |
| `listing_disclosure` | Công bố niêm yết cho khách, gắn với thông báo trên |

Cổng nhân sự hiện chưa có form nhập thông báo và báo cáo. Lựa chọn `listing` ở trang **Quy trình và công bố** cũng chưa gắn được với thông báo nên sẽ báo lỗi.

Trên máy local, lệnh dưới đây ghi một bộ hồ sơ giả lập cho `ETH/VND`. **Chỉ dùng để thử.** Khi vận hành thật, pháp chế phải gửi văn bản cho ba cơ quan và ghi đúng số văn bản cùng mã băm của từng văn bản.

```bash
docker exec -i exchange-vn-postgres psql -U postgres -d exchange -v ON_ERROR_STOP=1 <<'SQL'
DO $$
DECLARE
  v_a uuid;
  v_b uuid;
  v_notice uuid;
  v_body text := 'Cong bo thu nghiem tren may local.';
BEGIN
  SELECT id INTO STRICT v_a FROM staff_members WHERE venue_id = 'vn' AND display_name = 'Nhân sự một';
  SELECT id INTO STRICT v_b FROM staff_members WHERE venue_id = 'vn' AND display_name = 'Nhân sự hai';

  SELECT listing_notice_id INTO STRICT v_notice FROM markets WHERE id = 'ETH/VND' FOR UPDATE;
  IF v_notice IS NULL THEN
    INSERT INTO listing_notices (venue_id, market_id, reference)
    VALUES ('vn', 'ETH/VND', 'LAB-ETH-VND') RETURNING id INTO v_notice;
    UPDATE markets SET listing_notice_id = v_notice WHERE id = 'ETH/VND';
  END IF;

  INSERT INTO listing_filings (notice_id, agency, reference, body_sha256)
  SELECT v_notice, agency, 'LAB-' || upper(agency), sha256(convert_to('LAB-' || agency, 'UTF8'))
  FROM unnest(ARRAY['mof', 'mps', 'sbv']) AS agency
  ON CONFLICT (notice_id, agency) DO NOTHING;

  IF NOT EXISTS (SELECT 1 FROM disclosures WHERE listing_notice_id = v_notice AND kind = 'listing') THEN
    PERFORM disclosure_publish('vn', 'listing', 'Thu nghiem: niem yet ETH/VND', v_body,
      sha256(convert_to(v_body, 'UTF8')), v_notice, NULL, NULL, NULL, v_a, v_b);
  END IF;
END $$;
SQL
```

Lệnh in `DO` là thành công và chạy lại không tạo trùng. Lỗi `query returned no rows` nghĩa là sai tên nhân sự hoặc chưa có cặp.

Kiểm tra: tải lại trang chi tiết, dòng **Hồ sơ niêm yết còn thiếu** biến mất. Bản công bố hiện ở trang **Quy trình và công bố** và ở http://localhost:3000/disclosures.

## 9. Mở giao dịch

1. Trên trang chi tiết `ETH/VND`, ghi lý do vào ô **Lý do** phía trên nút **Mở giao dịch**, ví dụ `Mo giao dich ETH/VND lab`.
2. Bấm **Mở giao dịch**. Việc chờ người thứ hai.
3. Đăng xuất, đăng nhập nhân sự `market` khác, mở lại trang cặp, bấm **Xác nhận chỗ thứ hai**.

Kiểm tra: trạng thái chuyển sang **giao dịch** (`trading`). Từ đây không gỡ hẳn được cặp nữa.

Nếu menu **Thí điểm** đang **bật**, nút này kiểm tra thêm chính sách lưu ký, biên ngắt giá, trượt giá, ngưỡng giám sát và khoản nạp thử đã đối soát. Xem mục 6 của [đặc tả giai đoạn E](../spec/05-giai-doan-e.md).

### Để khách đặt được lệnh

- Hồ sơ khách đã được duyệt ở menu **Hồ sơ khách**.
- Khách có số dư. ETH nạp theo [Bật nạp rút ETH trên cổng nhân sự](bat-luu-ky-eth.md). VND cần khai đủ ba tài khoản ở khung **Tài khoản ngân hàng của sàn** rồi bấm **Bật cổng VND**.
- Lệnh nằm trong **Trần lệnh của sổ** ở menu **Rủi ro**. Mặc định **Giá trị tối đa một lệnh** là 100.000.000 đồng. Sau giao dịch đầu tiên, giá lệnh giới hạn chỉ được lệch tối đa 5% so với giá khớp gần nhất.
- Ví dụ, với giá giả định 80.000.000 đồng cho 1 ETH, lệnh tối đa là 1,25 ETH.
- Cần hai khách khác nhau để lệnh mua và lệnh bán khớp với nhau.

Trang giao dịch của khách: http://localhost:3000/trade/ETH/VND

## 10. Sau khi đã mở

Mọi thao tác dưới đây dùng chung ô **Lý do** ở khung giữa trang chi tiết.

| Muốn                     | Cách làm                                                                                                                                                          |
| ------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Đổi bước giá, khối lượng | Sửa số ở khung **Chèn tick, lot, min size**, chọn **Hiệu lực** trong tương lai, bấm nút cùng tên. Người `market` khác đăng nhập xác nhận. Lệnh đang mở giữ nguyên |
| Tạm dừng                 | Bấm **Ngắt**. Lệnh đang mở giữ nguyên                                                                                                                             |
| Mở lại                   | Nhân sự khác người đã ngắt đăng nhập và bấm **Mở lại giao dịch**                                                                                                  |
| Hủy mọi lệnh đang mở     | Khi cặp đang ngắt, bấm **Hủy lệnh mở**. Người `market` khác đăng nhập xác nhận                                                                                    |
| Ngừng giao dịch hẳn      | Gõ lại `ETH/VND`, bấm **Chỉ rút**. Người `market` khác đăng nhập xác nhận. Khi hết lệnh mở, làm tương tự với **Hủy niêm yết**                                     |

Cặp đã hủy niêm yết không mở lại được, và cũng không tạo lại được cặp cùng tên. Diện nhà đầu tư không đổi được sau khi cặp hết là bản nháp.

Tránh bấm **Chỉ lệnh chờ**. Hiện trạng thái này chặn mọi lệnh mới và cổng không có nút đưa cặp ra khỏi đó.

## 11. Thứ tự nên theo

**Tạo token → tạo cặp → rà và sửa → biên ngắt giá → biểu phí → hồ sơ niêm yết → Mở giao dịch**

## 12. Lỗi thường gặp

| Hiện trên màn hình                                     | Việc cần làm                                                                       |
| ------------------------------------------------------ | ---------------------------------------------------------------------------------- |
| Không thấy khung **Tạo token** hoặc **Tạo thị trường** | Đăng nhập bằng tài khoản có vai `legal`                                            |
| Nút tạo bị tắt                                         | Điền mã. Nếu có dòng **Chưa được duyệt trong 24 giờ đầu.** thì dùng tài khoản khác |
| `ASSET_EXISTS`                                         | Token đã có, dùng luôn token đó                                                    |
| `MARKET_EXISTS`                                        | Cặp đã có, mở cặp đó trong bảng                                                    |
| `INVALID_PARAMETER` khi chèn chính sách nạp rút ETH    | Kiểm tra token ETH có đúng 18 số lẻ                                                |
| `INVALID_PARAMETER` khi tạo cặp                        | Gõ đúng mã token đã tạo, ví dụ `ETH`, không kèm `/VND` hay khoảng trắng            |
| `DATABASE_ERROR` khi tạo cặp                           | Ba ô số phải là số nguyên lớn hơn 0, không có dấu chấm, dấu phẩy                   |
| `Không được duyệt cả hai chỗ.`                         | Chỗ 2 phải là người khác Chỗ 1                                                     |
| `Cần một lý do.`                                       | Điền lý do. Ở trang chi tiết, khung cuối dùng ô lý do của khung phía trên          |
| `EFFECTIVE_IN_PAST`                                    | Chọn **Hiệu lực** sau giờ hiện tại                                                 |
| `Hiệu lực phải sau công bố ít nhất 30 ngày.`           | Lùi ngày hiệu lực của biểu phí                                                     |
| Nút **Mở giao dịch** bị tắt                            | Làm đủ mục 8, tải lại trang. Người chỗ 1 chờ người `market` khác xác nhận          |
| `LISTING_INCOMPLETE`                                   | Hồ sơ niêm yết chưa đủ, xem mục 8                                                  |
| Khách gặp `MARKET_NOT_TRADING`                         | Cặp chưa ở trạng thái **giao dịch**                                                |
| Khách gặp `FEE_SCHEDULE_MISSING`                       | Chưa có biểu phí đang hiệu lực, xem mục 7                                          |
| Khách gặp `ACCOUNT_NOT_APPROVED`                       | Duyệt hồ sơ khách trước                                                            |
| Khách gặp `INVESTOR_SCOPE`                             | Cặp chỉ dành cho nhà đầu tư nước ngoài                                             |
| Khách gặp `RISK_LIMIT` hoặc `PRICE_BAND`               | Giảm giá trị lệnh hoặc đặt giá gần giá khớp gần nhất                               |
| Khách gặp `INVALID_PARAMETER`                          | Kiểm tra giá và khối lượng có đúng bội số và mức tối thiểu ở mục 2                 |
