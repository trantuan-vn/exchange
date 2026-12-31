# Nạp và rút BTC bằng Sparrow

Hướng dẫn này dành cho khách thử nạp và rút BTC trên sổ Việt Nam local. Sparrow đóng vai ví riêng của bạn ở ngoài sàn và kết nối tới mạng Bitcoin thử `bitcoin-regtest` chạy trong Docker. BTC trên mạng này chỉ để thử và không có giá trị.

MetaMask bản thường chỉ hỗ trợ Bitcoin mainnet, nên việc thử BTC dùng Sparrow.

1. Mở cổng kết nối tới mạng thử
2. Cài và mở Sparrow ở chế độ regtest
3. Kết nối Sparrow với node
4. Tạo ví và nhận BTC thử
5. Nạp BTC vào sàn
6. Rút BTC từ sàn về Sparrow

## 1. Trước khi bắt đầu

| Việc | Giá trị |
| --- | --- |
| Trang ví của khách | http://localhost:3000/wallet |
| Tài sản | `BTC` |
| Mạng thử | `bitcoin-regtest`, địa chỉ bắt đầu bằng `bcrt1` |
| Tốc độ sinh khối | Chỉ sinh khối khi bạn chạy lệnh đào |

Bạn cần có:

- Tài khoản khách trên sàn với hồ sơ định danh đã được duyệt. Cách tạo tài khoản và nộp hồ sơ có trong [Hướng dẫn người dùng](../handover/03-huong-dan-nguoi-dung.md).
- BTC đã được nhân sự mở nạp và rút theo [Bật nạp rút BTC trên cổng nhân sự](../staff_guide/bat-luu-ky-btc.md).

Các con số trong hướng dẫn ứng với cấu hình mẫu của tài liệu nhân sự: ghi có sau 3 xác nhận, chốt sau 6 xác nhận, rút tối thiểu 0,0001 BTC. Số thực tế hiện ngay trên trang ví.

Các lệnh bên dưới chạy trong thư mục gốc của dự án. Khi thay chỗ giữ chỗ như `<dia-chi-sparrow>`, bỏ cả hai dấu `<` và `>`. `-rpcuser` và `-rpcpassword` là thông tin đăng nhập cố định của node thử, khai trong `docker-compose.vn.yaml`.

## 2. Mở cổng kết nối tới mạng thử

Node Bitcoin thử chỉ nhận kết nối từ bên trong Docker. Bạn cần chạy thêm một container chuyển tiếp để Sparrow trên máy gọi được node.

```bash
just compose-vn-chains
docker run -d --rm --name btc-rpc-proxy --network exchange-vn_exchange-network -p 127.0.0.1:18443:18443 alpine/socat TCP-LISTEN:18443,fork,reuseaddr TCP:chain-bitcoin:18443
```

| Lệnh | Ý nghĩa |
| --- | --- |
| `just compose-vn-chains` | Khởi động node Bitcoin thử và node Ethereum thử |
| `docker run … btc-rpc-proxy …` | Mở cổng `18443` trên máy và chuyển tiếp tới node. Chỉ máy của bạn gọi được cổng này |

Kiểm tra node đã sẵn sàng. Lệnh trả về số khối hiện có, bằng `0` nếu chain mới dựng:

```bash
docker exec exchange-vn-chain-bitcoin bitcoin-cli -regtest -rpcuser=local -rpcpassword=local getblockcount
```

Nếu lệnh báo lỗi kết nối, đợi vài giây rồi chạy lại.

Container chuyển tiếp tự xóa khi bị dừng hoặc khi Docker Desktop tắt. Lần sau hãy chạy lại lệnh `docker run` ở trên.

## 3. Cài và mở Sparrow ở chế độ regtest

