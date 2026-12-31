# Bật nạp rút ETH trên cổng nhân sự

Hướng dẫn này dành cho sổ Việt Nam local và dùng mạng Ethereum thử `eip155:31337`. Mỗi token có khai báo chain riêng; hệ thống chọn cách cấp địa chỉ, đọc nạp và ký rút theo khai báo đó. Coin gốc của mạng EVM khác làm cùng các bước với khai báo của mạng ấy.

1. Kiểm tra token `ETH` có 18 số lẻ
2. Chèn chính sách, chọn họ chain và mạng
3. Thêm hai nguồn chain, mỗi nguồn một URL RPC
4. Thêm ba địa chỉ nóng, lạnh, treasury của cụm MPC
5. Bật lưu ký

`just compose-vn-up` chạy sẵn `custodyd` và `signer`. Sau bước 5, khoản nạp đủ xác nhận được cộng số dư.

## 1. Trước khi bắt đầu

| Việc           | Giá trị                                                            |
| -------------- | ------------------------------------------------------------------ |
| Cổng nhân sự   | http://127.0.0.1:3001                                              |
| Trang làm việc | **Tài sản** (`/assets`)                                            |
| Tài sản        | `ETH`                                                              |
| Số lẻ ETH      | 18, nên `1 ETH = 1.000.000.000.000.000.000 atoms` (1 atom = 1 wei) |

Chạy stack trong thư mục gốc của dự án:

```bash
just compose-vn-up
```

`just compose-vn-up` không bật node thử. Chạy tiếp ba lệnh sau để dựng mạng Ethereum thử và kiểm tra tiền thử:

```bash
just compose-vn-chains
docker exec exchange-vn-chain-evm cast chain-id
docker exec exchange-vn-chain-evm cast balance --ether 0xf39fd6e51aad88f6f4ce6ab8827279cfffb92266
```

| Lệnh                               | Ý nghĩa                                                                                                                                                        |
| ---------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `just compose-vn-chains`           | Khởi động node EVM `chain-evm` và node Bitcoin regtest `chain-bitcoin`. `custodyd` cần node này để đọc chain. Thiếu node thì khách không nhận được địa chỉ nạp |
| `cast chain-id`                    | Hỏi mã mạng của node. Kết quả phải là `31337`                                                                                                                  |
| `cast balance --ether 0xf39f…2266` | Xem số dư của ví thử có sẵn trong node. Ví này đóng vai ví riêng của khách ở ngoài sàn, tách biệt với ví MPC của sàn. Lúc mới dựng, ví có 10.000 ETH thử       |

Trong hai lệnh sau, `docker exec exchange-vn-chain-evm` chạy lệnh bên trong container của node, còn `cast` là công cụ dòng lệnh gọi node Ethereum.

Nếu `cast` báo lỗi kết nối, đợi vài giây cho node khởi động rồi chạy lại. Node tự sinh một khối mỗi 2 giây, nên không cần tạo ví hay đào khối. Dữ liệu chain và số dư được giữ lại kể cả khi Docker Desktop tắt đột ngột.

`signer` phải đang chạy để ghi khóa công khai của cụm MPC. Khóa ký nằm trong cụm MPC; không ai phải tạo hay giữ seed phrase.

Cần hai nhân sự khác nhau, cả hai đều được duyệt:

| Tên trên cổng | Địa chỉ ký local                             |
| ------------- | -------------------------------------------- |
| Nhân sự một   | `0x8d9d30a53a55723ef844cf60d8f497cc03411452` |
| Nhân sự hai   | `0x95e2a5aad1cbff216b494117e304e37ddc4e3847` |

Cả hai đang giữ vai `legal`, `market` và `reconciliation`.

1. Mở trình duyệt có ví, ví dụ MetaMask.
2. Chọn đúng địa chỉ của người đang đăng nhập.
3. Vào http://127.0.0.1:3001
4. Bấm **Ký và vào**.
5. Mở menu **Tài sản**.

Người đang đăng nhập là **Chỗ 1**. Mỗi lần tạo token, chèn chính sách, thêm nguồn, hoặc thêm địa chỉ, việc chờ người thứ hai. Người đủ vai trò chỗ 2 đăng nhập rồi xác nhận. Hai chỗ phải là hai người khác nhau.

Lý do bắt buộc, tối đa 200 ký tự, không chứa 9 chữ số liền nhau. Ví dụ: `Mo nap rut ETH lab`.

