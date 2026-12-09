# Kiến trúc bảo mật Vault + KMS + HSM + MPC cho sàn CEX

**Phiên bản:** 1.1\
**Ngày:** 09/12/2026\
**Phạm vi:** Kiến trúc tham chiếu cho sàn giao dịch tài sản số tập trung
(Centralized Exchange -- CEX), ưu tiên sổ Việt Nam theo NQ 05/2025/NQ-CP

**Thay đổi 1.1:** Loại trừ Turnkey và các SaaS custody/wallet ngoài lãnh
thổ. Chốt mô hình MPC tự vận hành (self-hosted) trên hạ tầng tại Việt
Nam, kết hợp KMS/HSM nội địa khi cần. Lý do: phí theo ví/giao dịch của
SaaS và dữ liệu khóa/nhật ký ký nằm ngoài lãnh thổ, xung đột yêu cầu lưu
trữ tại Việt Nam.

------------------------------------------------------------------------

## 1. Mục tiêu và nguyên tắc thiết kế

Tài liệu đề xuất kiến trúc bảo mật phân lớp cho một sàn CEX, tập trung
vào quản lý bí mật, khóa mã hóa, khóa mật mã cấp cao và quy trình
custody. Mục tiêu là giảm phạm vi ảnh hưởng khi một thành phần bị xâm
phạm, kiểm soát quyền truy cập, hỗ trợ kiểm toán và duy trì khả năng
phục hồi, đồng thời đáp ứng lưu trú dữ liệu và kiểm soát chi phí vận
hành tại Việt Nam.

### 1.1 Mục tiêu

-   Tách biệt quản lý secrets, mã hóa dữ liệu, bảo vệ khóa mật mã và
    quản lý khóa ký tài sản số.
-   Không để ứng dụng nghiệp vụ trực tiếp nắm giữ các khóa gốc hoặc bí
    mật có quyền lực cao.
-   Áp dụng least privilege, separation of duties và kiểm soát hai người
    trở lên đối với thao tác nhạy cảm.
-   Có khả năng xoay vòng, thu hồi, kiểm toán và khôi phục theo quy
    trình được phê duyệt.
-   Hỗ trợ triển khai theo từng giai đoạn, không buộc phải triển khai
    toàn bộ nền tảng ngay từ MVP.
-   Giữ key share, metadata ví, nhật ký ký và dữ liệu liên quan custody
    của sổ Việt Nam trên hạ tầng trong lãnh thổ Việt Nam.
-   Tránh phụ thuộc SaaS custody có phí theo ví/giao dịch và không kiểm
    soát được nơi lưu dữ liệu.

### 1.2 Nguyên tắc

1.  **Không có một hệ thống nào nắm toàn bộ quyền kiểm soát:** Vault,
    KMS, HSM và MPC có ranh giới trách nhiệm riêng.
2.  **Không xuất khóa bí mật không cần thiết:** Ưu tiên thao tác ký hoặc
    mã hóa bên trong ranh giới bảo vệ.
3.  **Danh tính workload thay cho bí mật tĩnh:** Service xác thực bằng
    workload identity, không nhúng token dài hạn trong mã nguồn.
4.  **Tách quyền vận hành và quyền phê duyệt:** Người triển khai, người
    vận hành và người phê duyệt không nên là một vai trò duy nhất.
5.  **Mặc định từ chối:** Không có policy rõ ràng thì không cấp quyền.
6.  **Kiểm toán độc lập:** Audit log phải được chuyển tới hệ thống lưu
    trữ tập trung, chống sửa đổi và được giám sát.
7.  **Thiết kế theo mức độ rủi ro:** Không phải mọi dữ liệu hay mọi giao
    dịch đều cần cùng một mức kiểm soát.
8.  **Lưu trú và kiểm soát tại Việt Nam (sổ VN):** Key material, nhật ký
    ký, địa chỉ ví gắn danh tính và bản sao phục hồi liên quan custody
    không được để mặc định trên dịch vụ nước ngoài.
9.  **Chi phí dự đoán được:** Custody không tính phí theo số ví hoặc số
    lần ký của nhà cung cấp SaaS; chi phí chính là hạ tầng, HSM và nhân
    sự vận hành do sàn kiểm soát.

### 1.3 Quyết định loại trừ Turnkey và SaaS custody ngoài lãnh thổ

**Quyết định:** Sổ Việt Nam không dùng Turnkey (embedded wallet / key
management SaaS) và không dùng các custody/wallet SaaS tương tự đặt
ngoài lãnh thổ làm lớp giữ khóa hoặc ký giao dịch.

**Lý do loại trừ**

  -----------------------------------------------------------------------
  Tiêu chí              Turnkey / SaaS        Yêu cầu sổ Việt Nam
                        offshore              
  --------------------- --------------------- ---------------------------
  Nơi lưu dữ liệu       Key share, metadata   Lịch sử giao dịch, địa chỉ
                        ví, nhật ký vận hành  ví gắn danh tính, thiết bị
                        thường nằm trên cloud /IP và hồ sơ liên quan phải
                        của nhà cung cấp ngoài lưu trữ tại Việt Nam ít nhất
                        Việt Nam              10 năm (NQ 05, Điều 15
                                              khoản 2 điểm l); hạ tầng
                                              phải kiểm soát và kiểm
                                              tra được trong lãnh thổ

  Chi phí               Phí theo tổ chức, số  Chi phí hạ tầng và vận hành
                        ví hoặc khối lượng ký do sàn dự toán; không phụ
                                              thuộc đơn giá SaaS theo
                                              tăng trưởng số ví

  Trách nhiệm pháp lý   Bên thứ ba không gỡ   Sàn phải giải trình, xuất
                        trách nhiệm của sàn;  dữ liệu và kiểm soát khôi
                        nhưng thực tế khó     phục mà không phụ thuộc
                        xuất/kiểm tra khi dữ  API nước ngoài
                        liệu nằm ngoài lãnh   
                        thổ                   

  Kiểm soát khóa        Phụ thuộc mô hình và  Ưu tiên self-hosted MPC:
                        region của vendor     mọi participant và storage
                                              trong lãnh thổ VN
  -----------------------------------------------------------------------

**Phương án thay thế đã chốt cho kiến trúc này**

1.  **Custody của sàn (ví nóng / ấm / lạnh):** MPC tự vận hành trên cụm
    node đặt tại Việt Nam (data center hoặc cloud nội địa được phê
    duyệt). Có thể bảo vệ share hoặc môi trường node bằng HSM on-prem /
    HSM đặt tại VN. Không gửi yêu cầu ký sang Turnkey hay custody SaaS
    ngoài lãnh thổ.
