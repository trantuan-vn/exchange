# Bật nạp rút BTC trên cổng nhân sự

Hướng dẫn này dành cho sổ Việt Nam local và dùng mạng thử `bitcoin-regtest`. Mỗi token có khai báo chain riêng; hệ thống chọn cách cấp địa chỉ, đọc nạp và ký rút theo khai báo đó. Token khác làm cùng các bước với khai báo của token ấy.

1. Chèn chính sách, chọn họ chain và mạng
2. Thêm hai nguồn chain, mỗi nguồn một URL RPC
3. Thêm ba địa chỉ nóng, lạnh, treasury của cụm MPC
4. Bật lưu ký

`just compose-vn-up` chạy sẵn `custodyd` và `signer`. Sau bước 4, khoản nạp đủ xác nhận được cộng số dư.

## 1. Trước khi bắt đầu

| Việc           | Giá trị                            |
| -------------- | ---------------------------------- |
| Cổng nhân sự   | http://127.0.0.1:3001              |
| Trang làm việc | **Tài sản** (`/assets`)            |
| Tài sản        | `BTC`                              |
| Số lẻ BTC      | 8, nên `1 BTC = 100.000.000 atoms` |

Chạy stack trong thư mục gốc của dự án:

```bash
just compose-vn-up
```

`just compose-vn-up` không bật node thử. Chạy tiếp ba lệnh sau để dựng mạng Bitcoin thử và tạo tiền thử:

```bash
just compose-vn-chains
docker exec exchange-vn-chain-bitcoin bitcoin-cli -regtest -rpcuser=local -rpcpassword=local createwallet thu
docker exec exchange-vn-chain-bitcoin bitcoin-cli -regtest -rpcuser=local -rpcpassword=local -generate 101
```

| Lệnh                     | Ý nghĩa                                                                                                                                                                   |
| ------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `just compose-vn-chains` | Khởi động node Bitcoin regtest `chain-bitcoin` và node EVM `chain-evm`. `custodyd` cần node này để đọc chain. Thiếu node thì khách không nhận được địa chỉ nạp            |
| `createwallet thu`       | Tạo ví tên `thu` trong node. Ví này đóng vai ví riêng của khách ở ngoài sàn, tách biệt với ví MPC của sàn                                                                 |
| `-generate 101`          | Đào 101 khối và trả phần thưởng vào ví `thu`. Phần thưởng phải chờ thêm 100 khối mới tiêu được, nên sau lệnh này ví có 50 BTC thử. Danh sách in ra là mã băm của các khối |

Trong hai lệnh sau, `docker exec exchange-vn-chain-bitcoin` chạy lệnh bên trong container của node, `bitcoin-cli -regtest` gọi Bitcoin Core trên mạng regtest, còn `-rpcuser` và `-rpcpassword` là thông tin đăng nhập RPC của node local.

Nếu `createwallet` báo lỗi kết nối, đợi vài giây cho node khởi động rồi chạy lại. Ví `thu` và 101 khối chỉ cần tạo một lần. Các khối đã đào được giữ lại kể cả khi Docker Desktop tắt đột ngột, và node tự mở lại ví `thu` khi khởi động. Sau lần tạo đầu tiên, bỏ qua hai lệnh này.

`signer` phải đang chạy để ghi khóa công khai của cụm MPC. Khóa ký nằm trong cụm MPC; không ai phải tạo hay giữ seed phrase.

Cần hai nhân sự khác nhau, cả hai đều được duyệt:

| Tên trên cổng | Địa chỉ ký local                             |
| ------------- | -------------------------------------------- |
| Nhân sự một   | `0x8d9d30a53a55723ef844cf60d8f497cc03411452` |
| Nhân sự hai   | `0x95e2a5aad1cbff216b494117e304e37ddc4e3847` |

Cả hai đang giữ vai `market` và `reconciliation`.

1. Mở trình duyệt có ví, ví dụ MetaMask.
2. Chọn đúng địa chỉ của người đang đăng nhập.
3. Vào http://127.0.0.1:3001
4. Bấm **Ký và vào**.
5. Mở menu **Tài sản**.
6. Bấm dòng `BTC`.

