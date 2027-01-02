# Hướng dẫn cụm MPC trên sổ Việt Nam local

Tài liệu này dành cho nhân sự vận hành stack `vn` trên máy local. Cụm MPC giữ khóa ký rút. Không ai trên cổng nhân sự, trang khách, hay backend giữ đủ khóa đó.

Đọc kèm:

- [Bật nạp rút BTC](bat-luu-ky-btc.md)
- [Bật nạp rút ETH](bat-luu-ky-eth.md)

VND không đi qua MPC. Nạp rút VND dùng tài khoản ngân hàng và nguồn sao kê.

## 1. MPC làm gì

Khi khách rút BTC hoặc ETH, số dư bị khóa ngay. Lệnh chỉ được phát lên chain sau khi có chữ ký. Chữ ký đó do cụm MPC tạo.

Ngưỡng là **2-of-3**:

- Có ba máy giữ mảnh: `mpc-han`, `mpc-hcm`, `mpc-sgn`
- Cần ít nhất hai mảnh mới ghép được chữ ký
- Một máy chết vẫn ký được nếu còn hai máy
- Dưới hai máy thì cụm từ chối, không có đường lấy khóa nóng thay thế

`signer` không giữ mảnh. Nó chỉ lấy lệnh `approved` rồi nhờ `mpc-coordinator` ký. Coordinator kiểm tra chính sách rồi mới hỏi các participant.

Nạp tiền **không cần** MPC ký. `custodyd` đọc chain và cộng số dư khi đủ xác nhận. MPC chỉ cần khi tiền phải **đi ra** từ ví sàn: rút khách, hoặc chuyển nội bộ giữa các địa chỉ lưu ký.

## 2. Các container

Chỉ `just compose-vn-up` bật profile `mpc`. Stack `internal` không có cụm này.

| Container | Việc |
| --- | --- |
| `exchange-vn-mpc-keygen` | Tạo khóa một lần lúc dựng stack. Chạy xong thì thoát, không còn trong `docker ps` |
| `exchange-vn-mpc-han` | Giữ mảnh 1 |
| `exchange-vn-mpc-hcm` | Giữ mảnh 2 |
| `exchange-vn-mpc-sgn` | Giữ mảnh 3 |
| `exchange-vn-mpc-coordinator` | Đọc sổ staff lúc ký, kiểm tra từng yêu cầu, ghép chữ ký, ghi audit |
| `exchange-vn-signer` | Lấy lệnh rút `approved`, gọi coordinator, ghi kết quả ký |
| `exchange-vn-custodyd` | Đọc nạp, phát giao dịch đã ký, theo dõi xác nhận |

Cụm MPC không mở cổng ra máy host. Kiểm tra từ bên trong container coordinator.

Không copy mảnh khóa, không mở volume `mpc_share_*`, không đưa cổng `8090`/`8091` ra Internet.

## 3. Một nguồn sự thật trên cổng staff

Hạn mức, chain và địa chỉ nhận được khai trên cổng staff. Coordinator tự đọc các dòng đó trong Postgres lúc ký. `signer` không chuyển các số ấy sang cụm.

| Việc | Nơi ghi | Coordinator đọc lúc ký |
| --- | --- | --- |
| Chain, hạn mức nóng/ấm, phí mạng | Trang **Tài sản**, dòng chính sách đang hiệu lực | `asset_policies` |
| Địa chỉ rút của khách | **Hàng rút**, sàng lọc **sạch** | dòng `address_screenings` mới nhất |
| Địa chỉ chuyển nội bộ | Địa chỉ lưu ký đã khai trên **Tài sản** | `custody_addresses` không gắn tài khoản khách |
| Tạm dừng ký | `deploy/local/mpc-policy.toml` hoặc file `/state/pause` | file local của cụm |

Coordinator dùng role chỉ đọc `exchange_mpc`. Nó không ghi sổ, không sửa sàng lọc, không sửa chính sách. Nếu Postgres không đọc được, cụm từ chối ký.

Đổi hạn mức trên cổng xong, lần ký sau dùng dòng mới. Không chép số sang file MPC. Không recreate coordinator vì đổi hạn mức hay vì sàng lọc địa chỉ mới.

File MPC chỉ còn `paused`, `region` và `venue_id`.

## 4. File đi kèm repo và file local

Repo giữ bản mặc định an toàn:

| File | Ý nghĩa lúc mới dựng |
| --- | --- |
| `deploy/mpc/policy.toml` | `paused = true` |
| `deploy/mpc/whitelist` | File cũ, coordinator không còn dùng để ký |

Không sửa file paused trong repo để thử rút. Chép `deploy/mpc/policy.toml` ra bản local, sửa bản chép, rồi trỏ stack vào bản chép.

Trên máy đang chạy hướng dẫn này, bản local là:

| File | Việc |
| --- | --- |
| `deploy/local/mpc-policy.toml` | Cờ `paused` của cụm local |
| `deploy/local/vn.env` | `MPC_POLICY_LOCAL` trỏ vào file trên |