2.  **Khóa phía khách (thay Turnkey embedded wallet):** Không nhúng ví
    SaaS nước ngoài. Đăng nhập và chứng minh sở hữu dùng WebAuthn /
    passkey hoặc khóa do thiết bị khách giữ, cộng phiên máy chủ do sàn
    cấp. Sàn không giữ seed khách; khôi phục tài khoản theo quy trình
    KYC đã phê duyệt, không qua vendor ngoài lãnh thổ.
3.  **Secrets và mã hóa dữ liệu ứng dụng:** Vẫn dùng Vault + KMS (+ HSM
    khi cần), triển khai trên hạ tầng sổ Việt Nam.
4.  **Sổ pháp nhân nước ngoài (nếu có sau này):** Có thể đánh giá lại
    SaaS theo giấy phép sở tại; quyết định đó không được nới luật hay
    chia sẻ key domain với sổ Việt Nam.

------------------------------------------------------------------------

## 2. Phân định vai trò của bốn thành phần

  -----------------------------------------------------------------------
  Thành phần        Vai trò chính     Dữ liệu/đối tượng Không nên dùng để
                                      quản lý           
  ----------------- ----------------- ----------------- -----------------
  HashiCorp Vault   Secrets           DB credentials,   Làm ledger, lưu
                    management, cấp   API secrets,      hồ sơ người dùng,
                    credentials động, service           hoặc thay thế
                    policy, PKI, một  credentials,      custody platform
                    số dịch vụ mật mã certificate, key  
                                      reference         

  KMS               Quản lý vòng đời  KEK, key          Quản lý phiên
                    khóa mã hóa,      metadata, key     đăng nhập hoặc
                    policy sử dụng    aliases,          lưu private key
                    khóa, rotation và encryption        ví dưới dạng ứng
                    audit             context           dụng có thể đọc

  HSM               Ranh giới phần    Khóa không xuất   Thay thế toàn bộ
                    cứng bảo vệ khóa  được, thao tác    IAM, secrets
                    và thực thi thao  ký/mã hóa/giải mã management hoặc
                    tác mật mã        được cho phép     MPC

  MPC               Phân tán quyền    Key shares, trạng Mã hóa database
                    kiểm soát khóa ký thái giao thức,   chung hoặc quản
                    giữa nhiều        policy ký và bằng lý mọi loại
                    bên/đơn vị giữ    chứng phê duyệt   secret của hệ
                    share                               thống
  -----------------------------------------------------------------------

### 2.1 Quan hệ giữa các lớp

-   Vault quản lý quyền truy cập tới secrets và có thể giữ tham chiếu
    hoặc thông tin tích hợp tới KMS/HSM.
-   KMS quản lý khóa mã hóa dữ liệu. Tùy sản phẩm, khóa gốc có thể được
    bảo vệ bởi HSM.
-   HSM cung cấp ranh giới phần cứng và dịch vụ mật mã cho các khóa được
    cấu hình phù hợp.
-   MPC tạo cơ chế phân tán quyền kiểm soát khóa ký; với sổ Việt Nam các
    participant chạy self-hosted trong lãnh thổ và có thể dùng HSM tại
    VN để bảo vệ share hoặc môi trường thực thi.
-   MPC và HSM không mặc nhiên thay thế nhau. Có thể sử dụng một trong
    hai hoặc kết hợp, tùy blockchain, yêu cầu vận hành, mô hình custody
    và đánh giá rủi ro. SaaS custody ngoài lãnh thổ (kể cả Turnkey)
    không thuộc phương án sổ VN.

**Lưu ý:** Cách tích hợp cụ thể phụ thuộc engine KMS/HSM/MPC được chọn,
thuật toán, blockchain, chuẩn chứng nhận và mô hình triển khai onshore.
Không giả định mọi sản phẩm hỗ trợ cùng một giao thức hoặc có thể ghép
nối trực tiếp.

------------------------------------------------------------------------

## 3. Kiến trúc tổng thể tham chiếu

``` mermaid
flowchart TB
    subgraph APP["Lớp ứng dụng CEX"]
      IAM["IAM / Authentication"]
      TRD["Trading Services"]
      WAL["Wallet Orchestrator"]
      WDR["Withdrawal Service"]
      ADM["Admin & Operations"]
    end

    subgraph CONTROL["Lớp kiểm soát và chính sách"]
      IDP["Workload Identity / IdP"]
      POL["Policy & Approval Engine"]
      RISK["Risk / Transaction Rules"]
      AUD["Audit Pipeline"]
    end

    subgraph SECRETS["Secrets Management"]
      VAULT["Vault"]
    end

    subgraph CRYPTO["Cryptographic Services"]
      KMS["KMS"]
      HSM["HSM boundary"]
    end

    subgraph CUSTODY["Custody / Signing (self-hosted, VN)"]
      MPC["Self-hosted MPC signing cluster"]
      SHARES["MPC participants / shares in VN"]
    end

    subgraph DATA["Dữ liệu và quan sát"]
      DB["PostgreSQL / Ledger"]
      LOG["Immutable Audit Storage / SIEM"]
      MON["Monitoring / Alerting"]
    end

    APP --> IDP
    IDP --> VAULT
    APP --> POL
    WDR --> RISK
    WAL --> POL
    POL --> MPC
    VAULT --> KMS
    KMS --> HSM
    MPC --> SHARES
    APP --> DB
    VAULT --> AUD
    KMS --> AUD
    HSM --> AUD
    MPC --> AUD
    AUD --> LOG
    LOG --> MON
```

### 3.1 Các trust boundary

1.  **Application boundary:** Chứa ứng dụng nghiệp vụ; không được lưu
    khóa gốc hoặc secrets dài hạn trong image/container.
2.  **Secrets boundary:** Vault xác thực workload, áp dụng policy và cấp
    secrets đúng phạm vi.
3.  **Cryptographic boundary:** KMS/HSM thực hiện các thao tác mật mã
    theo policy.
4.  **Custody boundary:** Cụm MPC tự vận hành tại Việt Nam kiểm soát
    quy trình ký, độc lập với API nghiệp vụ thông thường; không ủy quyền
    ký cho Turnkey hoặc SaaS ngoài lãnh thổ.
5.  **Audit boundary:** Log được chuyển ra vùng lưu trữ và giám sát
    riêng, hạn chế quyền sửa/xóa.

------------------------------------------------------------------------

## 4. Thiết kế Vault -- Secrets Management

### 4.1 Phạm vi quản lý

Vault phù hợp để quản lý:

-   Credentials truy cập PostgreSQL, Redis, Kafka và các hệ thống hạ
    tầng.
-   API credentials của nhà cung cấp bên ngoài.
-   OAuth client secrets, SMTP credentials và webhook signing secrets.
-   Chứng thư nội bộ và khóa riêng của certificate theo mô hình PKI phù
    hợp.
