# Spec scale: Kubernetes cho hàng triệu tài khoản

Spec này sửa biên triển khai của một sổ để cụm Kubernetes chịu được hàng triệu tài khoản mà lệnh đã commit không bị khớp hai lần, không mất, và không lộ sang tài khoản khác. Thuật toán khớp giá–thời gian, sổ cái kép và thứ tự commit của [giai đoạn A](01-giai-doan-a.md) giữ nguyên.

Đọc cùng [kiến trúc hệ thống](../core/04-kien-truc-he-thong.md) và [matching engine](../core/06-matching-engine.md). Khi lệch nhau về số replica, chỗ đặt WebSocket, hoặc process nào được phép sửa sổ nhớ, spec này thắng. Khi lệch nhau về bút toán, phục hồi, hoặc cửa vào lệnh, spec giai đoạn sản phẩm thắng.

Phạm vi là một sổ. Sổ `vn` và sổ nước ngoài vẫn là hai cụm, hai PostgreSQL, hai vùng. Spec này không mở đòn bẩy, không thêm thị trường, không đổi biểu phí.

Ra lệnh bằng `Làm scale N`. Một tin nhắn một lệnh. Hàng lệnh và chỗ chạy nằm ở mục 16. Lệnh tiếp theo là `Làm scale 3`.

## 1. Xong khi

Mốc 1 triệu tài khoản đóng khi đủ bảy điều:

1. Tăng pod `edge-api` và `edge-ws` không tạo thêm sổ lệnh trong bộ nhớ. Đúng một holder giữ fencing token của mỗi thị trường. Pod thứ hai của sequencer đã nạp sổ nhưng không nhận lệnh.
2. Giết holder đang khớp: standby đã bám sổ đến `market_seq` đã commit, chỉ phát lại đoạn đuôi, rồi mới nhận lệnh, trong 30 giây. Sổ standby lệch quá cửa sổ thì chạy `recover()` đầy đủ trước khi mở cổng. Truy vấn bất biến của giai đoạn A không có hàng lệch. Cùng `command_id` không sinh thêm giao dịch. Rolling update không gửi SIGTERM cho holder đang giữ epoch.
3. 50.000 kết nối WebSocket, rải trên nhiều pod, vẫn lọc kênh riêng theo tài khoản. Hai tài khoản không nhận số dư của nhau. Rút một pod chỉ làm client của pod đó nối lại, có jitter. Pod còn lại không vượt ngưỡng cứng vì đợt nối lại đó.
4. Ảnh hồ sơ định danh không nằm trên PersistentVolume `ReadWriteOnce`. PostgreSQL vận hành có primary, một replica cùng vùng, và phục hồi theo thời điểm. Process khớp không đi qua pool ở chế độ transaction.
5. Bộ đo trong mục 18 đạt ngân sách mốc 1 triệu ở mục 3 trên cụm trong lãnh thổ của sổ. Manifest lab `deploy/k8s/vn` vẫn dựng được một replica và vẫn bị đánh dấu không nhận tiền thật.
6. Vòng đo ở mục 15 tự thêm pod `edge-ws` khi dự báo sắp tới ngưỡng mềm, và pod mới sẵn sàng trước khi pod nào chạm ngưỡng cứng. Cùng bài đó, hàng sequencer sắp đầy không làm tăng số pod sequencer.
7. Một tài khoản làm đầy trần hàng của chính mình thì chỉ tài khoản đó bị từ chối. Tài khoản khác trên cùng thị trường vẫn đặt được. Cả thị trường không vào `SHED` chỉ vì một tài khoản.

Mốc 10 triệu chỉ mở sau khi mốc 1 triệu đã đo xong. Cổng ra của mốc đó là bước S6.

## 2. Ngoài spec này

| Việc                                          | Chỗ nhận                                                |
| --------------------------------------------- | ------------------------------------------------------- |
| Đổi thuật toán khớp, thêm loại lệnh, trần giá | Spec engine và giai đoạn A                              |
| Tách signer, `custodyd`, `fiatd`, cụm MPC     | Đã có biên. Spec này chỉ cô lập mạng và nút             |
| Shard số dư sang nhiều primary                | Cấm. Một sổ, một primary                                |
| Multi-region active cho sổ `vn`               | Cấm. Replica và backup cùng vùng đã khai trong `venues` |
| Cam kết độ trễ với khách trên hợp đồng        | Sau khi mốc đã đo. Số ở mục 3 là cổng kỹ thuật          |

## 3. Ngân sách tải

Số dưới đây là cổng ra để thiết kế và để chặn. Chưa phải cam kết với khách. “Tài khoản” là dòng `accounts` của một sổ, không phải người đang mở app.

|                                                 | Mốc 1 triệu                            | Mốc 10 triệu        |
| ----------------------------------------------- | -------------------------------------- | ------------------- |
| Tài khoản                                       | 1.000.000                              | 10.000.000          |
| Phiên đồng thời lúc cao điểm                    | 50.000                                 | 300.000             |
| Kết nối WebSocket                               | 50.000                                 | 300.000             |
| Đọc REST (lịch sử, sổ, nến, thị trường)         | 5.000 yêu cầu/giây                     | 20.000 yêu cầu/giây |
| Lệnh đặt và hủy trên thị trường nóng nhất       | 500/giây bền, 2.000/giây trong 10 giây | 2.000/giây bền      |
| p99 đặt hoặc hủy, trong vùng, trừ RTT máy khách | 50 ms                                  | 50 ms               |
| p99 từ commit tới bản tin WebSocket công khai   | 100 ms                                 | 150 ms              |
| Sẵn sàng nhận lệnh sau khi giết sequencer       | 30 giây                                | 30 giây             |
| Lệnh đã commit bị mất hoặc khớp thêm            | 0                                      | 0                   |

Ước lượng để khỏi nhầm nút thắt. Phần lớn tài khoản chỉ xem. Một thị trường nóng có một sổ nhớ. Độ trễ hiện tại bị giữ bởi hai commit PostgreSQL trên một vòng lặp, không phải bởi số pod. Nhân pod `backend` hôm nay không nâng 500 lệnh/giây. Nó tạo hai sổ nhớ.

Mỗi pod WebSocket ngân sách 20.000 kết nối. Mốc 1 triệu cần cỡ 3 pod. Mốc 10 triệu cần cỡ 15 pod. Mỗi pod chỉ giữ một subscription bus cho mỗi thị trường công khai, rồi nhân bản trong process.

## 4. Chỗ đang chặn

Những điều sau là trạng thái repo lúc viết spec. Sửa scale mà bỏ qua một dòng là sai hướng.

| Chỗ                                                                                               | Hệ quả khi có nhiều người dùng                                                                       |
| ------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------- |
| `apps/backend/src/main.rs` chạy REST, WebSocket, engine, strategy và giám sát trong một process   | Không thể nhân bản từng trục. Pod mới là một sàn thứ hai                                             |
| `MatchingEngine::run` một vòng lặp cho mọi thị trường                                             | Thị trường lạnh xếp hàng sau thị trường nóng                                                         |
| `mpsc` 100 chỗ và `broadcast` 1.000 chỗ                                                           | Hàng đầy thì request treo. Consumer chậm làm `broadcast` tụt và mất sự kiện trong process            |
| `ApiKeyLimiter` nằm trong RAM process                                                             | Hạn mức đổi theo số pod và reset khi pod chết                                                        |
| Mỗi lần xác thực WebSocket đọc phiên trên PostgreSQL                                              | Đọc phiên ăn vào primary đang ghi sổ cái                                                             |
| `deploy/k8s/vn/backend.yaml` `replicas: 1`, một PVC `kyc-store` `ReadWriteOnce`                   | Thêm replica không mount được kho hồ sơ, và nếu mount được thì vẫn hai sổ nhớ                        |
| Postgres StatefulSet `replicas: 1`, không pool, không replica đọc                                 | Primary vừa ghi khớp vừa phục vụ lịch sử                                                             |
| Ingress một service `backend:8888` cho cả REST và WebSocket                                       | Timeout và buffer của HTTP cắt kết nối dài                                                           |
| `OPS_ADDR=127.0.0.1:8002` trong pod, trong khi trình duyệt nhân sự gọi `NEXT_PUBLIC_OPS_BASE_URL` | Cổng nhân sự trên cụm không tới được listener ops. Host `ops.example.vn` đang trỏ vào frontend admin |

`lock_balance_projections` đã `FOR UPDATE` theo `account_id` rồi `token_ticker`. Đó là khóa đúng để sau này hai thị trường chạy song song mà không chi tiêu hai lần cùng một số dư. Chưa đủ để bật hai pod cùng sửa một sổ nhớ.

## 5. Luật giữ nguyên