Khi thành công, góc màn hình hiện **Đã ghi.**

VND không đi đường này. VND mở bằng tài khoản ngân hàng sàn rồi **Bật nạp rút VND**.

## 2. Kiểm tra token ETH

Sổ Việt Nam mới dựng có sẵn `BTC`, `ETH` và `VND`. `ETH` được tạo với 18 số lẻ từ `apps/backend/config.vn.toml`. Bấm dòng `ETH` trong bảng tài sản rồi sang mục 3. Sổ dựng từ bản cũ thì xem phần kiểm tra ở cuối mục này.

### Nếu chưa có ETH

Bước này cần người đăng nhập có vai `legal` và Chỗ 2 có vai `market`. Điền ở khối **Tạo token**:

| Ô trên form | Giá trị    |
| ----------- | ---------- |
| Mã          | `ETH`      |
| Số lẻ       | `18`       |
| Tên         | `Ethereum` |

Ô **Số lẻ** điền sẵn `8`. Phải sửa thành `18`, vì hệ thống chỉ nhận coin gốc EVM có 18 số lẻ và cổng nhân sự không sửa được số lẻ sau khi tạo.

1. Ghi lý do, ví dụ `Tao token ETH lab`.
2. Bấm **Tạo token**. Việc chờ người thứ hai.
3. Đăng xuất, đăng nhập nhân sự `market`, mở lại **Tài sản**, bấm **Xác nhận chỗ thứ hai**.

Kiểm tra: bảng tài sản có dòng `ETH`. Bấm dòng đó để mở phần cấu hình.

### Nếu sổ được dựng từ bản cũ

Bảng tài sản không hiện số lẻ. Xem bằng lệnh:

```bash
docker exec exchange-vn-postgres psql -U postgres -d exchange -c "SELECT ticker, decimals FROM tokens WHERE ticker = 'ETH'"
```

Kết quả là `18` thì bấm dòng `ETH` và sang mục 3. Kết quả khác `18` thì chọn một trong hai cách:

- Tạo một mã thử khác, ví dụ `TETH`, với 18 số lẻ và dùng mã đó ở mọi chỗ ghi `ETH` trong hướng dẫn này.
- Chỉ trên sổ local, xóa token chưa dùng rồi tạo lại qua cổng nhân sự:

  ```bash
  docker exec exchange-vn-postgres psql -U postgres -d exchange -c "DELETE FROM tokens WHERE ticker = 'ETH' AND decimals <> 18"
  ```

  Lệnh báo `DELETE 1` là đã xóa. Nếu `ETH` đã có chính sách, thị trường hoặc bút toán, lệnh báo lỗi khóa ngoại và không xóa gì. Khi đó dùng mã thử khác, hoặc chạy `just db-reset-vn` để xóa toàn bộ dữ liệu sổ và làm lại từ đầu.

## 3. Chèn chính sách

Chọn **Họ chain** trước. Form điền sẵn mạng, mẫu địa chỉ và phí gợi ý cho họ đó.

| Họ chain  | Mạng                                                                                          | Dùng khi                                                                 |
| --------- | --------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------ |
| `evm`     | `eip155:<chain id>`, ví dụ `eip155:31337`                                                     | Coin gốc (18 số lẻ) hoặc token ERC-20                                    |
| `bitcoin` | `bitcoin-regtest`, `bitcoin-signet`, `bitcoin-testnet`, `bitcoin-testnet4`, `bitcoin-mainnet` | Token có 8 số lẻ trên mạng Bitcoin                                       |
| `sim`     | `sim`                                                                                         | Sổ thử, địa chỉ `sim1…` không nhận tiền thật                             |
| `other`   | Tên tự đặt                                                                                    | Họ chain chưa có adapter. Lưu được chính sách nhưng chưa bật được lưu ký |

Với ETH local, chọn `evm`, giữ `eip155:31337`, rồi điền:

| Ô trên form           | Số điền                 | Nghĩa                                                       |
| --------------------- | ----------------------- | ----------------------------------------------------------- |
| Hợp đồng              | Để trống                | ETH là coin gốc của mạng                                    |
| Xác nhận ghi có       | `3`                     | Đủ 3 khối thì cộng số dư nạp                                |
| Xác nhận cuối         | `6`                     | Đủ 6 khối thì khoản được chốt                               |
| Bụi (atoms)           | `0`                     | Không bỏ khoản nhỏ                                          |
| Rút tối thiểu (atoms) | `10000000000000000`     | `0,01 ETH`                                                  |
| Phí mạng (atoms)      | `210000000000000`       | Tối đa `0,00021 ETH` mỗi giao dịch, ứng với giá gas 10 gwei |
| Nóng mỗi lần          | `1000000000000000000`   | `1 ETH`                                                     |
| Nóng mỗi ngày         | `3000000000000000000`   | `3 ETH`                                                     |
| Ấm mỗi lần            | `10000000000000000000`  | `10 ETH`                                                    |
| Ấm mỗi ngày           | `20000000000000000000`  | `20 ETH`                                                    |
| Tài khoản mỗi lần     | `100000000000000000000` | `100 ETH`                                                   |
| Tài khoản mỗi ngày    | `100000000000000000000` | `100 ETH`                                                   |
| Dung sai đối soát     | `2100000000000000`      | `0,0021 ETH`, đủ cho phí của 10 lần chuyển nội bộ           |
| Mẫu địa chỉ           | Giữ mẫu form điền       | `^0x[0-9a-fA-F]{40}$`, địa chỉ gồm `0x` và 40 ký tự hex     |

Các hạn mức form điền sẵn quá nhỏ cho 18 số lẻ, nên phải thay hết. Muốn đổi một số ETH khác ra atoms, chạy `docker exec exchange-vn-chain-evm cast to-wei 0.5 ether` và thay `0.5` bằng số cần đổi.

Giá gas của giao dịch sàn gửi bằng **Phí mạng** chia cho 21.000. Giá này phải đủ trả phí cơ sở của mạng thì giao dịch mới vào khối. Node local khởi động với phí cơ sở khoảng 1 gwei.

Phí thực trả của lệnh rút được ghi sổ. Phí của lần chuyển giữa các ví của sàn thì không, nên **Dung sai đối soát** phải đủ cho tổng phí của các lần chuyển đó. Vượt dung sai thì rút bị ngắt.

1. Để tick **Dòng mở sổ**. Bỏ tick thì chính sách đầu tiên của token bị từ chối.
2. Để trống **Bắt buộc memo**.
3. Ghi lý do, ví dụ `Chen chinh sach ETH lab`.
4. Bấm **Chèn chính sách**. Việc chờ người thứ hai.
5. Đăng xuất, đăng nhập nhân sự `reconciliation`, mở lại **Tài sản**, bấm dòng `ETH`, bấm **Xác nhận chỗ thứ hai**.

Kiểm tra: khối **Lưu ký chain · ETH** hiện `evm · eip155:31337`. Dòng **Còn thiếu** vẫn còn nguồn chain, nóng, lạnh, treasury.

Khi đã thêm địa chỉ của cụm MPC hoặc đã bật lưu ký, họ chain, mạng và hợp đồng của token không đổi được nữa. Nếu ETH trên sổ local đã bật lưu ký bằng `sim` từ trước, dùng một mã thử khác hoặc chạy `just db-reset-vn` để làm lại từ đầu.

## 4. Thêm nguồn chain `alpha` và `beta`

Sàn cần ít nhất hai nguồn với hai URL khác nhau. Tên nguồn chỉ gồm chữ, số, `.`, `_`, `-`. URL phải gọi được từ container `custodyd`, nên dùng tên `chain-evm` thay cho `localhost`.

| Tên nguồn | URL RPC                   |
| --------- | ------------------------- |
| `alpha`   | `http://chain-evm:8545`   |
| `beta`    | `http://chain-evm-b:8545` |

Hai URL local này trỏ vào cùng một node và chỉ để thử. Khi vận hành thật, dùng hai node độc lập.

Làm hai lần:

1. Điền **Tên nguồn** và **URL RPC**
2. Bấm nút chỗ 1, rồi để người đủ vai trò chỗ 2 đăng nhập xác nhận
3. Ghi lý do, ví dụ `Them nguon alpha ETH`
4. Bấm **Thêm nguồn**

Kiểm tra: bảng **Nguồn chain** có `alpha` và `beta`. Bảng chỉ hiện máy chủ và cổng; phần đăng nhập và đường dẫn trong URL được ẩn. Nguồn đã thêm không sửa được.

## 5. Thêm ba địa chỉ nóng, lạnh, treasury

Đây là địa chỉ vận hành của sàn. Mỗi tầng chỉ nhận đúng địa chỉ mà cụm MPC sinh cho token và tầng đó. Tầng **ấm** không bắt buộc.