Người đang đăng nhập là **Chỗ 1**. Mỗi lần chèn chính sách, thêm nguồn, hoặc thêm địa chỉ, việc chờ người thứ hai. Người `reconciliation` khác đăng nhập rồi xác nhận. Hai chỗ phải là hai người khác nhau.

Lý do bắt buộc, tối đa 200 ký tự, không chứa 9 chữ số liền nhau. Ví dụ: `Mo nap rut BTC lab`.

Khi thành công, góc màn hình hiện **Đã ghi.**

VND không đi đường này. VND mở bằng tài khoản ngân hàng sàn rồi **Bật nạp rút VND**.

## 2. Chèn chính sách

Chọn **Họ chain** trước. Form điền sẵn mạng, mẫu địa chỉ và phí gợi ý cho họ đó.

| Họ chain  | Mạng                                                                                          | Dùng khi                                                                 |
| --------- | --------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------ |
| `bitcoin` | `bitcoin-regtest`, `bitcoin-signet`, `bitcoin-testnet`, `bitcoin-testnet4`, `bitcoin-mainnet` | Token có 8 số lẻ trên mạng Bitcoin                                       |
| `evm`     | `eip155:<chain id>`, ví dụ `eip155:31337`                                                     | Coin gốc (18 số lẻ) hoặc token ERC-20                                    |
| `sim`     | `sim`                                                                                         | Sổ thử, địa chỉ `sim1…` không nhận tiền thật                             |
| `other`   | Tên tự đặt                                                                                    | Họ chain chưa có adapter. Lưu được chính sách nhưng chưa bật được lưu ký |

Với BTC local, chọn `bitcoin` và `bitcoin-regtest`, rồi điền:

| Ô trên form           | Số điền           | Nghĩa                                        |
| --------------------- | ----------------- | -------------------------------------------- |
| Xác nhận ghi có       | `3`               | Đủ 3 khối thì cộng số dư nạp                 |
| Xác nhận cuối         | `6`               | Đủ 6 khối thì khoản được chốt                |
| Bụi (atoms)           | `0`               | Không bỏ khoản nhỏ                           |
| Rút tối thiểu (atoms) | `10000`           | Bitcoin không cho rút dưới 546 satoshi       |
| Phí mạng (atoms)      | `2000`            | Phí cố định mỗi giao dịch, tính bằng satoshi |
| Nóng mỗi lần          | `1000000`         | `0,01 BTC`                                   |
| Nóng mỗi ngày         | `3000000`         | `0,03 BTC`                                   |
| Ấm mỗi lần            | `10000000`        | `0,1 BTC`                                    |
| Ấm mỗi ngày           | `20000000`        | `0,2 BTC`                                    |
| Tài khoản mỗi lần     | `1000000000`      | `10 BTC`                                     |
| Tài khoản mỗi ngày    | `1000000000`      | `10 BTC`                                     |
| Dung sai đối soát     | `20000`           | Đủ cho phí của 10 lần chuyển nội bộ          |
| Mẫu địa chỉ           | Giữ mẫu form điền | Địa chỉ regtest `bcrt1…`, `m…`, `n…`, `2…`   |

Phí của lệnh rút được ghi sổ. Phí của lần chuyển giữa các ví của sàn thì không, nên **Dung sai đối soát** phải đủ cho tổng phí các lần chuyển đó. Vượt dung sai thì rút bị ngắt.

1. Để tick **Dòng mở sổ**. Bỏ tick thì chính sách chưa hiệu lực ngay, các bước sau sẽ báo thiếu chính sách.
2. Để trống **Bắt buộc memo**.
3. Ghi lý do, ví dụ `Chen chinh sach BTC lab`.
4. Bấm **Chèn chính sách**. Việc chờ người thứ hai.
5. Đăng xuất, đăng nhập nhân sự `reconciliation`, mở lại **Tài sản**, bấm dòng `BTC`, bấm **Xác nhận chỗ thứ hai**.

Kiểm tra: khối **Lưu ký chain · BTC** hiện `bitcoin · bitcoin-regtest`. Dòng **Còn thiếu** vẫn còn nguồn chain, nóng, lạnh, treasury.

