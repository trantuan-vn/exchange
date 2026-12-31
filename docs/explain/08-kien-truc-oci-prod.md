# Kiến trúc OCI production — sổ `vn`

Tài liệu này là bức tranh cụm đang chạy: OKE trả phí `exchange-vn-oke-prod` ở `ap-singapore-1`, overlay `deploy/k8s/vn/overlays/prod-oci`. OCI không có region Việt Nam, nên cụm nằm ở Singapore. OKE ghi đè `topology.kubernetes.io/region` thành `ap-singapore-1`. Script gắn thêm `exchange.vn/region=vn` và overlay schedule theo nhãn đó. Sổ vẫn là `vn`.

Spec chịu tải nằm ở [scale](../spec/12-scale-k8s.md). Cách overlay prod lắp workload nằm ở [kiến trúc Kubernetes](07-kien-truc-k8s.md). Vai từng process nằm ở [tiến trình](06-tien-trinh.md). File này nói cụm OCI này đang nối với nhau thế nào, và giải thích đủ để người mới lần đầu mở cụm đọc được.

Đọc theo thứ tự: mục 1 bức tranh, mục 2 từ điển, mục 3 hai đường vào, rồi các mục sau theo nhu cầu. Mục 6.1 map từng pod với ảnh container và mã nguồn. Mục 7.1 lần từng kết nối: Redis, NATS, Postgres, ClickHouse, MinIO, Vault. Mục 7.2 là sơ đồ từng luồng trên cụm này. Mục 9 là ảnh chụp cụm. Mục 10 là những trạng thái trông như lỗi nhưng đúng thiết kế.

## 1. Một câu

Trình duyệt vào Cloudflare. Tunnel trong cụm đưa traffic tới ingress-nginx. Ingress tách giao diện, API và WebSocket. Lệnh đi từ `edge-api` sang `sequencer`. Sổ cái nằm trên một Postgres primary. Bí mật nằm trong Vault. Ký rút nằm trên nhóm custody, tách khỏi nhóm khớp lệnh.

```mermaid
flowchart TB
  Browser["Trình duyệt"]
  CF["Cloudflare<br/>unitoken.trade"]
  Tunnel["cloudflared<br/>namespace ingress-nginx"]
  Ing["ingress-nginx"]

  subgraph Edge["6 node edge"]
    FE["frontend"]
    Admin["frontend-admin"]
    API["edge-api"]
    WS["edge-ws"]
    Ops["ops"]
  end

  subgraph Trade["2 node trade"]
    Seq["sequencer<br/>1 holder + 1 standby"]
  end

  subgraph Data["3 node data"]
    PG["Postgres primary + replica"]
    Pool["PgBouncer"]
    NATS["NATS x3"]
    Redis["Redis primary + standby"]
    CH["ClickHouse"]
    MinIO["MinIO"]
    Vault["Vault"]
  end

  subgraph Custody["3 node custody"]
    Sign["signer"]
    MPC["coordinator + 3 participant"]
    Watch["custodyd / fiatd"]
  end

  Browser --> CF --> Tunnel --> Ing
  Ing --> FE
  Ing --> Admin
  Ing --> API
  Ing --> WS
  Admin --> Ops
  API -->|"mTLS"| Seq
  API --> Pool
  WS --> PG
  Seq --> PG
  Ops --> PG
  API --> Vault
  Seq --> NATS
  Sign --> MPC
  Watch --> PG
```

Ba ý cần nhớ trước khi vào chi tiết:

1. Khách không bao giờ gọi IP node. Họ gọi `unitoken.trade`. Cloudflare là cửa HTTPS.
2. Người vận hành không SSH vào node để xem pod. Họ SSH vào bastion, rồi `kubectl` nói chuyện với API Kubernetes.
3. Một binary `backend` chạy nhiều vai. Trên prod mỗi vai là một Deployment riêng. Compose local gộp các vai đó thành process `all`.

## 2. Từ điển ngắn

| Từ                 | Nghĩa trên cụm này                                                                             |
| ------------------ | ---------------------------------------------------------------------------------------------- |
| OCI                | Oracle Cloud. Nhà cung cấp máy, mạng, ổ đĩa, cụm Kubernetes.                                   |
| OKE                | Oracle Kubernetes Engine. Cụm Kubernetes do OCI quản lý control plane.                         |
| VCN                | Virtual Cloud Network. Mạng riêng `10.20.0.0/16` của cụm prod.                                 |
| Subnet             | Dải IP con trong VCN. Bastion, API, load balancer, worker mỗi thứ một subnet.                  |
| Node / worker      | Máy ảo chạy pod. 14 node, chia 4 nhóm `edge`, `trade`, `data`, `custody`.                      |
| Bastion            | Máy cửa. Có IP public. Máy vận hành SSH vào đây rồi mới tới API private.                       |
| Namespace          | Ngăn trong Kubernetes. Ứng dụng sàn ở `exchange-vn`. Ingress và Tunnel ở `ingress-nginx`.      |
| Pod                | Một lần chạy container. Tên pod có hậu tố ngẫu nhiên, ví dụ `edge-api-59c46768b6-4cfbr`.       |
| Deployment         | Khai báo "giữ N pod giống nhau". Kubernetes tạo ReplicaSet rồi tạo pod.                        |
| StatefulSet        | Như Deployment, nhưng pod có tên cố định `postgres-1`, `nats-0`, và gắn ổ đĩa riêng.           |
| Job                | Chạy một lần rồi dừng. `init-exchange` là Job.                                                 |
| Service            | Tên DNS nội bộ ổn định, ví dụ `edge-api`. Pod chết rồi lên lại, tên Service vẫn vậy.           |
| ClusterIP          | Service chỉ gọi được từ trong cụm. Hầu hết Service của sàn là loại này.                        |
| LoadBalancer       | Service có IP public OCI. Trên cụm này chỉ ingress-nginx có loại đó.                           |
| Ingress            | Luật "host này, path này, đưa tới Service kia".                                                |
| HPA                | HorizontalPodAutoscaler. Tự tăng giảm replica theo tải, trong khoảng min–max.                  |
| Taint / toleration | Taint là biển "cấm vào" trên node. Toleration là giấy phép pod mang theo để được vào.          |
| PVC                | PersistentVolumeClaim. Yêu cầu ổ đĩa. Trên OCI, ổ đó là Block Volume.                          |
| Overlay            | Lớp Kustomize. `prod-oci` lấy overlay `prod` rồi vá storage, capacity, Vault, lịch đặt pod.    |
| Sổ `vn`            | Sổ Việt Nam. `VENUE_ID=vn`. Thị trường BTC/VND và BP/VND. Tách khỏi sổ thử `internal`.         |
| Holder / standby   | Hai pod sequencer. Holder nhận lệnh. Standby chờ. Chỉ một holder.                              |
| Fence              | Khóa trên Postgres để chắc chỉ một sequencer được ghi sổ.                                      |
| mTLS               | TLS hai chiều. Client và server đều trình chứng chỉ. `edge-api` gọi sequencer bằng cách này.   |
| PgBouncer          | Bộ gom kết nối Postgres. `edge-api` đi qua đây, tên Service `postgres-pool`.                   |
| Redis              | Cache phiên và hạn mức khóa API. Postgres vẫn giữ phiên. Redis không giữ sổ cái.               |
| NATS               | Bus sự kiện sau commit. Sequencer phát. `edge-ws` nghe để đẩy WebSocket.                       |
| Vault              | Kho bí mật. Mật khẩu DB, khóa PII, token. Pod không đọc file `.env` trên đĩa máy.              |
| OCIR               | Oracle Cloud Infrastructure Registry. Kho ảnh container `ap-singapore-1.ocir.io/axjvsfsg1srv`. |
| Cloudflare Tunnel  | Kết nối đi ra từ trong cụm tới Cloudflare. Cụm không cần mở cổng 443 cho khách.                |

## 3. Hai đường vào

Có hai đường tách hẳn nhau. Khách đi Cloudflare. Người vận hành đi bastion. Hai đường không dùng chung cổng, không dùng chung xác thực.

```mermaid
flowchart LR
  Khach["Trình duyệt khách"] --> CF["Cloudflare HTTPS"]
  CF --> CFD["cloudflared x2<br/>ingress-nginx"]
  CFD --> Ing["ingress-nginx x3<br/>LB 129.221.159.71"]

  May["Máy vận hành"] -->|"SSH opc :443"| Bastion["bastion 129.221.190.73"]
  Bastion -->|"forward 6443"| API["API private 10.20.1.4:6443"]
  May -->|"kubectl 127.0.0.1:6444"| API
```

### 3.1 Khách

Người dùng gọi tên miền. HTTPS dừng ở Cloudflare. Trong cụm, hai pod `cloudflared` giữ Tunnel và gọi ingress bằng HTTP nội bộ `ingress-nginx-controller.ingress-nginx.svc:80`. Ingress-nginx chạy 3 replica. Ingress đọc host và path, rồi chuyển tới Service đúng.