Làm ba lần, mỗi lần một tầng:

1. Chọn **Tầng**
2. Bấm vào địa chỉ ở dòng **Địa chỉ của cụm MPC cho tầng này** để điền
3. Bấm nút chỗ 1, rồi để người đủ vai trò chỗ 2 đăng nhập xác nhận
4. Ghi lý do, ví dụ `Them dia chi nong ETH`
5. Bấm **Thêm địa chỉ**

Kiểm tra: màn hình hiện **Đủ điều kiện bật.** Nút **Bật lưu ký** sáng lên.

## 6. Bật lưu ký

Bước này cần vai `reconciliation`. Một người ghi, không chọn Chỗ 2.

1. Ô **Lý do**: `Bat luu ky ETH lab`
2. Bấm **Bật lưu ký**

Kiểm tra trên cổng nhân sự:

- Khối lưu ký hiện **Nạp và rút tài sản này đang mở.**
- Bảng tài sản: cột **Nạp** và **Rút** của `ETH` chuyển **mở**

`custodyd` bắt đầu đọc chain từ khối hiện tại ở lượt quét đầu tiên, khoảng 5 giây sau. Tiền gửi vào địa chỉ vận hành trước thời điểm đó sẽ không được ghi nhận.

Kiểm tra phía khách:

1. Mở http://localhost:3000/wallet bằng tài khoản đã được duyệt hồ sơ
2. Chọn ETH, mở **Nạp**
3. Địa chỉ nạp bắt đầu bằng `0x` và dài 42 ký tự

## 7. Thử nạp và rút trên mạng Ethereum thử

Các bước dưới đây ứng với chính sách ở mục 3. `--value` tính bằng ETH và phải có đuôi `ether`; thiếu đuôi này thì `cast` hiểu là wei. `--unlocked --from …` cho node ký thay ví thử, chỉ dùng được với ví có sẵn của node local.

### Thử nạp

Chép địa chỉ nạp `0x…` trên trang http://localhost:3000/wallet và thay vào `<dia-chi-nap>`.

1. Gửi 2 ETH thử từ ví thử:

   ```bash
   docker exec exchange-vn-chain-evm cast send --unlocked --from 0xf39fd6e51aad88f6f4ce6ab8827279cfffb92266 <dia-chi-nap> --value 2ether
   ```

   Sau vài giây lệnh in biên nhận. Dòng `status` phải là `1 (success)`; dòng `transactionHash` là mã giao dịch.

2. Đợi khoảng 15 giây rồi xem lại trang ví. Khoản nạp chuyển sang **Đã ghi có** và số dư ETH của khách tăng 2.

Trong vài giây đầu, khoản nạp có thể hiện **Đã thấy, chờ đủ xác nhận**. Lúc đó tiền nằm ở `suspense` nên số dư khả dụng chưa tăng. Node tự sinh khối nên trạng thái này qua rất nhanh.

### Nạp tiền trả phí cho sàn

Trước khi thử rút, gửi 0,1 ETH vào địa chỉ treasury để sàn có tiền trả phí mạng. Lấy `<dia-chi-treasury>` trong khối **Lưu ký chain · ETH** trên trang **Tài sản**.

```bash
docker exec exchange-vn-chain-evm cast send --unlocked --from 0xf39fd6e51aad88f6f4ce6ab8827279cfffb92266 <dia-chi-treasury> --value 0.1ether
```

Chỉ gửi tiền của sàn vào địa chỉ treasury. Tiền gửi từ ngoài vào địa chỉ nóng hoặc lạnh bị giữ lại.

### Chuẩn bị để thử rút

Để rút được, cần thêm ba việc:

1. Địa chỉ nhận đã được sàng lọc với kết quả `clear`: `address_screen --actor <staff_uuid> --asset ETH --address <dia-chi> --list sanctions --version 2026-12 --outcome clear`.
2. Địa chỉ nhận nằm trong danh sách cho phép của cụm MPC, mỗi dòng một địa chỉ. Chuyển nội bộ cũng cần địa chỉ nhận trong danh sách này.
3. Chính sách của cụm MPC khai cùng chain với chính sách tài sản.

