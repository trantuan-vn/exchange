# Local Docker: hai stack riêng

Mỗi sổ một stack Docker. Postgres, ClickHouse, Vault và kho KYC không dùng chung.

| Stack      | Lệnh                       | Dữ liệu                                              | Việc                                                                                                                        |
| ---------- | -------------------------- | ---------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------- |
| `internal` | `just compose-internal-up` | `data/internal/`, volume project `exchange-internal` | Sổ thử: `test-tools`, faucet, `BTC/USDC`, bot USDC                                                                          |
| `vn`       | `just compose-vn-up`       | `data/vn/`, volume project `exchange-vn`             | Sổ Việt Nam theo binary vận hành: không `test-tools`, `BTC/VND`, bot USDC idle. Dùng để kiểm tra trước Railway / Kubernetes |

Hai stack dùng cùng cổng host (`3000`, `8888`, `5433`, …). Lệnh `just compose-*-up` dừng stack kia trước khi bật stack này. Dữ liệu stack đã dừng vẫn còn trên đĩa.

Secret local (`PII_KEY`, mật khẩu Vault) vẫn nằm ở `.env` gốc, không commit. Mỗi stack tự bootstrap Vault riêng lần đầu.

`just db` khởi tạo database stack `internal`, cho `just backend` trên máy host.

Reset chỉ một stack:

```bash
just db-reset-internal
just db-reset-vn
```

Khi backend bị recreate, chạy lại `ops-proxy` của đúng project:

```bash
docker compose -p exchange-vn --env-file .env --env-file deploy/local/vn.env \
  -f docker-compose.yaml -f docker-compose.vn.yaml --profile mpc \
  up -d --force-recreate ops-proxy
```

Node Bitcoin regtest của `just compose-vn-chains` chạy qua `docker/chains/bitcoin.sh`. Sau mỗi lần Docker tắt đột ngột, node dựng lại chỉ mục khối từ dữ liệu khối gốc trước khi mở RPC, rồi tự mở các ví đã tạo.

Node EVM chạy qua `docker/chains/evm.pl`. Mỗi khối mới được ghi thành ảnh chụp trước khi RPC trả lời, nên tắt Docker đột ngột không làm mất khối hay số dư.

Deploy sổ `vn` ra ngoài local: [Railway](../railway/vn/README.md), [Kubernetes](../k8s/vn/README.md).