-   Thông tin kết nối và policy truy cập tới dịch vụ mật mã.
-   Secrets ngắn hạn do hệ thống cấp động, nếu backend tương ứng hỗ trợ.

Vault không nên là nơi lưu dữ liệu nghiệp vụ như hồ sơ người dùng, số
dư, lịch sử lệnh hoặc ledger.

### 4.2 Cấu trúc logical path gợi ý

``` text
kv/
  cex/
    iam/
      oauth/
      smtp/
      notification/
    trading/
      market-data-provider/
      external-connectors/
    wallet/
      rpc-provider/
      node-access/
    infrastructure/
      observability/
      messaging/

database/
  roles/
    iam-readwrite/
    trading-readonly/
    wallet-readonly/

pki/
  internal-services/

transit/
  pii-field-encryption/
  application-data-encryption/
```

Đây là cấu trúc tham khảo. Tên mount, path và engine phải được chuẩn hóa
theo môi trường triển khai; không đặt secrets thật trong tài liệu hoặc
repository.

### 4.3 Authentication và authorization

-   Ưu tiên Kubernetes Auth, cloud workload identity hoặc phương thức
    workload identity tương đương.
-   Mỗi service có identity và policy riêng.
-   Không dùng chung một Vault token cho nhiều microservice.
-   Token có TTL ngắn, giới hạn audience và quyền; tự động thu hồi khi
    workload kết thúc nếu nền tảng hỗ trợ.
-   Root token chỉ dành cho bootstrap/khôi phục theo quy trình ngoại lệ;
    không dùng trong ứng dụng.
-   Phân tách quyền quản trị Vault, quyền đọc secrets và quyền thay đổi
    policy.

### 4.4 Dynamic secrets

Với database được hỗ trợ, Vault có thể cấp username/password riêng, có
TTL và tự thu hồi. Ứng dụng cần xử lý:

-   Làm mới credentials trước khi hết hạn.
-   Kết nối lại pool an toàn khi credentials thay đổi.
-   Xử lý tình huống Vault tạm thời không truy cập được.
-   Không ghi credentials vào log, trace, exception hoặc telemetry.

Không phải mọi backend đều hỗ trợ dynamic credentials; cần xác nhận theo
phiên bản và plugin thực tế.

### 4.5 HA và vận hành

-   Triển khai HA theo hướng dẫn chính thức của phiên bản Vault và
    storage backend được chọn.
-   Phân vùng mạng riêng; chỉ các workload được phép mới truy cập
    endpoint.
-   Bảo vệ quy trình unseal/recovery và lưu trữ recovery material theo
    chính sách độc lập.
-   Sao lưu, kiểm tra khôi phục định kỳ và kiểm soát thay đổi cấu hình.
-   Audit device phải được bật và giám sát. Nếu audit sink lỗi, áp dụng
    chính sách fail-closed/fail-open có đánh giá rủi ro rõ ràng; thao
    tác nhạy cảm không nên âm thầm tiếp tục khi không thể ghi nhận kiểm
    toán.

------------------------------------------------------------------------

## 5. Thiết kế KMS -- Key Management Service

### 5.1 Mục tiêu

KMS quản lý vòng đời khóa dùng để mã hóa dữ liệu ứng dụng, bảo vệ DEK và
kiểm soát các thao tác mã hóa/giải mã theo policy.

### 5.2 Mô hình envelope encryption

-   **DEK (Data Encryption Key):** Khóa dữ liệu dùng mã hóa một đối
    tượng hoặc một nhóm dữ liệu phù hợp.
-   **KEK (Key Encryption Key):** Khóa cấp cao dùng bọc/mã hóa DEK.
-   Dữ liệu mã hóa và encrypted DEK có thể lưu trong database/object
    storage.
-   KEK được quản lý trong KMS hoặc được bảo vệ bởi HSM theo khả năng
    sản phẩm.
-   Ứng dụng chỉ nhận quyền sử dụng thao tác cần thiết; không mặc nhiên
    được export KEK.

``` mermaid
flowchart TD
  APP["Application"] --> REQ["Request data encryption"]
  REQ --> DEK["Generate / obtain DEK"]
  DEK --> ENC["Encrypt data locally or via approved crypto service"]
  DEK --> WRAP["KMS wraps DEK using KEK"]
  ENC --> STORE["Store ciphertext"]
  WRAP --> STORE2["Store wrapped DEK + key version"]
  STORE --> DB["Database / Object Storage"]
  STORE2 --> DB
```

### 5.3 Key taxonomy

  -----------------------------------------------------------------------
  Loại khóa               Mục đích                Chính sách gợi ý
  ----------------------- ----------------------- -----------------------
  KEK                     Bọc DEK                 Không export nếu có
                                                  thể; kiểm soát truy cập
                                                  nghiêm ngặt

  DEK                     Mã hóa dữ liệu          Tách theo ứng
                                                  dụng/tenant/data domain
                                                  khi phù hợp

  PII encryption key      Mã hóa trường dữ liệu   Phân quyền theo service
                          nhạy cảm                và mục đích

  Backup encryption key   Mã hóa backup           Tách quyền và miền khôi
                                                  phục

  Signing key cho ứng     Ký dữ liệu/token không  Dùng cơ chế chuyên
  dụng                    liên quan custody       biệt, rotation và key
                                                  versioning
  -----------------------------------------------------------------------

Không dùng cùng một khóa cho nhiều mục đích mật mã. Không dùng khóa ký
token IAM làm khóa mã hóa dữ liệu hoặc khóa ký giao dịch blockchain.

### 5.4 Rotation và versioning

-   Tạo phiên bản khóa mới theo chính sách.
-   Dữ liệu mới dùng phiên bản mới.
-   Dữ liệu cũ được giải mã bằng phiên bản cũ và mã hóa lại theo kế
    hoạch khi cần.
-   Duy trì metadata xác định key ID/version cho mỗi ciphertext.
-   Chỉ hủy phiên bản cũ sau khi xác nhận không còn dữ liệu phụ thuộc,
    backup cần khôi phục hoặc quy trình pháp lý/kiểm toán yêu cầu.
-   Thử nghiệm rotation và rollback trong môi trường không production
    trước.

### 5.5 KMS và HSM

Có thể có các mô hình:

1.  Cloud KMS với khóa được bảo vệ bởi HSM của nhà cung cấp.
2.  KMS on-premise tích hợp HSM.
3.  Hybrid KMS, với policy và audit thống nhất nhưng vùng khóa khác
    nhau.

