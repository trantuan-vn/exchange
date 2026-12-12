# Giải thích repo

Bộ này mô tả cái đang có trong cây mã và trong Compose local: một mã nguồn, hai sổ, các tiến trình, và đường dữ liệu giữa chúng. Spec giai đoạn và 12 tài liệu cốt lõi vẫn là nguồn khi triển khai. Khi hai bên lệch ở việc đang làm, spec giai đoạn thắng. Bộ này chỉ nói repo đang được lắp thế nào.

Đọc theo thứ tự:

1. [Bản đồ repo](03-ban-do-repo.md)
2. [Hai sổ](04-hai-so.md)
3. [Dữ liệu](05-du-lieu.md)
4. [Tiến trình](06-tien-trinh.md)
5. [Kiến trúc container local](01-kien-truc-container.md)
6. [Các luồng chính trên stack đang chạy](02-luong-chinh.md)

Hai lệnh local:

```bash
just compose-internal-up   # sổ thử, faucet, bot USDC, data/internal
just compose-vn-up         # sổ vn, không test-tools, profile mpc, data/vn
```

Hai stack dùng chung cổng host nên mỗi lúc chỉ chạy một stack. Volume và thư mục dữ liệu của stack kia vẫn còn trên đĩa.

Nguồn kỹ thuật:

- [`docker-compose.yaml`](../../docker-compose.yaml), [`docker-compose.internal.yaml`](../../docker-compose.internal.yaml), [`docker-compose.vn.yaml`](../../docker-compose.vn.yaml)
- [Local Docker](../../deploy/local/README.md)
- [Kiến trúc hệ thống](../core/04-kien-truc-he-thong.md)
