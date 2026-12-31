# Nạp và rút ETH bằng MetaMask

Hướng dẫn này dành cho khách thử nạp và rút ETH trên sổ Việt Nam local. MetaMask đóng vai ví riêng của bạn ở ngoài sàn và kết nối tới mạng Ethereum thử `eip155:31337` chạy trong Docker. ETH trên mạng này chỉ để thử và không có giá trị.

1. Mở cổng kết nối tới mạng thử
2. Thêm mạng thử vào MetaMask
3. Nhận ETH thử vào MetaMask
4. Nạp ETH vào sàn
5. Rút ETH từ sàn về MetaMask

Tên nút trong MetaMask được ghi theo giao diện tiếng Anh của tiện ích trình duyệt. Vị trí và tên nút có thể khác đôi chút giữa các phiên bản.

## 1. Trước khi bắt đầu

| Việc | Giá trị |
| --- | --- |
| Trang ví của khách | http://localhost:3000/wallet |
| Tài sản | `ETH` |
| Mạng thử | `eip155:31337` (chain ID `31337`) |
| Tốc độ sinh khối | Tự sinh một khối mỗi 2 giây |

Bạn cần có:

- Trình duyệt trên máy tính đã cài tiện ích [MetaMask](https://metamask.io/download/) và đã tạo ví. Nên dùng một ví riêng cho việc thử.
- Tài khoản khách trên sàn với hồ sơ định danh đã được duyệt. Cách tạo tài khoản và nộp hồ sơ có trong [Hướng dẫn người dùng](../handover/03-huong-dan-nguoi-dung.md).
- ETH đã được nhân sự mở nạp và rút theo [Bật nạp rút ETH trên cổng nhân sự](../staff_guide/bat-luu-ky-eth.md).

Các con số trong hướng dẫn ứng với cấu hình mẫu của tài liệu nhân sự: ghi có sau 3 xác nhận, chốt sau 6 xác nhận, rút tối thiểu 0,01 ETH. Số thực tế hiện ngay trên trang ví.

Các lệnh bên dưới chạy trong thư mục gốc của dự án. Khi thay chỗ giữ chỗ như `<dia-chi-metamask>`, bỏ cả hai dấu `<` và `>`.

## 2. Mở cổng kết nối tới mạng thử

Node Ethereum thử chỉ nhận kết nối từ bên trong Docker. Bạn cần chạy thêm một container chuyển tiếp để MetaMask trên máy gọi được node.

```bash
just compose-vn-chains
docker run -d --rm --name evm-rpc-proxy --network exchange-vn_exchange-network -p 127.0.0.1:8545:8545 alpine/socat TCP-LISTEN:8545,fork,reuseaddr TCP:chain-evm:8545
```

| Lệnh | Ý nghĩa |
| --- | --- |
| `just compose-vn-chains` | Khởi động node Ethereum thử và node Bitcoin thử |
| `docker run … evm-rpc-proxy …` | Mở cổng `8545` trên máy và chuyển tiếp tới node. Chỉ máy của bạn gọi được cổng này |

Kiểm tra cổng đã thông:

```bash
curl -s -H "content-type: application/json" -d '{"jsonrpc":"2.0","id":1,"method":"eth_chainId","params":[]}' http://127.0.0.1:8545
```

Kết quả có `"result":"0x7a69"` là đúng. `0x7a69` chính là `31337` viết ở hệ 16. Trên Windows, chạy lệnh này trong Git Bash.

Container chuyển tiếp tự xóa khi bị dừng hoặc khi Docker Desktop tắt. Lần sau hãy chạy lại lệnh `docker run` ở trên.

## 3. Thêm mạng thử vào MetaMask

1. Mở MetaMask.
2. Ở tab **Tokens**, bấm danh sách **All networks**.
3. Bấm **Manage networks**.
4. Bấm **Add a custom network** ở cuối danh sách.
5. Điền các ô sau rồi bấm **Save**:

| Ô | Giá trị |
| --- | --- |
| Network name | `Local EVM` |
| Default RPC URL | `http://127.0.0.1:8545` |
| Chain ID | `31337` |
| Currency symbol | `ETH` |
| Block explorer URL | Để trống |

Nếu MetaMask yêu cầu thêm RPC URL trước, chọn **Add RPC URL**, nhập `http://127.0.0.1:8545` và đặt tên tùy ý.

Sau khi lưu, chọn `Local EVM` trong danh sách mạng. Nếu danh sách đã có sẵn một mạng dùng chain ID `31337`, sửa RPC URL của mạng đó thành `http://127.0.0.1:8545`.

## 4. Nhận ETH thử vào MetaMask

Ví mới có số dư bằng 0 trên mạng thử. Node có sẵn một ví chứa ETH thử để cấp cho bạn.

1. Trong MetaMask, sao chép địa chỉ Ethereum của tài khoản. Địa chỉ bắt đầu bằng `0x` và dài 42 ký tự.
2. Gửi 10 ETH thử tới địa chỉ đó:

```bash
docker exec exchange-vn-chain-evm cast send --unlocked --from 0xf39fd6e51aad88f6f4ce6ab8827279cfffb92266 <dia-chi-metamask> --value 10ether
```

Giữ đuôi `ether` sau số lượng. Thiếu đuôi này thì lệnh hiểu số đó là wei, đơn vị nhỏ nhất của ETH.

Sau vài giây lệnh in biên nhận. Dòng `status` là `1 (success)` nghĩa là tiền đã chuyển. MetaMask hiện số dư 10 ETH trên mạng `Local EVM`. Bạn cũng có thể xem số dư bằng lệnh:

```bash
docker exec exchange-vn-chain-evm cast balance --ether <dia-chi-metamask>
```

## 5. Nạp ETH vào sàn

### Lấy địa chỉ nạp

1. Mở http://localhost:3000/wallet và đăng nhập.
2. Ở khối **Nạp và rút**, chọn `ETH` rồi mở tab **Nạp**.
3. Bấm **Sao chép** ở ô **Địa chỉ nạp**.

### Gửi từ MetaMask

1. Mở MetaMask và bấm **Send**.
2. Chọn mạng `Local EVM` và token `ETH`. Kiểm tra kỹ tên mạng, vì địa chỉ `0x…` trông giống nhau trên mọi mạng EVM.
3. Dán địa chỉ nạp vào ô người nhận.
4. Nhập số lượng `2` rồi bấm **Continue**.
5. Xem lại địa chỉ nhận và phí mạng, rồi bấm **Confirm**.

Phí mạng của lần gửi này trừ vào số dư trong MetaMask. Hãy chừa lại một ít ETH trong ví để trả phí.

### Theo dõi trên sàn

Quay lại trang ví. Khoản nạp xuất hiện ở **Các khoản nạp** và **Lịch sử chuyển**.

| Trạng thái | Ý nghĩa |
| --- | --- |
| **Đã thấy, chờ đủ xác nhận** | Sàn đã thấy giao dịch và đang chờ đủ số khối. Số dư khả dụng chưa tăng |
| **Đã ghi có** | Tiền đã vào số dư **Khả dụng** |
| **Tạm giữ, chưa ghi có** | Khoản nạp nhỏ hơn mức tối thiểu ghi trên tab **Nạp**, hoặc thiếu memo |
| **Đã đảo** | Khối chứa giao dịch không còn trên chain, khoản nạp bị hủy |

Thường sau khoảng 15 giây khoản nạp chuyển sang **Đã ghi có** và số dư ETH tăng 2. Trạng thái chờ có thể qua nhanh tới mức bạn không kịp thấy.

Nên nạp một lần đủ lớn. Mỗi lệnh rút ETH lấy tiền từ một địa chỉ duy nhất trên chain, thường là địa chỉ nạp của bạn, nên lệnh rút cần nhỏ hơn số ETH đã nạp vào địa chỉ đó.

## 6. Rút ETH từ sàn về MetaMask

### Chuẩn bị

Trên môi trường local, nhân sự phải chuẩn bị trước khi lệnh rút đi được. Gửi địa chỉ MetaMask của bạn cho nhân sự để họ làm các việc sau, theo mục 7 của [Bật nạp rút ETH trên cổng nhân sự](../staff_guide/bat-luu-ky-eth.md):

- Nạp tiền trả phí mạng cho sàn.
- Sàng lọc địa chỉ MetaMask của bạn với kết quả `clear`.
- Thêm địa chỉ đó vào danh sách cho phép của cụm ký MPC và bật chính sách ký cho ETH.

### Gửi yêu cầu rút

1. Trên trang ví, chọn `ETH` rồi mở tab **Rút**.
2. **Số lượng**: `0.5`. Giữ trong mức 1 ETH mỗi lần để lệnh không phải chờ duyệt.
3. **Địa chỉ đích**: dán đúng địa chỉ MetaMask đã được chuẩn bị.
4. Nếu hiện phần **Người thụ hưởng**, điền **Họ tên** và **Địa chỉ**. Ô **Địa chỉ** ở đây là nơi ở của người nhận. Phần này luôn hiện khi ETH chưa có giá VND.
5. Bấm **Rút ETH**.

Phí mạng của lệnh rút do sàn trả, nên MetaMask nhận đủ 0,5 ETH.

### Theo dõi lệnh rút

| Trạng thái | Ý nghĩa |
| --- | --- |
| **Đã khóa số dư** | Sàn đã nhận yêu cầu và đang chờ kết quả sàng lọc địa chỉ |
| **Chờ duyệt** | Lệnh cần nhân sự duyệt hoặc sàn chưa đủ tiền sẵn để chi |
| **Đã duyệt, chờ phát** | Lệnh đang chờ ký |
| **Đang phát** | Lệnh đã ký và đang được gửi lên mạng |
| **Đã phát, chờ đủ xác nhận** | Giao dịch đã lên mạng, đang chờ đủ số khối |
| **Hoàn tất** | Lệnh rút đã xong |

Khi nút **Hủy yêu cầu** còn hiện, bạn có thể hủy để lấy lại số dư.

Sau khi lệnh **Hoàn tất**, số dư ETH trong MetaMask tăng 0,5. Tab **Activity** của MetaMask có thể không liệt kê giao dịch nhận trên mạng thử, nên hãy đối chiếu bằng số dư.

## 7. Khi dùng xong

Đóng cổng chuyển tiếp trước khi tắt hoặc reset stack:

```bash
docker stop evm-rpc-proxy
```

Số dư trên mạng thử được giữ lại. Lần sau bạn chỉ cần chạy lại hai lệnh ở mục 2. Nếu chain bị xóa, ví dụ sau `just db-reset-vn`, hãy nhận lại ETH thử theo mục 4.

## 8. Lỗi thường gặp

| Hiện tượng | Việc cần làm |
| --- | --- |
| `network exchange-vn_exchange-network not found` | Chạy `just compose-vn-chains` trước |
| `The container name "/evm-rpc-proxy" is already in use` | Cổng đã mở từ trước. Bỏ qua lệnh này |
| `port is already allocated` hoặc `address already in use` | Tắt chương trình khác đang dùng cổng `8545`, hoặc đổi thành `-p 127.0.0.1:18545:8545` và dùng `http://127.0.0.1:18545` trong MetaMask |
| MetaMask không kết nối được RPC | Đợi vài giây cho node khởi động rồi kiểm tra lại bằng lệnh `curl` ở mục 2. Nếu `evm-rpc-proxy` không còn chạy, mở lại cổng |
| Số dư trong MetaMask vẫn là 0 | Kiểm tra đang xem mạng `Local EVM` và địa chỉ nhận tiền đúng với tài khoản đang chọn |
| Giao dịch treo hoặc báo lỗi nonce sau khi chain bị xóa | Chọn mạng `Local EVM`, vào **Settings** → **Developer tools** → **Delete activity and nonce data**. Bản cũ nằm ở **Settings** → **Advanced** → **Clear activity tab data** |
| **Nạp và rút mở khi hồ sơ được duyệt.** | Bấm **Mở hồ sơ** để nộp hồ sơ hoặc chờ nhân sự duyệt |
| **Tài sản này chưa mở nạp và rút.** | Nhờ nhân sự mở nạp rút ETH |
| **Cổng lưu ký chưa cấu hình đủ.** | Chạy `just compose-vn-chains`, đợi khoảng 10 giây rồi tải lại trang |
| MetaMask báo đã gửi nhưng sàn không thấy khoản nạp | Kiểm tra đã gửi trên mạng `Local EVM` và đúng địa chỉ nạp. Nếu đúng cả hai, báo nhân sự |
| Lệnh rút đứng ở **Đã khóa số dư** | Địa chỉ đích chưa được sàng lọc |
| Lệnh rút đứng ở **Đã duyệt, chờ phát** | Địa chỉ đích có thể chưa nằm trong danh sách cho phép, hoặc không có một địa chỉ nạp nào đủ tiền cho cả lệnh. Hủy lệnh và thử số nhỏ hơn, hoặc báo nhân sự |
| **Rút tài sản này đang tạm ngắt để đối soát.** | Chờ nhân sự xử lý. Số dư của bạn không đổi |

## 9. Lưu ý an toàn

- Dùng ví riêng cho việc thử. Không nhập cụm từ khôi phục của ví chứa tiền thật vào môi trường thử.
- Không gửi ETH thật từ Ethereum mainnet tới địa chỉ nạp của môi trường local.
- Chỉ gửi trực tiếp từ tài khoản MetaMask thường. ETH đi qua hợp đồng thông minh không được sàn ghi nhận.

Để thử BTC, xem [Nạp và rút BTC bằng Sparrow](su-dung-sparrow.md). Để nạp và rút VND, xem [Nạp và rút VND](nap-rut-vnd.md).