Khi đã thêm địa chỉ của cụm MPC hoặc đã bật lưu ký, họ chain, mạng và hợp đồng của token không đổi được nữa. Nếu BTC trên sổ local đã bật lưu ký bằng `sim` từ trước, chạy `just db-reset-vn` để làm lại từ đầu.

## 3. Thêm nguồn chain `alpha` và `beta`

Sàn cần ít nhất hai nguồn với hai URL khác nhau. Tên nguồn chỉ gồm chữ, số, `.`, `_`, `-`. URL phải gọi được từ container `custodyd`.

| Tên nguồn | URL RPC                                    |
| --------- | ------------------------------------------ |
| `alpha`   | `http://local:local@chain-bitcoin:18443`   |
| `beta`    | `http://local:local@chain-bitcoin-b:18443` |

Hai URL local này trỏ vào cùng một node và chỉ để thử. Khi vận hành thật, dùng hai node độc lập.

Làm hai lần:

1. Điền **Tên nguồn** và **URL RPC**
2. Bấm nút chỗ 1, rồi để người `reconciliation` khác đăng nhập xác nhận
3. Ghi lý do, ví dụ `Them nguon alpha BTC`
4. Bấm **Thêm nguồn**

Kiểm tra: bảng **Nguồn chain** có `alpha` và `beta`. Bảng chỉ hiện máy chủ và cổng, phần đăng nhập trong URL được ẩn. Nguồn đã thêm không sửa được.

## 4. Thêm ba địa chỉ nóng, lạnh, treasury

Đây là địa chỉ vận hành của sàn. Mỗi tầng chỉ nhận đúng địa chỉ mà cụm MPC sinh cho token và tầng đó. Tầng **ấm** không bắt buộc.

Làm ba lần, mỗi lần một tầng:

1. Chọn **Tầng**
2. Bấm vào địa chỉ ở dòng **Địa chỉ của cụm MPC cho tầng này** để điền
3. Bấm nút chỗ 1, rồi để người `reconciliation` khác đăng nhập xác nhận
4. Ghi lý do, ví dụ `Them dia chi nong BTC`
5. Bấm **Thêm địa chỉ**

Kiểm tra: màn hình hiện **Đủ điều kiện bật.** Nút **Bật lưu ký** sáng lên.

## 5. Bật lưu ký

Bước này cần vai `reconciliation`. Một người ghi, không chọn Chỗ 2.

1. Ô **Lý do**: `Bat luu ky BTC lab`
2. Bấm **Bật lưu ký**

Kiểm tra trên cổng nhân sự:

- Khối lưu ký hiện **Nạp và rút tài sản này đang mở.**
- Bảng tài sản: cột **Nạp** và **Rút** của `BTC` chuyển **mở**

`custodyd` bắt đầu đọc chain từ khối hiện tại ở lượt quét đầu tiên, khoảng 5 giây sau. Tiền gửi vào địa chỉ vận hành trước thời điểm đó sẽ không được ghi nhận.

Kiểm tra phía khách:

1. Mở http://localhost:3000/wallet
2. Chọn BTC, mở nạp
3. Địa chỉ nạp bắt đầu bằng `bcrt1p`

## 6. Thử nạp và rút trên regtest

Regtest chỉ sinh khối khi được yêu cầu bằng `-generate`. Các số dưới đây ứng với chính sách ở mục 2: ghi có sau 3 xác nhận và chốt sau 6 xác nhận. Số lượng trong `sendtoaddress` tính bằng BTC.

### Thử nạp

Chép địa chỉ nạp `bcrt1p…` trên trang http://localhost:3000/wallet và thay vào `<dia-chi-nap>`.

1. Gửi 0,05 BTC thử từ ví `thu`. Lệnh trả về mã giao dịch:

   ```bash
   docker exec exchange-vn-chain-bitcoin bitcoin-cli -regtest -rpcuser=local -rpcpassword=local sendtoaddress <dia-chi-nap> 0.05
   ```