Đánh giá theo yêu cầu lưu trú tại Việt Nam, quyền kiểm soát, SLA, chứng
nhận, khả năng khôi phục, độ trễ và chi phí. Với sổ VN, không chọn KMS/
HSM cloud đặt vùng ngoài lãnh thổ làm nơi giữ KEK hoặc material ký.

------------------------------------------------------------------------

## 6. Thiết kế HSM -- Hardware Security Module

### 6.1 Vai trò

HSM là ranh giới phần cứng chuyên dụng để bảo vệ khóa và thực thi các
phép toán mật mã được phép. HSM phù hợp với các khóa có mức độ quan
trọng cao, chẳng hạn khóa ký hạ tầng, khóa CA nội bộ hoặc khóa gốc của
hệ thống mã hóa, tùy mô hình.

### 6.2 Các yêu cầu kiến trúc

-   Đánh giá chứng nhận và mức bảo đảm phù hợp với yêu cầu pháp lý, kiểm
    toán và threat model.
-   Phân tách partition/tenant/role theo hệ thống.
-   Quản lý backup/replication theo hướng dẫn nhà cung cấp.
-   Quản lý quorum và dual control đối với thao tác quản trị nhạy cảm.
-   Tách môi trường production, staging và development.
-   Ghi nhận audit event và đồng bộ thời gian.
-   Kiểm tra HA, failover và phục hồi trước khi đưa vào production.

### 6.3 Tích hợp

Ứng dụng không nên kết nối trực tiếp tới HSM bằng quyền quản trị. Luồng
phổ biến là:

``` text
Application
   |
   | authenticated request
   v
KMS / Crypto Service
   |
   | approved operation
   v
HSM interface / provider
   |
   v
Protected cryptographic operation
```

Giao thức và adapter phụ thuộc nhà cung cấp, ví dụ PKCS#11 hoặc API
riêng. Cần kiểm tra hỗ trợ thuật toán, key attributes, HA behavior và
giới hạn throughput.

### 6.4 HSM không đồng nghĩa với MPC

HSM có thể bảo vệ một khóa trong phần cứng; MPC phân tán quyền kiểm soát
một khóa logic qua nhiều participant. HSM có thể là một lớp bảo vệ cho
môi trường hoặc share của MPC, nhưng không phải mọi kiến trúc MPC đều
yêu cầu HSM và không phải HSM nào cũng hỗ trợ trực tiếp một giao thức
MPC cụ thể.

------------------------------------------------------------------------

## 7. Thiết kế MPC -- Custody và transaction signing

### 7.1 Mục tiêu

MPC được dùng để giảm rủi ro tập trung quyền kiểm soát khóa ký tài sản
số. Thay vì một thành phần đơn lẻ nắm toàn bộ private key, hệ thống sử
dụng nhiều participant nắm các key share và phối hợp theo giao thức mật
mã để tạo chữ ký.

Với sổ Việt Nam, MPC phải **tự vận hành (self-hosted)** trên hạ tầng do
sàn kiểm soát trong lãnh thổ. Không dùng Turnkey hay custody SaaS ngoài
nước làm nơi giữ share, điều phối ký, hoặc lưu nhật ký ký mặc định.

Tài liệu này mô tả kiến trúc quản trị và tích hợp ở mức hệ thống. Việc
chọn thư viện/giao thức threshold (ví dụ ECDSA/EdDSA t-of-n), tham số
mật mã, triển khai key generation/signing và xử lý share phải được thẩm
định độc lập trước production.

### 7.2 Mô hình triển khai đã chốt (thay Turnkey)

``` text
[Withdrawal / Wallet Orchestrator]  -- trong VPC/DC Việt Nam
              |
              v
[Policy + Risk + Approval]          -- không gọi API custody nước ngoài
              |
              v
[MPC Coordinator / Signing API]     -- self-hosted, private network
       |            |            |
       v            v            v
   Node-0        Node-1        Node-2     -- mỗi node một vùng tin cậy
   (share)       (share)       (share)       tách biệt trong lãnh thổ VN
       \            |            /
        \___________|___________/
                    |
                    v
            Chữ ký giao dịch (không tái tạo full private key)
```

Yêu cầu bắt buộc:

-   Mọi MPC node, storage của share (đã mã hóa), coordinator và audit
    trail ký nằm trong lãnh thổ Việt Nam.
-   Ngưỡng t-of-n với `t ≥ ⌊n/2⌋ + 1` (ví dụ 2-of-3); không một node nào
    ký được một mình.
-   Node không expose cổng công cộng; chỉ nhận yêu cầu từ Wallet
    Orchestrator qua mạng riêng và workload identity.
-   Có thể gắn HSM để bảo vệ material cục bộ của node hoặc khóa bọc
    share; HSM cũng phải đặt/kiểm soát được tại Việt Nam.
-   Chi phí vận hành là máy chủ, HSM, mạng và nhân sự -- không có dòng
    phí SaaS theo số ví khách hoặc số lần ký.

Khuyến nghị kỹ thuật tham khảo (không khóa vendor): engine MPC
open-source self-hostable dựa trên threshold signature đã được cộng đồng
thẩm định (ví dụ họ thư viện kiểu tss-lib), hoặc nền tảng custody
self-hosted tương đương miễn là toàn bộ participant chạy onshore. Pháp
chế và Security chốt sản phẩm cụ thể sau đánh giá chứng nhận, SLA nội bộ
và khả năng kiểm tra tại chỗ.

### 7.3 Thành phần

-   **Wallet Orchestrator:** Nhận yêu cầu nghiệp vụ và điều phối quy
    trình custody.
-   **Policy Engine:** Đánh giá quyền, hạn mức, trạng thái tài khoản và
    điều kiện phê duyệt.
-   **Transaction Risk Engine:** Kiểm tra rủi ro giao dịch theo chính
    sách.
-   **Approval Workflow:** Áp dụng maker-checker hoặc nhiều cấp phê
    duyệt.
-   **Self-hosted MPC cluster:** Các participant do sàn vận hành; thực
    hiện DKG và ký theo giao thức đã chọn.
-   **Audit Service:** Ghi nhận yêu cầu, quyết định policy, phê duyệt và
    kết quả; lưu tại Việt Nam.
-   **Blockchain Adapter:** Theo dõi trạng thái giao dịch sau khi phát
    hành.
-   **Client Auth (thay Turnkey embedded):** WebAuthn/passkey hoặc khóa
    thiết bị khách + phiên máy chủ; không đồng nhất với khóa custody của
    sàn.

### 7.4 Luồng rút tiền ở mức nghiệp vụ