Chính sách MPC đi kèm repo đang tạm dừng. Chép `deploy/mpc/policy.toml` và `deploy/mpc/whitelist` ra chỗ khác, sửa bản chép, rồi đặt `MPC_POLICY_LOCAL` và `MPC_WHITELIST_LOCAL` trỏ tới hai file đó trước khi chạy `just compose-vn-up`.

```toml
region = "vn"
paused = false
venue_id = "vn"

[[assets]]
token = "ETH"
network = "evm"
network_id = "eip155:31337"
# contract = "0x..."   # chỉ cho token ERC-20
hot_per_tx = "1000000000000000000"
hot_daily = "3000000000000000000"
warm_per_tx = "10000000000000000000"
warm_daily = "20000000000000000000"
max_gas = "210000000000000"
```

Nếu đang thử cả BTC, giữ khối `[[assets]]` của BTC và thêm khối của ETH vào cùng file.

Cụm MPC chỉ ký từ ví nóng, ví ấm và địa chỉ nạp. Ví lạnh và treasury không ký qua cụm này.

### Thử rút

1. Trên trang ví, chọn ETH rồi mở **Rút**.
2. **Số lượng**: `0.5` (dùng dấu chấm). Giữ trong mức **Nóng mỗi lần** để lệnh không phải chờ duyệt.
3. **Địa chỉ đích**: địa chỉ đã chuẩn bị ở trên, ví dụ `0x70997970c51812dc3a010c7d01b50e0d17dc79c8`.
4. Điền **Họ tên** và **Địa chỉ** ở phần **Người thụ hưởng**. Phần này bắt buộc khi ETH chưa có giá VND.
5. Bấm **Rút ETH**.

Lệnh rút chuyển sang **Hoàn tất** sau khi giao dịch đủ 6 xác nhận. Xem số dư trên chain bằng `docker exec exchange-vn-chain-evm cast balance --ether <dia-chi>`.

Mỗi lệnh rút ETH lấy tiền từ một địa chỉ duy nhất, thường là một địa chỉ nạp của khách. Địa chỉ đó phải có đủ số tiền rút cộng **Phí mạng**, nên lệnh rút không thể lấy hết số ETH đang nằm ở đó. Tiền trong treasury chỉ bù phí trên sổ sách.

Nếu tiền nằm rải ở nhiều địa chỉ nạp, cần gom về ví nóng bằng chuyển nội bộ. Hiện cổng nhân sự chưa có màn hình hay lệnh cho việc này, nên khi thử hãy nạp một lần đủ lớn vào một địa chỉ.

## 8. Mạng EVM khác và token ERC-20

- Mạng ghi dạng `eip155:<chain id>`, ví dụ `eip155:11155111` cho Sepolia và `eip155:1` cho Ethereum mainnet. Cả hai nguồn RPC phải cùng mạng đó.
- Số xác nhận và phí ở mục 3 chỉ dành cho mạng local. Trên mạng công khai, chọn lại theo mạng đó. Xem phí cơ sở hiện tại bằng `cast base-fee --rpc-url <url>`.
- **Hợp đồng** để trống với coin gốc. Với ERC-20, điền địa chỉ hợp đồng; số lẻ của token phải bằng `decimals()` của hợp đồng.
- **Phí mạng** luôn tính bằng wei. Với ERC-20, giá gas bằng phí này chia cho 100.000.
- Địa chỉ gửi ERC-20 phải có sẵn coin gốc để trả phí. Hệ thống không tự nạp phí.
- Mỗi token có bộ địa chỉ riêng, kể cả khi hai token cùng nằm trên một mạng.
- ETH gửi qua lệnh gọi bên trong hợp đồng, ví dụ từ ví hợp đồng thông minh, không được ghi nhận. Khách nên gửi trực tiếp từ ví thường.
- Lệnh rút ETH chỉ có 21.000 gas. Địa chỉ nhận là hợp đồng cần nhiều gas hơn thì giao dịch không được gửi.
- Nếu một giao dịch EVM của sàn bị revert trên chain, `custodyd` dừng xử lý token đó cho tới khi kỹ thuật kiểm tra.
- Memo của ETH đọc từ dữ liệu kèm giao dịch. ERC-20 không hỗ trợ memo.
- BTC xem [Bật nạp rút BTC trên cổng nhân sự](bat-luu-ky-btc.md).

Nhận tiền mainnet vẫn phải qua cổng vận hành và pháp chế. Cụm MPC hiện tại là bản thử nghiệm.

## 9. Thứ tự không được đảo