Tải Sparrow tại [sparrowwallet.com/download](https://sparrowwallet.com/download/). Trên macOS có thể cài bằng Homebrew:

```bash
brew install --cask sparrow
```

Menu của Sparrow không có mục chuyển sang regtest, nên mỗi lần dùng bạn mở Sparrow bằng lệnh. Thoát hẳn Sparrow trước nếu ứng dụng đang mở.

macOS:

```bash
open /Applications/Sparrow.app --args -n regtest
```

Windows (PowerShell), sửa đường dẫn nếu bạn cài ở chỗ khác:

```powershell
$env:SPARROW_NETWORK = "regtest"
& "$env:LOCALAPPDATA\Sparrow\Sparrow.exe"
```

Linux, với bản cài từ gói `.deb` hoặc `.rpm`:

```bash
/opt/sparrow/bin/Sparrow -n regtest
```

Khi mở đúng chế độ, thanh trạng thái của Sparrow hiện **Regtest**. Ví và cấu hình regtest được lưu riêng, tách khỏi ví mainnet.

## 4. Kết nối Sparrow với node

Lần đầu mở, bấm **Next** qua các trang giới thiệu rồi bấm **Configure Server**. Những lần sau, mở phần cài đặt bằng `Cmd + ,` trên macOS hoặc **File** → **Settings...** trên Windows và Linux, rồi chọn tab **Server**.

1. Ở **Type**, chọn **Bitcoin Core**.
2. Điền các ô sau:

| Ô | Giá trị |
| --- | --- |
| URL | `127.0.0.1`, cổng `18443` |
| Authentication | **User / Pass** |
| User / Pass | `local` và `local` |

3. Bấm **Test Connection**. Kết quả báo đã kết nối tới `Cormorant` là thành công.
4. Đóng cửa sổ cài đặt. Công tắc ở góc dưới bên phải chuyển sang màu xanh.

Nếu các ô đang bị khóa, bấm **Edit Existing Connection** để sửa.

Sparrow tạo trong node một ví chỉ đọc tên `cormorant` để theo dõi giao dịch. Khóa của ví vẫn nằm trong Sparrow. Khi node có thêm ví này, các lệnh `-generate` và `sendtoaddress` trong tài liệu nhân sự cần thêm `-rpcwallet=thu`.

## 5. Tạo ví và nhận BTC thử

### Tạo ví

1. Chọn **File** → **New Wallet**, đặt tên ví dụ `khach-thu` rồi bấm **Create Wallet**.
2. Giữ nguyên **Policy Type** là `Single Signature` và **Script Type** là `Native Segwit`.
3. Bấm **New or Imported Software Wallet**.
4. Ở dòng **Mnemonic Words (BIP39)**, mở mũi tên cạnh **Use 24 Words**, chọn **Use 12 Words**, rồi bấm **Generate New**.
5. Ghi lại 12 từ. Bấm **Confirm Backup...**, xác nhận đã ghi, rồi bấm **Re-enter Words...** và nhập lại.
6. Bấm **Create Keystore**, rồi **Import Keystore**.
7. Bấm **Apply**. Với ví thử, có thể chọn **No Password**.

### Nhận BTC thử

1. Mở tab **Receive** và sao chép địa chỉ ở ô **Address**. Địa chỉ bắt đầu bằng `bcrt1q`.
2. Đào 101 khối và nhận phần thưởng vào địa chỉ đó:

```bash
docker exec exchange-vn-chain-bitcoin bitcoin-cli -regtest -rpcuser=local -rpcpassword=local generatetoaddress 101 <dia-chi-sparrow>
```

Phần thưởng của một khối phải chờ thêm 100 khối mới tiêu được. Sau 101 khối, bạn tiêu được phần thưởng của khối đầu tiên, là 50 BTC nếu chain còn mới. Mỗi khối đào thêm sau đó mở khóa tiếp phần thưởng của một khối.

Mở tab **Transactions** để xem số dư. Chỉ cần đào 101 khối một lần.

## 6. Nạp BTC vào sàn

### Lấy địa chỉ nạp

1. Mở http://localhost:3000/wallet và đăng nhập.
2. Ở khối **Nạp và rút**, chọn `BTC` rồi mở tab **Nạp**.
3. Bấm **Sao chép** ở ô **Địa chỉ nạp**. Địa chỉ bắt đầu bằng `bcrt1p`.

### Gửi từ Sparrow

1. Mở tab **Send**.
2. **Pay to**: dán địa chỉ nạp.
3. **Label**: ghi chú tùy ý, ví dụ `Nap san`. Ô này bắt buộc và chỉ lưu trong ví của bạn.
4. **Amount**: `0.05`. Kiểm tra đơn vị cạnh ô là BTC. Có thể cố định đơn vị ở **View** → **Bitcoin Unit** → **BTC**.
5. Giữ nguyên mức phí Sparrow đề xuất rồi bấm **Create Transaction**.
6. Bấm **Finalize Transaction for Signing**, **Sign**, rồi **Broadcast Transaction**.

Phí mạng của lần gửi này trừ vào số dư trong Sparrow.

### Đào khối để xác nhận

Giao dịch vừa gửi nằm chờ trong node. Sàn chỉ thấy khoản nạp khi giao dịch đã vào một khối.

```bash
docker exec exchange-vn-chain-bitcoin bitcoin-cli -regtest -rpcuser=local -rpcpassword=local generatetoaddress 6 <dia-chi-sparrow>
```

Luôn dùng địa chỉ Sparrow của bạn trong lệnh đào. Nếu đào vào địa chỉ nạp, phần thưởng khối cũng bị tính là một khoản nạp.

Muốn xem trạng thái chờ, đào 1 khối trước, đợi khoảng 10 giây, rồi đào tiếp 5 khối.

### Theo dõi trên sàn

Quay lại trang ví. Khoản nạp xuất hiện ở **Các khoản nạp** và **Lịch sử chuyển**.

| Trạng thái | Ý nghĩa |
| --- | --- |
| **Đã thấy, chờ đủ xác nhận** | Sàn đã thấy giao dịch và đang chờ đủ số khối. Số dư khả dụng chưa tăng |
| **Đã ghi có** | Tiền đã vào số dư **Khả dụng** |
| **Tạm giữ, chưa ghi có** | Khoản nạp nhỏ hơn mức tối thiểu ghi trên tab **Nạp**, hoặc thiếu memo |
| **Đã đảo** | Khối chứa giao dịch không còn trên chain, khoản nạp bị hủy |

Khoảng 10 giây sau khi đào đủ khối, khoản nạp chuyển sang **Đã ghi có** và số dư BTC tăng 0,05.

## 7. Rút BTC từ sàn về Sparrow

### Chuẩn bị

Lấy một địa chỉ nhận trong tab **Receive** của Sparrow và ghi lại. Sparrow tự đổi sang địa chỉ mới sau mỗi lần nhận tiền, nhưng địa chỉ cũ vẫn thuộc ví của bạn. Bạn xem lại được mọi địa chỉ ở tab **Addresses**.

Trên môi trường local, nhân sự phải chuẩn bị trước khi lệnh rút đi được. Gửi đúng địa chỉ vừa ghi cho nhân sự để họ làm các việc sau, theo mục 6 của [Bật nạp rút BTC trên cổng nhân sự](../staff_guide/bat-luu-ky-btc.md):

- Nạp tiền trả phí mạng cho sàn.
- Sàng lọc địa chỉ Sparrow của bạn với kết quả `clear`.
- Thêm địa chỉ đó vào danh sách cho phép của cụm ký MPC và bật chính sách ký cho BTC.

### Gửi yêu cầu rút

1. Trên trang ví, chọn `BTC` rồi mở tab **Rút**.
2. **Số lượng**: `0.005`. Giữ trong mức 0,01 BTC mỗi lần để lệnh không phải chờ duyệt.
3. **Địa chỉ đích**: dán đúng địa chỉ đã được chuẩn bị.
4. Nếu hiện phần **Người thụ hưởng**, điền **Họ tên** và **Địa chỉ**. Ô **Địa chỉ** ở đây là nơi ở của người nhận. Phần này luôn hiện khi BTC chưa có giá VND.
5. Bấm **Rút BTC**.

Phí mạng của lệnh rút do sàn trả, nên Sparrow nhận đủ 0,005 BTC.

### Xác nhận lệnh rút

1. Đợi lệnh rút chuyển sang **Đã phát, chờ đủ xác nhận**. Lúc này tab **Transactions** của Sparrow hiện khoản nhận đang chờ xác nhận.
2. Đào 6 khối:

```bash
docker exec exchange-vn-chain-bitcoin bitcoin-cli -regtest -rpcuser=local -rpcpassword=local generatetoaddress 6 <dia-chi-sparrow>
```

3. Đợi khoảng 10 giây. Lệnh rút chuyển sang **Hoàn tất**.

| Trạng thái | Ý nghĩa |
| --- | --- |
| **Đã khóa số dư** | Sàn đã nhận yêu cầu và đang chờ kết quả sàng lọc địa chỉ |
| **Chờ duyệt** | Lệnh cần nhân sự duyệt hoặc sàn chưa đủ tiền sẵn để chi |
| **Đã duyệt, chờ phát** | Lệnh đang chờ ký |
| **Đang phát** | Lệnh đã ký và đang được gửi lên mạng |
| **Đã phát, chờ đủ xác nhận** | Giao dịch đã gửi lên mạng. Hãy đào khối |
| **Hoàn tất** | Lệnh rút đã xong |

Khi nút **Hủy yêu cầu** còn hiện, bạn có thể hủy để lấy lại số dư.

## 8. Khi dùng xong

Thoát Sparrow rồi đóng cổng chuyển tiếp trước khi tắt hoặc reset stack:

```bash
docker stop btc-rpc-proxy
```

Số dư trên mạng thử được giữ lại. Lần sau bạn chạy lại hai lệnh ở mục 2 và mở Sparrow bằng lệnh ở mục 3. Nếu chain bị xóa, ví dụ sau `just db-reset-vn`, hãy đào lại 101 khối theo mục 5.

## 9. Lỗi thường gặp

| Hiện tượng | Việc cần làm |
| --- | --- |
| `network exchange-vn_exchange-network not found` | Chạy `just compose-vn-chains` trước |
| `The container name "/btc-rpc-proxy" is already in use` | Cổng đã mở từ trước. Bỏ qua lệnh này |
| `port is already allocated` hoặc `address already in use` | Tắt chương trình khác đang dùng cổng `18443`, hoặc đổi thành `-p 127.0.0.1:28443:18443` và dùng cổng `28443` trong Sparrow |
| Sparrow mở ở mainnet, địa chỉ bắt đầu bằng `bc1` | Thoát hẳn Sparrow rồi mở lại bằng lệnh ở mục 3 |
| **Test Connection** báo lỗi | Kiểm tra `btc-rpc-proxy` đang chạy, cổng là `18443` và đã chọn **User / Pass** |
| **Test Connection** đứng ở trạng thái đồng bộ | Node vừa khởi động lại và khối mới nhất đã cũ hơn một ngày. Đào 1 khối bằng lệnh `generatetoaddress` |
| Sparrow mất kết nối | Mở lại cổng theo mục 2 rồi bật công tắc ở góc dưới bên phải |
| **Insufficient funds** dù ví có số dư | Phần thưởng khối chưa đủ 100 khối. Đào thêm khối |
| Nút **Create Transaction** bị tắt | Điền ô **Label** và kiểm tra địa chỉ, số lượng |
| Đã gửi nhưng sàn không thấy khoản nạp | Đào thêm khối. Kiểm tra đã gửi đúng địa chỉ nạp |
| **Nạp và rút mở khi hồ sơ được duyệt.** | Bấm **Mở hồ sơ** để nộp hồ sơ hoặc chờ nhân sự duyệt |
| **Tài sản này chưa mở nạp và rút.** | Nhờ nhân sự mở nạp rút BTC |
| **Cổng lưu ký chưa cấu hình đủ.** | Chạy `just compose-vn-chains`, đợi khoảng 10 giây rồi tải lại trang |
| **Đích không hợp lệ hoặc chưa liên kết.** | Dùng địa chỉ regtest bắt đầu bằng `bcrt1` |
| Lệnh rút đứng ở **Đã khóa số dư** | Địa chỉ đích chưa được sàng lọc. Kiểm tra bạn có dán nhầm địa chỉ mới do Sparrow tự đổi không |
| Lệnh rút đứng ở **Đã duyệt, chờ phát** | Địa chỉ đích có thể chưa nằm trong danh sách cho phép. Báo nhân sự |
| **Rút tài sản này đang tạm ngắt để đối soát.** | Chờ nhân sự xử lý. Số dư của bạn không đổi |
| Lệnh `-generate` báo lỗi vì node có nhiều ví | Thêm `-rpcwallet=thu` vào lệnh, hoặc dùng `generatetoaddress` như trong hướng dẫn này |

## 10. Lưu ý an toàn

- Luôn tạo bộ từ khôi phục mới cho ví thử. Không nhập bộ từ của ví chứa tiền thật.
- Không dùng địa chỉ nạp của môi trường local để nhận BTC thật.

Để thử ETH, xem [Nạp và rút ETH bằng MetaMask](su-dung-metamask.md). Để nạp và rút VND, xem [Nạp và rút VND](nap-rut-vnd.md).