``` mermaid
sequenceDiagram
  participant U as User
  participant W as Withdrawal Service
  participant R as Risk & Policy Engine
  participant A as Approval Workflow
  participant O as Wallet Orchestrator
  participant M as Self-hosted MPC VN
  participant B as Blockchain Adapter
  participant L as Audit Log VN

  U->>W: Submit withdrawal request
  W->>R: Validate account, destination, limits
  R->>L: Record risk decision
  R-->>W: Allow / Hold / Reject
  W->>A: Request approval if required
  A->>L: Record approver decisions
  A-->>O: Approved request
  O->>M: Submit authorized signing request
  Note over M: Nodes t-of-n trong lãnh thổ VN; không gọi Turnkey
  M->>L: Record signing request/result metadata
  M-->>O: Signed transaction or failure
  O->>B: Submit transaction
  B-->>W: Transaction status
  W->>L: Record final status
```

### 7.5 Các kiểm soát bắt buộc

-   Ràng buộc chữ ký với một transaction đã được policy engine xác thực.
-   Kiểm tra chain, asset, destination, amount, fee và nonce theo logic
    của blockchain adapter.
-   Có hạn mức theo tài khoản, tài sản, địa chỉ, thời gian và mức rủi
    ro.
-   Maker-checker hoặc phê duyệt nhiều bên cho các trường hợp vượt
    ngưỡng.
-   Chặn phát lại yêu cầu và xử lý idempotency.
-   Tách quyền thay đổi whitelist, hạn mức, policy và quyền yêu cầu ký.
-   Có quy trình pause/stop toàn bộ hoạt động rút tiền khi phát hiện sự
    cố.
-   Không cho phép ứng dụng web hoặc client người dùng gọi trực tiếp
    dịch vụ MPC.
-   Không đưa key share, dữ liệu nhạy cảm của giao thức hoặc thông tin
    xác thực MPC vào log.
-   Không chuyển key share, yêu cầu ký, hoặc audit ký sang Turnkey /
    custody SaaS ngoài lãnh thổ.
-   Không phụ thuộc API nước ngoài để hoàn tất rút tiền thường xuyên của
    sổ Việt Nam.

Các điều kiện và ngưỡng cụ thể phải được xác định trong risk assessment,
chính sách vận hành và yêu cầu pháp lý; không dùng một bộ ngưỡng chung
cho mọi CEX.

### 7.6 Khóa phía khách -- thay Turnkey embedded wallet

Turnkey embedded wallet trước đây dùng để giữ khóa ký phiên/lệnh phía
khách. Với yêu cầu lưu trú và kiểm soát chi phí, sổ Việt Nam thay bằng:

  -----------------------------------------------------------------------
  Hạng mục              Cách làm mới              Không làm
  --------------------- ------------------------- -----------------------
  Yếu tố giữ khóa khách WebAuthn / passkey hoặc   Nhúng Turnkey iframe /
                        khóa trên thiết bị khách  API key management ngoài
                                                  lãnh thổ

  Phiên giao dịch       Máy chủ sàn cấp session   Coi địa chỉ ví SaaS ngoài
                        sau xác thực; gắn KYC     nước là danh tính duy
                                                  nhất

  Chữ ký lệnh (nếu cần) Thông điệp do khóa thiết  Gửi payload sang vendor
                        bị hoặc khóa do sàn cấp   ngoài lãnh thổ để ký hộ
                        trong mô hình đã phê      
                        duyệt                     

  Khôi phục             Quy trình KYC + cấp lại   Xuất seed từ Turnkey
                        yếu tố xác thực           hoặc phụ thuộc hỗ trợ
                                                  vendor ngoài nước

  Dữ liệu lưu tại VN    Hồ sơ đăng nhập, thiết    Đồng bộ identity wallet
                        bị/IP, liên kết địa chỉ   sang cloud Turnkey
                        ví (nếu có)               
  -----------------------------------------------------------------------

Sàn không giữ bản sao seed của khách để “hỗ trợ đăng nhập”. Mất yếu tố
xác thực trên thiết bị là việc khôi phục tài khoản theo KYC, không phải
xuất private key từ dịch vụ nước ngoài.

------------------------------------------------------------------------

## 8. Phân loại khóa và dữ liệu

  -----------------------------------------------------------------------
  Đối tượng         Hệ thống sở hữu   Nơi lưu/ranh giới Ghi chú
                    chính                               
  ----------------- ----------------- ----------------- -----------------
  DB password động  Vault             Vault backend /   Cấp theo workload
                                      database lease    

  OAuth client      Vault             Secrets engine    Không commit vào
  secret                                                source

  JWT signing key   KMS/HSM hoặc      Theo thiết kế IAM Không dùng chung
                    signing service                     với custody

  DEK               Application       Được bảo vệ bằng  Có key version
                    crypto service    KEK               

  KEK               KMS               Có thể được HSM   Không export tùy
                                      bảo vệ            tiện

  CA private key    PKI/HSM           HSM nếu yêu cầu   Tách CA root và
                                                        issuing CA

  Blockchain        Self-hosted MPC   MPC participants  Không đặt trong
  signing key logic                   tại VN            DB ứng dụng; không
                                                        dùng Turnkey

  MPC key shares    Self-hosted MPC   Node/storage trong Theo engine đã
                                      lãnh thổ VN        thẩm định; có thể
                                                         bọc bằng HSM VN

  User password     IAM               Chỉ lưu password  Argon2id hoặc
                                      hash              thuật toán phù
                                                        hợp

  TOTP seed         IAM               Mã hóa bằng cơ    Không lưu
                                      chế quản lý khóa  plaintext

  Recovery code     IAM               Hash trong        Chỉ hiển thị lúc
                                      database          tạo
  -----------------------------------------------------------------------

------------------------------------------------------------------------

## 9. Tích hợp với các dịch vụ CEX

### 9.1 IAM / Authentication

-   Vault cấp credentials kết nối database, cache và dịch vụ thông báo.
-   KMS hoặc crypto service bảo vệ dữ liệu PII và TOTP seed.
-   Khóa ký token được quản lý tách biệt, có key ID và rotation.
-   IAM không có quyền truy cập khóa ký giao dịch blockchain.
-   Audit sự kiện login, MFA reset, device enrollment và session
    revocation.

### 9.2 Trading

-   Trading service chỉ có quyền secrets cần cho market data, message
    broker và database.
-   Không có quyền đọc secrets của Wallet hoặc MPC.
-   Không có quyền yêu cầu ký giao dịch tài sản.
-   Các thao tác điều chỉnh số dư phải đi qua ledger và quy trình kiểm
    soát riêng.

### 9.3 Wallet

-   Wallet Orchestrator dùng workload identity để xác thực với Vault và
    các dịch vụ nội bộ.
-   Wallet không lưu private key ký giao dịch trong PostgreSQL, Redis,
    file cấu hình hoặc container image.