| Host                         | Vào                                                        | Việc                                    |
| ---------------------------- | ---------------------------------------------------------- | --------------------------------------- |
| `https://unitoken.trade`     | `frontend:3000`, path `/api` vào `edge-api:8888`           | Trang khách và REST cùng origin         |
| `https://api.unitoken.trade` | `edge-api:8888`                                            | REST tách host, cùng process `edge-api` |
| `https://ops.unitoken.trade` | `frontend-admin:3001`. Pod đó chuyển `/ops` tới `ops:8002` | Cổng nhân sự                            |
| `wss://unitoken.trade/ws`    | `edge-ws:8888`                                             | Sổ lệnh, lệnh, số dư đẩy realtime       |

```mermaid
flowchart LR
  Browser["Trình duyệt"]
  CF["Cloudflare"]
  CFD["cloudflared"]
  Ing["ingress-nginx"]
  FE["frontend :3000"]
  API["edge-api :8888"]
  WS["edge-ws :8888"]
  Admin["frontend-admin :3001"]
  Ops["ops :8002"]

  Browser --> CF --> CFD --> Ing
  Ing -->|"unitoken.trade /"| FE
  Ing -->|"unitoken.trade /api<br/>api.unitoken.trade"| API
  Ing -->|"unitoken.trade /ws"| WS
  Ing -->|"ops.unitoken.trade"| Admin
  Admin -->|"chỉ pod admin"| Ops
```

Load balancer OCI `129.221.159.71` vẫn đứng trước ingress, cổng 80 và 443. Đó là cửa của Service `ingress-nginx-controller`. Đường khách đang dùng là Tunnel. Bản ghi DNS public của `unitoken.trade` trỏ CNAME tới Tunnel Cloudflare, không trỏ A vào IP load balancer.

Vì sao có Tunnel: cụm không cần mở HTTPS cho cả internet. `cloudflared` chủ động nối ra Cloudflare. Request khách đi vào đường đã mở sẵn đó.

Passkey gắn với host. ConfigMap đang đặt `PASSKEY_RP_ID=unitoken.trade` và `PASSKEY_ORIGIN=https://unitoken.trade`. Đổi domain mà quên hai giá trị này thì đăng nhập passkey hỏng.

### 3.2 Bastion và kubectl

API Kubernetes là bộ não của cụm: tạo pod, đọc trạng thái, apply manifest. API này không có public endpoint. Nó chỉ nghe `10.20.1.4:6443` trong subnet API. Máy ngoài VCN không mở được cổng đó. Đó là chủ ý: internet không được nói chuyện thẳng với API cụm.

Bastion là máy 1 OCPU / 8 GB, IP public `129.221.190.73`, user `opc`. `sshd` nghe cổng 22 và 443 vì máy vận hành này không ra được TCP 22. Cổng đang dùng là 443, ghi trong `BASTION_SSH_PORT` của `deploy/oci/state/oke-prod.env`. Bastion không chạy ứng dụng sàn. Nó chỉ là cửa SSH.

`oke-prod-up.sh` tạo kubeconfig bằng `--kube-endpoint PRIVATE_ENDPOINT`, rồi sửa hai chỗ:

- `server` thành `https://127.0.0.1:6444`. `kubectl` sẽ gọi cổng local trên máy vận hành.
- `tls-server-name` thành `10.20.1.4`. Chứng chỉ API được cấp cho tên private. Nếu để nguyên `127.0.0.1`, TLS sẽ từ chối vì tên không khớp.

Tunnel SSH map cổng local sang API:

```text
máy vận hành 127.0.0.1:6444  ->  SSH qua bastion  ->  10.20.1.4:6443
```

`kubectl` xác thực bằng `oci ce cluster generate-token` trong kubeconfig, profile OCI mặc định. Tunnel chỉ đưa gói tin tới API. Token OCI mới chứng minh người gọi được vào cụm. Không có tunnel thì `127.0.0.1:6444` không ai nghe, `kubectl` báo connection refused hoặc timeout.

`kubectl -n exchange-vn get pod` không kèm kubeconfig này sẽ hỏi cụm khác, thường là context mặc định trên máy. Trên máy này lệnh đó từng trả `No resources found in exchange-vn namespace` vì context hiện tại không phải cụm prod. Cụm prod vẫn chạy. Chỉ là `kubectl` đang nhìn nhầm chỗ.

### 3.3 Lệnh mở tunnel, từng dòng

```bash
export KUBECONFIG=/Users/cunkem/exchange/deploy/oci/state/oke-prod.kubeconfig
if ! nc -z 127.0.0.1 6444 2>/dev/null; then
  BASTION_IP=$(awk -F= '/^BASTION_IP=/{print $2}' /Users/cunkem/exchange/deploy/oci/state/oke-prod.env)
  SSH_KEY=/Users/cunkem/exchange/deploy/oci/state/oke-prod-bastion
  if [[ ! -f "$SSH_KEY" ]]; then SSH_KEY="$HOME/.ssh/id_ed25519"; fi
  ssh -f -N -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o ExitOnForwardFailure=yes \
    -o ServerAliveInterval=30 -i "$SSH_KEY" \
    -p 443 -L 127.0.0.1:6444:10.20.1.4:6443 opc@"$BASTION_IP"
fi
kubectl -n exchange-vn get all
```

| Dòng                               | Việc                                                                                     |
| ---------------------------------- | ---------------------------------------------------------------------------------------- |
| `export KUBECONFIG=...`            | Bảo `kubectl` dùng file của cụm prod. Thiếu dòng này thì lệnh sau hỏi cụm khác.          |
| `nc -z 127.0.0.1 6444`             | Kiểm tra cổng local đã có ai listen chưa. Có rồi thì bỏ qua SSH.                         |
| `BASTION_IP=...`                   | Đọc IP bastion từ file state. IP này đổi nếu bastion bị tạo lại.                         |
| `SSH_KEY=...`                      | Ưu tiên khoá riêng của bastion prod. Không có file đó thì dùng `~/.ssh/id_ed25519`.      |
| `ssh -f -N`                        | `-f` chạy nền. `-N` không mở shell trên bastion. Chỉ giữ đường hầm.                      |
| `-L 127.0.0.1:6444:10.20.1.4:6443` | Mọi kết nối tới cổng 6444 trên máy này được bastion chuyển tới API private.              |
| `-p 443`                           | SSH vào bastion bằng cổng 443.                                                           |
| `ExitOnForwardFailure=yes`         | Nếu không bind được 6444 thì SSH thoát, tránh tưởng tunnel đã lên.                       |
| `ServerAliveInterval=30`           | Gửi keepalive mỗi 30 giây, giảm khả năng tunnel bị cắt im lặng.                          |
| `kubectl -n exchange-vn get all`   | Liệt kê pod, Service, Deployment, ReplicaSet, StatefulSet, HPA, Job trong namespace sàn. |

`oke-prod-up.sh` dùng khoá `~/.ssh/id_ed25519` trừ khi đặt `OCI_PROD_SSH_KEY`. Script đó còn giữ control socket `deploy/oci/state/oke-prod-ssh.sock`. Lệnh tay ở trên không cần socket đó: chỉ cần cổng 6444 đang listen.

`kubectl get all` trong `exchange-vn` không liệt kê `cloudflared` và `ingress-nginx`. Hai thứ đó nằm namespace `ingress-nginx`. Node cũng không nằm trong namespace. Muốn thấy đủ cửa vào và máy:

```bash
kubectl -n ingress-nginx get deploy,svc,pods
kubectl get nodes -L pool,exchange.vn/region
```

File state `deploy/oci/state/` bị gitignore. Máy mới clone repo sẽ chưa có kubeconfig, chưa có IP bastion. Phải lấy lại từ người đang giữ state, hoặc chạy lại script tạo cụm. Không commit các file đó.

## 4. Mạng OCI

Một VCN `10.20.0.0/16`, tách khỏi VCN demo. Tách VCN nghĩa là cụm prod và cụm demo không chung mạng, không chung security list.

| Subnet          | Việc                         | Vì sao tách                                                       |
| --------------- | ---------------------------- | ----------------------------------------------------------------- |
| `10.20.0.0/24`  | Bastion, có Internet Gateway | Cần IP public để máy vận hành SSH vào                             |
| `10.20.1.0/28`  | API Kubernetes private       | API chỉ nói chuyện trong VCN. `/28` đủ cho endpoint control plane |
| `10.20.2.0/24`  | Load balancer ingress        | Load balancer cần subnet riêng, có đường ra public                |
| `10.20.16.0/20` | Worker. Ra internet qua NAT  | Node không có IP public. `/20` đủ chỗ cho 14 node và pod network  |

```mermaid
flowchart TB
  Inet["Internet"]
  IGW["Internet Gateway"]
  NAT["NAT Gateway"]
  Bastion["Bastion<br/>10.20.0.0/24"]
  API["API Kubernetes<br/>10.20.1.0/28"]
  LB["Load balancer ingress<br/>10.20.2.0/24"]
  Worker["Worker 14 node<br/>10.20.16.0/20"]
  OCIR["OCIR / registry"]

  Inet --> IGW --> Bastion
  Inet --> LB
  Bastion -->|"6443"| API
  Worker --> NAT --> OCIR
  Worker --> API
```

Worker không có IP public. Ảnh kéo từ OCIR `ap-singapore-1.ocir.io` và các registry công khai đi qua NAT. NAT cho phép node đi ra để kéo ảnh, chặn chiều internet đi vào node.

