# Spec thứ tự lệnh sau giai đoạn 2

Hàng đợi lập trình từ thời điểm giai đoạn 1 và giai đoạn 2 của [08 lệnh lập trình](08-lenh-lap-trinh.md) đã đóng, và [09 lệnh bảo mật](09-lenh-bao-mat-vault-mpc.md) chưa làm bước nào.

Spec này không thêm sản phẩm và không đổi tiêu chí “xong khi” của 08 hay 09. Nó chỉ khóa thứ tự trộn hai đường. Một tin nhắn một lệnh. Không gộp `Làm giai đoạn N` với `Làm bảo mật N`.

Điểm xuất phát trong repo:

- `signer` đã tách khỏi API. Hot signer thử nghiệm là `SimSigner` trong `apps/backend/src/custody/signer.rs`. Bảo mật 4 thay lớp này.
- Turnkey còn trên frontend khách: `@turnkey/react-wallet-kit` và `useTurnkey` trong `apps/frontend`. Bảo mật 5 gỡ nợ này.
- Chưa có Vault, KMS, HSM, cụm MPC, hay passkey thay Turnkey.

## 1. Hàng đợi

| #   | Câu lệnh          | Đọc                                                                                           | Vì sao đứng ở đây                                                                                                                                                        |
| --- | ----------------- | --------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| 1   | `Làm bảo mật 0`   | [09](09-lenh-bao-mat-vault-mpc.md) Bảo mật 0                                                  | Kiểm kê secret, đánh dấu nợ Turnkey, chốt biên. Chưa dựng Vault hay MPC, chưa xóa Turnkey.                                                                               |
| 2   | `Làm bảo mật 1`   | 09 Bảo mật 1                                                                                  | Nền secret trong lãnh thổ, trước khi giai đoạn 3 thêm cổng vận hành và cấu hình.                                                                                         |
| 3   | `Làm bảo mật 2`   | 09 Bảo mật 2                                                                                  | Envelope encryption cho PII đã có từ giai đoạn B.                                                                                                                        |
| 4   | `Làm bảo mật 3`   | 09 Bảo mật 3                                                                                  | Trait HSM, fake trong test, runbook. Chưa có thiết bị thì dừng ở giao diện + fake + runbook.                                                                             |
| 5   | `Làm bảo mật 5`   | 09 Bảo mật 5; [07 giao diện](07-giao-dien.md)                                                 | Passkey thay Turnkey trên `apps/frontend`. 09 cho phép làm ngay sau Bảo mật 0. Đặt trước giai đoạn 3 để trang khách và `apps/frontend_admin` không mọc thêm trên SDK ví. |
| 6   | `Làm giai đoạn 3` | [08](08-lenh-lap-trinh.md) giai đoạn 3; [spec D](04-giai-doan-d.md) mục 21; 07 đợt 4 và đợt 5 | Giám sát, vận hành, trang công bố, cổng nhân sự, duyệt ấm/lạnh hai người.                                                                                                |
| 7   | `Làm bảo mật 4`   | 09 Bảo mật 4; [spec C](03-giai-doan-c.md) mục signer                                          | Thay `SimSigner` bằng cụm MPC. Cửa duyệt của giai đoạn 3 đã có; signer chỉ ký yêu cầu đã `approved`.                                                                     |
| 8   | `Làm bảo mật 6`   | 09 Bảo mật 6                                                                                  | Audit, pause rút, diễn tập onshore, checklist nghiệm thu.                                                                                                                |
| 9   | `Làm giai đoạn 4` | 08 giai đoạn 4; [spec E](05-giai-doan-e.md)                                                   | Thí điểm. Chỉ mở khi giai đoạn 3 đã đóng và Bảo mật 4, 5, 6 đạt tiêu chí nghiệm thu của 09.                                                                              |
| 10  | `Làm giai đoạn 5` | 08 giai đoạn 5; [spec F](06-giai-doan-f.md)                                                   | Pháp nhân nước ngoài. Cụm MPC và database tách khỏi sổ Việt Nam.                                                                                                         |

