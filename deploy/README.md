# Deploy

| Mục | Đường |
| --- | --- |
| Local chọn sổ thử / sổ Việt Nam | [local/README.md](local/README.md) |
| Railway sổ `vn` | [railway/vn/README.md](railway/vn/README.md) |
| Kubernetes sổ `internal` | [k8s/internal/README.md](k8s/internal/README.md) |
| Kubernetes sổ `vn` | [k8s/vn/README.md](k8s/vn/README.md) |
| Demo Always Free OCI, overlay prod thu nhỏ | [k8s/vn/overlays/prod-oci-demo/README.md](k8s/vn/overlays/prod-oci-demo/README.md) |
| Kind local, hai namespace | [k8s/kind/README.md](k8s/kind/README.md) |
| Vault local | [vault/](vault/) |
| MPC local | [mpc/](mpc/) |

Local, hai stack tách database:

```bash
just compose-internal-up   # sổ thử, faucet, bot USDC, data/internal
just compose-vn-up         # sổ Việt Nam, không test-tools, data/vn
```