1. PostgreSQL của sổ là nguồn sự thật của lệnh, giao dịch, sổ cái và nhật ký. Sửa sổ nhớ chỉ sau commit.
2. Một lệnh hợp lệ vẫn đi: commit `received`, lập khớp, một commit sổ cái và `committed` hoặc một commit `rejected`, rồi mới sửa sổ nhớ.
3. Engine không gọi KYC, ngân hàng, chain, Vault transit cho nghiệp vụ khớp.
4. Bot nhà cái và bot của khách đi cửa lệnh, không ghi vào bộ nhớ sổ.
5. Kênh riêng chỉ tới phiên của chủ tài khoản.
6. Một sổ, một `DATABASE_URL`, một vùng dữ liệu. `reject_extra_database` giữ nguyên.
7. Bản vận hành không có `test-tools`.
8. Phục hồi vẫn nạp lệnh mở từ PostgreSQL rồi phát lại `received` chưa có kết cục. Standby ấm chỉ áp dụng kết quả đã commit. Khi sổ standby lệch quá cửa sổ, holder mới chạy đúng đường nạp đầy đủ này. Bus và Redis không nằm trong đường đó.
9. `command_id` do khách sinh đi nguyên từ edge tới sequencer. Thử lại không đổi mã. Chưa biết kết cục thì không báo khách là lệnh đã thất bại.

## 6. Kiến trúc đích

Ba trục nhân bản khác nhau. Trộn chúng vào một Deployment là lỗi.

```text
Khách
  │
  ├─ CDN ──────── frontend, frontend-admin          HPA, không trạng thái
  │
  ├─ api.sổ ───── edge-api                          HPA
  │                 đọc: replica hoặc cache
  │                 đặt, hủy: chuyển tới sequencer của đúng thị trường
  │
  ├─ ws.sổ ────── edge-ws                           HPA
  │                 một subscription bus / thị trường / pod
  │                 lọc kênh riêng trong pod
  │
  └─ ops-api.sổ ─ ops                               không HPA theo khách
                    Service riêng, không chung cổng 8888

sequencer   đúng một holder / nhóm thị trường
  │  commit trên primary, kèm fencing epoch
  │  sau commit mới sửa sổ nhớ và phát sự kiện
  ├─ PostgreSQL primary ── replica đọc, cùng vùng
  ├─ PgBouncer            ── mọi process trừ kết nối fence của sequencer
  ├─ Bus (NATS JetStream, 3 nút) ── phát lại ngắn, không phải sổ cái
  ├─ Redis chủ và dự phòng ── cache phiên và hạn mức. Mất cache thì đọc PostgreSQL qua một query cho mỗi hash phiên
  ├─ Object storage       ── ảnh hồ sơ, cùng vùng
  └─ ClickHouse           ── nến, consumer riêng, dựng lại được từ primary

signer, custodyd, fiatd, cụm MPC
  ngoài đường khớp, NetworkPolicy riêng, nút riêng
```

```mermaid
flowchart LR
  Khach["Trình duyệt và API"]
  FE["frontend"]
  API["edge-api"]
  WS["edge-ws"]
  Ops["ops"]
  Seq["sequencer<br/>một holder"]
  Bus["JetStream"]
  PG[("PostgreSQL primary")]
  RO[("replica đọc")]
  CH[("ClickHouse")]

  Khach --> FE
  Khach --> API
  Khach --> WS
  Khach --> Ops
  API -->|"đặt, hủy"| Seq
  API --> RO
  API --> PG
  Seq --> PG
  Seq -->|"sau commit"| Bus
  Bus --> WS
  Bus --> CH
  PG --> RO
```

## 7. Biên tiến trình

Cùng một crate `apps/backend`. Khác nhau bằng lệnh khởi động, không phải bằng cách copy thuật toán khớp. Local và CI vẫn được chạy tất cả trong một process như hôm nay.

| Process                            | Được làm                                                          | Không được làm                                      |
| ---------------------------------- | ----------------------------------------------------------------- | --------------------------------------------------- |
| `edge-api`                         | Xác thực, cửa vào, hạn mức, đọc, chuyển lệnh, trả kết quả đồng bộ | Giữ sổ nhớ, commit sổ cái, phát sự kiện khớp        |
| `edge-ws`                          | Giữ socket, lọc subscription, đẩy snapshot và sự kiện             | Nhận `POST /api/trade`, sửa số dư                   |
| `sequencer`                        | Hàng đợi theo thị trường, khớp, commit, sửa sổ nhớ, phát sự kiện  | Phục vụ socket khách, đọc hồ sơ KYC, ký rút         |
| `ops`                              | Đúng router ops hiện có                                           | Nghe trên cùng cổng với API khách, dùng phiên khách |
| `strategy`                         | Đặt và hủy qua cửa lệnh nội bộ, với `command_id`                  | Ghi thẳng vào `Orderbooks`                          |
| `surveillance`                     | Đọc replica và sổ công khai                                       | Nằm trên vòng khớp                                  |
| `ingest`                           | Kéo giao dịch đã commit sang ClickHouse                           | Xóa hoặc sửa dòng trên primary khi insert nến lỗi   |
| `signer`, `custodyd`, `fiatd`, MPC | Như biên hiện tại                                                 | Vào mạng của edge hoặc giữ fencing token            |

`AppState.engine_tx` chỉ còn trong process sequencer. Edge gửi lệnh qua API nội bộ, mTLS, và chỉ danh tính của `edge-api` được gọi cổng đó. `command_id` trên đường này là mã khách đã gửi. Edge thử lại cùng mã khi đứt kết nối. Edge không sinh mã khác. Sequencer trả lại kết quả đã lưu nếu lệnh đó đã có kết cục.

## 8. Đường lệnh và đường đọc

Đặt và hủy vẫn đồng bộ với khách. Khách nhận kết quả khớp trong phản hồi HTTP, không phải chờ WebSocket.

1. `edge-api` kiểm phiên, trạng thái tài khoản, thị trường, tick, lot, hạn mức, IP. Sai thì trả lỗi, không ghi `received`.
2. Edge chuyển lệnh tới holder của thị trường đó bằng mTLS. Path và identity nằm ở mục 19. Bước chuyển trong cụm có ngân sách 5 ms. Edge chờ kết cục tối đa 2 giây. `command_id` đi nguyên. Hết 2 giây mà chưa có kết cục đã lưu: trả `503` mã `OUTCOME_UNKNOWN`. Khách gửi lại đúng mã đó. Edge không báo lệnh thất bại khi chưa biết sequencer đã commit hay chưa.
3. Sequencer ghi `received` và chạy đúng thứ tự commit hiện có, trên kết nối primary dành riêng. Caller không phải danh tính `edge-api` thì từ chối, không ghi `received`.
4. Trần hàng là hai lớp. Lớp tài khoản, giá trị đầu trong `scale-policy`: 32 lệnh đặt đang chờ trên một thị trường cho một tài khoản khách. Tài khoản nhà cái có quỹ riêng 128, không dùng chỗ của khách. Vượt quỹ của mình thì `429` mã `ACCOUNT_QUEUE`, chỉ tài khoản đó. Hủy không tính vào trần này và vẫn đứng trước đặt của cùng tài khoản. Lớp thị trường: hàng chung đầy thì `503` mã `QUEUE_FULL`. Hàng chưa đầy nhưng dự báo sắp đầy thì `503` mã `SHED` cho đặt mới, theo mục 15. Một tài khoản chạm `ACCOUNT_QUEUE` không đẩy cả thị trường vào `SHED`. Không xếp vô hạn.
5. Sau commit, sequencer sửa sổ nhớ của thị trường đó, gán sự kiện một `market_seq`, phát lên bus. Phát bus lỗi không hoàn tác commit. Client thấy khoảng trống `market_seq` thì lấy snapshot.

Đọc tách khỏi vòng khớp:

| Dữ liệu                                      | Nguồn                                  |
| -------------------------------------------- | -------------------------------------- |
| Kết quả đặt, hủy, hủy hết                    | Phản hồi từ sequencer                  |
| Số dư và lệnh đang mở của chính chủ          | Primary                                |
| Lịch sử lệnh và lịch sử khớp                 | Replica                                |
| Danh sách thị trường, sổ lệnh công khai, nến | Cache trên edge, replica, ClickHouse   |
| Kênh riêng trên WebSocket                    | Bus, rồi snapshot primary khi lệch seq |

Replica được trễ tới 1 giây cho lịch sử. Số dư vừa khớp không lấy từ replica. UI dùng phản hồi lệnh và bản tin kênh riêng.

Hai thị trường được khớp song song từ bước S2. Giao dịch của hai thị trường chỉ đụng nhau ở dòng `balance_projections`. `FOR UPDATE` theo thứ tự đã có trong `lock_balance_projections` là hàng rào chống chi tiêu hai lần. Cấm khóa số dư trong bộ nhớ rồi mới chờ database.

## 9. WebSocket

Tách host `wss://ws.<sổ>` khỏi API. Ingress của host này tắt buffer, timeout idle dài hơn nhịp ping, và không cắt kết nối ở 60 giây.