Lệnh tiếp theo tại thời điểm spec này được viết là `Làm bảo mật 0`.

Trên nhánh hiện tại, Bảo mật 0–6 và giai đoạn 1–5 đã có trong code. Giai đoạn 4 và 5 đã lập trình xong. Mở thí điểm và sổ nước ngoài trên máy vận hành vẫn là cấu hình pháp lý ở [11 lệnh E/F](11-lenh-giai-doan-e-f.md) mục 5, khi có hồ sơ thật. Không còn lệnh `Làm giai đoạn 4` hay `Làm giai đoạn 5`.

Lệnh lập trình tiếp theo là `Làm scale 1`, theo [spec scale](12-scale-k8s.md) mục 16. Một tin nhắn một lệnh scale. Không gộp với lệnh giai đoạn.

Cổng nhân sự đủ CRUD, theo dõi và cửa ghi tham số rủi ro nằm ở [13 cổng vận hành](13-cong-van-hanh-nhan-su.md). Ra lệnh bằng `Làm vận hành N`, mục 16 của spec đó. Một tin nhắn một đợt. Không gộp với `Làm scale N` hay `Làm bảo mật N`. Spec 13 chưa được duyệt để lập trình thì chưa có lệnh `Làm vận hành 1`.

## 2. Khóa thứ tự

1. Bảo mật 1 xong rồi mới Bảo mật 2. Bảo mật 2 xong rồi mới Bảo mật 3. Bảo mật 3 xong rồi mới tới Bảo mật 5 trong hàng đợi này.
2. Bảo mật 5 vẫn là bước 09 cho phép sau Bảo mật 0, không cần MPC. Hàng đợi này hoãn nó tới sau Bảo mật 3 để khỏi xen vào chuỗi Vault → KMS → HSM.
3. Giai đoạn 3 dùng cửa duyệt và ngắt của spec D. Bảo mật 4 giữ biên giai đoạn C: `backend` khóa rút, `signer` ký, `custodyd` phát. Không nhét MPC vào matching engine.
4. Giai đoạn 4 không bắt đầu khi còn thiếu một trong Bảo mật 4, Bảo mật 5, Bảo mật 6. Spec E chỉ bắt đầu trên nhánh đã đóng giai đoạn D. Thiếu giấy phép không chặn `Làm giai đoạn 4`.
5. Giai đoạn 5 đứng sau giai đoạn 4 đã đóng bằng test. Sổ nước ngoài không dùng chung cụm MPC của sổ Việt Nam. Không chờ `pilot_open` trên máy vận hành mới làm F.
6. Trong mỗi lệnh, làm đúng mục “Thứ tự làm” của spec được trỏ, từ bước 1 đến bước cuối. Giữ test của giai đoạn sản phẩm đã đóng. Phí và thuế trên phiếu vẫn lấy từ `POST /api/preview`.

## 3. Việc cấm

- Nhảy tới giai đoạn 4 khi Bảo mật 6 chưa đạt nghiệm thu.
- Thêm lại Turnkey cho sổ `vn` trong giai đoạn 3 hoặc trong lúc chờ Bảo mật 5.
- Trộn hai lệnh trong một tin nhắn.
- Đổi bút toán sổ cái hoặc nới hạn mức nóng để lách thiếu HSM/MPC.
- Mở `pilot_open` / `foreign_arm` bằng fixture hoặc biến môi trường trên binary vận hành.
- Làm giai đoạn 5 trước khi test giai đoạn 4 xanh.

Tiêu chí bàn giao của mỗi `Làm bảo mật N` vẫn là mục 6 của spec 09. Giai đoạn 3, 4, 5 không thêm sản phẩm ngoài spec được trỏ ở spec 08.
