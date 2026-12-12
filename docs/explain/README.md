# Giải thích stack Docker local

Bộ này mô tả kiến trúc container đang chạy trên máy khi `docker compose --profile mpc up` và các luồng chính giữa những container đó.

Đọc theo thứ tự:

1. [Kiến trúc và sơ đồ kết nối container](01-kien-truc-container.md)
2. [Các luồng chính](02-luong-chinh.md)

Nguồn kỹ thuật trong repo:

- [`docker-compose.yaml`](../../docker-compose.yaml)
- [Kiến trúc hệ thống](../core/04-kien-truc-he-thong.md)
- [ADR Bảo mật 4: MPC](../spec/adr-bao-mat-4-mpc.md)

Phạm vi là stack local của repo này. `buildx_buildkit_netbuilder0` là builder của Docker Desktop, không thuộc sàn. Binary `custodyd` và `fiatd` có trong mã nguồn nhưng chưa có container trong compose hiện tại.
