# Overlay demo OCI — sổ `vn`

Bản này apply `overlays/prod` đã thu nhỏ lên OKE Basic trong hạn Always Free. Không phải cụm trong lãnh thổ và không nhận tiền thật.

Always Free của tenancy này: 2 OCPU và 12 GB Ampere A1, 200 GB block volume. Một node `VM.Standard.A1.Flex` 2 OCPU / 12 GB, boot volume 50 GB. API private (không load balancer), worker đi internet gateway có sẵn (không NAT). Không tạo OKE Enhanced.

```bash
./deploy/oci/oke-demo-up.sh
./deploy/oci/oke-demo-down.sh   # xoá đúng tài nguyên do up tạo, sau khi demo xong
```

`oke-demo-down.sh` xoá cluster, node, boot volume mới, subnet demo. Không xoá VCN cũ hay các volume đã có trước lúc chạy up.

Nếu Singapore trả `Out of host capacity`, chạy lại `oke-demo-up.sh` sau. Always Free A1 chỉ có ở home region.

Một node không có bốn nhóm nút. Overlay giữ workload của prod, rồi:

- gộp mọi pod lên nhãn `pool=demo` và `topology.kubernetes.io/region=vn`
- một replica cho sequencer, edge, NATS, Redis
- bỏ HPA, PrometheusRule, và pod giữ chỗ `edge-overprovisioning`
- HSM `dev` / `fake` vì cụm demo không có PKCS#11
- PVC nhỏ trên đĩa boot, không tạo block volume OCI

```bash
kubectl kustomize --load-restrictor LoadRestrictionsNone deploy/k8s/vn/overlays/prod-oci-demo | kubectl apply -f -
```

Host demo gắn IP công cộng của node. Secret `exchange-vn`, `postgres-roles`, `exchange-vn-object`, `mpc-material`, `sequencer-tls`, `edge-api-tls` tạo ngoài git.