**Kiểm tra token 18 số lẻ → chèn chính sách → thêm `alpha` → thêm `beta` → thêm nóng → thêm lạnh → thêm treasury → Bật lưu ký**

## 10. Lỗi thường gặp

| Hiện trên màn hình                                                | Việc cần làm                                                                                                                                                             |
| ----------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `Không có quyền vào cổng này.`                                    | Đổi đúng địa chỉ ví của nhân sự, rồi ký lại. Nếu vẫn lỗi, kiểm tra `exchange-vn-ops-proxy` có đang chạy không                                                            |
| Nút ghi bị tắt, dòng **Chưa được duyệt trong 24 giờ đầu.**        | Dùng Nhân sự một hoặc Nhân sự hai                                                                                                                                        |
| Không thấy khối **Tạo token**                                     | Đăng nhập bằng nhân sự có vai `legal`                                                                                                                                    |
| `ASSET_EXISTS`                                                    | Mã `ETH` đã có. Kiểm tra số lẻ theo mục 2                                                                                                                                |
| `SELF_APPROVAL`                                                   | Chỗ 2 phải là người khác Chỗ 1                                                                                                                                           |
| `Cần một lý do.`                                                  | Điền lý do trước khi bấm                                                                                                                                                 |
| `INVALID_PARAMETER` khi chèn chính sách                           | Kiểm tra ETH có 18 số lẻ, mạng đúng dạng `eip155:31337`, phí mạng lớn hơn 0 và lần chèn đầu có tick **Dòng mở sổ**. Token đã có địa chỉ cụm MPC thì không đổi chain được |
| `CUSTODY_DISABLED` khi thêm địa chỉ                               | Chèn chính sách trước                                                                                                                                                    |
| `ADDRESS_INVALID`                                                 | Dùng đúng địa chỉ cụm MPC gợi ý cho tầng đó                                                                                                                              |
| `COMMAND_CONFLICT`                                                | Tên nguồn, URL RPC hoặc địa chỉ đó đã có trên token                                                                                                                      |
| Còn thiếu **khóa công khai của cụm MPC**                          | Kiểm tra `docker logs exchange-vn-signer`                                                                                                                                |
| Còn thiếu **adapter chain**                                       | Token đang khai `other`                                                                                                                                                  |
| `CUSTODY_INCOMPLETE`                                              | Đọc dòng **Còn thiếu**                                                                                                                                                   |
| `RECON_HALT`                                                      | Cửa đang ngắt. Gỡ ngắt ở trang **Đối soát** sau khi sổ sạch                                                                                                              |
| Khách vẫn thấy `CUSTODY_DISABLED`                                 | Chưa bấm **Bật lưu ký**, hoặc chính sách chưa hiệu lực                                                                                                                   |
| Trang **Tài sản** báo đã mở nhưng khách thấy `CUSTODY_INCOMPLETE` | `custodyd` chưa đọc được khối đầu tiên. Chạy `just compose-vn-chains` rồi đợi khoảng 10 giây. Nếu vẫn lỗi, xem `docker logs exchange-vn-custodyd`                        |
| Log `custodyd` có `node is on eip155:…, declared eip155:…`        | Mạng khai trong chính sách khác mạng của node                                                                                                                            |
| Log `custodyd` có `is catching up`                                | `custodyd` đang đọc bù các khối cũ. Đợi nó đọc tới khối mới nhất                                                                                                         |
| Nạp không về                                                      | Kiểm tra biên nhận có `status` là `1 (success)` và đúng địa chỉ nạp, rồi xem `docker logs exchange-vn-custodyd`                                                          |
| Lệnh rút đứng ở `requested`                                       | Địa chỉ nhận chưa có kết quả sàng lọc `clear`                                                                                                                            |
| Lệnh rút đứng ở `needs_liquidity`                                 | Tổng ETH ở tầng nóng chưa đủ cho số tiền rút cộng phí mạng. Hủy lệnh và rút ít hơn                                                                                       |
| Lệnh rút đứng ở `approved`                                        | Xem `docker logs exchange-vn-signer` và chính sách cụm MPC. Cũng kiểm tra có một địa chỉ nạp đủ tiền cho cả lệnh cộng phí mạng không                                     |
| Lệnh rút đứng ở `signed`                                          | Kiểm tra node còn chạy. Có thể giá gas thấp hơn phí cơ sở của mạng, hoặc địa chỉ nhận cần hơn 21.000 gas                                                                 |