-   Wallet gửi yêu cầu ký tới cụm MPC self-hosted sau khi policy và
    approval hoàn tất; không gọi Turnkey.
-   MPC cluster không tin cậy mù quáng dữ liệu từ Wallet; cần xác thực
    và kiểm tra policy độc lập.
-   Frontend khách không nhúng SDK/ví Turnkey; xác thực khách theo mục
    7.6.

### 9.4 Admin / Operations

-   Quản trị viên sử dụng MFA mạnh và tài khoản định danh riêng.
-   Tách quyền cấu hình policy khỏi quyền phê duyệt giao dịch.
-   Thao tác nhạy cảm yêu cầu ticket/change record và phê duyệt.
-   Truy cập khẩn cấp (break-glass) phải có thời hạn, cảnh báo và hậu
    kiểm.

------------------------------------------------------------------------

## 10. Ma trận phân quyền tham chiếu

  -----------------------------------------------------------------------------------
  Vai trò               Vault      KMS key              HSM   MPC policy  MPC signing
                      secrets        usage   administration              
  -------------- ------------ ------------ ---------------- ------------ ------------
  IAM service         Chỉ IAM Chỉ khóa IAM            Không        Không        Không
                                  được cấp                               

  Trading         Chỉ Trading     Chỉ khóa            Không        Không        Không
  service                     Trading được                               
                                       cấp                               

  Wallet           Chỉ Wallet     Theo use            Không  Gửi yêu cầu Không tự phê
  orchestrator                   case được                   theo policy        duyệt
                                     duyệt                               

  Security           Vận hành         Giám  Theo phân quyền      Quản lý    Không mặc
  operator       theo phạm vi   sát/policy                   policy theo        nhiên
                                                               phê duyệt 

  Custody           Không mặc Theo phạm vi      Theo quorum     Vận hành     Theo quy
  operator              nhiên                                   theo quy  trình nhiều
                                                                   trình          bên

  Auditor           Không đọc    Đọc audit        Đọc audit    Đọc hồ sơ     Đọc bằng
                 secret value     metadata                     phê duyệt        chứng

  Break-glass       Quyền tạm    Quyền tạm      Quorum/dual    Quyền tạm Không bỏ qua
  role           thời có kiểm         thời          control         thời       policy
                         soát                                            
  -----------------------------------------------------------------------------------

Đây là ma trận khởi điểm; cần chuyển thành policy thực thi cụ thể cho
từng sản phẩm, service account và môi trường.

------------------------------------------------------------------------

## 11. Audit, monitoring và cảnh báo

### 11.1 Sự kiện cần ghi nhận

**Vault** - Authentication success/failure. - Secret
read/write/delete. - Policy change, auth method change. - Token
creation, renewal, revocation. - Seal/unseal hoặc recovery-related
event.

**KMS/HSM** - Key create, rotate, disable, enable, delete. -
Encrypt/decrypt/sign operation metadata. - Permission/policy changes. -
HSM administrative event và trạng thái thiết bị.

**MPC/Custody** - Key lifecycle event. - Signing request, policy
decision, approval state. - Participant availability và lỗi giao thức. -
Thay đổi whitelist/hạn mức/policy. - Emergency pause và recovery event.

Không ghi plaintext secrets, private key, key shares, OTP, password hoặc
payload nhạy cảm vào audit log.

### 11.2 Giám sát

-   Đẩy log về SIEM hoặc nền tảng log tập trung độc lập.
-   Đồng bộ thời gian trên các hệ thống.
-   Phát hiện bất thường về số lần đọc secrets, thao tác key và yêu cầu
    ký.
-   Cảnh báo khi policy bị thay đổi, audit pipeline gián đoạn hoặc
    participant không khả dụng.
-   Thiết lập dashboard về độ sẵn sàng, latency, lỗi, quota và tình
    trạng rotation.
-   Bảo vệ audit storage khỏi sửa/xóa trái phép; kiểm tra khả năng truy
    xuất khi điều tra sự cố.

------------------------------------------------------------------------

## 12. HA, Backup và Disaster Recovery

### 12.1 Mục tiêu

Thiết kế HA/DR theo từng lớp, tránh giả định rằng backup của Vault có
thể khôi phục KMS, HSM hoặc MPC. Mỗi lớp có cơ chế backup, replication
và recovery riêng. Bản sao phục hồi của sổ Việt Nam, gồm key metadata và
audit ký, cũng phải nằm trong lãnh thổ Việt Nam -- không dựa vào bản sao
ngoài nước của Turnkey hoặc SaaS tương tự.

### 12.2 Yêu cầu

-   Xác định RTO/RPO cho từng dịch vụ và từng loại dữ liệu.
-   Có bản sao cấu hình, policy và metadata được bảo vệ.
-   Backup phải được mã hóa và quyền khôi phục tách biệt quyền vận hành
    thường ngày.
-   Kiểm thử khôi phục định kỳ trong môi trường cô lập.
-   Có runbook khi Vault mất quorum, KMS không khả dụng, HSM lỗi hoặc
    MPC participant gián đoạn.
-   Không thực hiện thao tác khôi phục khóa nếu chưa có phê duyệt theo
    quy trình.
-   Duy trì khả năng dừng rút tiền an toàn khi custody service không đạt
    điều kiện tin cậy.

### 12.3 Ma trận sự cố

  -----------------------------------------------------------------------
  Sự cố                               Phản ứng cấp hệ thống
  ----------------------------------- -----------------------------------
  Vault không khả dụng                Dừng cấp secrets mới; dùng
                                      lease/cache còn hiệu lực theo
                                      policy; không hardcode fallback

  KMS không khả dụng                  Tạm dừng tác vụ cần key operation;
                                      dữ liệu hiện có vẫn giữ ciphertext

  HSM lỗi                             Chuyển sang cấu hình HA/DR đã kiểm
                                      thử; không tự ý export khóa

  MPC participant lỗi                 Đánh giá quorum t-of-n của cụm
                                      self-hosted; giữ yêu cầu ở trạng
                                      thái an toàn; không failover sang
                                      Turnkey/SaaS ngoài lãnh thổ

  Audit pipeline lỗi                  Cảnh báo; hạn chế hoặc dừng thao
                                      tác nhạy cảm theo chính sách

  Nghi ngờ lộ credentials             Thu hồi, rotate, điều tra phạm vi
                                      ảnh hưởng

  Nghi ngờ xâm phạm custody           Pause signing/withdrawal, kích hoạt
                                      incident response và bảo toàn bằng
                                      chứng
  -----------------------------------------------------------------------

------------------------------------------------------------------------