Ổ dữ liệu là Block Volume, StorageClass `exchange-data`, CSI `blockvolume.csi.oraclecloud.com`, giữ volume khi xoá PVC. Xoá pod không xoá sổ. Xoá PVC cũng chưa xoá ổ, vì StorageClass đặt reclaim giữ volume. Muốn xoá ổ phải làm thêm bước có chủ đích.

Security list / NSG cho phép bastion gọi API cổng 6443. Máy khác trong VCN không mặc định được vào API. Đó là lý do tunnel phải đi qua bastion.

## 5. Bốn nhóm node

Shape `VM.Standard.E4.Flex`. Nhãn `pool` và `exchange.vn/region=vn`. Kubernetes đặt pod lên node khớp `nodeSelector`. Overlay `schedule.yaml` gắn selector đó.

| Nhóm      | Số node | Cỡ             | Taint          | Việc                                                                  |
| --------- | ------- | -------------- | -------------- | --------------------------------------------------------------------- |
| `edge`    | 6       | 8 OCPU / 32 GB | không          | Giao diện, API, WebSocket, ops, strategy                              |
| `trade`   | 2       | 8 OCPU / 16 GB | `pool=trade`   | Chỉ sequencer                                                         |
| `data`    | 3       | 8 OCPU / 64 GB | không          | Postgres, Redis, NATS, ClickHouse, MinIO, Vault, ingest, surveillance |
| `custody` | 3       | 2 OCPU / 8 GB  | `pool=custody` | Signer, MPC, custodyd, fiatd                                          |

```mermaid
flowchart TB
  subgraph Edge["pool edge · 6 node · không taint"]
    FE["frontend"]
    Admin["frontend-admin"]
    API["edge-api"]
    WS["edge-ws"]
    Ops["ops"]
    Strat["strategy"]
    Pause["edge-overprovisioning"]
  end

  subgraph Trade["pool trade · 2 node · taint pool=trade"]
    SeqH["sequencer holder"]
    SeqS["sequencer standby"]
  end

  subgraph Data["pool data · 3 node · không taint"]
    PG["postgres-1 / postgres-2"]
    Pool["postgres-pool"]
    Redis["redis-0 / redis-1"]
    NATS["nats-0..2"]
    CH["clickhouse"]
    MinIO["object-storage"]
    Vault["vault"]
    In["ingest"]
    Surv["surveillance"]
    Renewer["vault-token-renewer"]
  end

  subgraph Custody["pool custody · 3 node · taint pool=custody"]
    Sign["signer"]
    Coord["mpc-coordinator"]
    P["mpc-1 mpc-2 mpc-3"]
    CD["custodyd"]
    FD["fiatd"]
  end
```

Vì sao tách nhóm:

- `edge` nhận traffic khách. Tải tăng thì HPA thêm pod, autoscaler thêm node `edge`.
- `trade` giữ sequencer. Taint ngăn pod giao diện chen vào máy khớp lệnh.
- `data` cần RAM lớn vì Postgres, ClickHouse, MinIO.
- `custody` giữ khóa ký. Taint ngăn process khách vào cùng máy với signer.

Pod không khai toleration không lên `trade` hay `custody`. Sequencer là QoS Guaranteed: request bằng limit, 4 CPU và 8 GiB. Hai pod, anti-affinity bắt buộc hai node. Một node trade chết thì pod kia vẫn còn trên node còn lại.

Một pod sequencer là holder và Ready. Pod còn lại là standby, probe `/ready` trả 503 cho đến khi nó giữ fence. Service `sequencer` chỉ đưa traffic tới pod Ready. Deployment vì vậy hiện `1/2`. Đó là trạng thái đúng.

`backend` và `bots` có trong manifest nhưng `replicas: 0`. Prod không chạy process gộp `all`. Bot thanh khoản cũng tắt.

`edge-overprovisioning` là pod giữ chỗ trên `edge`: xin 6 CPU và 20 GiB, priority thấp. Pod thật cần chỗ thì đẩy pod giữ chỗ đi. Autoscaler thấy thiếu chỗ sẽ thêm node `edge`. Autoscaler không thêm node `trade`, `data`, `custody`.

## 6. Từng process làm gì

Cùng image `exchange-backend`, khác đối số. Đổi đối số là đổi vai. Ảnh đó build từ `apps/backend`. Các pod còn lại lấy ảnh khác: giao diện từ `apps/frontend` và `apps/frontend_admin`, ký rút từ ảnh MPC, hạ tầng từ registry công khai. Bảng nguồn nằm ở mục 6.1.

| Process                        | Vai                   | Việc trên cụm này                                                     |
| ------------------------------ | --------------------- | --------------------------------------------------------------------- |
| `frontend`                     | Next.js khách         | Trả trang `unitoken.trade`                                            |
| `frontend-admin`               | Next.js nhân sự       | Trả trang `ops.unitoken.trade`, chuyển `/ops` vào `ops:8002`          |
| `edge-api`                     | REST khách            | Đăng nhập, đọc số dư, nhận đặt/hủy, chuyển lệnh sang sequencer        |
| `edge-ws`                      | WebSocket             | Đẩy sổ lệnh và cập nhật. Chỉ đọc replica Postgres                     |
| `ops`                          | Cổng nhân sự          | KYC, duyệt rút, halt, đối soát. Trình duyệt không gọi thẳng cổng 8002 |
| `strategy`                     | Bot lưới / DCA nội bộ | Đặt lệnh qua cửa `edge-api-door:9102`                                 |
| `sequencer`                    | Khớp lệnh             | Nhận lệnh từ `edge-api`, ghi sổ, phát sự kiện                         |
| `ingest`                       | Kéo lịch sử           | Đọc primary, ghi nến sang ClickHouse                                  |
| `surveillance`                 | Giám sát              | Đọc sổ ngoài vòng khớp                                                |
| `postgres-1` / `postgres-2`    | CloudNativePG         | Primary ghi. Replica đọc                                              |
| `postgres-pool`                | PgBouncer             | Gom kết nối cho `edge-api` và `strategy`                              |
| `redis`                        | Cache / phiên         | `redis-0` ghi. Cache hash phiên 5 giây và cửa sổ hạn mức khóa API 10 giây. Mất Redis thì đọc lại Postgres, hạn mức siết |
| `nats`                         | Bus sự kiện           | Sequencer phát sau commit. `edge-ws` nghe `market.>` và `account.>`   |
| `clickhouse`                   | Kho nến               | Biểu đồ và thống kê                                                   |
| `object-storage`               | MinIO                 | Ảnh KYC và backup WAL                                                 |
| `vault`                        | Kho bí mật            | Mật khẩu, khóa, token                                                 |
| `vault-token-renewer`          | Gia hạn token         | Login Vault, ghi Secret `backend-vault-token`                         |
| `signer`                       | Điều phối ký          | Nhờ cụm MPC ký giao dịch rút                                          |
| `mpc-coordinator` + `mpc-1..3` | MPC 2-of-3            | Mỗi participant giữ một mảnh. Cần 2 mảnh để ký                        |
| `custodyd`                     | Theo dõi chain        | Đọc khối, ghi có nạp, phát giao dịch đã ký                            |
| `fiatd`                        | Cổng VND              | Đọc sao kê, khớp mã tham chiếu                                        |
| `init-exchange`                | Job một lần           | Nạp token, thị trường, niêm sổ `vn`                                   |
| `nats-stream`                  | Job một lần           | Tạo stream JetStream                                                  |
| `object-buckets`               | Job một lần           | Tạo bucket MinIO                                                      |
| `sequencer-promote`            | Job đang Suspended    | Đổi holder có kế hoạch. Apply không tự chạy job này                   |
| `backend`                      | Vai `all`             | Có Deployment, replica 0                                              |
| `bots`                         | Bot khách             | Có Deployment, replica 0                                              |

Ba việc của một lần rút, để thấy vì sao custody tách nhóm:

1. `edge-api` khóa số dư, tạo yêu cầu rút.
2. Nhân sự duyệt trên `/ops`.
3. `signer` nhờ MPC ký. `custodyd` phát thân đã ký lên chain.

API không ký. Signer không phát sóng. `custodyd` không giữ mảnh khóa.

```mermaid
flowchart LR
  API["edge-api<br/>khóa số dư, tạo yêu cầu"] --> Staff["ops duyệt"]
  Staff --> PG["Postgres approved"]
  PG --> Signer["signer"]
  Signer --> MPC["MPC 2-of-3"]
  MPC --> Signer
  Signer --> PG2["Postgres đã ký"]
  PG2 --> CD["custodyd phát chain"]
```

### 6.1 Pod được build từ nguồn nào

Mỗi pod kéo một ảnh container đã build sẵn. Ảnh sàn build từ repo này, đẩy lên OCIR `ap-singapore-1.ocir.io/axjvsfsg1srv`. Ảnh hạ tầng kéo từ registry công khai, hoặc từ bản sao MinIO trên cùng OCIR.

Manifest overlay ghi tên ngắn, ví dụ `exchange-backend:vn`. Lúc `oke-prod-up.sh` apply, script đổi tên đó thành đường OCIR. Backend trên cụm đang chạy tag `vn-demo3`. MPC, frontend, frontend-admin và bots dùng tag `vn`.

Năm ảnh sàn, context build là gốc repo `.`:

| Ảnh trên cụm | Dockerfile | Mã nguồn chính | Binary / process trong ảnh |
| --- | --- | --- | --- |
| `exchange-backend:vn-demo3` | `apps/backend/Dockerfile` | `apps/backend`, kèm workspace `apps/bots`, `packages/sdk-rust`, `packages/test-utils`, `scripts/postgres/ledger_invariants.sql` | `backend`, `init_exchange`, `vault_token_renewer`, `custodyd`, `fiatd` |
| `exchange-mpc:vn` | `apps/backend/Dockerfile.mpc` | Cùng cây Rust, feature `hot-signer` | `signer`, `mpc-coordinator`, `mpc-participant`, `mpc-keygen` |
| `exchange-frontend:vn` | `apps/frontend/Dockerfile` | `apps/frontend`, `packages/sdk-typescript`, `packages/shared` | Next.js khách, cổng 3000 |
| `exchange-frontend-admin:vn` | `apps/frontend_admin/Dockerfile` | `apps/frontend_admin` | Next.js nhân sự, cổng 3001 |
| `exchange-bots:vn` | `apps/bots/Dockerfile` | `apps/bots`, phụ thuộc crate `backend` | binary `bots` |

Ảnh backend sổ `vn` truyền `BACKEND_CONFIG=config.vn.toml`, nên file `apps/backend/config.vn.toml` được nướng vào ảnh. `CARGO_FEATURES` để trống: ảnh API chứa logic sàn, đọc chain và cổng VND. Binary ký nằm trong ảnh MPC. Lệnh build lab nằm ở `deploy/k8s/vn/README.md`. Overlay prod thêm:

```bash
docker build -f apps/backend/Dockerfile.mpc -t exchange-mpc:vn .
```

Cùng một ảnh, nhiều pod. Kubernetes chọn binary bằng `command` trong manifest.

| Pod / Job | Ảnh trên cụm | Lệnh container | Nguồn mã |
| --- | --- | --- | --- |
| `frontend` | `…/exchange-frontend:vn` | mặc định của ảnh | `apps/frontend` |
| `frontend-admin` | `…/exchange-frontend-admin:vn` | mặc định của ảnh | `apps/frontend_admin`. Overlay đặt `OPS_UPSTREAM=http://ops:8002` |
| `edge-api` | `…/exchange-backend:vn-demo3` | `backend edge-api` | `apps/backend`, vai trong `process` |
| `edge-ws` | cùng ảnh backend | `backend edge-ws` | cùng binary `backend` |
| `ops` | cùng ảnh backend | `backend ops` | cùng binary `backend` |
| `strategy` | cùng ảnh backend | `backend strategy` | `apps/backend/src/strategy` |
| `sequencer` | cùng ảnh backend | `backend sequencer` | cùng binary `backend` |
| `ingest` | cùng ảnh backend | `backend ingest` | `apps/backend/src/ingest` |
| `surveillance` | cùng ảnh backend | `backend surveillance` | cùng binary `backend` |
| `backend` | cùng ảnh backend | mặc định `backend`, vai `all` | cùng binary. Prod để `replicas: 0` |
| `init-exchange` | cùng ảnh backend | `init_exchange` | `apps/backend/src/bin/init_exchange.rs` |
| `vault-token-renewer` | cùng ảnh backend | `vault_token_renewer` | `apps/backend/src/bin/vault_token_renewer.rs` |
| `custodyd` | cùng ảnh backend | `custodyd` | `apps/backend/src/bin/custodyd.rs` |
| `fiatd` | cùng ảnh backend | `fiatd` | `apps/backend/src/bin/fiatd.rs` |
| `sequencer-promote` | cùng ảnh backend | `backend promote` | cùng binary `backend`. Job đang Suspended |
| `bots` | `…/exchange-bots:vn` | mặc định `bots` | `apps/bots`. Prod để `replicas: 0` |
| `signer` | `…/exchange-mpc:vn` | `signer` | `apps/backend/src/bin/signer.rs` |
| `mpc-coordinator` | cùng ảnh MPC | `mpc-coordinator` | `apps/backend/src/bin/mpc_coordinator.rs` |
| `mpc-1`, `mpc-2`, `mpc-3` | cùng ảnh MPC | `mpc-participant` | `apps/backend/src/bin/mpc_participant.rs`. Mỗi pod một `MPC_INDEX` |

Frontend đọc `NEXT_PUBLIC_API_URL` và `NEXT_PUBLIC_WS_URL` từ ConfigMap lúc pod chạy. Policy MPC gắn từ `deploy/mpc/policy.toml` và `deploy/mpc/whitelist` vào ConfigMap `mpc-policy`. Hai thứ đó là cấu hình runtime, tách khỏi lần build ảnh.

Pod hạ tầng lấy ảnh upstream. Repo chỉ khai báo phiên bản trong manifest:

| Pod / Job | Ảnh | Nguồn |
| --- | --- | --- |
| `postgres-1`, `postgres-2` | `ghcr.io/cloudnative-pg/postgresql:17` | CloudNativePG. Operator cài từ `cnpg-1.25.1.yaml`, namespace `cnpg-system` |
| `postgres-pool` | `ghcr.io/cloudnative-pg/pgbouncer:1.24.1` | PgBouncer do CloudNativePG chạy |
| `redis` | `docker.io/library/redis:7` | Redis upstream |
| `nats` | `docker.io/library/nats:2.10` | NATS upstream, bật JetStream |
| `nats-stream` | `docker.io/natsio/nats-box:0.14.5` | CLI `nats` tạo stream `EVENTS` |
| `clickhouse` | `docker.io/clickhouse/clickhouse-server:24.8` | ClickHouse upstream |
| `object-storage` | `…/minio:demo` | Bản sao `minio/minio:RELEASE.2024-12-18T13-15-44Z` trên OCIR |
| `object-buckets` | `…/mc:demo` | Bản sao `minio/mc:RELEASE.2024-11-21T17-21-54Z` trên OCIR |
| `vault` | `docker.io/hashicorp/vault:1.18.5` | Vault upstream. Entrypoint prod nằm trong ConfigMap `vault-prod` của overlay |
| `edge-overprovisioning` | `registry.k8s.io/pause:3.10` | Ảnh pause của Kubernetes, chỉ giữ chỗ node `edge` |
| `ingress-nginx-controller` | manifest `ingress-nginx` `controller-v1.12.1` | Namespace `ingress-nginx`. `oke-prod-up.sh` apply bản cloud |
| `cloudflared` | connector Cloudflare Tunnel | Namespace `ingress-nginx`. `deploy/bind-domain.sh` tạo Tunnel |

Muốn biết một pod đang chạy ảnh nào:

```bash
kubectl -n exchange-vn get pod <tên-pod> -o jsonpath='{.spec.containers[*].image}{"\n"}{.spec.containers[*].command}{"\n"}'
```

Cột `image` là ảnh đã kéo. Cột `command` là binary được chọn trong ảnh đó.

## 7. Một lệnh đi đâu

1. Trình duyệt mở `https://unitoken.trade`. Cloudflare đưa request vào Tunnel.
2. Ingress đưa trang cho `frontend`. Trang đọc `NEXT_PUBLIC_API_URL=https://unitoken.trade` và `NEXT_PUBLIC_WS_URL=wss://unitoken.trade/ws` từ ConfigMap lúc pod chạy.
3. REST `/api` vào `edge-api`. Process này nối Postgres qua PgBouncer `postgres-pool`, timeout câu lệnh 2 giây. Mỗi request có phiên thì `edge-api` hỏi Redis trước: khóa `sess:<hash token>`. Trúng cache thì khỏi đọc Postgres. Trượt thì đọc phiên trên primary, ghi lại Redis với hạn 5 giây. `edge-api` đọc và xác thực. Nó không khớp lệnh.
4. Lệnh giao dịch đi tiếp. `edge-api` gọi `https://sequencer:9101` bằng mTLS. Chỉ ServiceAccount `edge-api` được vào cổng đó. Sequencer từ chối client khác.
5. Sequencer holder ghi sổ trên primary `postgres-rw`, timeout 5 giây, rồi phát sự kiện lên NATS. Hết 2 giây mà `edge-api` chưa thấy kết cục đã lưu thì trả `OUTCOME_UNKNOWN`. Client hỏi lại, không tự đoán lệnh đã khớp.
6. `edge-ws` nghe NATS để đẩy sổ lệnh, lệnh và số dư. Khi socket gửi token, `edge-ws` hỏi Redis cache phiên, trượt thì đọc replica. Lịch sử và snapshot đọc replica `postgres-ro`. Đọc realtime không tranh khóa với đường ghi.
7. `ingest` đứng ngoài vòng khớp, kéo lịch sử sang ClickHouse. Biểu đồ gọi `edge-api`, `edge-api` đọc ClickHouse.
8. Ảnh hồ sơ KYC nằm trên MinIO trong cụm, bucket `kyc-vn`. Đây là MinIO, không phải OCI Object Storage. Vùng chữ ký SigV4 là `vn`.

Ops đi đường riêng: `https://ops.unitoken.trade` vào `frontend-admin`, rồi `ops:8002`. Cổng 8002 không có Ingress riêng. NetworkPolicy chỉ cho pod `frontend-admin` vào cổng đó. Hai nhân sự đầu đã được `staff_bootstrap` trên sổ `vn`: Admin1 và Admin2. Lần sau hàm đó trả `STAFF_BOOTSTRAPPED` và không tạo thêm.

