# Spec lệnh lập trình

Spec giai đoạn A và B đã lập trình xong. Các lệnh dưới đây đánh số từ 1. Ra lệnh bằng câu `Làm giai đoạn 1`, `Làm giai đoạn 2`, và tiếp tục như vậy.

Một tin nhắn một giai đoạn. Giai đoạn trước chưa xong thì không làm giai đoạn sau. Trong giai đoạn, làm đúng mục “Thứ tự làm” của spec được trỏ, từ bước 1 đến bước cuối. Giữ test của giai đoạn đã đóng. Phí và thuế trên phiếu vẫn lấy từ `POST /api/preview`.

Đường bảo mật Vault / KMS / HSM / MPC và gỡ Turnkey là lệnh riêng: [09 lệnh bảo mật](09-lenh-bao-mat-vault-mpc.md), câu `Làm bảo mật 0` … `Làm bảo mật 6`. Không trộn một tin nhắn với `Làm giai đoạn N`. Sau khi giai đoạn 2 đóng, thứ tự trộn hai đường nằm ở [10 thứ tự lệnh](10-thu-tu-lenh.md).

| Lệnh        | Làm                                                  | Đọc                                                                      |
| ----------- | ---------------------------------------------------- | ------------------------------------------------------------------------ |
| Giai đoạn 1 | Vỏ kênh khách, rồi hồ sơ, phí và thuế trên giao diện | [Spec giao diện](07-giao-dien.md) đợt 1 và đợt 2                         |
| Giai đoạn 2 | Nạp, rút, lưu ký, rồi trang ví thật                  | [Spec giai đoạn C](03-giai-doan-c.md), sau đó spec giao diện đợt 3       |
| Giai đoạn 3 | Giám sát, vận hành, trang công bố, cổng nhân sự      | [Spec giai đoạn D](04-giai-doan-d.md), rồi spec giao diện đợt 4 và đợt 5 |
| Giai đoạn 4 | Vận hành thí điểm                                    | [Spec giai đoạn E](05-giai-doan-e.md)                                    |
| Giai đoạn 5 | Pháp nhân nước ngoài                                 | [Spec giai đoạn F](06-giai-doan-f.md)                                    |

Giai đoạn 1 được làm ngay. Chưa tạo `apps/frontend_admin`, chưa có form nạp rút.

Giai đoạn 2 đọc mục 18 của spec C. Bước cuối của spec C là hộp thoại nạp rút. Làm xong hộp thoại thì đưa cùng luồng đó lên `/wallet` theo đợt 3 của spec giao diện. Engine không gọi chain và không gọi ngân hàng.

Giai đoạn 3 đọc mục 21 của spec D. Bước 7 của mục đó là trang khách và `apps/frontend_admin`, làm theo đợt 4 và đợt 5 của spec giao diện.

Giai đoạn 4 và 5 không thêm sản phẩm ngoài spec được trỏ.

Khi chưa có hồ sơ pháp lý, vẫn làm đủ chức năng giai đoạn 4 rồi 5 theo [11 lệnh E/F](11-lenh-giai-doan-e-f.md): lập trình và test fixture trước; mở thí điểm thật chỉ bằng cấu hình ref sau. `Làm giai đoạn 4` không chờ giấy phép. `Làm giai đoạn 5` chờ test giai đoạn 4 xanh, không chờ `pilot_open` trên máy vận hành.