## 13. Threat model và biện pháp giảm thiểu

  -----------------------------------------------------------------------
  Mối đe dọa              Rủi ro                  Kiểm soát chính
  ----------------------- ----------------------- -----------------------
  Lộ secrets trong source Truy cập trái phép hạ   Secret scanning, Vault,
  code                    tầng                    rotation

  Workload bị chiếm quyền Đọc secrets trong phạm  Workload identity,
                          vi service              least privilege,
                                                  network policy

  Tài khoản quản trị bị   Thay đổi policy hoặc    MFA mạnh, dual control,
  chiếm                   key settings            PAM, alert

  Database bị đọc trái    Lộ PII/ciphertext       Encryption at rest,
  phép                                            field encryption,
                                                  access control

  API Wallet bị lạm dụng  Yêu cầu ký không hợp lệ Policy engine độc lập,
                                                  approval, idempotency

  MPC/custody bị gián     Không thể ký hoặc rút   HA/DR cụm self-hosted,
  đoạn                    tài sản                 pause mechanism, runbook;
                                                  không failover sang
                                                  Turnkey

  Phụ thuộc SaaS ngoài    Lưu dữ liệu ngoài lãnh  Loại trừ Turnkey/SaaS
  lãnh thổ                thổ; phí theo ví; khó   offshore; MPC onshore;
                          kiểm tra/xuất dữ liệu   WebAuthn/passkey phía
                                                  khách

  Audit bị xóa/sửa        Mất khả năng điều tra   Immutable storage tại VN,
                                                  tách quyền, SIEM

  Sai cấu hình rotation   Ứng dụng mất khả năng   Versioning, staged
                          giải mã                 rollout, recovery test
  -----------------------------------------------------------------------

------------------------------------------------------------------------

## 14. Mô hình triển khai theo môi trường

### Development

-   Dùng secrets và khóa giả lập.
-   Không sử dụng dữ liệu hoặc khóa production.
-   Giới hạn quyền và thời gian sống của credentials.
-   Có thể dùng emulator/sandbox do nhà cung cấp hỗ trợ.

### Staging

-   Cấu hình gần production.
-   Dùng tài khoản, khóa và dữ liệu riêng.
-   Kiểm thử rotation, failover, audit, approval và recovery.
-   Không dùng chung trust domain với production.

### Production

-   Tách network, identity, secrets path, key hierarchy và quyền quản
    trị.
-   HSM/KMS/custody theo yêu cầu rủi ro và pháp lý.
-   Áp dụng change management, dual control và monitoring 24/7 phù hợp
    mức vận hành.
-   Không cho phép developer truy cập trực tiếp secrets hoặc key
    material production theo mặc định.

------------------------------------------------------------------------

## 15. Lộ trình triển khai

  -----------------------------------------------------------------------
  Giai đoạn               Hạng mục                Kết quả
  ----------------------- ----------------------- -----------------------
  0 -- Architecture &     Phân loại dữ liệu/khóa, Kiến trúc được phê
  Risk                    threat model, RTO/RPO,  duyệt
                          lựa chọn nhà cung cấp   

  1 -- Secrets Foundation Vault, workload         Không còn secrets tĩnh
                          identity, policy,       trong ứng dụng
                          audit, secret scanning  

  2 -- Data Encryption    KMS, envelope           Mã hóa dữ liệu nhạy cảm
                          encryption, key         
                          versioning, rotation    

  3 -- HSM Integration    HSM/KMS integration,    Ranh giới khóa phần
                          HA, backup, quorum và   cứng được kiểm chứng
                          runbook                 

  4 -- Custody            Self-hosted MPC tại VN, Quy trình custody onshore
  Integration             policy engine,          được kiểm soát; không
                          approval, audit; gỡ     còn phụ thuộc Turnkey
                          Turnkey khỏi đường      
                          nóng                    

  5 -- Client auth thay   WebAuthn/passkey +      Đăng nhập/ký lệnh không
  Turnkey embedded        phiên máy chủ; bỏ SDK   gọi SaaS ví ngoài lãnh
                          Turnkey trên frontend   thổ

  6 -- Resilience &       Penetration test,       Sẵn sàng production
  Assurance               recovery exercise       theo tiêu chí nghiệm thu
                          onshore, independent    
                          review                  
  -----------------------------------------------------------------------

### 15.1 Tiêu chí nghiệm thu

-   Mỗi workload có identity và policy riêng.
-   Không có secrets production trong source code, image hoặc CI
    artifact.
-   Rotation được kiểm thử không gây gián đoạn ngoài ngưỡng chấp nhận.
-   Có bằng chứng audit cho thao tác nhạy cảm; audit ký lưu tại Việt
    Nam.
-   KMS/HSM có quy trình backup và recovery được kiểm thử; bản sao trong
    lãnh thổ.
-   Cụm MPC self-hosted có policy, phê duyệt, pause, quorum t-of-n và
    incident runbook; không có đường ký production qua Turnkey.
-   Frontend sổ Việt Nam không nhúng Turnkey; client auth theo mục 7.6.
-   Đã kiểm thử các kịch bản mất dịch vụ, mất participant và mất audit
    pipeline mà không failover sang vendor ngoài lãnh thổ.
-   Có đánh giá bảo mật độc lập trước khi đưa vào production.

------------------------------------------------------------------------

## 16. Các quyết định kiến trúc

### 16.1 Đã chốt (sổ Việt Nam)

1.  **Không dùng Turnkey** và không dùng custody/wallet SaaS ngoài lãnh
    thổ cho giữ khóa, ký giao dịch, hoặc identity ví nhúng của sổ Việt
    Nam.
2.  **MPC tự vận hành** trên hạ tầng trong lãnh thổ Việt Nam; participant,
    storage share và audit ký không rời lãnh thổ.
3.  **Khóa phía khách:** WebAuthn/passkey (hoặc khóa thiết bị tương
    đương) + phiên máy chủ; không embedded wallet SaaS nước ngoài.
4.  **Chi phí:** Không chấp nhận mô hình phí theo số ví/lần ký của
    vendor SaaS cho lớp custody; ngân sách là hạ tầng + HSM + vận hành.
5.  **Lưu trú:** Dữ liệu thuộc NQ 05 Điều 15 khoản 2 điểm l và dữ liệu
    custody liên quan phải lưu/sao lưu tại Việt Nam.

### 16.2 Còn cần chốt trước triển khai

1.  CEX triển khai trên DC riêng, cloud nội địa hay hybrid -- miễn toàn
    bộ vùng khóa/ký sổ VN trong lãnh thổ?
2.  KMS: cloud KMS vùng Việt Nam, HSM-backed KMS hay KMS on-premise?
3.  HSM: mức chứng nhận, số lượng thiết bị HA và nơi đặt tại VN?
4.  Engine MPC cụ thể (thư viện/open-source/platform self-hosted) sau
    thẩm định mật mã và vận hành?