`strategy` đặt lệnh nội bộ qua `http://edge-api-door:9102/internal/strategy/commands`. Cửa 9102 không nằm trên Ingress khách.

```mermaid
sequenceDiagram
  actor Khach as Trình duyệt
  participant FE as frontend
  participant API as edge-api
  participant R as redis-0
  participant Pool as postgres-pool
  participant Seq as sequencer holder
  participant RW as postgres-rw
  participant NATS as nats
  participant WS as edge-ws

  Khach->>FE: GET unitoken.trade
  FE-->>Khach: HTML/JS
  Khach->>API: POST /api/trade + Bearer
  API->>R: GET sess:hash
  alt cache trượt
    API->>Pool: đọc phiên
  end
  API->>Seq: mTLS lệnh
  Seq->>RW: commit khớp + sổ cái
  Seq->>NATS: PUB market.* / account.*
  Seq-->>API: kết cục đã lưu
  API-->>Khach: JSON lệnh
  NATS-->>WS: sự kiện
  WS-->>Khach: sổ lệnh / số dư
```

### 7.1 Các thành phần nối với nhau

Pod gọi nhau bằng tên Service trong namespace `exchange-vn`. Trình duyệt chỉ thấy Cloudflare. Redis, NATS, Postgres, ClickHouse, MinIO, Vault không có Ingress.

```mermaid
flowchart LR
  FE["frontend"]
  API["edge-api"]
  WS["edge-ws"]
  Seq["sequencer"]
  Pool["postgres-pool"]
  RW["postgres-rw"]
  RO["postgres-ro"]
  Redis["redis-0"]
  NATS["nats"]
  CH["clickhouse"]
  MinIO["object-storage"]
  Vault["vault"]

  FE -.->|"trình duyệt gọi /api và /ws"| API
  API --> Pool
  API --> Redis
  API -->|"mTLS :9101"| Seq
  API --> CH
  API --> MinIO
  API --> Vault
  WS --> RO
  WS --> Redis
  WS --> NATS
  Seq --> RW
  Seq --> NATS
  Seq --> Vault
```

Bốn đường dữ liệu tách nhau:

| Đường | Đi qua | Giữ gì |
| --- | --- | --- |
| Sổ cái | Postgres primary | Lệnh, giao dịch, số dư, phiên, khóa API |
| Cache nóng | Redis | Bản sao phiên vài giây, bộ đếm hạn mức |
| Sự kiện sống | NATS | Khớp, hủy, đổi số dư vừa commit |
| Nến | ClickHouse | OHLCV cho biểu đồ |

Mất Redis hay NATS không mất sổ. Mất Postgres primary mới là mất đường ghi.

#### Redis làm gì

Redis trên cụm này có đúng hai việc: cache phiên, và hạn mức khóa API dùng chung giữa các pod `edge-api`. Khớp lệnh, số dư và đẩy WebSocket đi đường khác: Postgres, sequencer, NATS.

ConfigMap đặt `REDIS_URL=redis://redis-0.redis:6379`. Mọi client ghi và đọc `redis-0`. `redis-1` chạy `--replicaof redis-0.redis 6379`. Ổ Redis là `emptyDir`, `appendonly no`: restart pod là mất cache, process dựng lại từ Postgres.

NetworkPolicy chỉ cho `edge-api`, `edge-ws`, `ops`, `strategy` vào cổng 6379. Sequencer không nằm trong danh sách đó. Đường khớp lệnh không gọi Redis.

**Cache phiên.** Phiên nằm bảng `sessions` trên Postgres. Mỗi request mang `Authorization: Bearer …` thì process băm token rồi:

1. Tìm trong bộ nhớ process, hạn 5 giây.
2. Trượt thì `GET sess:<hash>` trên Redis.
3. Trượt tiếp thì một query Postgres. Các request cùng hash đang chờ dùng chung kết quả đó, không mỗi request một query.
4. Có tài khoản thì `SET sess:<hash>` JSON tài khoản, `EX 5`.

Đăng xuất xóa hàng Postgres rồi `DEL` khóa Redis. Đổi trạng thái tài khoản, bật close-only, hoặc ghi có nạp thì `forget_account_sessions` xóa cache các phiên của tài khoản đó. Request sau đọc lại Postgres.

`edge-api` đọc phiên trên primary qua pool. `edge-ws` xác thực token trên replica. Cả hai cùng nhìn một Redis, nên pod này vừa xác thực xong thì pod kia có thể trúng cache.

**Hạn mức khóa API.** Khách gọi bằng khóa API thì `edge-api` đếm trên Redis, cửa sổ 10 giây, khóa `rl:<key_id>:<loại>`. `INCR` lần đầu thì `PEXPIRE 10000`. Cùng `command_id` gửi lại thì khóa `rlcmd:<key_id>:<command_id>` cho qua, không tính thêm một lần. Nhiều pod `edge-api` cùng một bộ đếm, nên HPA thêm pod không nới hạn mức.

Redis chết: log `redis unavailable`, hạn mức siết về `RATE_SAFE_LIMIT=2` trong process, phiên đọc Postgres. Đặt lệnh vẫn chạy.

```mermaid
sequenceDiagram
  participant C as Trình duyệt
  participant API as edge-api
  participant R as redis-0
  participant PG as postgres-pool

  C->>API: REST kèm Bearer token
  API->>R: GET sess:hash
  alt cache trúng
    R-->>API: JSON tài khoản
  else cache trượt
    API->>PG: SELECT sessions + accounts
    PG-->>API: hàng phiên
    API->>R: SET sess:hash EX 5
  end
  API-->>C: JSON nghiệp vụ
```

Xem Redis đang sống:

```bash
kubectl -n exchange-vn exec redis-0 -- redis-cli ping
kubectl -n exchange-vn exec redis-0 -- redis-cli info replication
kubectl -n exchange-vn exec redis-1 -- redis-cli info replication
```

`redis-0` phải `role:master`. `redis-1` phải `role:slave` và `master_host:redis-0.redis`.

#### NATS làm gì

NATS là ống sự kiện sau commit. Sequencer ghi Postgres xong mới `PUB`. `edge-ws` `SUB market.>` và `account.>`, rồi đẩy đúng kênh xuống socket khách. `edge-api` và `surveillance` cũng nghe bus để giữ ảnh sổ trong process. `ingest` đọc giao dịch từ Postgres.

Subject công khai theo thị trường: `market.BTC_VND`. Subject riêng theo tài khoản: `account.<uuid>`. Số dư của tài khoản A không đi kênh của tài khoản B.

Ba pod NATS, JetStream bật, cluster cổng 6222. Job `nats-stream` tạo stream `EVENTS`, subject `market.>` và `account.>`, giữ 60 giây. Bus không phải nhật ký phục hồi. Phát lỗi thì ghi metric, không hoàn tác commit. Mất bus: khớp vẫn chạy, WebSocket báo lệch, khách lấy snapshot lại.

Sự kiện giá và số dư đi NATS. Redis giữ cache phiên và hạn mức.

```mermaid
sequenceDiagram
  participant Seq as sequencer
  participant RW as postgres-rw
  participant NATS as nats
  participant WS as edge-ws
  participant API as edge-api
  participant Surv as surveillance
  actor Khach as Trình duyệt

  Seq->>RW: commit lệnh / trade / số dư
  Seq->>NATS: PUB market.BTC_VND
  Seq->>NATS: PUB account.uuid
  NATS-->>WS: SUB market.> account.>
  NATS-->>API: ảnh sổ trong process
  NATS-->>Surv: giám sát ngoài vòng khớp
  WS-->>Khach: đẩy đúng kênh đã subscribe
```

#### Postgres: mỗi vai một cửa

| Process | Service | Việc |
| --- | --- | --- |
| `edge-api`, `strategy` | `postgres-pool` | Nhiều kết nối ngắn. `edge-api` bị từ chối nếu trỏ primary thẳng |
| `sequencer`, `ops`, `ingest`, `surveillance` | `postgres-rw` | Ghi sổ, migration, đọc primary |
| `edge-ws` | `postgres-ro` | Chỉ đọc replica. Không mở primary |
| `signer`, `custodyd`, `fiatd` | `postgres-rw` | Yêu cầu rút, ghi có nạp, đối soát |

PgBouncer đứng trước primary, chế độ transaction. Sequencer không đi pool vì một lệnh khớp cần transaction dài hơn và role `sequencer`.

```mermaid
flowchart LR
  API["edge-api"] --> Pool["postgres-pool"]
  Strat["strategy"] --> Pool
  Pool --> Primary["postgres-1 primary"]
  Seq["sequencer"] --> RW["postgres-rw"]
  Ops["ops"] --> RW
  In["ingest"] --> RW
  Surv["surveillance"] --> RW
  Sign["signer / custodyd / fiatd"] --> RW
  RW --> Primary
  Primary -->|"streaming"| Replica["postgres-2 replica"]
  WS["edge-ws"] --> RO["postgres-ro"]
  RO --> Replica
  Primary -->|"WAL"| MinIO["MinIO exchange-vn-backup"]
```

#### ClickHouse làm gì

