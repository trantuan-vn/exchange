# SPEC: Tiêu chuẩn quốc tế cho sàn giao dịch tiền mã hóa tập trung (CEX)

| Mục        | Nội dung                                                                                       |
| ---------- | ---------------------------------------------------------------------------------------------- |
| Phiên bản  | 0.1 (draft)                                                                                    |
| Ngày       | 10/12/2026                                                                                     |
| Trạng thái | Bản nháp, cần đối chiếu văn bản gốc trước khi dùng cho mục đích pháp lý                        |
| Phạm vi    | Sàn giao dịch tài sản mã hóa tập trung (CEX) hoạt động hoặc phục vụ khách hàng xuyên biên giới |

> **Lưu ý:** Tài liệu này là bản tổng hợp kỹ thuật từ các khuôn khổ công khai, không phải tư vấn pháp lý hay tài chính. Hiện **không tồn tại một chuẩn quốc tế duy nhất có hiệu lực bắt buộc** cho CEX. Các chuẩn dưới đây chủ yếu là khuyến nghị quốc tế, được từng quốc gia luật hóa theo cách riêng.

---

## 1. Mục tiêu

1. Xác định bộ yêu cầu tối thiểu mà một CEX nên đáp ứng để phù hợp với chuẩn quốc tế.
2. Cung cấp danh mục yêu cầu có mã định danh để dùng cho đánh giá, đối chiếu tuân thủ (gap analysis) và thiết kế sản phẩm.
3. Chỉ rõ yêu cầu nào là **chuẩn quốc tế**, yêu cầu nào là **luật khu vực/quốc gia**, yêu cầu nào là **thực hành ngành**.

## 2. Ngoài phạm vi

- Sàn phi tập trung (DEX), DeFi (IOSCO có khuyến nghị riêng).
- Quy định chi tiết của từng quốc gia, gồm cả Việt Nam (nên lập spec riêng).
- Tư vấn cấu trúc pháp lý, thuế cụ thể cho doanh nghiệp.

## 3. Thuật ngữ

| Thuật ngữ   | Ý nghĩa                                                                      |
| ----------- | ---------------------------------------------------------------------------- |
| CEX         | Sàn giao dịch tài sản mã hóa tập trung                                       |
| VASP / CASP | Nhà cung cấp dịch vụ tài sản ảo / tài sản mã hóa (thuật ngữ của FATF / MiCA) |
| KYC / CDD   | Nhận biết khách hàng / thẩm định khách hàng                                  |
| AML / CFT   | Chống rửa tiền / chống tài trợ khủng bố                                      |
| Travel Rule | Quy tắc truyền thông tin bên chuyển và bên nhận giữa các VASP                |
| PoR         | Proof of Reserves, bằng chứng dự trữ                                         |

Từ khóa **MUST**, **SHOULD**, **MAY** dùng theo nghĩa RFC 2119: bắt buộc, nên, có thể.

## 4. Bản đồ các khuôn khổ

| Tầng     | Khuôn khổ                                                               | Tổ chức                    | Tính chất                                 | Trọng tâm                              |
| -------- | ----------------------------------------------------------------------- | -------------------------- | ----------------------------------------- | -------------------------------------- |
| Quốc tế  | Khuyến nghị FATF về tài sản ảo (R.15, R.16)                             | FATF                       | Chuẩn quốc tế, các nước luật hóa          | AML/CFT, Travel Rule                   |
| Quốc tế  | 18 khuyến nghị cho thị trường crypto và tài sản số (2023)               | IOSCO                      | Không ràng buộc, dành cho cơ quan quản lý | Bảo vệ nhà đầu tư, toàn vẹn thị trường |
| Quốc tế  | Crypto-Asset Reporting Framework (CARF)                                 | OECD / G20                 | Chuẩn trao đổi thông tin thuế             | Báo cáo thuế                           |
| Khu vực  | MiCA, DORA, gói AML của EU                                              | EU                         | Luật có hiệu lực                          | Cấp phép, vận hành, an toàn số         |
| Quốc gia | BSA/FinCEN, quy định SEC/CFTC, GENIUS Act (Mỹ); FCA (Anh); MAS; VARA... | Từng nước                  | Luật có hiệu lực                          | Tùy khu vực pháp lý                    |
| Ngành    | ISO 27001, SOC 2, PoR, kiểm toán độc lập                                | Tổ chức tiêu chuẩn / ngành | Tự nguyện                                 | Bảo mật, minh bạch                     |

