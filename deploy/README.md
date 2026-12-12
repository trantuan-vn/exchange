# Deploy

| Mục | Đường |
| --- | --- |
| Local chọn sổ thử / sổ Việt Nam | [local/README.md](local/README.md) |
| Railway sổ `vn` | [railway/vn/README.md](railway/vn/README.md) |
| Kubernetes sổ `vn` | [k8s/vn/README.md](k8s/vn/README.md) |
| Vault local | [vault/](vault/) |
| MPC local | [mpc/](mpc/) |

Local, hai stack tách database:

```bash
just compose-internal-up   # sổ thử, faucet, bot USDC, data/internal
just compose-vn-up         # sổ Việt Nam, không test-tools, data/vn
```