Mỗi pod `edge-ws` subscribe một lần mỗi thị trường cho kênh công khai, rồi fan-out trong process. Cấm mỗi socket mở một subscription bus.

Kênh riêng (`orders`, `balances`, lệnh của chủ) lọc bằng `account_id` đã xác thực trên socket. Ở mốc 1 triệu, mọi pod nhận bản tin riêng và bỏ bản tin không có socket cục bộ. Cách này đúng và đủ ở vài nghìn sự kiện mỗi giây. Mốc 10 triệu chỉ chuyển sang băm `account_id` ra pod khi hồ sơ CPU của fan-out yêu cầu. Client không tự chọn pod.

`market_seq` là số nguyên tăng đều trong cùng transaction commit, một dãy cho mỗi thị trường. Bản tin công khai và bản tin riêng của thị trường đó mang số này. Bus giữ cửa sổ phát lại 60 giây để pod mới đuổi kịp. Hết cửa sổ, hoặc lệch seq, pod lấy snapshot từ sequencer hoặc từ primary. Snapshot không phục hồi sổ khớp. Phục hồi sổ khớp chỉ có đường ở mục 5.

`broadcast` trong process sequencer chỉ còn cho các task cùng pod. Socket khách không subscribe kênh đó.

Mỗi socket có buffer gửi riêng, trần 256 bản tin. Buffer đầy quá 2 giây thì đóng socket đó. Fan-out sang socket khác trên cùng pod không chờ. Client chậm không được giữ độ trễ của cả pod.

Rút pod `edge-ws` làm theo thứ tự: gỡ pod khỏi Service, ngừng nhận socket mới, chờ tối đa 30 giây cho client rời, rồi mới đóng process. `preStop` giữ đúng hạn này.

Client và SDK nối lại với full jitter từ 0 đến 5 giây cho lần đầu. Lần sau nhân đôi khoảng chờ, trần 30 giây, mỗi lần vẫn full jitter. Cấm vòng lặp nối lại không chờ.

Ingress của host WebSocket, số đầu ghi trong `scale-policy`: 200 handshake mới mỗi giây trên một pod, 10 handshake mỗi giây trên một IP, 20 kết nối đang mở trên một IP. HTTP chưa xác thực trên `api`: 20 request mỗi giây trên một IP. Các trần này đứng trước HPA. Tải nhảy bậc bị chặn ở cửa, không chờ pod mới.

## 10. Một holder, fencing

Mỗi nhóm thị trường có đúng một process được commit. Trước mốc 10 triệu, cả sổ là một nhóm.

Bảng trên primary:

```text
sequencer_fence
  venue_id
  market_group
  epoch          số nguyên tăng
  holder         định danh pod
  leased_until
  PRIMARY KEY (venue_id, market_group)
```

Cột, kiểu, cách tăng `epoch`, và hàng `market_seq` mà standby dùng để áp sổ nằm ở mục 19. Khi mục này và mục 19 lệch nhau về cột hoặc kiểu, mục 19 thắng.

Luật:

1. Holder mới tăng `epoch` trong một transaction, ghi `holder` và hạn thuê. Sổ đã đuổi kịp thì chỉ phát lại đuôi theo luật 5. Chưa có sổ ấm thì nạp đầy đủ. Rồi mới mở cổng nhận lệnh.
2. Mọi commit khớp của nhóm đó khóa dòng fence `FOR UPDATE` đến hết transaction và chỉ ghi khi `epoch` vẫn là epoch của holder. Promote cũng khóa dòng đó. Hết hạn hoặc sai epoch thì rollback, process thoát khỏi vai holder. Không có commit của epoch cũ chen sau promote.
3. Kết nối giữ fence là kết nối PostgreSQL riêng, không đi qua PgBouncer chế độ transaction. Mất kết nối này là mất quyền commit.
4. Pod standby cùng Deployment, `replicas: 2` khi không phát hành, anti-affinity hai nút, `PodDisruptionBudget` `minAvailable: 1`. Standby không giữ fence và không mở cổng lệnh. Standby đọc `market_seq` đã commit trên primary và áp vào sổ nhớ của mình cùng cách holder áp sau commit. Standby không tự khớp lệnh mới.
5. Khi thắng fence, standby chỉ phát lại phần commit và phần `received` chưa có kết cục sau con trỏ của nó, rồi mới mở cổng. Con trỏ lệch quá cửa sổ áp được, hoặc vòng áp dừng lâu hơn 5 giây, thì bỏ sổ nhớ và chạy `recover()` đầy đủ trước khi mở cổng. Cấm mở cổng trên sổ lệch.
6. Lease Kubernetes chỉ để quan sát. Quyền ghi nằm ở `epoch` trên PostgreSQL. Process bị `SIGSTOP` rồi tỉnh lại phải thấy epoch cũ và từ chối commit.
7. Phát hành sequencer là một lần đổi holder có chủ đích, không phải `rollout restart` trần. Thứ tự: pod mới vào vai standby và đuổi kịp seq, Job `sequencer-promote` tăng epoch cho pod đó, holder cũ thấy epoch lệch thì ngừng nhận lệnh và kết thúc transaction đang mở, sau đó process cũ mới được SIGTERM. `preStop` của holder giữ process đến khi epoch không còn là của mình hoặc hết 25 giây. `maxUnavailable: 0`. Trong lúc promote được `maxSurge: 1`, tức có lúc ba pod, vẫn một holder. Rolling update gửi SIGTERM cho holder đang giữ epoch là một phát hành hỏng.

Cổng nhận lệnh của sequencer là ClusterIP nội bộ. Ingress công khai không trỏ tới service này.

## 11. PostgreSQL

Một primary cho một sổ. Ghi sổ cái, lệnh, phiên gốc, fence. Replica streaming cùng vùng cho đường đọc ở mục 8. Backup và bản phục hồi theo thời điểm cùng vùng đã ghi trong `venues.data_region` và `BACKUP_REGION`. `reject_residency` giữ nguyên.

Cụm vận hành không dùng StatefulSet `postgres:17` một ổ trong `deploy/k8s/vn/postgres.yaml`. Dùng operator có failover trong vùng, ví dụ CloudNativePG, với WAL lưu đủ để phục hồi theo thời điểm. Manifest lab giữ một replica và không nhận tiền thật.

PgBouncer chạy chế độ transaction cho `edge-api`, `ops`, `ingest`, bot. Sequencer không dùng pool đó cho kết nối fence và cho transaction khớp.

Ba role trên primary, timeout gắn với phiên:

| Role        | `statement_timeout`            | Việc                                                                     |
| ----------- | ------------------------------ | ------------------------------------------------------------------------ |
| `edge`      | 2 giây                         | Đọc số dư và lệnh đang mở. Hết giờ thì lỗi, không giữ khóa               |
| `sequencer` | 5 giây                         | Commit khớp và fence                                                     |
| `report`    | Không có `CONNECT` vào primary | Báo cáo tháng, export quản lý, gói lưu trữ. Chỉ replica hoặc bản restore |

`balance_projections` giữ autovacuum. Cấm `VACUUM FULL` trên bảng này khi còn thị trường `trading`.

Trước khi bảng lệnh và sổ cái vượt phần nóng vừa RAM:

- Phân vùng theo tháng cho `orders`, `trades`, `ledger_entries`, nhật ký lệnh.
- Primary chỉ cập nhật phân vùng đang mở và các lệnh còn `pending` hoặc `partially_filled`.
- Phân vùng đã đóng, cũ hơn 90 ngày, tách khỏi primary sang lưu trữ cùng vùng. Lệnh còn mở ở lại primary dù lệnh đó cũ. Replica và bản lưu trữ phục vụ lịch sử đủ 10 năm. Bản đó không rời vùng đã niêm.
- Truy vấn lịch sử của edge đọc replica và nêu rõ khoảng thời gian.

Không tách số dư của một sổ ra nhiều primary. Trần ghi của primary được nâng bằng commit gộp ở mốc 10 triệu, không bằng cách thêm primary thứ hai.

Commit gộp, chỉ khi đo thấy WAL là trần, và chỉ trong một thị trường: sequencer gom lệnh đã nhận trong cửa sổ tối đa 1 ms, đúng thứ tự hàng đợi, một transaction. Hủy của một tài khoản vẫn đứng trước đặt mới của chính tài khoản đó trong cửa sổ. Sổ nhớ sửa một lần sau commit của cả lô. Lô không gộp hai thị trường.

## 12. Phiên, hạn mức, hồ sơ

PostgreSQL vẫn giữ phiên và khóa API. Redis trong vùng chỉ là cache: một chủ và một dự phòng, failover trong vùng. Mất cả hai thì coi là mất cache, không mất sổ.