## 5. Yêu cầu chi tiết

### 5.1 Cấp phép và quản trị (nguồn: FATF, IOSCO, MiCA)

| ID     | Yêu cầu                                                                                                                | Mức    |
| ------ | ---------------------------------------------------------------------------------------------------------------------- | ------ |
| GOV-01 | Sàn MUST có giấy phép hoặc đăng ký tại mỗi khu vực pháp lý mà sàn phục vụ khách hàng                                   | MUST   |
| GOV-02 | Sàn MUST xác định rõ pháp nhân chịu trách nhiệm, cơ cấu sở hữu và người hưởng lợi cuối cùng                            | MUST   |
| GOV-03 | Ban điều hành MUST đáp ứng tiêu chí năng lực và tư cách (fit and proper)                                               | MUST   |
| GOV-04 | Sàn MUST có chính sách quản lý xung đột lợi ích, gồm cả việc sàn tự doanh và niêm yết token do sàn liên quan phát hành | MUST   |
| GOV-05 | Sàn SHOULD có chức năng tuân thủ độc lập với bộ phận kinh doanh                                                        | SHOULD |

### 5.2 AML/CFT và Travel Rule (nguồn: FATF)

| ID     | Yêu cầu                                                                                    | Mức    |
| ------ | ------------------------------------------------------------------------------------------ | ------ |
| AML-01 | MUST thực hiện KYC/CDD theo mức rủi ro trước khi cho phép giao dịch                        | MUST   |
| AML-02 | MUST sàng lọc danh sách trừng phạt và đối tượng chính trị nhạy cảm (PEP)                   | MUST   |
| AML-03 | MUST giám sát giao dịch liên tục và báo cáo giao dịch đáng ngờ cho cơ quan có thẩm quyền   | MUST   |
| AML-04 | MUST thu thập, gửi và nhận thông tin bên chuyển/bên nhận theo Travel Rule với VASP đối tác | MUST   |
| AML-05 | SHOULD dùng công cụ phân tích blockchain để đánh giá rủi ro ví và nguồn tiền               | SHOULD |
| AML-06 | MUST lưu hồ sơ KYC và giao dịch theo thời hạn mà luật sở tại quy định                      | MUST   |
| AML-07 | Cơ chế kiểm soát MUST vận hành hiệu quả trên thực tế, không chỉ tồn tại trên văn bản       | MUST   |

### 5.3 Bảo vệ nhà đầu tư và toàn vẹn thị trường (nguồn: IOSCO, MiCA)

| ID     | Yêu cầu                                                                                            | Mức  |
| ------ | -------------------------------------------------------------------------------------------------- | ---- |
| MKT-01 | MUST có hệ thống giám sát thao túng thị trường, giao dịch nội gián và giao dịch rửa (wash trading) | MUST |
| MKT-02 | MUST công bố công khai quy tắc khớp lệnh, phí và cơ chế xử lý lỗi                                  | MUST |
| MKT-03 | MUST có tiêu chí niêm yết và hủy niêm yết minh bạch, có thẩm định tài sản trước khi niêm yết       | MUST |
| MKT-04 | MUST công bố rủi ro rõ ràng cho khách hàng cá nhân và kiểm soát hoạt động quảng bá                 | MUST |
| MKT-05 | MUST có quy trình tiếp nhận và xử lý khiếu nại                                                     | MUST |
| MKT-06 | MUST hợp tác chia sẻ thông tin với cơ quan quản lý trong và ngoài nước                             | MUST |