`ingest` đọc giao dịch đã commit trên `postgres-rw`, chèn ClickHouse, rồi nhích `ingest_cursor`. Lỗi chèn không hoàn tác khớp. `edge-api` đọc nến cổng 8123 khi biểu đồ hỏi. Frontend không gọi ClickHouse. Số dư không đọc từ ClickHouse.

```mermaid
sequenceDiagram
  participant Seq as sequencer
  participant RW as postgres-rw
  participant In as ingest
  participant CH as clickhouse
  participant API as edge-api
  actor Khach as Trình duyệt

  Seq->>RW: commit trade
  In->>RW: đọc trade sau ingest_cursor
  In->>CH: chèn OHLCV
  In->>RW: nhích ingest_cursor
  Khach->>API: GET nến / POST /api/candles
  API->>CH: Query OHLCV :8123
  CH-->>API: các cây nến
  API-->>Khach: JSON nến
```

#### MinIO làm gì

`object-storage:9000` giữ hai bucket: `kyc-vn` cho ảnh hồ sơ, `exchange-vn-backup` cho WAL Postgres. `edge-api` và `ops` ghi/đọc ảnh KYC. Metadata hồ sơ vẫn ở Postgres. Cụm Postgres đẩy WAL sang bucket backup. Đây là MinIO trong cụm, không phải OCI Object Storage.

```mermaid
flowchart LR
  API["edge-api"] -->|"PUT/GET ảnh KYC"| MinIO["object-storage :9000"]
  Ops["ops"] -->|"đọc ảnh KYC"| MinIO
  PG["Postgres CNPG"] -->|"WAL 30 ngày"| MinIO
  MinIO --> KYC["bucket kyc-vn"]
  MinIO --> Bak["bucket exchange-vn-backup"]
```

#### Vault làm gì

Lúc khởi động, process đọc token trong Secret `backend-vault-token`, gọi `vault:8200`, lấy mật khẩu Postgres và khóa PII. `vault-token-renewer` là process duy nhất login Vault bằng ServiceAccount. Đường khớp lệnh không gọi Vault sau khi đã có mật khẩu DB.

```mermaid
sequenceDiagram
  participant Vault as vault
  participant Renewer as vault-token-renewer
  participant Sec as Secret backend-vault-token
  participant Pod as edge-api / sequencer / ops / ...
  participant PG as Postgres

  Vault->>Vault: unseal từ file trên PVC
  Renewer->>Vault: login Kubernetes SA backend
  Vault-->>Renewer: token TTL 1h
  Renewer->>Sec: ghi token
  Pod->>Sec: mount /vault/tokens
  Pod->>Vault: đọc mật khẩu DB, khóa PII
  Vault-->>Pod: secret
  Pod->>PG: kết nối
```

### 7.2 Sơ đồ từng luồng trên cụm này

Các sơ đồ dưới đây bám process đã tách trên prod. Stack local gộp nhiều bước vào một process `backend` vai `all`; sơ đồ local nằm ở [các luồng chính](02-luong-chinh.md).

#### Đăng nhập passkey

```mermaid
sequenceDiagram
  actor Khach as Trình duyệt
  participant FE as frontend
  participant API as edge-api
  participant Pool as postgres-pool

  Khach->>FE: GET unitoken.trade
  FE-->>Khach: HTML/JS
  Khach->>API: POST /api/passkey/login/options
  API->>Pool: đọc credential passkey
  API-->>Khach: challenge WebAuthn
  Khach->>Khach: ký bằng passkey trên máy
  Khach->>API: POST /api/passkey/login
  API->>API: xác minh assertion
  API->>Pool: ghi sessions
  API-->>Khach: token phiên
  Note over Khach,API: request sau gửi Authorization Bearer, edge-api hỏi Redis
```

Passkey gắn `PASSKEY_RP_ID=unitoken.trade`. Frontend không gọi Vault.

#### Đặt lệnh và khớp

```mermaid
sequenceDiagram
  actor Khach as Trình duyệt
  participant API as edge-api
  participant Seq as sequencer holder
  participant RW as postgres-rw
  participant Mem as sổ nhớ holder
  participant NATS as nats

  Khach->>API: POST /api/trade
  API->>API: phiên, hạn mức, cửa HTTP
  alt cửa từ chối
    API-->>Khach: lỗi, chưa sang sequencer
  else cửa cho qua
    API->>Seq: mTLS :9101
    Seq->>RW: commit received
    Seq->>Seq: lập khớp trên bản sao sổ nhớ
    alt từ chối nghiệp vụ
      Seq->>RW: ghi rejected
      Seq-->>API: lỗi
    else khớp được
      Seq->>RW: một transaction lệnh, trade, sổ cái, committed
      Seq->>Mem: sửa sổ nhớ sau commit
      Seq->>NATS: PUB sự kiện
      Seq-->>API: kết cục
    end
    API-->>Khach: JSON
  end
  Note over API: quá 2 giây chưa thấy kết cục thì OUTCOME_UNKNOWN
```

Standby không nhận lệnh. Service `sequencer` chỉ chọn pod Ready, tức holder.

#### Holder và standby

```mermaid
flowchart LR
  API["edge-api"] -->|"chỉ pod Ready"| Svc["Service sequencer :9101"]
  Svc --> Holder["pod holder<br/>/ready 200"]
  Standby["pod standby<br/>/ready 503"] -.->|"không vào Service"| Svc
  Holder --> Fence["sequencer_fence trên Postgres"]
  Standby --> Fence
  Holder --> RW["postgres-rw"]
```

Hai pod, hai node `trade`. Fence giữ đúng một holder được ghi sổ.

#### WebSocket

```mermaid
sequenceDiagram
  actor Khach as Trình duyệt
  participant WS as edge-ws
  participant R as redis-0
  participant RO as postgres-ro
  participant NATS as nats

  Khach->>WS: WSS /ws
  Khach->>WS: Auth token
  WS->>R: GET sess:hash
  alt cache trượt
    WS->>RO: đọc phiên trên replica
  end
  Khach->>WS: subscribe sổ lệnh / số dư / lệnh
  WS->>RO: snapshot ban đầu
  WS-->>Khach: ảnh chụp
  NATS-->>WS: sự kiện sau commit
  WS-->>Khach: cập nhật realtime
```

REST lấy ảnh chụp. WebSocket giữ UI sống. `edge-ws` không mở primary.

#### Nến biểu đồ

```mermaid
sequenceDiagram
  actor Khach as Trình duyệt
  participant FE as frontend
  participant API as edge-api
  participant CH as clickhouse
  participant WS as edge-ws

  Khach->>FE: mở chart
  FE->>API: POST /api/candles
  API->>CH: OHLCV
  CH-->>API: nến đã lưu
  API-->>FE: JSON
  FE-->>Khach: vẽ chart
  WS-->>FE: trade mới
  FE-->>Khach: cập nhật nến đang chạy
```

#### Cổng nhân sự

```mermaid
sequenceDiagram
  actor Staff as Trình duyệt nhân sự
  participant Admin as frontend-admin
  participant Ops as ops :8002
  participant RW as postgres-rw

  Staff->>Admin: GET ops.unitoken.trade
  Admin-->>Staff: UI
  Staff->>Admin: POST /ops/session cùng origin
  Admin->>Ops: chuyển /ops
  Ops->>RW: kiểm nhân sự, ghi phiên staff
  Ops-->>Admin: token staff
  Admin-->>Staff: phiên ops
  Staff->>Admin: GET /ops/kyc/queue, /ops/withdrawals
  Admin->>Ops: /ops/*
  Ops->>RW: hàng đợi vận hành
  Ops-->>Staff: JSON
```

Cổng 8002 không có Ingress. NetworkPolicy chỉ cho pod `frontend-admin` vào.

#### Bot lưới / DCA của khách

```mermaid
sequenceDiagram
  participant Strat as strategy
  participant Pool as postgres-pool
  participant Door as edge-api-door :9102
  participant API as edge-api
  participant Seq as sequencer

  Strat->>Pool: đọc bot đang chạy
  Strat->>Door: POST /internal/strategy/commands
  Door->>API: cùng process edge-api
  API->>Seq: mTLS đặt hoặc hủy
  Seq-->>API: kết cục
  API-->>Strat: kết quả
```

Cửa 9102 không nằm trên Ingress khách. Lệnh bot đi cùng sequencer với lệnh tay.

#### Rút coin

```mermaid
sequenceDiagram
  actor Khach as Trình duyệt
  participant API as edge-api
  participant Pool as postgres-pool
  actor Staff as Nhân sự
  participant Ops as ops
  participant RW as postgres-rw
  participant Signer as signer
  participant Coord as mpc-coordinator
  participant P as mpc-1..3
  participant CD as custodyd

  Khach->>API: POST /api/withdrawals
  API->>Pool: khóa số dư, tạo yêu cầu
  API-->>Khach: chờ duyệt
  Staff->>Ops: POST /ops/withdrawals/approve
  Ops->>RW: đủ hai người thì approved
  Signer->>RW: đọc hàng approved
  Signer->>Coord: nhờ ký
  Coord->>P: partial sign, cần 2 mảnh
  P-->>Coord: phần chữ ký
  Coord-->>Signer: chữ ký ngưỡng
  Signer->>RW: ghi thân đã ký
  CD->>RW: lấy thân đã ký
  CD->>CD: phát lên chain
```