2. Đào 1 khối để đưa giao dịch vào chain:

   ```bash
   docker exec exchange-vn-chain-bitcoin bitcoin-cli -regtest -rpcuser=local -rpcpassword=local -generate 1
   ```

   Đợi khoảng 10 giây. Khoản nạp hiện **Đã thấy, chờ đủ xác nhận**. Tiền đang nằm ở `suspense` nên số dư khả dụng chưa tăng.

3. Đào thêm 5 khối cho đủ 6 xác nhận:

   ```bash
   docker exec exchange-vn-chain-bitcoin bitcoin-cli -regtest -rpcuser=local -rpcpassword=local -generate 5
   ```

   Đợi khoảng 10 giây rồi tải lại trang ví. Khoản nạp chuyển sang **Đã ghi có** và số dư BTC của khách tăng 0,05.

Nếu không cần xem trạng thái chờ, có thể gộp bước 2 và 3 thành `-generate 6`. Mỗi khối đào thêm cũng mở khóa thêm 50 BTC thử cho ví `thu`.

### Nạp tiền trả phí cho sàn

Trước khi thử rút, gửi 0,01 BTC vào địa chỉ treasury để sàn có tiền trả phí mạng. Lấy `<dia-chi-treasury>` trong khối **Lưu ký chain · BTC** trên trang **Tài sản**.

```bash
docker exec exchange-vn-chain-bitcoin bitcoin-cli -regtest -rpcuser=local -rpcpassword=local sendtoaddress <dia-chi-treasury> 0.01
docker exec exchange-vn-chain-bitcoin bitcoin-cli -regtest -rpcuser=local -rpcpassword=local -generate 6
```

Chỉ gửi tiền của sàn vào địa chỉ treasury. Tiền gửi từ ngoài vào địa chỉ nóng hoặc lạnh bị giữ lại.

### Chuẩn bị để thử rút

Để rút được, cần thêm ba việc:

1. Địa chỉ nhận đã được sàng lọc với kết quả `clear`: `address_screen --actor <staff_uuid> --asset BTC --address <dia-chi> --list sanctions --version 2026-12 --outcome clear`.
2. Địa chỉ nhận nằm trong danh sách cho phép của cụm MPC, mỗi dòng một địa chỉ. Chuyển nội bộ cũng cần địa chỉ nhận trong danh sách này.
3. Chính sách của cụm MPC khai cùng chain với chính sách tài sản.

Chính sách MPC đi kèm repo đang tạm dừng. Chép `deploy/mpc/policy.toml` và `deploy/mpc/whitelist` ra chỗ khác, sửa bản chép, rồi đặt `MPC_POLICY_LOCAL` và `MPC_WHITELIST_LOCAL` trỏ tới hai file đó trước khi chạy `just compose-vn-up`.

```toml
region = "vn"
paused = false
venue_id = "vn"

[[assets]]
token = "BTC"
network = "bitcoin"
network_id = "bitcoin-regtest"
# contract = "0x..."   # chỉ cho token ERC-20
hot_per_tx = "1000000"
hot_daily = "3000000"
warm_per_tx = "10000000"
warm_daily = "20000000"
max_gas = "2000"
```

Cụm MPC chỉ ký từ ví nóng, ví ấm và địa chỉ nạp. Ví lạnh và treasury không ký qua cụm này.

## 7. Token EVM và các token khác

- Node EVM local: mạng `eip155:31337`, URL `http://chain-evm:8545` và `http://chain-evm-b:8545`, tự sinh khối mỗi 2 giây.
- **Hợp đồng** để trống với coin gốc. Với ERC-20, điền địa chỉ hợp đồng; số lẻ của token phải bằng `decimals()` của hợp đồng.
- **Phí mạng** luôn tính bằng wei và là mức tối đa cho một giao dịch. Giá gas bằng phí này chia cho 21.000 (coin gốc) hoặc 100.000 (ERC-20).
- Với coin gốc 18 số lẻ, nâng các hạn mức cho phù hợp: `1 coin = 1000000000000000000 atoms`.
- Mỗi lệnh rút EVM lấy tiền từ một địa chỉ duy nhất. Nếu tiền nằm rải ở nhiều địa chỉ nạp, gom về ví nóng bằng chuyển nội bộ.
- Địa chỉ gửi ERC-20 phải có sẵn coin gốc để trả phí. Hệ thống không tự nạp phí.
- Coin gốc gửi qua lệnh gọi bên trong hợp đồng không được ghi nhận. Khách nên gửi trực tiếp từ ví.
- Nếu một giao dịch EVM của sàn bị revert trên chain, `custodyd` dừng xử lý token đó cho tới khi kỹ thuật kiểm tra.
- Memo: Bitcoin đọc từ output `OP_RETURN`, coin gốc EVM đọc từ dữ liệu kèm giao dịch. ERC-20 không hỗ trợ memo.
- ETH xem [Bật nạp rút ETH trên cổng nhân sự](bat-luu-ky-eth.md).