### 5.4 Lưu ký và bảo vệ tài sản khách hàng (nguồn: IOSCO, MiCA, thực hành ngành)

| ID     | Yêu cầu                                                                                         | Mức    |
| ------ | ----------------------------------------------------------------------------------------------- | ------ |
| CUS-01 | MUST tách biệt tài sản khách hàng với tài sản của sàn                                           | MUST   |
| CUS-02 | MUST đối soát số dư sổ sách với số dư on-chain thường xuyên                                     | MUST   |
| CUS-03 | SHOULD lưu phần lớn tài sản ở ví lạnh, dùng multi-sig hoặc MPC                                  | SHOULD |
| CUS-04 | SHOULD công bố Proof of Reserves có kiểm toán độc lập, kèm bằng chứng về nghĩa vụ phải trả      | SHOULD |
| CUS-05 | SHOULD có quỹ bảo hiểm hoặc cơ chế bồi thường sự cố                                             | SHOULD |
| CUS-06 | MUST có kế hoạch xử lý khi sàn mất khả năng thanh toán, bảo đảm khách hàng lấy lại được tài sản | MUST   |

### 5.5 An ninh và khả năng chống chịu vận hành (nguồn: IOSCO, DORA, thực hành ngành)

| ID     | Yêu cầu                                                                           | Mức    |
| ------ | --------------------------------------------------------------------------------- | ------ |
| SEC-01 | MUST có khung quản lý rủi ro CNTT và an ninh mạng, gồm kiểm thử xâm nhập định kỳ  | MUST   |
| SEC-02 | MUST có kế hoạch ứng phó sự cố và báo cáo sự cố cho cơ quan quản lý theo quy định | MUST   |
| SEC-03 | MUST có kế hoạch liên tục kinh doanh và khôi phục sau thảm họa                    | MUST   |
| SEC-04 | MUST quản lý rủi ro từ nhà cung cấp bên thứ ba, gồm dịch vụ đám mây               | MUST   |
| SEC-05 | SHOULD đạt chứng nhận ISO 27001 và báo cáo SOC 2                                  | SHOULD |
| SEC-06 | SHOULD áp dụng xác thực mạnh (2FA, whitelist địa chỉ rút) cho khách hàng          | SHOULD |

### 5.6 Báo cáo thuế (nguồn: OECD CARF)

| ID     | Yêu cầu                                                                                                        | Mức  |
| ------ | -------------------------------------------------------------------------------------------------------------- | ---- |
| TAX-01 | MUST thu thập thông tin cư trú thuế (tự khai báo) của khách hàng                                               | MUST |
| TAX-02 | MUST tổng hợp và báo cáo dữ liệu giao dịch cho cơ quan thuế theo định dạng CARF tại khu vực pháp lý đã áp dụng | MUST |
| TAX-03 | MUST theo dõi lộ trình áp dụng CARF của từng quốc gia mà sàn phục vụ                                           | MUST |

## 6. Ma trận đối chiếu nhanh

| Nhóm yêu cầu              | FATF | IOSCO | OECD CARF | MiCA/EU  | Thực hành ngành |
| ------------------------- | :--: | :---: | :-------: | :------: | :-------------: |
| Cấp phép và quản trị      |  ✓   |   ✓   |           |    ✓     |                 |
| AML/CFT, Travel Rule      |  ✓   |       |           |    ✓     |                 |
| Giám sát thị trường       |      |   ✓   |           |    ✓     |                 |
| Lưu ký, tách biệt tài sản |      |   ✓   |           |    ✓     |        ✓        |
| Bảo mật, vận hành         |      |   ✓   |           | ✓ (DORA) |        ✓        |
| Báo cáo thuế              |      |       |     ✓     |          |                 |
| Proof of Reserves         |      |       |           |          |        ✓        |

