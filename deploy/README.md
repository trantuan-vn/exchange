# Deploy

| Mục                                                            | Đường                                                                                |
| -------------------------------------------------------------- | ------------------------------------------------------------------------------------ |
| Local chọn sổ thử / sổ Việt Nam                                | [local/README.md](local/README.md)                                                   |
| Railway sổ `vn`                                                | [railway/vn/README.md](railway/vn/README.md)                                         |
| Kubernetes sổ `internal`                                       | [k8s/internal/README.md](k8s/internal/README.md)                                     |
| Kubernetes sổ `vn`                                             | [k8s/vn/README.md](k8s/vn/README.md)                                                 |
| Demo Always Free OCI, overlay prod thu nhỏ                     | [k8s/vn/overlays/prod-oci-demo/README.md](k8s/vn/overlays/prod-oci-demo/README.md)   |
| Production OCI, mốc hàng triệu tài khoản                       | [k8s/vn/overlays/prod-oci/README.md](k8s/vn/overlays/prod-oci/README.md)             |
| Bức tranh cụm OCI prod đang chạy                               | [../docs/explain/08-kien-truc-oci-prod.md](../docs/explain/08-kien-truc-oci-prod.md) |
| Trỏ tên miền Cloudflare vào cụm OCI demo hoặc prod bằng Tunnel | `./deploy/bind-domain.sh demo\|prod <tên-miền>`                                      |
| Demo GKE một node, overlay prod thu nhỏ                        | [k8s/vn/overlays/prod-gcp-demo/README.md](k8s/vn/overlays/prod-gcp-demo/README.md)   |
| Production GKE, mốc hàng triệu tài khoản                       | [k8s/vn/overlays/prod-gcp/README.md](k8s/vn/overlays/prod-gcp/README.md)             |
| Demo EKS một node, overlay prod thu nhỏ                        | [k8s/vn/overlays/prod-aws-demo/README.md](k8s/vn/overlays/prod-aws-demo/README.md)   |
| Production EKS, mốc hàng triệu tài khoản                       | [k8s/vn/overlays/prod-aws/README.md](k8s/vn/overlays/prod-aws/README.md)             |
| Kind local, hai namespace                                      | [k8s/kind/README.md](k8s/kind/README.md)                                             |
| Vault local                                                    | [vault/](vault/)                                                                     |
| MPC local                                                      | [mpc/](mpc/)                                                                         |

Local, hai stack tách database:

```bash
just compose-internal-up   # sổ thử, faucet, bot USDC, data/internal
just compose-vn-up         # sổ Việt Nam, không test-tools, data/vn
```
