# 04. Kiến trúc hệ thống

Tài liệu này mô tả các thành phần và đường nối. Tên khối là biên trách nhiệm. Giai đoạn đầu không bắt buộc mỗi khối là một crate.

## 1. Hiện trạng trong repo

```text
apps/frontend          Next.js, TradingView, WebAuthn/passkey (gỡ Turnkey), Zustand
apps/backend           Axum REST + WebSocket, matching engine một luồng
apps/bots              Bot tự doanh thử, gồm phản chiếu sổ Hyperliquid
packages/shared        openapi.json, websocket.json
packages/sdk-*         Client Rust, TypeScript, Python sinh từ schema
PostgreSQL             users, tokens, markets, orders, trades, balances
ClickHouse             nến OHLCV
```

Luồng đặt lệnh đang chạy trong `MatchingEngine::handle_place_order`:

1. REST nhận `POST /api/trade` với `user_address` trong body. Trường chữ ký chưa được kiểm.
2. Engine kiểm tra cấu hình thị trường, khóa số dư bằng một câu lệnh, ghi lệnh, khớp trên sổ trong bộ nhớ, ghi giao dịch và phí ở giao dịch database khác, rồi mới sửa sổ nhớ.
3. WebSocket phát giao dịch, sổ lệnh và số dư.

Điểm đứt khi tiến trình chết, và cách giai đoạn A bịt các điểm đó, nằm ở spec giai đoạn A. Kiến trúc đích dưới đây giữ thuật toán khớp, đổi biên quanh engine.

## 2. Kiến trúc đích

```text
Kênh
  Web, khóa API, bot tự doanh, cổng vận hành
        │
Định danh và phiên          Phân quyền           Cổng vào lệnh
  KYC, thiết bị, IP           RBAC                 tick, lot, hạn mức,
                                                   diện nhà đầu tư, trần giá
        │
Hàng đợi lệnh ──────────► Matching engine
        │                     sự kiện khớp, hủy
        ▼                     ▼
Sổ cái kép ◄──────────── Thực thi trong một commit
  khách | nhà cái | phí | thuế | đang chuyển
        │
Lưu ký on-chain            Cổng VND              Thuế và báo cáo
  ví nóng, ấm, lạnh          ngân hàng             khấu trừ, gói tháng
        │
Giám sát                   Nhật ký               Công bố
  thao túng, rửa tiền        chỉ chèn              phí, sự cố
```

Hai sổ không nằm trong một tiến trình dùng chung database:

```text
Triển khai sổ VN                         Triển khai sổ INTL
  vùng Việt Nam                            vùng theo giấy phép sở tại
  PostgreSQL riêng                         PostgreSQL riêng
  khóa ví riêng                            khóa ví riêng
  cổng ngân hàng VND                       cổng tiền theo giấy phép đó
  cùng mã nguồn                            cùng mã nguồn
```

Bot tạo thanh khoản gọi API như một khách nội bộ của đúng sổ. Bot không có đường tắt vào bộ nhớ sổ lệnh và không đọc hàng chờ rút.

## 3. Biên từng khối

| Khối            | Được làm                                                                                    | Không được làm                           |
| --------------- | ------------------------------------------------------------------------------------------- | ---------------------------------------- |
| Cổng vào lệnh   | Xác thực phiên hoặc chữ ký, trạng thái tài khoản, diện nhà đầu tư, tick, lot, trần, hạn mức | Khớp lệnh, sửa số dư                     |
| Matching engine | Khớp trên sổ nhớ, lập danh sách khớp                                                        | Gọi KYC, ngân hàng, chain                |
| Sổ cái          | Ghi bút toán và cập nhật bảng số dư vật hóa trong cùng một commit                           | Nhận giá từ chain                        |
| Lưu ký          | Theo dõi giao dịch chain, ký trong hạn mức, đối soát ví                                     | Sửa số dư ngoài bút toán                 |
| Cổng VND        | Khớp sao kê với mã tham chiếu                                                               | Ghi có khi chưa khớp tên và số tài khoản |
| ClickHouse      | Nến và thống kê                                                                             | Nguồn số dư, nguồn phục hồi lệnh         |
| Cổng vận hành   | Duyệt, ngắt, công bố, xuất báo cáo                                                          | Dùng chung phiên với ứng dụng khách      |

## 4. Đường đặt lệnh đích

Bám thứ tự đã chốt cho giai đoạn A, rồi thêm các cửa của giai đoạn sau ở cổng vào.

1. Cổng vào kiểm tra phiên, trạng thái tài khoản, diện nhà đầu tư, bước giá, lô, trần, hạn mức. Sai ở đây thì trả lỗi, không ghi nhật ký lệnh.
2. Ghi nhật ký `received` và commit. Sổ nhớ chưa đổi.
3. Engine đọc sổ nhớ, lập danh sách khớp và bút toán. Bước này thuần.
4. Không đủ số dư hoặc ngoài trần: ghi `rejected`, không bút toán, không sửa sổ nhớ.
5. Một commit ghi sổ cái, số dư vật hóa, lệnh, giao dịch và nhật ký `committed`.
6. Sau commit mới sửa sổ nhớ.
7. WebSocket phát sự kiện. Kênh riêng chỉ tới phiên của chủ tài khoản.