## 7. Quy trình đánh giá tuân thủ đề xuất

1. **Xác định phạm vi địa lý:** liệt kê các khu vực pháp lý nơi sàn có khách hàng hoặc pháp nhân.
2. **Ánh xạ:** với mỗi khu vực, xác định luật nào đã luật hóa chuẩn FATF, IOSCO, CARF.
3. **Gap analysis:** chấm từng ID yêu cầu ở Mục 5 theo thang: Đạt / Đạt một phần / Chưa đạt / Không áp dụng.
4. **Kế hoạch khắc phục:** gán người chịu trách nhiệm, hạn hoàn thành, mức ưu tiên.
5. **Rà soát định kỳ:** ít nhất mỗi năm một lần hoặc khi có thay đổi quy định lớn.

## 8. Tiêu chí chấp nhận

- [ ] Mọi yêu cầu MUST ở Mục 5 có bằng chứng (chính sách, log, báo cáo kiểm toán) đối chiếu được.
- [ ] Có giấy phép hoặc đăng ký hợp lệ tại tất cả khu vực pháp lý đang phục vụ.
- [ ] Travel Rule hoạt động được với các VASP đối tác chính.
- [ ] Có báo cáo đối soát tài sản khách hàng gần nhất.
- [ ] Có kết quả kiểm thử xâm nhập và kế hoạch ứng phó sự cố được cập nhật.

## 9. Rủi ro và điểm cần lưu ý

| Rủi ro                         | Mô tả                                                                                    |
| ------------------------------ | ---------------------------------------------------------------------------------------- |
| Phân mảnh quy định             | Mỗi nước áp dụng chuẩn khác nhau, mức độ chi tiết và thời điểm hiệu lực khác nhau        |
| Khả năng tương tác Travel Rule | Các giải pháp Travel Rule chưa thống nhất, khó trao đổi dữ liệu giữa các nhà cung cấp    |
| Chuẩn thay đổi nhanh           | FATF, IOSCO, ESMA và các cơ quan quốc gia thường xuyên cập nhật hướng dẫn                |
| Hạn chế của PoR                | PoR không tự nó chứng minh khả năng thanh toán nếu thiếu bằng chứng về nghĩa vụ phải trả |

## 10. Cần xác minh trước khi dùng chính thức

Các điểm dưới đây dựa trên nguồn thứ cấp hoặc có thể đã thay đổi:

- Thời điểm kết thúc giai đoạn chuyển tiếp MiCA tại từng quốc gia thành viên EU (một nguồn nêu hạn chót muộn nhất là 1/7/2026).
- Số lượng khu vực pháp lý đã ban hành Travel Rule (một nguồn nêu 85 theo cập nhật của FATF tháng 6/2025).
- Danh sách quốc gia đã kích hoạt CARF và lịch trao đổi dữ liệu đầu tiên.
- Tiến độ ban hành quy định thi hành GENIUS Act tại Mỹ.
- Phương pháp đánh giá mức độ nhất quán của IOSCO dự kiến công bố trong năm 2026.

## 11. Tài liệu tham chiếu

- FATF: Recommendations (R.15, R.16), Guidance on Virtual Assets and VASPs, các bản Targeted Update hằng năm
- IOSCO: Policy Recommendations for Crypto and Digital Asset Markets (FR11/2023); Thematic Review (FR13/2025)
- OECD: Crypto-Asset Reporting Framework và bản cập nhật Common Reporting Standard 2023
- EU: Regulation (EU) 2023/1114 (MiCA); DORA; EU AML Regulation
- ISO/IEC 27001; AICPA SOC 2

## 12. Lịch sử thay đổi

| Phiên bản | Ngày       | Nội dung          |
| --------- | ---------- | ----------------- |
| 0.1       | 10/12/2026 | Bản nháp đầu tiên |
