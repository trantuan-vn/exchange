# ADR — Bảo mật 6: audit, pause ký, diễn tập

**Ngày:** 10/12/2026
**Sổ:** Việt Nam
**Môi trường đích của bước lập trình:** harness local onshore (dev/test). Không phải production.
**Đọc cùng:** [09](09-lenh-bao-mat-vault-mpc.md) mục Bảo mật 6, [kiến trúc](kien-truc-vault-kms-hsm-mpc-cex.md) mục 11, 12, 13, 15.1, [runbook](../core/12-runbook-ir-dr.md) mục 4.8–4.13

Bước lập trình của Bảo mật 6 nằm trong repo. **Chưa gọi là xong Bảo mật 6.** Checklist 15.1 còn mục chưa đạt trên chính harness này. Giai đoạn 4 vẫn bị chặn cho đến khi các mục đó đóng.

## 1. Pipeline audit

Bảng `security_audit` nhận năm nguồn: `vault`, `kms`, `hsm`, `mpc`, `approval`. Dòng có nguồn, hành động, chủ thể, kết quả. Không có secret, mảnh khóa, seed, mật khẩu, hay chữ ký.

`UPDATE` bị trigger từ chối. `DELETE` bị từ chối trừ khi hàm `security_audit_erase` đặt cờ trong cùng giao dịch. Hàm đó cần hai `staff_members` còn hiệu lực và khác nhau, rồi chèn một dòng `audit_erasure` trước khi xóa. Dòng xóa đó không xóa được tiếp.

Role `exchange_audit_erase` là role duy nhất được `EXECUTE` hàm này. `exchange_app`, `exchange_ops`, `exchange_signer`, `exchange_custody`, `exchange_fiat` chỉ `SELECT` và `INSERT`. Không binary nào `SET ROLE` sang role xóa.

Duyệt rút và chữ ký đã ghi ở sổ cái chèn một dòng trong cùng giao dịch. Process `signer` thấy `SIGNING_PAUSE_FILE` thì không gọi cụm. Coordinator không trả chữ ký khi file audit của cụm hoặc `SECURITY_AUDIT_FILE` không ghi được.

File audit là một dòng JSON mỗi sự kiện, chế độ `0600`. Cảnh báo ghi cạnh file đó: `policy_change`, `participant_down`, `audit_interrupted`, `signing_spike`.

## 2. Khi sink hoặc cụm hỏng

Quyết định trong code, khớp runbook:

| Sự cố                 | Việc                                                                           |
| --------------------- | ------------------------------------------------------------------------------ |
| Vault mất quorum      | Dừng secret mới, giữ lease còn hạn, không hardcode, không Vault ngoài lãnh thổ |
| KMS down              | Dừng phép toán khóa, giữ ciphertext, không export KEK                          |
| HSM lỗi               | Fail đóng, không file khóa, không HSM ngoài lãnh thổ                           |
| MPC dưới ngưỡng       | Giữ `approved`, không signer ngoài lãnh thổ                                    |
| Audit đứt             | Dừng thao tác nhạy cảm đang đi qua sink, không tắt sink                        |
| Nghi xâm phạm custody | Pause ký, giữ audit, không signer ngoài lãnh thổ                               |

## 3. Diễn tập đã ghi

`just drill-onshore` copy policy Vault và policy MPC vào thư mục tạm, ghi `region=vn`, và thất bại nếu cây đó hoặc `apps/frontend/package.json` còn Turnkey hay SDK custody ngoài lãnh thổ. Script không copy `data/vault`, `data/mpc`, mảnh khóa, hay unseal.

`just drill-restore` vẫn là diễn tập database. Hai lệnh không gộp thành một sản phẩm giao dịch mới.

Test `onshore_drill_restores_config_without_turnkey` là bản ghi của buổi diễn tập cấu hình trên harness.

## 4. Checklist 15.1

| Mục                                                                              | Harness local                          | Production                         |
| -------------------------------------------------------------------------------- | -------------------------------------- | ---------------------------------- |
| Mỗi workload một identity và một policy                                          | Đạt. AppRole local                     | Chưa. Chưa cấp identity production |
| Không có secret production trong source, image, CI                               | Đạt                                    | Đạt trên cây git hiện tại          |
| Rotation được kiểm thử trong ngưỡng chấp nhận                                    | Đạt ở test envelope. Chưa có ngưỡng số | Chưa                               |
| Audit cho thao tác nhạy cảm; audit ký tại Việt Nam                               | Đạt trên bảng và file local            | Chưa. Chưa có SIEM                 |
| KMS/HSM backup và recovery đã kiểm thử, bản sao trong lãnh thổ                   | Chưa. Chưa có thiết bị                 | Chưa                               |
| MPC có policy, duyệt, pause, quorum, runbook; không ký production qua Turnkey    | Đạt trên cụm local 2-of-3              | Chưa. Chưa chọn engine TSS         |
| Frontend sổ Việt Nam không nhúng Turnkey                                         | Đạt                                    | Đạt                                |
| Đã thử mất dịch vụ, mất participant, mất audit, không failover ra ngoài lãnh thổ | Đạt trong test process                 | Chưa diễn trên hạ tầng production  |
| Đánh giá bảo mật độc lập trước production                                        | Chưa                                   | Chưa                               |

Hai dòng “Chưa” trên harness là lý do không gọi Bảo mật 6 đã xong: backup/recovery HSM chưa kiểm thử, và chưa có đánh giá độc lập.

## 5. Còn nợ, chặn bước sau

- Gắn HSM thật tại Việt Nam, diễn tập backup/restore hai người, rồi mới đánh dấu mục KMS/HSM.
- Chọn engine MPC production theo kiến trúc 16.2. Adapter trong repo không phải nghiệm thu TSS.
- Đánh giá bảo mật độc lập. Không có báo cáo đó trong repo.
- Chốt RTO/RPO số. Runbook mục 4.2 của database vẫn là mục tiêu diễn tập, chưa phải cam kết hợp đồng.
- SIEM production trong lãnh thổ. File local không thay SIEM.

Giai đoạn 4 không bắt đầu khi checklist này còn mục chưa đạt.
