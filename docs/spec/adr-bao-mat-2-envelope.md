# ADR — Bảo mật 2: envelope encryption

**Ngày:** 09/12/2026
**Sổ:** Việt Nam
**Đọc cùng:** [09](09-lenh-bao-mat-vault-mpc.md) mục Bảo mật 2, [kiến trúc](kien-truc-vault-kms-hsm-mpc-cex.md) mục 5 và 8, [Bảo mật 1](adr-bao-mat-1-secrets.md)

## 1. KMS đã chọn

**Vault Transit trên binary Vault tự chạy trong lãnh thổ**, cùng tiến trình đã chốt ở Bảo mật 1. Không dùng Cloud KMS, HCP, hay region ngoài Việt Nam.

KEK không export. Policy của `backend`, `fiatd`, `staff` chỉ có `transit/encrypt` và `transit/decrypt`. Không có `transit/export`, `transit/keys`, hay `rotate`. Xoay KEK là thao tác vận hành trên Vault, không phải quyền của ứng dụng.

Hai KEK, không dùng chung:

| Key id                 | Việc                                                                       |
| ---------------------- | -------------------------------------------------------------------------- |
| `pii-field-encryption` | Bọc DEK của trường hồ sơ, byte ảnh giấy tờ, số tài khoản, snapshot bên rút |
| `totp-seed-encryption` | Bọc DEK của TOTP seed. Chưa có cột. Không được dùng KEK hồ sơ              |

`KMS_PROVIDER` chỉ nhận `vault-transit` (và các tên tương đương `vault`, `onprem`). `KMS_REGION` trên sổ `vn` chỉ nhận `vn`, `vn-han`, `vn-hcm`, `vn-sgn`, `onprem`. Thiếu hoặc lệch thì process đóng. Sổ `internal` không gắn KMS.

## 2. Trường được mã hóa

Bọc bằng `pii-field-encryption`. Không gồm số dư sổ cái.

| Object                                                                              | Nội dung                                                                                                           |
| ----------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------ |
| `party_attributes.ciphertext`                                                       | Trường hồ sơ giai đoạn B                                                                                           |
| `beneficial_owners.name_ciphertext`, `id_ciphertext`                                | Chủ sở hữu hưởng lợi                                                                                               |
| Byte trong `KYC_STORE`                                                              | Ảnh giấy tờ (`id_front`, `id_back`, `face`, `passport`, `registration`, `resolution`). Postgres chỉ giữ id và hash |
| `transfer_parties.ciphertext`                                                       | Snapshot người khởi tạo / thụ hưởng lúc rút                                                                        |
| `venue_bank_accounts.account_ciphertext`, `client_bank_accounts.account_ciphertext` | Số tài khoản                                                                                                       |

Không mã hóa bằng khóa này: `ledger_entries` (debit/credit), các cột HMAC (`parties.id_hmac`, `account_hmac`, `name_hmac`). HMAC định danh vẫn là `hmac_key` trong `kv/cex/iam/pii`. Đó là khóa MAC, không phải DEK, không phải KEK.

TOTP seed, khi có cột, đi qua `PiiKeys::seal_totp` và `totp-seed-encryption`. Không có đường ghi seed bằng khóa hồ sơ.

## 3. Bản ghi

Ứng dụng sinh DEK 32 byte, mã hóa locally bằng AES-256-GCM, rồi đưa **chỉ DEK** sang Transit để bọc. Plaintext hồ sơ không rời process.

Bản `0x02`: phiên bản, `key_id`, phiên bản KEK, DEK đã bọc, nonce, ciphertext. Bản mới luôn là `0x02` khi process đã gắn KMS.

Bản `0x01` là seal cũ bằng `seal_key` trần. Giai đoạn B không lưu plaintext vào cột. Cửa sổ chuyển đổi đọc bản `0x01`, không trả byte không có phiên bản.

`PII_LEGACY_READ=1` mới mở bản `0x01`, và lúc đó Vault vẫn phải còn `seal_key`. Mặc định tắt. Ghi mới không bao giờ tạo `0x01` khi KMS đã gắn. Tắt cờ rồi bản cũ không mở được.

Xoay: tạo phiên bản KEK mới. Ghi mới mang version mới. Bản cũ mở bằng version ghi trong ciphertext. Test trong process và test Transit giả lập đều kiểm tra điều này.

## 4. Chưa làm

- KEK production chưa nằm trong thiết bị HSM. Giao diện, harness và runbook là [Bảo mật 3](adr-bao-mat-3-hsm.md).
- Không có job seal lại hàng loạt. Trước khi tắt `PII_LEGACY_READ` phải đọc và ghi lại bản `0x01` còn lại.
- Chưa có cột TOTP. Key id đã tách sẵn.
- `hmac_key` vẫn nằm ở KV. Không bọc nó bằng KEK hồ sơ, vì đó là mục đích mật mã khác và đổi nó làm đổi `id_hmac`.