Khóa số dư là bút toán `client_available` sang `client_locked`. Mỗi giao dịch khớp thêm bút toán phí. Từ giai đoạn B, lệnh bán thuộc diện bị khấu trừ thêm bút toán thuế.

## 5. Dữ liệu

PostgreSQL là nguồn sự thật của lệnh, giao dịch, sổ cái và nhật ký. Bảng số dư vật hóa chỉ để đọc nhanh, cập nhật trong cùng giao dịch với bút toán.

ClickHouse nhận giao dịch đã commit để dựng nến. Mất ClickHouse thì dựng lại nến từ PostgreSQL. Không chiều ngược lại.

Ảnh chụp sổ lệnh mỗi giây chỉ để phát WebSocket. Phục hồi nạp lệnh còn mở từ PostgreSQL, rồi phát lại nhật ký `received` chưa có kết cục.

## 6. Trạng thái thị trường và ngắt

Ngắt là đổi trạng thái, không xóa sổ. Lệnh mở giữ nguyên cho đến khi vận hành hủy. Hủy hàng loạt trả phần khóa còn lại bằng bút toán.

| Trạng thái      | Lệnh mới                      | Lệnh đang mở       | Rút                                 |
| --------------- | ----------------------------- | ------------------ | ----------------------------------- |
| `trading`       | Nhận                          | Giữ                | Theo hạn mức                        |
| `post_only`     | Chỉ lệnh không ăn thanh khoản | Giữ                | Theo hạn mức                        |
| `halt`          | Từ chối                       | Giữ                | Theo quyết định sự cố               |
| `withdraw_only` | Từ chối                       | Không còn khớp mới | Mở                                  |
| `delisted`      | Từ chối                       | Không còn          | Mở cho đến khi số dư khách về không |

## 7. Triển khai và môi trường

| Môi trường        | Faucet                                       | Dữ liệu                                      | Việc                              |
| ----------------- | -------------------------------------------- | -------------------------------------------- | --------------------------------- |
| Thử local và CI   | Bật bằng cờ biên dịch `test-tools`           | Database riêng, được tạo lại                 | Test                              |
| Diễn tập phục hồi | Tắt                                          | Bản sao trong lãnh thổ Việt Nam khi là sổ VN | `pg_restore` và truy vấn bất biến |
| Vận hành          | Tắt, không có đường bật bằng biến môi trường | Sổ thật                                      | Nhận khách sau giai đoạn E        |

Ảnh Docker vận hành build release không bật `test-tools`. Biến môi trường không được mở lại route faucet trên bản đã dịch.

Metric khớp lệnh và độ sâu phục vụ tại địa chỉ nội bộ, không gắn vào router công khai, không có nhãn tài khoản.

## 8. Phụ thuộc bên ngoài

| Bên                         | Vai trò                              | Ràng buộc                                                                                            |
| --------------------------- | ------------------------------------ | ---------------------------------------------------------------------------------------------------- |
| WebAuthn / passkey (khách)  | Yếu tố giữ khóa đăng nhập phía khách | Không phải danh tính pháp lý. Không dùng Turnkey/SaaS ví ngoài lãnh thổ                              |
| MPC self-hosted + HSM (sàn) | Ký rút / custody ví nóng–ấm–lạnh     | Toàn bộ node và audit ký trong lãnh thổ Việt Nam; xem `docs/spec/kien-truc-vault-kms-hsm-mpc-cex.md` |
| Ngân hàng                   | Tiền VND tách biệt                   | Sàn đối soát; ngân hàng báo cáo tài khoản chuyên dùng                                                |
| Hãng KYC, nếu dùng          | Hỗ trợ đối chiếu                     | Dữ liệu gốc vẫn ở Việt Nam                                                                           |
| Node chain                  | Đọc khối và phát giao dịch           | Ít nhất hai nguồn cho mỗi tài sản trước khi ghi có tiền thật                                         |
| Cloud / DC nội địa          | Chạy ứng dụng                        | Vùng của sổ Việt Nam nằm trong lãnh thổ. Bên này không gỡ trách nhiệm của sàn                        |

## 9. Việc cố ý chưa tách service

Giai đoạn A và B vẫn chạy engine, API và sổ cái trong `apps/backend`. Tách tiến trình lưu ký và cổng ngân hàng khi bắt đầu giai đoạn C, vì hai khối đó có khóa và mạng khác với tiến trình nhận lệnh.

Khi một sổ cần hàng triệu tài khoản, số replica và biên process lấy theo [spec scale Kubernetes](../spec/12-scale-k8s.md). Thuật toán khớp và thứ tự commit ở tài liệu này giữ nguyên. Spec đó cấm tăng replica của process đang giữ sổ nhớ.