5.  Ngưỡng t-of-n, số site và mô hình phân tách node?
6.  Blockchain và loại tài sản trong phạm vi giai đoạn đầu?
7.  RTO/RPO và mức sẵn sàng cho từng lớp?
8.  Quy trình phê duyệt, phân tách nhiệm vụ và kiểm soát khẩn cấp?
9.  Lộ trình gỡ Turnkey khỏi frontend/backend hiện có (feature flag, cắt
    SDK, chuyển phiên sang WebAuthn/passkey)?

Không nên chốt sản phẩm chỉ dựa trên tên thương hiệu. Cần đánh giá tương
thích thuật toán, chứng nhận, khả năng kiểm tra tại chỗ, auditability,
xuất/khôi phục theo policy, chi phí hạ tầng và rủi ro lock-in -- với ràng
buộc cứng là onshore và không phụ thuộc Turnkey.

------------------------------------------------------------------------

## 17. Kết luận kiến trúc

Kiến trúc CEX nên phân định trách nhiệm như sau:

-   **Vault:** quản lý secrets và danh tính truy cập workload.
-   **KMS:** quản lý vòng đời khóa mã hóa và policy sử dụng khóa.
-   **HSM:** bảo vệ khóa mật mã trong ranh giới phần cứng và thực hiện
    các thao tác được phép (đặt/kiểm soát tại Việt Nam khi phục vụ sổ
    VN).
-   **MPC self-hosted:** phân tán quyền kiểm soát khóa ký tài sản số trên
    cụm node trong lãnh thổ Việt Nam; thay thế Turnkey/SaaS custody ngoài
    nước.
-   **Client auth:** WebAuthn/passkey + phiên máy chủ; thay Turnkey
    embedded wallet.

Bốn lớp mật mã phối hợp nhưng không thay thế nhau. Các dịch vụ IAM,
Trading, Wallet và Withdrawal chỉ được cấp quyền tối thiểu cần thiết.
Quy trình ký tài sản phải đi qua policy, kiểm tra rủi ro, phê duyệt và
audit độc lập, toàn bộ trên hạ tầng onshore.

**Khuyến nghị:** Triển khai Vault và workload identity trước; tiếp theo
chuẩn hóa KMS/envelope encryption; sau đó tích hợp HSM theo phân loại
khóa; dựng cụm MPC self-hosted tại Việt Nam cùng policy engine và phê
duyệt; song song gỡ Turnkey khỏi đường đăng nhập/ký phía khách. Với tài
sản khách hàng, không đưa hệ thống ký vào production trước khi hoàn tất
threat modeling, kiểm thử độc lập, DR exercise onshore và phê duyệt vận
hành.

------------------------------------------------------------------------

## Phụ lục A -- Thuật ngữ

  -----------------------------------------------------------------------
  Thuật ngữ                           Giải thích
  ----------------------------------- -----------------------------------
  Secret                              Bí mật dùng để xác thực hoặc truy
                                      cập dịch vụ

  KEK                                 Key Encryption Key -- khóa dùng bảo
                                      vệ DEK

  DEK                                 Data Encryption Key -- khóa mã hóa
                                      dữ liệu

  KMS                                 Key Management Service

  HSM                                 Hardware Security Module

  MPC                                 Multi-Party Computation

  Workload Identity                   Danh tính của ứng dụng/service đang
                                      chạy

  Envelope Encryption                 Mã hóa dữ liệu bằng DEK và dùng KEK
                                      bảo vệ DEK

  Dual Control                        Hai người hoặc hai vai trò độc lập
                                      cùng kiểm soát thao tác

  Break-glass                         Quyền truy cập khẩn cấp, có thời
                                      hạn và hậu kiểm

  RTO                                 Thời gian mục tiêu khôi phục dịch
                                      vụ

  RPO                                 Mức mất dữ liệu tối đa chấp nhận
                                      được theo thời gian

  Self-hosted MPC                     Cụm MPC do sàn tự vận hành; share
                                      và ký không ủy thác cho SaaS ngoài
                                      lãnh thổ

  WebAuthn / passkey                  Chuẩn xác thực dựa trên khóa thiết
                                      bị; thay ví nhúng SaaS phía khách

  Data residency (lưu trú)            Yêu cầu dữ liệu và bản sao nằm trong
                                      lãnh thổ Việt Nam theo quy định áp
                                      dụng
  -----------------------------------------------------------------------

## Phụ lục B -- Tài liệu tham khảo kỹ thuật

-   HashiCorp Vault Documentation:
    https://developer.hashicorp.com/vault/docs
-   HashiCorp Vault Security Model:
    https://developer.hashicorp.com/vault/docs/internals/security
-   NIST SP 800-57 -- Recommendation for Key Management:
    https://csrc.nist.gov/pubs/sp/800/57/pt1/r5/final
-   NIST SP 800- cryptographic standards and guidance:
    https://csrc.nist.gov/projects
-   PKCS #11 -- Cryptographic Token Interface:
    https://www.oasis-open.org/standard/pkcs11/
-   FIPS 140-3 -- Security Requirements for Cryptographic Modules:
    https://csrc.nist.gov/pubs/fips/140-3/final
-   W3C WebAuthn:
    https://www.w3.org/TR/webauthn-3/
-   Nghị quyết 05/2025/NQ-CP (thí điểm tài sản mã hóa tại Việt Nam), đặc
    biệt Điều 15 khoản 2 điểm l (lưu trữ tại Việt Nam) và điểm p (trách
    nhiệm khi dùng bên thứ ba)
-   Khung sản phẩm sổ Việt Nam trong repo:
    `docs/spec/00-khung-san-pham.md`
-   Kiến trúc bảo mật lõi:
    `docs/core/05-kien-truc-bao-mat.md`

**Ghi chú:** Đây là kiến trúc tham chiếu, không phải chứng nhận tuân thủ
hoặc cấu hình triển khai đã được kiểm thử. Cần rà soát tài liệu chính
thức của engine MPC/HSM được chọn và đánh giá pháp lý/bảo mật theo phạm
vi hoạt động thực tế của sàn. Tài liệu này **không** khuyến nghị Turnkey
cho sổ Việt Nam.

**Lập trình:** Ra lệnh theo [09 lệnh bảo mật](09-lenh-bao-mat-vault-mpc.md)
(`Làm bảo mật 0` … `Làm bảo mật 6`). Không trộn với lệnh sản phẩm ở
[08 lệnh lập trình](08-lenh-lap-trinh.md). Sau giai đoạn 2, theo
[10 thứ tự lệnh](10-thu-tu-lenh.md).