- Edge cache kết quả đúng của hash phiên trong vài giây. Thu hồi phiên xóa khóa cache rồi mới trả lời khách.
- Nhiều request cùng một hash phiên trong lúc cache miss chỉ tạo một query lên primary. Các request kia chờ kết quả đó. Redis chết không được biến thành một query primary cho mỗi request.
- Redis chết: hạn mức siết về mức an toàn đã cấu hình, không mở cửa vô hạn.
- Token Vault cấp theo ServiceAccount, gia hạn nền. Pod không ready khi chưa có token. Thêm pod không phát một lần login Vault cho từng pod mới.
- `ApiKeyLimiter` chuyển sang cửa sổ trên Redis để mọi pod `edge-api` cùng một hạn mức. Cùng khóa API, cùng nội dung `command_id`, vẫn trả kết quả đã lưu chứ không tính là một lệnh mới.
- Ảnh hồ sơ chuyển sang object storage cùng vùng. Bảng metadata ở PostgreSQL. `KYC_STORE` trên đĩa local chỉ còn cho lab. Pod edge không mount PVC `ReadWriteOnce`.
- Hai pod không được cùng ghi một object hồ sơ. Tên object gồm `account_id` và id hồ sơ.

## 13. ClickHouse và bus

NATS JetStream chạy ba nút trên nhóm `data`, trong vùng của sổ, quorum 2. Subject công khai theo thị trường, subject riêng theo `account_id`. Mất một nút thì phát và nhận vẫn tiếp. Mất quorum thì coi là mất bus.

JetStream không phải nhật ký phục hồi. Mất bus: khớp vẫn commit, WebSocket báo lệch seq, khách lấy snapshot. Cấm chặn commit để chờ ack bền của bus. Sequencer thử phát sau commit, ghi metric khi thất bại, và cho phép ingest đọc `market_seq` còn thiếu từ primary.

Consumer `ingest` kéo giao dịch đã commit sang ClickHouse. Lỗi insert không hoàn tác khớp. Mất ClickHouse thì dựng lại nến từ primary, như kiến trúc hiện tại.

Redis không phát sự kiện khớp. Pub/sub của Redis được phép rơi bản tin. Kênh giá không dùng đường đó.

## 14. Topology Kubernetes

Một namespace cho một sổ, đúng như `exchange-vn`. Overlay kustomize:

| Overlay                       | Việc                                                                            |
| ----------------------------- | ------------------------------------------------------------------------------- |
| `deploy/k8s/vn` lab           | Giữ hành vi hiện tại, một replica, để dựng thử. README ghi không nhận tiền thật |
| `deploy/k8s/vn/overlays/prod` | Đích của spec này. Chỉ apply lên cụm trong lãnh thổ                             |

Prod dùng bốn nhóm nút. Pod không chọn nhóm thì không được xếp vào nút `trade` hoặc `custody`.

| Nhóm nút  | Pod                                                       | Quy tắc                                                                                             |
| --------- | --------------------------------------------------------- | --------------------------------------------------------------------------------------------------- |
| `edge`    | frontend, frontend-admin, edge-api, edge-ws, ops          | Vòng tự mở rộng ở mục 15. Request và limit bắt buộc                                                 |
| `trade`   | sequencer                                                 | Hai pod trên hai nút. QoS Guaranteed. Không đặt chung Postgres, Redis, NATS, bot                    |
| `data`    | Postgres operator, PgBouncer, Redis, NATS, ClickHouse     | Ổ riêng. Không dùng ổ node tạm cho primary                                                          |
| `custody` | signer, participant MPC, coordinator, `custodyd`, `fiatd` | Không Ingress. NetworkPolicy chỉ nhận đường đã có: signer đọc hàng `approved`, không nghe API khách |

Ai được tự thêm pod, thêm lúc nào, và trần nằm ở mục 15. Tóm tắt để khỏi đặt HPA lên nhầm Deployment:

| Deployment                               | Tự mở rộng        |
| ---------------------------------------- | ----------------- |
| frontend, frontend-admin                 | Có, từ S1         |
| edge-api, edge-ws                        | Có, từ S3         |
| sequencer                                | Không. Đúng 2 pod |
| bots, signer, MPC, Postgres, Redis, NATS | Không             |

Probe:

| Pod               | Readiness                                                                                                | Liveness                                                                               |
| ----------------- | -------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------- |
| sequencer         | Holder: đang giữ fence và sổ đã đuổi kịp seq. Standby không mở cổng lệnh nên không vào Service nhận lệnh | Process sống. Cấm restart vì recover đang chạy, vì đang đuổi seq, hoặc vì hàng đợi dài |
| edge-api, edge-ws | Nghe cổng và tới được primary hoặc replica đúng vai trò                                                  | Process sống                                                                           |
| ops               | Nghe cổng ops                                                                                            | Process sống                                                                           |

Cổng:

| Host             | Service        | Ghi chú                                                                                                           |
| ---------------- | -------------- | ----------------------------------------------------------------------------------------------------------------- |
| `example.vn`     | frontend       | CDN được phép cache asset tĩnh                                                                                    |
| `api.example.vn` | edge-api       | Không cache đặt lệnh. Cache được danh sách thị trường công khai với TTL ngắn                                      |
| `ws.example.vn`  | edge-ws        | Timeout dài, không buffer                                                                                         |
| `ops.example.vn` | frontend-admin | UI nhân sự. Trình duyệt chỉ gọi host này. Pod chuyển `/ops` tới Service `ops:8002`. Không có Ingress cho cổng ops |

`PORT` khách và cổng ops là hai cổng, hai Service. Service `edge-api` không chọn cổng ops. Điều kiện loopback của sổ đã niêm trong `main.rs` đổi thành điều kiện này khi chạy overlay prod: sai cổng thì process thoát. Lab vẫn bind `127.0.0.1`.

NetworkPolicy tối thiểu: Internet chỉ vào Ingress. `edge-ws` không nối Postgres để ghi. `sequencer` không nhận Ingress. Cổng lệnh của sequencer chỉ nhận kết nối từ pod `edge-api`, và chỉ sau mTLS. Nhóm `custody` không nhận kết nối từ namespace khác ngoài đường signer đã định. Bot chỉ gọi `edge-api`. Pod khác trong namespace gọi thẳng sequencer là lệch, process sequencer từ chối trước khi ghi `received`.

Giới hạn phá: một pod edge chết không làm sequencer restart. Xả nút `trade` chỉ được phép khi còn một holder ready. Xả primary là failover của operator, sequencer ngừng nhận lệnh đến khi primary mới có fence, rồi chạy tiếp. Không có đường hai primary cùng nhận commit.

## 15. Đo liên tục và mở pod trước ngưỡng

Vòng này chạy suốt trên overlay prod. Bài ở mục 18 là bài thi. Vòng này giữ khoảng trống trước ngân sách mục 3, bằng cách đo liên tục và thêm pod khi dự báo sắp chạm ngưỡng mềm.

Lab không bật vòng này. Process `backend` một replica không có HPA ở bất kỳ bước nào.

### 15.1 Chỗ đo

Prometheus cào `GET /metrics` mỗi 15 giây trên cổng nội bộ. Không nhãn tài khoản, không nhãn địa chỉ, không nhãn khóa API. metrics-server cho CPU và bộ nhớ so với request. kube-state-metrics cho số pod ready và số replica mong muốn.

Ngưỡng, `minReplicas`, `maxReplicas` và cửa sổ dự báo nằm trong ConfigMap `scale-policy` của overlay prod. Đổi số là đổi manifest có review. Binary không giữ bản sao của các số đó.

Mỗi lần đổi số pod ghi `exchange_scale_actions_total{deployment,direction,reason}`. `reason` là tên tín hiệu đã vượt, ví dụ `ws_connections` hoặc `predicted_ws`.

Mẫu đo cũ hơn 30 giây thì coi là mù: không tăng pod, không giảm pod, cảnh báo `METRICS_STALE`.

### 15.2 Sắp chạm ngưỡng

Có hai mức.

| Mức  | Ý nghĩa                                      | Việc                                                        |
| ---- | -------------------------------------------- | ----------------------------------------------------------- |
| Mềm  | Còn chỗ, nhưng hết chỗ nếu tải giữ hướng này | Thêm pod của Deployment được phép                           |
| Cứng | Sát trần một pod hoặc sát trần cả cụm        | Ngừng nhận việc mới, báo người. Không chờ tới đây mới scale |

Dự báo dùng độ dốc 2 phút gần nhất, nhìn trước 120 giây:

```text
dự báo = predict_linear(chuỗi 2 phút, 120 giây)
```

Sắp chạm khi đo hiện tại ≥ ngưỡng mềm, hoặc dự báo trong 120 giây ≥ ngưỡng mềm. HorizontalPodAutoscaler nhận một số: phần sử dụng lớn hơn trong hai giá trị đó, chia cho trần một pod. Target của HPA là đúng ngưỡng mềm, nên pod mới được xin trước khi pod đang chạy tới ngưỡng cứng.

Hành vi HPA:

| Chiều | Luật                                                                                                  |
| ----- | ----------------------------------------------------------------------------------------------------- |
| Tăng  | Cửa ổn định 30 giây. Tối đa gấp đôi số pod trong một phút                                             |
| Giảm  | Cả đo hiện tại và dự báo dưới 40% ngưỡng mềm, liên tục 10 phút. Mỗi lần bớt một pod, cách nhau 3 phút |
| Sàn   | `minReplicas` trong `scale-policy`. Prod để 2 với frontend và edge khi còn thị trường `trading`       |
| Trần  | `maxReplicas` tính sẵn trong `scale-policy`. Vòng scale không tự nâng số này                          |

Đang ở `maxReplicas` mà vẫn sắp chạm: giữ nguyên số pod, cảnh báo `AT_CAP`, từ chối phần việc mới vượt chỗ còn lại. Nâng trần là một thay đổi manifest sau khi đã xem kết nối Postgres và số nút.

### 15.3 Pod được tự thêm

Trần một pod WebSocket là 20.000 kết nối, như mục 3.

| Deployment               | Ngưỡng mềm, bắt đầu thêm pod                   | Ngưỡng cứng, ngừng nhận thêm    | Trần pod                                                  |
| ------------------------ | ---------------------------------------------- | ------------------------------- | --------------------------------------------------------- |
| `edge-ws`                | 60% kết nối của trần một pod                   | 85% kết nối trên một pod        | Số nút nhóm `edge` còn xếp được, ghi trong `scale-policy` |
| `edge-api`               | CPU 50% request, hoặc p99 xử lý trên pod 30 ms | CPU 80% request, hoặc p99 45 ms | `floor(chỗ kết nối dành cho edge / số kết nối một pod)`   |
| frontend, frontend-admin | CPU 50% request                                | CPU 80% request                 | Ghi trong `scale-policy`                                  |

p99 30 ms trên edge nằm dưới ngân sách 50 ms của cả đường đặt lệnh, nên edge được thêm pod trước khi khách thấy p99 50 ms. Phần còn lại của 50 ms dành cho sequencer và primary.

`maxReplicas` của `edge-api` trừ trước phần kết nối primary dành cho sequencer và cho replica. Thêm pod edge không được làm primary hết connection.

Từ ngưỡng cứng, pod `edge-ws` bỏ readiness nhận socket mới. Ingress dồn kết nối mới sang pod còn dưới cứng. Socket đang mở giữ đến khi client rời hoặc pod bị xả có chủ đích.

### 15.4 Rủi ro không được xử lý bằng cách thêm pod

Sequencer, signer, MPC, Postgres, Redis, NATS và bot giữ đúng số replica đã khai. Không có HorizontalPodAutoscaler trên các Deployment đó.

Hàng khớp và p99 khớp là trần của một holder, không phải thiếu pod edge. Thêm `edge-api` lúc này chỉ thêm người gửi lệnh.

Sequencer tự tính dự báo hàng của từng thị trường từ độ sâu hiện tại và tốc độ nhận trong 30 giây. Cửa sổ này ngắn hơn 120 giây của Prometheus vì burst ở mục 3 chỉ dài 10 giây. Prometheus vẫn cào cùng số đó để cảnh báo, không để ra lệnh scale.

| Dự báo hàng              | Việc                                                               |
| ------------------------ | ------------------------------------------------------------------ |
| ≥ 40% trần trong 30 giây | Cảnh báo. Không đổi số pod                                         |
| ≥ 70% trần trong 30 giây | Sequencer trả `503` mã `SHED` cho đặt mới. Hủy và hủy hết vẫn nhận |
| Đầy                      | `503` mã `QUEUE_FULL`, như mục 8                                   |

`SHED` là từ chối sớm cho cả thị trường. `QUEUE_FULL` là hàng chung đã kín. `ACCOUNT_QUEUE` là trần riêng của một tài khoản ở mục 8 và không bật `SHED`. Edge chuyển nguyên mã sequencer trả về, không xếp thêm trong RAM, không mở thêm pod edge vì các mã này.

Replica đọc trễ quá 500 ms: ngừng tăng `edge-api`, lịch sử có thể `503`, primary không bị kéo sang để chữa. Cách nâng trần là replica hoặc phân vùng ở S4, không phải thêm primary.

p99 khớp quá 25 ms trong 1 phút: cảnh báo người. Cách xử lý nằm ở S2 hoặc ở commit gộp của S6. Không thêm pod sequencer.

### 15.5 Nút cho pod mới

Cluster autoscaler chỉ chạy trên nhóm nút `edge`. Chỗ trống không phải một nút cố định. Tổng request của pod overprovisioning ưu tiên thấp trên nhóm này bằng tổng request của workload edge đang chạy, làm tròn lên theo cỡ nút, đủ cho một lần gấp đôi số pod. Khi HPA tăng, pod thật chiếm chỗ đó trước. Pod overprovisioning được xếp lại trên nút mới sau đó.

Nhóm `trade`, `data` và `custody` không tự thêm nút theo HPA. Pod edge ở trạng thái Pending quá 60 giây là cảnh báo `EDGE_PENDING`. Không nâng `maxReplicas` để che việc cụm hết nút. Trần handshake và request theo IP ở mục 9 chặn cú tăng tức thì trong lúc pod mới chưa ready. `predict_linear` không phải cơ chế duy nhất cho tải nhảy bậc.

### 15.6 Lúc bật

| Bước | Vòng đo                                                                                          |
| ---- | ------------------------------------------------------------------------------------------------ |
| S1   | Cào metric, rule dự báo, cảnh báo. Tự mở rộng frontend và frontend-admin. `backend` không có HPA |
| S3   | Bật thêm HPA của `edge-api` và `edge-ws`                                                         |
| Lab  | Tắt                                                                                              |

### 15.7 Suy hao

Người trực xếp mức theo [runbook sự cố](../core/12-runbook-ir-dr.md). Lệch sổ cái vẫn là S1 của runbook. Bảng này chỉ nói pod và cache làm gì khi một phần chết mà sổ chưa lệch.

| Hỏng                            | Khớp                                               | Khách thấy                                             | Pod                                                    |
| ------------------------------- | -------------------------------------------------- | ------------------------------------------------------ | ------------------------------------------------------ |
| Primary mất                     | Ngừng nhận lệnh đến khi fence nằm trên primary mới | Lệnh mới lỗi. Lệnh đã commit còn                       | Không thêm sequencer                                   |
| Mất quorum bus                  | Tiếp tục commit                                    | WebSocket báo gap, lấy snapshot                        | Không scale vì bus                                     |
| Còn 2 trong 3 nút NATS          | Tiếp tục                                           | WebSocket vẫn nhận                                     | Không đổi                                              |
| Replica mất hoặc trễ quá 500 ms | Tiếp tục                                           | Lịch sử `503`. Số dư và lệnh đang mở vẫn đọc primary   | Ngừng tăng `edge-api`                                  |
| Redis mất                       | Tiếp tục                                           | Hạn mức siết. Phiên qua một query primary cho mỗi hash | Không tăng edge để chịu thay cache                     |
| Một pod `edge-ws` mất           | Tiếp tục                                           | Client pod đó nối lại có jitter                        | Pod còn lại không vượt ngưỡng cứng                     |
| Vault không cấp token mới       | Pod đang chạy giữ token đến hết hạn                | Pod mới không ready, không nhận traffic                | Không login hàng loạt                                  |
| `SHED` hoặc `AT_CAP` kéo dài    | Tiếp tục với phần còn chỗ                          | Đặt mới bị từ chối theo mã tương ứng                   | Không thêm sequencer. Mở hồ sơ S3 nếu sổ vẫn khớp đúng |

## 16. Lệnh

Một tin nhắn một lệnh. Không gộp hai lệnh scale. Không gộp `Làm scale N` với `Làm giai đoạn N`. Trong mỗi lệnh, làm đúng các bước của mục được trỏ, từ bước 1 đến bước cuối. `just test` xanh trước khi coi lệnh xong. Test giai đoạn A đến F giữ nguyên kỳ vọng.

Máy lập trình có Docker là đủ cho `Làm scale 1` và `Làm scale 2`. Không cài Minikube, kind, hay k3d để bắt đầu. Docker không kèm hai công cụ đó. Local và CI vẫn một process `backend`. Lab `deploy/k8s/vn` giữ `replicas: 1` cho đến khi `Làm scale 3` đã có fence và test fence xanh. Bài đo 50.000 socket trong mục 18 là cổng mốc 1 triệu trên cụm trong vùng, không phải việc phải chạy trên laptop.

Lệnh tiếp theo là `Làm scale 3`.