Policy MPC trong ConfigMap đang tạm dừng thì coordinator trả lời health và từ chối ký.

#### Nạp coin

```mermaid
sequenceDiagram
  actor Khach as Trình duyệt
  participant API as edge-api
  participant Pool as postgres-pool
  participant CD as custodyd
  participant RW as postgres-rw
  participant Chain as chain RPC

  Khach->>API: POST /api/deposits/address
  API->>Pool: địa chỉ custody của tài khoản
  API-->>Khach: địa chỉ
  Khach->>Chain: chuyển coin
  CD->>Chain: đọc khối
  CD->>RW: đủ xác nhận thì ghi có, cộng số dư
```

`custodyd` không ký. Nó chỉ nhìn chain và ghi sổ.

#### Nạp / rút VND

```mermaid
sequenceDiagram
  actor Khach as Trình duyệt
  participant API as edge-api
  participant Pool as postgres-pool
  participant FD as fiatd
  participant RW as postgres-rw

  Khach->>API: GET /api/fiat/reference
  API->>Pool: mã tham chiếu của tài khoản
  API-->>Khach: mã chuyển khoản
  FD->>FD: đọc sao kê
  FD->>RW: khớp mã, ghi có VND
  Khach->>API: yêu cầu rút VND
  API->>Pool: khóa số dư VND
  Note over FD,RW: fiatd đối soát tiền đồng, không ký chain
```

`fiatd` chỉ chạy sổ `vn`. Trong mã hiện tại feed sao kê là `Scripted`.

#### KYC

```mermaid
sequenceDiagram
  actor Khach as Trình duyệt
  participant API as edge-api
  participant MinIO as object-storage
  participant Pool as postgres-pool
  actor Staff as Nhân sự
  participant Ops as ops
  participant RW as postgres-rw

  Khach->>API: POST /api/kyc/documents
  API->>MinIO: PUT bucket kyc-vn
  API->>Pool: metadata, không lưu byte trên Postgres
  Khach->>API: POST /api/kyc/applications
  API->>Pool: đơn in_review
  Staff->>Ops: GET /ops/kyc/queue
  Ops->>RW: hàng chờ
  Staff->>Ops: POST /ops/kyc/decide
  Ops->>MinIO: đọc ảnh khi duyệt
  Ops->>RW: approved hoặc từ chối
```

#### Khởi động cụm, thứ tự phụ thuộc

```mermaid
flowchart TD
  Vault["vault unseal"] --> Renewer["vault-token-renewer ghi Secret"]
  PG["postgres primary + replica"] --> Pool["postgres-pool"]
  MinIO["object-storage"] --> Buckets["Job object-buckets"]
  NATS["nats x3"] --> Stream["Job nats-stream"]
  Vault --> Init["Job init-exchange niêm sổ"]
  PG --> Init
  Renewer --> Seq["sequencer holder"]
  Pool --> API["edge-api"]
  Seq --> API
  API --> WS["edge-ws"]
  Renewer --> Sign["signer"]
  Coord["mpc-coordinator"] --> Sign
  P["mpc participant"] --> Coord
```

Job `init-exchange` đọc AppRole trên PVC Vault, không dùng Secret token ngắn hạn. `sequencer-promote` không nằm trong chuỗi này vì đang Suspended.

#### Redis primary và standby

```mermaid
flowchart LR
  API["edge-api"] --> R0["redis-0 master"]
  WS["edge-ws"] --> R0
  Ops["ops"] --> R0
  Strat["strategy"] --> R0
  R0 -->|"replicaof"| R1["redis-1 slave"]
```

Client chỉ trỏ `redis-0`. `redis-1` chưa phải đường đọc của ứng dụng.

## 8. Dữ liệu và bí mật

### 8.1 Ổ và bản sao

Tất cả PVC dưới đây bind StorageClass `exchange-data`.

| Thứ             | Số                   | Dung lượng                         | Ghi chú                                                                 |
| --------------- | -------------------- | ---------------------------------- | ----------------------------------------------------------------------- |
| Postgres        | 1 primary, 1 replica | 1 TiB mỗi instance                 | CloudNativePG 17. Database `exchange`. Archive 10 năm nằm cùng database |
| PgBouncer       | 2                    |                                    | Transaction pool. `edge-api` bắt buộc đi pool                           |
| Redis           | primary + standby    | `emptyDir`, không AOF              | Cache phiên và hạn mức. Mất pod thì dựng lại từ Postgres                |
| NATS            | 3                    | 50 GiB mỗi pod                     | JetStream, một pod một node `data`                                      |
| ClickHouse      | 1                    | 500 GiB                            | Nến và thống kê                                                         |
| MinIO           | 1                    | 1 TiB                              | Bucket `kyc-vn` và `exchange-vn-backup`                                 |
| Vault           | 1                    | 50 GiB file + 50 GiB token AppRole | Một process, tự unseal từ file trên ổ của nó                            |
| MPC coordinator | 1                    | 50 GiB                             |                                                                         |

Postgres có bốn Service, cùng cổng 5432, khác đích:

| Service         | Trỏ tới                 | Ai dùng                                                                  |
| --------------- | ----------------------- | ------------------------------------------------------------------------ |
| `postgres-rw`   | Primary                 | Sequencer, ops, ingest, surveillance. Process ghi sổ hoặc chạy migration |
| `postgres-ro`   | Replica                 | `edge-ws`. Đọc lịch sử, không ghi                                        |
| `postgres-r`    | Mọi instance            | CloudNativePG tạo sẵn. Ứng dụng sàn không lấy đây làm đường chính        |
| `postgres-pool` | PgBouncer trước primary | `edge-api`, `strategy`. Nhiều kết nối ngắn                               |

`edge-api` đi `postgres-rw` sẽ bị process từ chối với `POOL_FORBIDDEN`. Sequencer đi pool cũng bị từ chối. Mỗi vai có đúng một cửa Postgres.

Role Postgres `edge`, `sequencer`, `report`, `replica_reader` lấy mật khẩu từ Secret basic-auth. Owner `postgres` dùng mật khẩu trong Vault, cùng giá trị Secret `exchange-vn`. Role `report` bị thu hồi `CONNECT` lúc process khởi động. Báo cáo tháng dùng bản restore, không đọc primary đang chạy.

WAL Postgres đẩy về `s3://exchange-vn-backup/postgres` trên MinIO, giữ 30 ngày. WAL là nhật ký thay đổi của Postgres. Mất primary thì còn replica và bản WAL để dựng lại.

```mermaid
flowchart LR
  Primary["postgres-1 primary"] -->|"streaming replica"| Replica["postgres-2"]
  Primary -->|"barman WAL"| MinIO["s3://exchange-vn-backup/postgres"]
  Replica -->|"edge-ws đọc"| RO["postgres-ro"]
  Primary -->|"ghi sổ"| RW["postgres-rw"]
  Primary --> Pool["PgBouncer postgres-pool"]
```

### 8.2 Vault

Vault nghe HTTP `vault:8200`, file storage trên PVC. Pod tự init và tự unseal. Unseal key nằm trên chính ổ đó. Trước khi giữ tiền khách, unseal phải chuyển sang KMS. Hiện tại ai đọc được PVC Vault thì mở được Vault.

`vault-token-renewer` là process duy nhất đăng nhập Vault bằng ServiceAccount `backend`. Nó ghi token ngắn hạn vào Secret `backend-vault-token`. Các process còn lại mount Secret đó. Role Kubernetes `exchange-backend` gom policy `backend`, `signer`, `custodyd`, `fiatd`, `staff`, `init`, `migrate` vì các process đó dùng chung một token.

Job `init-exchange` là ngoại lệ. Nó ngồi cùng node với Vault, đọc file AppRole trên PVC `vault-tokens`, và đã niêm sổ `vn` với thị trường BTC/VND và BP/VND. Niêm sổ nghĩa là process `vn` chịu lắng nghe chỉ khi bảng `venues` đã có dòng đã niêm, đúng vùng.

Ảnh sàn và bản sao MinIO nằm trên OCIR `ap-singapore-1.ocir.io/axjvsfsg1srv`. Backend đang chạy tag `vn-demo3`. MPC, frontend, frontend-admin và bots dùng tag `vn`. MinIO và `mc` là `minio:demo` và `mc:demo`. Bảng nguồn từng pod nằm ở mục 6.1. Node kéo ảnh qua NAT, dùng quyền OCIR của cụm.

## 9. Cụm đang chạy, nhìn qua bastion

Ảnh chụp `kubectl get all` ngày 24/12/2026, sau khi tunnel 6444 đã mở. ReplicaSet cũ còn tên trong danh sách với `desired 0`. Bảng dưới chỉ ghi cái đang chạy.

### 9.1 Cách đọc `get all`

`kubectl get all` in nhiều khối. Mỗi khối một loại object.

