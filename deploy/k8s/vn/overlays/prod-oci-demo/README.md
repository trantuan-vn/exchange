# Overlay demo OCI — sổ `vn`

Bản này apply `overlays/prod` đã thu nhỏ lên OKE Basic. Không phải cụm trong lãnh thổ và không nhận tiền thật.

Ưu tiên Always Free: 2 OCPU và 12 GB Ampere A1, 200 GB block volume. Một node `VM.Standard.A1.Flex`, boot volume 50 GB. API Kubernetes public cổng 6443 (không load balancer), worker đi internet gateway có sẵn (không NAT). Không tạo OKE Enhanced.

Nếu Singapore hết máy A1, `oke-demo-up.sh` chuyển sang máy trả phí rẻ nhất còn chỗ và đủ RAM cho overlay này: `VM.Standard.E4.Flex` 1 OCPU / 12 GB, khoảng 0,043 USD/giờ.

```bash
./deploy/oci/oke-demo-up.sh
./deploy/oci/oke-demo-down.sh   # xoá đúng tài nguyên do up tạo, sau khi demo xong
```

`oke-demo-down.sh` xoá cluster, node, boot volume mới, subnet demo. Không xoá VCN cũ hay các volume đã có trước lúc chạy up.

Nếu A1 trả `Out of host capacity`, script tự thử E4.Flex. Always Free A1 chỉ có ở home region.

Một node không có bốn nhóm nút. Overlay giữ workload của prod, rồi:

- gộp mọi pod lên nhãn `pool=demo`. OKE giữ `topology.kubernetes.io/region` bằng region cloud, nên overlay demo không chọn theo nhãn đó
- một replica cho sequencer, edge, NATS, Redis
- bỏ HPA, PrometheusRule, và pod giữ chỗ `edge-overprovisioning`
- HSM `dev` / `fake` vì cụm demo không có PKCS#11
- PVC nhỏ trên đĩa boot, không tạo block volume OCI

```bash
kubectl kustomize --load-restrictor LoadRestrictionsNone deploy/k8s/vn/overlays/prod-oci-demo | kubectl apply -f -
```

Host demo gắn IP công cộng của node. Passkey chỉ chạy trên HTTPS với chứng thư trình duyệt tin cậy. Chrome từ chối WebAuthn nếu chứng thư tự ký. Mở:

```
https://<PUBLIC_IP>.sslip.io
https://ops.<PUBLIC_IP>.sslip.io
```

Secret `exchange-vn`, `postgres-roles`, `exchange-vn-object`, `mpc-material`, `sequencer-tls`, `edge-api-tls`, `demo-tls` tạo ngoài git.