`just compose-vn-up` đọc `deploy/local/vn.env`. Nếu `MPC_POLICY_LOCAL` chưa có, coordinator gắn lại file paused trong `deploy/mpc/`.

Coordinator đọc cờ `paused` trong file **lúc khởi động**. Đổi `paused` xong phải recreate coordinator.

## 5. `paused = true` và `paused = false`

`paused` chỉ điều khiển việc cụm có được ký hay không. Health vẫn trả lời ở cả hai trạng thái.

| Giá trị | Khi nào dùng | Hệ quả |
| --- | --- | --- |
| `true` | Mới dựng stack, đang khai lưu ký, bảo trì, đối soát lệch, nghi sự cố | Nạp vẫn có thể chạy. Lệnh rút có thể lên **đã duyệt**. Không có chữ ký, không có tx hash, số dư vẫn khóa |
| `false` | Chính sách token đã hiệu lực, lưu ký đã bật, sẵn sàng cho tiền ra chain | Signer lấy được chữ ký nếu sàng lọc, hạn mức và các kiểm tra khác đều qua |

Cách xem trạng thái đang chạy:

```bash
docker exec exchange-vn-mpc-coordinator curl -sS http://127.0.0.1:8090/health
```

Kết quả cần thấy `"paused":false` khi đang thử rút, và `"peers":3`. `"paused":true` nghĩa là cụm đang từ chối ký.

Ngoài cờ trong file policy, coordinator còn tạm dừng nếu tồn tại file `/state/pause` trong volume `mpc_state`. File đó dùng để cắt ký nhanh mà không sửa TOML. Có file thì health cũng báo paused.

## 6. Địa chỉ được nhận tiền

Coordinator không giữ file whitelist riêng. Lúc ký nó đọc sổ:

1. Rút khách: dòng sàng lọc mới nhất của đúng token và đúng địa chỉ phải là **sạch**.
2. Chuyển nội bộ: địa chỉ nhận phải là địa chỉ lưu ký đang hiệu lực của sàn, không gắn tài khoản khách.

Sàng lọc **sạch** trên **Hàng rút** là đủ để cụm nhận địa chỉ khách. Lần sàng lọc sau nếu không còn **sạch**, cụm từ chối ký.

ETH so địa chỉ không phân biệt hoa thường. BTC phải khớp đúng chuỗi địa chỉ.

## 7. Mẫu cờ local

Hạn mức BTC và ETH khai trên cổng **Tài sản**, theo [hướng dẫn BTC](bat-luu-ky-btc.md) và [hướng dẫn ETH](bat-luu-ky-eth.md). File local chỉ mở hoặc khóa ký:

```toml
region = "vn"
paused = false
venue_id = "vn"
```

## 8. Việc cần làm trước khi thử rút

Làm đủ các bước lưu ký trong hướng dẫn BTC hoặc ETH trước. Sau đó:

1. Sàng lọc địa chỉ nhận trên **Hàng rút**, kết quả **sạch**.
2. Đặt `paused = false` khi đã sẵn sàng ký.
3. Trong `deploy/local/vn.env` giữ:

   ```bash
   MPC_POLICY_LOCAL=./deploy/local/mpc-policy.toml
   ```

4. Recreate coordinator nếu vừa đổi `paused`:

   ```bash
   docker compose -p exchange-vn --env-file .env --env-file deploy/local/vn.env \
     -f docker-compose.yaml -f docker-compose.vn.yaml --profile mpc \
     up -d --force-recreate --no-deps mpc-coordinator
   ```

5. Kiểm tra health: `"paused":false`, `"peers":3`.
6. Kiểm tra file đã gắn đúng:

   ```bash
   docker exec exchange-vn-mpc-coordinator cat /policy/policy.toml
   ```

`signer` tự thử lại lệnh `approved` khoảng mỗi 2 giây. Không cần restart signer sau khi coordinator đã healthy với policy mới.

Trước khi rút ETH, địa chỉ gửi phải có đủ số rút cộng phí mạng. Treasury cần có ETH để sàn trả phí trên chain. Chi tiết nằm trong hướng dẫn ETH.

## 9. Lệnh rút đi qua MPC thế nào

1. Khách tạo lệnh rút. Số dư chuyển sang **Đang khóa**. Trạng thái ban đầu là **đã yêu cầu**.
2. Nhân sự sàng lọc địa chỉ. Kết quả **sạch** thì lệnh đi tiếp. Kết quả trừng phạt thì lệnh bị từ chối và số dư mở khóa.
3. Lệnh trong hạn mức nóng tự lên **đã duyệt**. Lệnh ấm cần hai nhân sự duyệt trên **Hàng rút**.
4. `signer` thấy lệnh `approved`, gửi yêu cầu ký sang coordinator.
5. Coordinator đọc sổ staff rồi kiểm tra lần lượt: sổ `vn`, không paused, đúng chain của dòng chính sách đang hiệu lực, địa chỉ rút đã sàng lọc **sạch** hoặc địa chỉ chuyển nội bộ là địa chỉ lưu ký, phí không vượt phí mạng, số tiền không vượt trần mỗi lần và trần ngày.
6. Nếu qua, ít nhất hai participant ký. Coordinator ghép chữ ký, ghi audit.
7. `custodyd` phát giao dịch. Ví khách chuyển số khóa sang **Đang rút**.
8. Đủ xác nhận cuối thì lệnh **Hoàn tất**, số đang rút về 0.