| Khối                         | Cột cần nhìn                     | Ý                                                                                                            |
| ---------------------------- | -------------------------------- | ------------------------------------------------------------------------------------------------------------ |
| `pod/...`                    | `READY`, `STATUS`                | `1/1 Running` là container sẵn sàng. `0/1 Running` là pod sống nhưng probe chưa qua. `Completed` là Job xong |
| `service/...`                | `TYPE`, `CLUSTER-IP`, `PORT(S)`  | `ClusterIP` là nội bộ. `EXTERNAL-IP <none>` là đúng với Service sàn                                          |
| `deployment.apps/...`        | `READY` dạng `a/b`               | `a` pod sẵn sàng, `b` pod mong muốn                                                                          |
| `replicaset.apps/...`        | `DESIRED`                        | `0` là bản cũ sau lần rollout. Giữ lại để rollback, không phải pod đang phục vụ                              |
| `statefulset.apps/...`       | `READY`                          | Postgres do operator CNPG quản lý, hiện dưới dạng pod `postgres-1`, `postgres-2`                             |
| `horizontalpodautoscaler...` | `MINPODS`, `MAXPODS`, `REPLICAS` | Khoảng co giãn. `TARGETS <unknown>` nghĩa là HPA chưa đọc được metric, replica đứng ở min                    |
| `job.batch/...`              | `STATUS`, `COMPLETIONS`          | `Complete 1/1` là xong. `Suspended` là Job bị treo, chưa chạy                                                |

Lệnh xem thêm khi cần lần một pod:

```bash
kubectl -n exchange-vn get pods -o wide
kubectl -n exchange-vn describe pod <tên-pod>
kubectl -n exchange-vn logs <tên-pod> --tail=100
```

`get pods -o wide` thêm cột node. Dùng để kiểm tra sequencer nằm trên `trade`, Vault nằm trên `data`.

### 9.2 Node

14 node Ready: 6 `edge`, 2 `trade`, 3 `data`, 3 `custody`. Tất cả mang `exchange.vn/region=vn`. Tên node là IP nội bộ, ví dụ `10.20.27.235`.

### 9.3 Workload `exchange-vn`

| Tên                                          | Ready       | Ghi chú                        |
| -------------------------------------------- | ----------- | ------------------------------ |
| `frontend`                                   | 2/2         | HPA 2–16                       |
| `frontend-admin`                             | 2/2         | HPA 2–6                        |
| `edge-api`                                   | 2/2         | HPA 2–16                       |
| `edge-ws`                                    | 2/2         | HPA 2–20                       |
| `ops`                                        | 1/1         |                                |
| `strategy`                                   | 1/1         |                                |
| `edge-overprovisioning`                      | 1/1         | Giữ chỗ node edge              |
| `sequencer`                                  | 1/2         | Holder Ready, standby trả 503  |
| `ingest`                                     | 1/1         |                                |
| `surveillance`                               | 1/1         |                                |
| `postgres-1`                                 | 1/1         | Primary                        |
| `postgres-2`                                 | 1/1         | Replica                        |
| `postgres-pool`                              | 2/2         | PgBouncer                      |
| `redis`                                      | 2/2         | StatefulSet                    |
| `nats`                                       | 3/3         | StatefulSet                    |
| `clickhouse`                                 | 1/1         | StatefulSet                    |
| `object-storage`                             | 1/1         | MinIO                          |
| `vault`                                      | 1/1         | StatefulSet                    |
| `vault-token-renewer`                        | 1/1         |                                |
| `signer`                                     | 1/1         |                                |
| `mpc-coordinator`, `mpc-1`, `mpc-2`, `mpc-3` | 1/1 mỗi cái |                                |
| `custodyd`                                   | 1/1         |                                |
| `fiatd`                                      | 1/1         |                                |
| `backend`                                    | 0/0         | Vai `all` không chạy trên prod |
| `bots`                                       | 0/0         |                                |

Job `init-exchange`, `nats-stream`, `object-buckets` đã Complete. `sequencer-promote` vẫn Suspended.

### 9.4 Service và cổng

Service trong `exchange-vn` đều là ClusterIP. Namespace này không có Service LoadBalancer. Pod gọi nhau bằng tên Service, không bằng IP pod.

| Service                                                     | Cổng       | Ai gọi                                          |
| ----------------------------------------------------------- | ---------- | ----------------------------------------------- |
| `frontend`                                                  | 3000       | Ingress, host `unitoken.trade`                  |
| `frontend-admin`                                            | 3001       | Ingress, host `ops.unitoken.trade`              |
| `edge-api`                                                  | 8888       | Ingress, path `/api` và host `api.`             |
| `edge-ws`                                                   | 8888       | Ingress, path `/ws`                             |
| `edge-api-door`                                             | 9102       | `strategy`, `ops`                               |
| `ops`                                                       | 8002       | Chỉ `frontend-admin`                            |
| `sequencer`                                                 | 9101       | Chỉ `edge-api`, mTLS                            |
| `postgres-rw`, `postgres-ro`, `postgres-r`, `postgres-pool` | 5432       | Các process sàn, theo bảng mục 8                |
| `redis`                                                     | 6379       | `edge-api`, `edge-ws`, `ops`, `strategy`. Headless, client trỏ `redis-0.redis` |
| `nats`                                                      | 4222       | Sequencer phát. `edge-ws`, `edge-api`, `surveillance` nghe |
| `object-storage`                                            | 9000       | KYC và backup                                   |
| `clickhouse`                                                | 8123, 9000 | Ingest và đọc nến                               |
| `vault`                                                     | 8200       | Renewer và các process lấy secret lúc khởi động |
| `mpc-coordinator`                                           | 8090       | Signer                                          |
| `mpc-1`, `mpc-2`, `mpc-3`                                   | 8091       | Coordinator                                     |
| `backend`                                                   | 8888       | Có Service, không có pod vì replica 0           |

Namespace `ingress-nginx`: `ingress-nginx-controller` 3/3, Service LoadBalancer `129.221.159.71`, `cloudflared` 2/2.

## 10. Trạng thái trông như lỗi

Người mới mở `get all` thường dừng ở các dòng sau. Trên cụm này chúng đang đúng thiết kế.

| Thấy                                         | Thực tế                                                                 |
| -------------------------------------------- | ----------------------------------------------------------------------- |
| `kubectl get pod` ra `No resources found`    | Đang hỏi kubeconfig khác. Export `KUBECONFIG` của prod, mở tunnel 6444  |
| `sequencer` Deployment `1/2`                 | Standby cố ý chưa Ready. Service lệnh chỉ chọn holder                   |
| Pod sequencer `0/1 Running`                  | Cùng ý trên. Probe `/ready` trả 503 khi chưa giữ fence                  |
| `backend` `0/0`, `bots` `0/0`                | Prod tách vai. Process gộp và bot khách đang tắt                        |
| ReplicaSet `DESIRED 0`                       | Bản cũ sau rollout. Pod đang chạy thuộc ReplicaSet `DESIRED` khác 0     |
| HPA `TARGETS <unknown>`                      | Metric CPU chưa về. Replica đứng ở min, cụm vẫn phục vụ                 |
| Job `sequencer-promote` `Suspended`          | Đổi holder là việc có kế hoạch. Apply không tự promote                  |
| `edge-ws`, `ingest`, `strategy` từng restart | Pod đã Ready lại. Xem `RESTARTS` và `AGE` trước khi kết luận đang crash |
| Giá trên trang là `— VND`                    | Chưa có giao dịch. Sổ đã niêm, thị trường đã tạo                        |

Khi một pod `CrashLoopBackOff` hoặc `Pending` lâu, đó mới là lỗi cần lần. `Pending` thường là thiếu node đúng nhóm, thiếu toleration, hoặc PVC chưa bind. `CrashLoop` thì đọc `logs` và `describe`.

## 11. Việc ngày đầu của người mới

Làm lần lượt, không apply gì:

1. Mở tunnel theo mục 3.3. Xác nhận `kubectl config current-context` ra context `...oke-prod...`.
2. `kubectl get nodes -L pool,exchange.vn/region`. Đủ 14 node Ready, đủ 4 nhóm.
3. `kubectl -n exchange-vn get pods`. Đối chiếu bảng mục 9.3.
4. `kubectl -n ingress-nginx get pods`. Đủ 3 ingress và 2 cloudflared.
5. Mở `https://unitoken.trade` và `https://ops.unitoken.trade`. Trang lên thì đường khách thông.
6. Đọc mục 7.1 và 7.2 nếu cần lần Redis, NATS và từng luồng trên sơ đồ. Đọc tiếp [tiến trình](06-tien-trinh.md) nếu cần biết binary làm gì, [dữ liệu](05-du-lieu.md) nếu cần biết lệnh nằm bảng nào.

Chưa làm trên cụm này nếu chưa được giao: `oke-prod-down.sh`, xoá PVC, unsuspend `sequencer-promote`, scale `backend` lên, sửa Secret, đổi domain.

## 12. Cái cụm này chưa phải nơi giữ tiền

- HSM vẫn là harness trong process, chưa phải PKCS#11 tới thiết bị thật.
- Vault một process, unseal key nằm trên PVC của chính nó.
- Host mẫu `example.vn` vẫn còn trên Ingress bên cạnh host `unitoken.trade`. Đường khách đang dùng là host Cloudflare.
- `sequencer-promote` đang Suspended. Apply không tự đổi holder.

Gỡ cụm, giữ ổ: `OCI_PROD_CONFIRM=yes ./deploy/oci/oke-prod-down.sh`. Xoá cả ổ chỉ khi thêm `OCI_PROD_DELETE_VOLUMES=yes`.
