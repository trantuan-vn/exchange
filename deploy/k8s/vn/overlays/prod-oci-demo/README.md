# Overlay demo OCI — sổ `vn`

Bản này apply `overlays/prod` lên một máy Always Free còn lại của tenancy. Không phải cụm trong lãnh thổ và không nhận tiền thật.

Always Free hiện tại: 2 OCPU và 12 GB Ampere A1, 200 GB block volume. Demo dùng hết hạn A1 trên một node. Không tạo OKE Enhanced, NAT Gateway mới, hay Load Balancer mới.

Tạo máy (chỉ gắn boot volume OKE cũ, không tạo đĩa mới):

```bash
OCI_DEMO_SHAPE_CONFIG='{"ocpus":2,"memoryInGBs":12}' ./deploy/oci/launch-always-free-demo.sh
```

Nếu Singapore trả `Out of host capacity`, chạy lại sau; Always Free A1 chỉ có ở home region.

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