Nhận tiền mainnet vẫn phải qua cổng vận hành và pháp chế. Cụm MPC hiện tại là bản thử nghiệm.

## 8. Thứ tự không được đảo

**Chèn chính sách → thêm `alpha` → thêm `beta` → thêm nóng → thêm lạnh → thêm treasury → Bật lưu ký**

## 9. Lỗi thường gặp

| Hiện trên màn hình                                                | Việc cần làm                                                                                                                                                             |
| ----------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `Không có quyền vào cổng này.`                                    | Đổi đúng địa chỉ ví của nhân sự, rồi ký lại                                                                                                                              |
| Nút ghi bị tắt, dòng **Chưa được duyệt trong 24 giờ đầu.**        | Dùng Nhân sự một hoặc Nhân sự hai                                                                                                                                        |
| `SELF_APPROVAL`                                                   | Chỗ 2 phải là người khác Chỗ 1                                                                                                                                           |
| `Cần một lý do.`                                                  | Điền lý do trước khi bấm                                                                                                                                                 |
| `INVALID_PARAMETER` khi chèn chính sách                           | Kiểm tra số lẻ của token, tên mạng, hợp đồng, phí mạng lớn hơn 0, và mẫu địa chỉ có nhận địa chỉ của mạng đó không. Token đã có địa chỉ cụm MPC thì không đổi chain được |
| `CUSTODY_DISABLED` khi thêm địa chỉ                               | Chèn chính sách trước, và giữ tick **Dòng mở sổ**                                                                                                                        |
| `ADDRESS_INVALID`                                                 | Dùng đúng địa chỉ cụm MPC gợi ý cho tầng đó                                                                                                                              |
| `COMMAND_CONFLICT`                                                | Tên nguồn, URL RPC hoặc địa chỉ đó đã có trên token                                                                                                                      |
| Còn thiếu **khóa công khai của cụm MPC**                          | Kiểm tra `docker logs exchange-vn-signer`                                                                                                                                |
| Còn thiếu **adapter chain**                                       | Token đang khai `other`                                                                                                                                                  |
| `CUSTODY_INCOMPLETE`                                              | Đọc dòng **Còn thiếu**                                                                                                                                                   |
| `RECON_HALT`                                                      | Cửa đang ngắt. Gỡ ngắt ở trang **Đối soát** sau khi sổ sạch                                                                                                              |
| Khách vẫn thấy `CUSTODY_DISABLED`                                 | Chưa bấm **Bật lưu ký**, hoặc chính sách chưa hiệu lực                                                                                                                   |
| Trang **Tài sản** báo đã mở nhưng khách thấy `CUSTODY_INCOMPLETE` | `custodyd` chưa đọc được khối đầu tiên. Chạy `just compose-vn-chains` rồi đợi khoảng 10 giây. Nếu vẫn lỗi, xem `docker logs exchange-vn-custodyd`                        |
| Log `exchange-vn-chain-bitcoin` có `not serving RPC`              | Node không dựng lại đủ các khối đã ghi nhận nên tạm ngừng phục vụ để sàn không đảo khoản nạp. Giữ nguyên volume `chain_bitcoin` và báo kỹ thuật                          |
| Nạp không về                                                      | Kiểm tra đã đào khối sau `sendtoaddress` chưa, rồi xem `docker logs exchange-vn-custodyd`                                                                                |
| Lệnh rút đứng ở `approved`                                        | Xem `docker logs exchange-vn-signer` và chính sách cụm MPC                                                                                                               |