| #   | Câu lệnh               | Làm              | Đóng khi                                                                                                                                                                                                                | Chưa được làm                                                       |
| --- | ---------------------- | ---------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------- |
| 1   | `Làm scale 1`          | S1               | CI từ chối manifest lab nếu Deployment vừa giữ sổ nhớ vừa phục vụ API có `replicas` khác 1. Lab vẫn một replica. Có số đo một process trên Docker, ghi ở `docs/spec/scale-do-s1.md`, không ghi secret. `just test` xanh | Sửa vòng khớp. Cài cụm. Apply overlay prod. Gắn HPA vào `backend`   |
| 2   | `Làm scale 2`          | S2               | Test một task mỗi thị trường, `ACCOUNT_QUEUE`, hủy đứng trước đặt của cùng tài khoản, hai thị trường không chi quá `available`. `just test` xanh                                                                        | Tách process. Tăng `replicas`                                       |
| 3   | `Làm scale 3 hợp đồng` | Chỉ sửa spec này | Có schema `sequencer_fence` và `market_seq`, bản ghi standby dùng để áp sổ, path cùng identity mTLS, và `SHED`, `OUTCOME_UNKNOWN`, `ACCOUNT_QUEUE` trong mô tả lỗi sẽ vào OpenAPI                                       | Đổi Rust. Đổi manifest. Tách process                                |
| 4   | `Làm scale 3`          | S3               | Test fence, standby không mở cổng, `command_id` không bị đổi, `OUTCOME_UNKNOWN` khi chưa có kết cục. `just test` xanh. Manifest prod được viết. Laptop không bắt buộc apply                                             | HPA cho sequencer. Cài kind hoặc k3d, trừ khi câu lệnh bảo chạy cụm |
| 5   | `Làm scale 4`          | S4               | Đọc lịch sử không đụng role ghi của primary. Cache miss cùng hash chỉ một query. `just test` xanh                                                                                                                       | Thêm primary thứ hai                                                |
| 6   | `Làm scale 5`          | S5               | NetworkPolicy và chỗ trống edge có trong manifest. Anti-affinity sequencer được kiểm trên cụm ít nhất hai nút. Cụm đó là kind hoặc k3d cài trong lệnh này nếu máy chưa có cụm. Minikube không phải yêu cầu              | Coi Minikube một nút là overlay prod                                |
| 7   | `Làm scale 6`          | S6               | Chỉ mở sau khi mục 18 đạt mốc 1 triệu trên cụm trong vùng. Commit gộp chỉ khi bản đo chỉ ra WAL là trần                                                                                                                 | Làm trước khi mốc 1 triệu đo đạt                                    |

## 16.1 Việc từng lệnh làm

Mỗi lệnh để lại hệ thống chạy được. Cấm nhảy tới tách pod khi `Làm scale 1` chưa ghi bản đo.

### S1. Cụm chịu được nhân bản phần không trạng thái

Chưa tách engine. `backend` vẫn `replicas: 1`.

1. Request, limit, PDB cho lab. Ingress WebSocket có timeout riêng dù chưa tách host.
2. Tách Service ops và host `ops-api` trên overlay prod. Sửa cửa bind đã niêm như mục 14.
3. Đưa ảnh hồ sơ lên object storage. Gỡ PVC `kyc-store` khỏi đường prod.
4. PgBouncer và primary có replica, PITR, cùng vùng, trên overlay prod.
5. Cài vòng đo mục 15 ở chế độ cảnh báo. Bật tự mở rộng cho frontend và frontend-admin. `backend` không có HPA. Token Vault theo ServiceAccount. Pod không ready khi chưa có token.
6. Ghi trần hiện tại bằng bài đo mục 18, một process, để so với các bước sau.

### S2. Một vòng lặp mỗi thị trường

Vẫn một process `backend`, vẫn một replica.

1. Mỗi thị trường một task và một hàng có trần. Đầy hàng thì `QUEUE_FULL`. Trần riêng từng tài khoản theo mục 8. Vượt thì `ACCOUNT_QUEUE`.
2. Giữ thứ tự hủy trước đặt trong cùng tài khoản, trong cùng thị trường. Hủy không tính vào trần tài khoản.
3. Chứng minh hai thị trường, cùng một số dư quote, không chi tiêu quá `available`. Khóa vẫn là `lock_balance_projections`.
4. Strategy và giám sát vẫn được nằm trong process ở bước này.

### S3. Tách edge và sequencer

1. Thêm `sequencer_fence` và kiểm epoch trong transaction commit.
2. Process `sequencer` với hai pod. Standby bám `market_seq` đã commit và không mở cổng. Bài `SIGSTOP` holder cũ: epoch mới từ chối commit của holder cũ.
3. Job `sequencer-promote` theo mục 10. `maxUnavailable: 0`.
4. `edge-api` và `edge-ws`. Cổng lệnh chỉ nhận mTLS từ `edge-api`. `command_id` đi nguyên. Hết 2 giây thì `OUTCOME_UNKNOWN`. Khách đặt lệnh vẫn nhận kết quả đồng bộ khi sequencer đã có kết cục.
5. `market_seq` và bus ba nút. Mất bus không làm mất lệnh đã commit.
6. Rút pod WebSocket có `preStop`, client nối lại có jitter, Ingress có trần handshake theo mục 9. Socket chậm bị đóng riêng.
7. Strategy và surveillance ra khỏi process sequencer, đi cửa lệnh hoặc đọc replica.
8. Bật tự mở rộng `edge-api` và `edge-ws` theo mục 15. Sequencer không có HPA.

### S4. Mặt phẳng đọc

1. Đọc lịch sử và nến rời primary theo bảng mục 8. Role `report` không có `CONNECT` vào primary.
2. Redis chủ và dự phòng. Cache phiên và hạn mức. Cache miss cùng hash dùng một query primary.
3. `statement_timeout` của role `edge` và `sequencer` theo mục 11. Phân vùng cũ hơn 90 ngày rời primary, ở lại trong vùng, đủ 10 năm trên replica hoặc bản lưu trữ.
4. Consumer ClickHouse tách khỏi vòng khớp.

### S5. Cô lập nút

1. Bốn nhóm nút và NetworkPolicy của mục 14.
2. Sequencer QoS Guaranteed, anti-affinity.
3. Chỗ trống nhóm `edge` đủ cho một lần gấp đôi số pod, theo mục 15.
4. NATS ba nút trên nhóm `data`.
5. Bot có quỹ hàng riêng trên cùng cửa lệnh, không dùng chỗ của khách.
6. Signer và MPC chỉ nằm trên nhóm `custody`.

### S6. Mốc 10 triệu

Chỉ mở khi mục 18 đã đạt mốc 1 triệu và hồ sơ cho thấy trần kế tiếp.

1. Chia nhóm thị trường ra nhiều sequencer. Mỗi thị trường vẫn một holder, một sổ nhớ, một dòng fence.
2. Commit gộp 1 ms trong một thị trường, nếu WAL là trần.
3. Băm kênh riêng theo `account_id` khi fan-out đòi hỏi.
4. Cụm ClickHouse. Primary PostgreSQL vẫn là một.

## 17. Việc cấm

- Tăng `replicas` của Deployment đang vừa giữ sổ nhớ vừa phục vụ API, kể cả để “chịu tải tạm”.
- Hai holder cùng `epoch` mà cả hai commit.
- Ghi số dư, lệnh hoặc giao dịch sang Redis, NATS, hoặc ClickHouse như nguồn sự thật.
- Tách commit khớp và commit sổ cái thành hai service.
- Cho sequencer đi qua PgBouncer chế độ transaction.
- HPA sequencer theo CPU, theo độ dài hàng, hoặc theo p99 khớp.
- Tự nâng `maxReplicas` khi đang `AT_CAP`.
- Tăng hoặc giảm pod khi mẫu đo cũ hơn 30 giây.
- Tăng `edge-api` vì `SHED`, `QUEUE_FULL`, p99 khớp, hoặc replica trễ.
- Bật vòng mục 15 trên manifest lab.
- Dùng pub/sub Redis cho số dư và lệnh riêng.
- Shard `balance_projections` ra nhiều primary trong một sổ.
- Đưa primary, replica, backup hoặc object storage của sổ `vn` ra ngoài vùng đã niêm.
- Mở faucet hoặc `test-tools` trên overlay prod.
- Đặt route `/ops` lên service mà Ingress `api` đang trỏ.
- Sửa sổ nhớ khi phát bus thất bại để “đồng bộ lại” với subscriber.
- Gộp hai lệnh `Làm scale` trong một tin nhắn, hoặc làm lệnh sau khi lệnh trước chưa đóng.
- Cài Minikube, kind, hoặc k3d trong `Làm scale 1` hoặc `Làm scale 2`.
- Nuốt `QUEUE_FULL` hoặc `SHED` bằng cách xếp thêm trong RAM edge.
- Mở cổng lệnh của standby khi pod đó chưa giữ fence, hoặc mở cổng trên sổ lệch quá cửa sổ.
- Phát hành sequencer bằng SIGTERM tới holder đang giữ epoch.
- Để edge tự sinh `command_id`, hoặc trả lỗi dứt khoát cho khách khi kết cục còn `OUTCOME_UNKNOWN`.
- Để một tài khoản không có trần hàng riêng.
- Cho role báo cáo `CONNECT` vào primary.
- `VACUUM FULL` trên `balance_projections` khi còn thị trường `trading`.
- Đưa phân vùng lịch sử ra ngoài vùng đã niêm khi tách khỏi primary.
- Login Vault một lần cho mỗi pod mới khi scale.
- Chạy NATS một nút trên overlay prod.
- Để một socket WebSocket chậm chặn fan-out của pod.
- Nối lại WebSocket không có jitter.