Cụm chỉ ký từ ví nóng, ví ấm và địa chỉ nạp. Ví lạnh và treasury không ký qua cụm này. Lệnh vượt hạn mức ấm cần ví lạnh và hiện chưa xử lý được trên luồng thường.

## 10. Tạm dừng lại sau khi thử

Khi muốn khóa ký:

1. Sửa `deploy/local/mpc-policy.toml`: `paused = true`
2. Recreate coordinator bằng lệnh ở mục 8
3. Kiểm tra health: `"paused":true`

Lệnh đã **đã duyệt** sẽ đứng lại, không bị hủy. Mở `paused = false` thì signer thử ký tiếp.

Không xóa volume MPC để “reset cho nhanh”. Mất mảnh thì cụm không ký được nữa, và địa chỉ lưu ký đã cấp không còn khớp khóa mới.

## 11. Kiểm tra cụm đang chạy

```bash
docker compose -p exchange-vn --env-file .env --env-file deploy/local/vn.env \
  -f docker-compose.yaml -f docker-compose.vn.yaml --profile mpc \
  ps mpc-han mpc-hcm mpc-sgn mpc-coordinator signer custodyd
```

Cần thấy ba participant và coordinator **healthy**, `signer` và `custodyd` **Up**.

Xem lần ký gần nhất:

```bash
docker exec exchange-vn-mpc-coordinator tail -20 /state/audit.jsonl
```

Mỗi dòng là một lần coordinator cho phép hoặc từ chối. `"policy":"allow"` và `"outcome":"signed"` là đã ký. `"policy":"deny"` kèm `reason` là bị giữ lại.

## 12. Việc nhân sự không làm

- Không sửa `deploy/mpc/policy.toml` để thử local. File đó giữ mặc định paused.
- Không dán seed, không xuất mảnh, không mở volume share.
- Không gọi coordinator từ trình duyệt hay từ máy ngoài Docker.
- Không sửa số dư hay trạng thái lệnh rút trên database khi lệnh đứng ở **đã duyệt**.
- Không ghi sàng lọc **sạch** cho địa chỉ lạ chỉ để “cho qua”. Sàng lọc là cửa cuối trước khi tiền ra chain.
- Không dùng `paused = false` khi còn địa chỉ thử đã hết việc, nếu máy đó còn giữ tiền thật.

## 13. Lỗi thường gặp

| Hiện tượng | Việc cần làm |
| --- | --- |
| Health `"paused":true` | Đang dùng file paused, hoặc còn file `/state/pause`. Đổi bản local sang `paused = false` rồi recreate coordinator |
| Lệnh đứng ở **đã yêu cầu** | Chưa sàng lọc địa chỉ, hoặc kết quả chưa **sạch**. Ghi sàng lọc trên **Hàng rút** |
| Lệnh đứng ở **đã duyệt**, ví khách vẫn **Đang khóa** | Coordinator đang paused, địa chỉ chưa sàng lọc **sạch**, token chưa có chính sách hiệu lực, lưu ký đang tắt, hoặc `signer`/`custodyd` không chạy |
| Audit `reason=whitelist` | Địa chỉ rút chưa có kết quả **sạch**, hoặc địa chỉ chuyển nội bộ chưa phải địa chỉ lưu ký của sàn |
| Audit `reason=limit` | Số rút vượt hạn mức đang hiệu lực trên cổng, trần ngày đã hết, hoặc token chưa có chính sách |
| Audit `reason=gas` | Phí của lệnh vượt **Phí mạng** trên chính sách token |
| Audit `reason=book` | Coordinator không đọc được Postgres |
| Audit `reason=paused` | Cụm đang tạm dừng ký, hoặc lưu ký của token đang tắt |
| Audit `reason=quorum` | Không đủ hai participant healthy |
| Cổng **Tài sản** báo còn thiếu khóa công khai của cụm MPC | `signer` chưa chạy hoặc chưa ghi được khóa. Xem `docker logs exchange-vn-signer` |
| Sửa `paused` rồi mà health vẫn như cũ | Coordinator chưa recreate, vẫn giữ cờ lúc khởi động |
| `just compose-vn-up` xong cụm lại paused | `deploy/local/vn.env` chưa trỏ `MPC_POLICY_LOCAL`, coordinator đang gắn file repo |

Khi sự cố tiền hoặc khóa, giữ nguyên volume MPC và báo kỹ thuật. Không tự tạo lại khóa.