## 18. Kiểm tra

Bài đo chạy trên overlay prod trong vùng của sổ, dữ liệu riêng, không dùng sổ đang có tiền thật. Hình dạng tải mốc 1 triệu:

- 50.000 socket, mỗi socket một thị trường công khai và một kênh riêng.
- 5.000 yêu cầu đọc/giây: lịch sử, sổ, nến, số dư.
- 500 lệnh/giây bền trên một thị trường, gồm đặt limit, hủy, và khớp một phần. Burst 2.000 lệnh/giây trong 10 giây rồi trở về 500.
- Một thị trường thứ hai chạy 50 lệnh/giây cùng lúc, chung token quote với một tập tài khoản của thị trường nóng.

Đạt khi p99 và thời gian phục hồi nằm trong mục 3, primary không hết connection, replica trễ dưới 1 giây ở tải bền, và không có `QUEUE_FULL` ở 500 lệnh/giây.

Bài phá:

| Việc                                                   | Kỳ vọng                                                                                                                |
| ------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------- |
| `kill -9` holder khi standby đã đuổi kịp               | Holder mới chỉ phát lại đuôi và nhận lệnh trong 30 giây. Bất biến giai đoạn A sạch. Không giao dịch trùng `command_id` |
| Standby lệch quá cửa sổ rồi mới được promote           | Không mở cổng cho đến khi `recover()` đầy đủ xong                                                                      |
| Job `sequencer-promote`                                | Pod mới giữ epoch trước. Pod cũ không nhận SIGTERM khi vẫn còn epoch. Sau promote chỉ còn một holder                   |
| `SIGSTOP` holder lâu hơn hạn thuê                      | Epoch tăng. Process cũ không commit được dòng nào sau đó                                                               |
| Xóa một pod `edge-ws`                                  | Socket pod đó đứt. Client nối lại có jitter. Pod khác vẫn nhận seq và không vượt ngưỡng cứng                           |
| Một socket ngừng đọc                                   | Socket đó bị đóng trong 2 giây. Socket khác trên cùng pod vẫn nhận bản tin                                             |
| Ngắt quorum bus 60 giây                                | Khớp vẫn commit. WebSocket báo gap. Hết ngắt thì seq đuổi kịp hoặc snapshot lấp lỗ                                     |
| Tắt một trong ba nút NATS                              | Khớp và WebSocket vẫn chạy                                                                                             |
| Ngắt Redis                                             | Đặt lệnh vẫn chạy. Hạn mức siết. Các request cùng hash phiên chỉ tạo một query primary                                 |
| Failover primary trong vùng                            | Sequencer ngừng nhận lệnh đến khi fence nằm trên primary mới, rồi nhận tiếp. Không hai primary cùng ghi                |
| Hai tài khoản trên hai pod edge                        | Không đọc và không nhận sự kiện riêng của nhau                                                                         |
| Một tài khoản gửi đặt liên tục quá 32 lệnh đang chờ    | Tài khoản đó nhận `ACCOUNT_QUEUE`. Tài khoản khác trên thị trường vẫn đặt được. Không có `SHED` chỉ vì tài khoản này   |
| Cắt phản hồi sau khi sequencer đã commit, edge thử lại | Cùng `command_id`, một giao dịch. Edge không sinh mã mới                                                               |
| Edge chờ quá 2 giây khi chưa có kết cục đã lưu         | Khách nhận `OUTCOME_UNKNOWN`. Gửi lại cùng mã thì nhận kết quả đã lưu nếu lệnh đã commit                               |
| Role `report` nối vào primary                          | Bị từ chối `CONNECT`                                                                                                   |
| Pod mới chưa có token Vault                            | Không ready, không nhận traffic                                                                                        |

Bài tự mở rộng, chạy sau S3, `maxReplicas` của `edge-ws` để cao hơn số pod lúc đầu ít nhất hai pod:

| Việc                                                      | Kỳ vọng                                                                                                                           |
| --------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------- |
| Tăng kết nối đều trong 3 phút, hướng tới 60% trần một pod | Pod mới ready trước khi pod nào tới 85%. `exchange_scale_actions_total` tăng với `reason` là `ws_connections` hoặc `predicted_ws` |
| Giữ tải dưới 40% ngưỡng mềm                               | Không giảm pod trong 10 phút đầu. Sau 10 phút mới được bớt từng pod                                                               |
| Ngừng cào metric quá 30 giây                              | Số pod đứng yên. Có cảnh báo `METRICS_STALE`                                                                                      |
| Đẩy tốc độ đặt lệnh để dự báo hàng vượt 70% trần          | Khách nhận `SHED`. Số pod sequencer vẫn là 2. `edge-api` không tăng vì mã này                                                     |
| Giữ `edge-ws` ở `maxReplicas` rồi tiếp tục thêm kết nối   | Không tự nâng trần. Có `AT_CAP`. Kết nối mới không vào pod đã quá ngưỡng cứng                                                     |

Metric cần có trước S3, gắn trên cổng nội bộ như `GET /metrics` hiện tại, không gắn nhãn tài khoản: độ sâu hàng từng thị trường, tốc độ nhận lệnh để sequencer tính dự báo 30 giây, `engine_match_duration_seconds`, epoch fence, số lần phát bus lỗi, số kết nối WebSocket từng pod, độ trễ replica, số `QUEUE_FULL`, số `SHED`, số `ACCOUNT_QUEUE`, số `OUTCOME_UNKNOWN`. `exchange_scale_actions_total` nằm ở Prometheus, không nằm trên cổng công khai.

Cảnh báo: hai holder cùng lúc, replica trễ quá 500 ms, p99 khớp quá 25 ms trong 1 phút, dự báo hàng một thị trường quá 40% trần, sequencer không ready, phát bus lỗi liên tiếp, failover primary, `METRICS_STALE`, `AT_CAP`, `EDGE_PENDING`.

Bộ test giết tiến trình của giai đoạn A chạy trên sequencer một holder trước khi bật pod thứ hai. Test hiện có của workspace giữ xanh sau mỗi bước S1 đến S5.

## 19. Hợp đồng S3

Mục này là hợp đồng mà `Làm scale 3` triển khai. Lệnh `Làm scale 3 hợp đồng` dừng ở đây: không đổi Rust, không đổi manifest, không tách process. `POST /internal/sequencer/commands` không vào OpenAPI. Hai câu `description` ở mục 19.4 là nguyên văn utoipa trên `POST /api/trade`, rồi `just types` sinh lại `packages/shared/openapi.json`.

Giá, khối lượng và `quote_locked` trong JSON của mục này là chuỗi thập phân của số nguyên đơn vị nhỏ nhất. Không dùng số thực JSON. `market_seq` trên dây là số nguyên JSON.

### 19.1 `sequencer_fence`

Một nhóm cho đến S6. Giá trị duy nhất của `market_group` ở S3 là `all`. S6 thêm nhóm bằng cách thêm hàng, không đổi khóa chính.

```sql
CREATE TABLE sequencer_fence (
    venue_id TEXT NOT NULL REFERENCES venues (id),
    market_group TEXT NOT NULL,
    epoch BIGINT NOT NULL CHECK (epoch >= 0),
    holder TEXT,
    leased_until TIMESTAMPTZ,
    PRIMARY KEY (venue_id, market_group),
    CHECK (
        (epoch = 0 AND holder IS NULL AND leased_until IS NULL)
        OR (epoch > 0 AND holder IS NOT NULL AND leased_until IS NOT NULL)
    )
);

INSERT INTO sequencer_fence (venue_id, market_group, epoch)
SELECT id, 'all', 0 FROM venues;
```

`holder` là tên pod. `epoch` 0 nghĩa là chưa có holder. Hạn thuê giá trị đầu: 10 giây. Holder gia hạn trên kết nối fence, không qua PgBouncer chế độ transaction, ít nhất mỗi 3 giây:

```sql
UPDATE sequencer_fence
SET leased_until = now() + interval '10 seconds'
WHERE venue_id = $venue
  AND market_group = 'all'
  AND epoch = $epoch
  AND holder = $holder
RETURNING epoch;
```

Không có hàng trả về: process thôi vai holder và không commit.

Giành fence khi chưa có holder hoặc `leased_until < now()`, so sánh-và-đặt `epoch`:

```sql
UPDATE sequencer_fence
SET epoch = epoch + 1,
    holder = $holder,
    leased_until = now() + interval '10 seconds'
WHERE venue_id = $venue
  AND market_group = 'all'
  AND epoch = $seen
  AND (leased_until IS NULL OR leased_until < now())
RETURNING epoch;
```

Job `sequencer-promote` dùng câu riêng, được phép tăng `epoch` khi hạn thuê của holder cũ còn:

```sql
UPDATE sequencer_fence
SET epoch = epoch + 1,
    holder = $holder,
    leased_until = now() + interval '10 seconds'
WHERE venue_id = $venue
  AND market_group = 'all'
  AND epoch = $seen
RETURNING epoch;
```

Standby không chạy câu promote. Mỗi commit khóa hàng fence đến hết transaction:

```sql
SELECT epoch FROM sequencer_fence
WHERE venue_id = $venue AND market_group = 'all'
FOR UPDATE;
```

`epoch` đọc ra khác epoch của holder: rollback, thôi vai holder. Không có commit của epoch cũ sau lần tăng sau đó.

### 19.2 `market_seq` và bản ghi áp sổ

Mỗi thị trường một dãy. Hàng này được ghi trong cùng transaction với sổ cái và hàng `committed` hoặc `rejected`. Standby đọc hàng đã commit và áp sổ nhớ. Standby không khớp lại từ hàng này, không ghi sổ cái từ hàng này.

```sql
CREATE TABLE market_seq (
    venue_id TEXT NOT NULL REFERENCES venues (id),
    market_id TEXT NOT NULL REFERENCES markets (id),
    market_seq BIGINT NOT NULL CHECK (market_seq > 0),
    command_id UUID NOT NULL,
    epoch BIGINT NOT NULL CHECK (epoch > 0),
    kind TEXT NOT NULL CHECK (kind IN ('place', 'cancel', 'cancel_all')),
    state TEXT NOT NULL CHECK (state IN ('committed', 'rejected')),
    apply JSONB NOT NULL,
    PRIMARY KEY (venue_id, market_id, market_seq),
    UNIQUE (venue_id, market_id, command_id)
);
```

Trong transaction đã giữ fence, số tiếp theo là `COALESCE(MAX(market_seq), 0) + 1` của đúng `venue_id` và `market_id`. Commit có tên thị trường thì có đúng một hàng cho thị trường đó, kể cả khi sổ không đổi. `cancel_all` đụng nhiều thị trường thì mỗi thị trường một hàng, cùng `command_id`, mỗi hàng một `market_seq` của thị trường đó. `cancel_all` không tên thị trường và không gỡ lệnh nào thì không có hàng.

`apply` là bản ghi standby áp vào sổ, cùng thao tác holder gọi sau commit:

| `kind` và `state`                       | Standby làm                                                                                                                                                                                                                                                   |
| --------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `place`, `committed`                    | Với từng phần tử `maker_fills`, gọi cùng một lần cập nhật maker như `apply_maker_fill(order_id, fill_size, quote_locked)`. `fill_size` là khối lượng của lần khớp đó, cộng một lần vào `filled_size`. Rồi nếu `rest` khác null thì `add_order` đúng object đó |
| `cancel` hoặc `cancel_all`, `committed` | `remove_order` từng id trong `remove_order_ids`                                                                                                                                                                                                               |
| `rejected`, hoặc `apply` rỗng           | Sổ không đổi. Con trỏ vẫn tiến                                                                                                                                                                                                                                |

```json
{
  "maker_fills": [{ "order_id": "uuid", "fill_size": "1", "quote_locked": "0" }],
  "rest": null,
  "remove_order_ids": []
}
```

`rest` khi có mặt mang các trường holder đưa vào `add_order`: `id`, `account_id`, `command_id`, `market_id`, `price`, `size`, `side`, `order_type`, `status`, `filled_size`, `created_at`, `updated_at`, `quote_locked`, `lock_price`. `quote_locked` và `lock_price` bắt buộc trên lệnh mua nằm sổ vì hai trường này không có cột trên `orders`. Không ghi `match_keys` vào `apply`. Trước khi mở cổng lệnh, holder nạp `match_keys` của lệnh đang nằm sổ từ `account_match_keys`, cùng đường `recover()`.

Thứ tự trong một hàng `place`: maker trước, `rest` sau.

Standby mỗi thị trường giữ con trỏ `market_seq` đã áp. Đọc primary:

```sql
SELECT market_seq, kind, state, apply
FROM market_seq
WHERE venue_id = $venue AND market_id = $market AND market_seq > $pointer
ORDER BY market_seq;
```

Khi khởi động, standby nạp lệnh mở cùng một snapshot như nửa đầu `recover()`, đặt con trỏ bằng `market_seq` lớn nhất nhìn thấy trong snapshot đó, rồi áp các hàng lớn hơn con trỏ. Chưa giữ fence thì không phát lại `received` chưa có kết cục.

Dãy áp được là các số liền nhau `pointer + 1`, `pointer + 2`, … tới `last`. Thiếu một số trong khoảng đó, hoặc vòng áp còn chậm hơn 5 giây trong khi con trỏ chưa tới `last`: bỏ sổ nhớ, chạy `recover()` đầy đủ, không mở cổng. Sau khi thắng fence, áp nốt hàng commit sau con trỏ, rồi phát lại `received` chưa có hàng kết cục, theo thứ tự hiện có của `recover()`. Lệnh đã có hàng `market_seq` không bị khớp lần nữa. Xong hai việc đó mới mở cổng.

Bản tin công khai và bản tin riêng của thị trường mang `market_seq` của hàng vừa commit. Phát bus sau commit. Lỗi phát bus không xóa hàng `market_seq` và không sửa lại sổ.

### 19.3 Path và identity mTLS

Cổng lệnh của sequencer, ClusterIP nội bộ, TLS bắt buộc chứng chỉ client:

|                     |                                                                                                       |
| ------------------- | ----------------------------------------------------------------------------------------------------- |
| Phương thức và path | `POST /internal/sequencer/commands`                                                                   |
| Identity được nhận  | URI SAN đúng `spiffe://<venue_id>/sa/edge-api`. Sổ `vn` là `spiffe://vn/sa/edge-api`                  |
| Body                | `TradeRequest` khách đã gửi. `command_id` giữ nguyên. Edge không sinh mã khác                         |
| Trả lời             | Đúng status và body mà khách nhận khi sequencer đã có kết cục, gồm kết cục đã lưu khi gọi lại cùng mã |

Identity khác, thiếu chứng chỉ client, hoặc path khác trên cổng này: HTTP 403, `code` là `FORBIDDEN`, không ghi `received`. Ingress công khai không có path này. Process một replica của lab không mở path này.

Edge chờ kết cục đã lưu tối đa 2 giây. Hết giờ mà chưa có hàng `committed` hoặc `rejected` của `command_id`: HTTP 503, body mục 19.4 cho `OUTCOME_UNKNOWN`. Edge không ghi hàng kết cục cho mã này. `OUTCOME_UNKNOWN` không phải trạng thái trong `engine_events`. Gửi lại cùng `command_id` trả kết cục đã lưu nếu lệnh đã commit hoặc đã reject. `ACCOUNT_QUEUE`, `SHED` và `QUEUE_FULL` sequencer trả thì edge chuyển nguyên status và body, không xếp thêm.

### 19.4 Mô tả lỗi trên `POST /api/trade`

`ErrorResponse` giữ `error` và `code`. `Làm scale 3` đặt đúng các câu sau vào `description` của utoipa. Câu 429 thay mô tả hiện có của status 429. Câu 503 thay mô tả hiện có của status 503. Các status khác giữ nguyên.

429:

```text
ACCOUNT_QUEUE: this account's place queue on this market is full. Only that account is rejected. Cancels are not counted and do not put the market into SHED.
```

503:

```text
QUEUE_FULL: the market queue is full. SHED: new places are refused because the market queue is predicted to reach 70 percent of its cap; cancels are still accepted; ACCOUNT_QUEUE on one account does not cause SHED. OUTCOME_UNKNOWN: no stored outcome after 2 seconds. Retry the same command_id. This is not a definite failure.
```

Body tương ứng:

| `code`            | HTTP | `error`                         |
| ----------------- | ---- | ------------------------------- |
| `ACCOUNT_QUEUE`   | 429  | `Account queue is full`         |
| `QUEUE_FULL`      | 503  | `Market queue is full`          |
| `SHED`            | 503  | `Market is shedding new orders` |
| `OUTCOME_UNKNOWN` | 503  | `Outcome is not yet known`      |

Ba mã đầu đã có trên `ExchangeError`. `OUTCOME_UNKNOWN` thêm lúc `Làm scale 3`, cùng `error` ở bảng. `ACCOUNT_QUEUE` từ chối trước khi ghi `received`. `SHED` và `QUEUE_FULL` cũng vậy. `OUTCOME_UNKNOWN` chỉ do edge trả khi chưa thấy kết cục đã lưu.
