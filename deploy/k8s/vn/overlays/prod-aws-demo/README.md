# Overlay demo EKS — sổ `vn`

Bản này apply `overlays/prod` đã thu nhỏ lên một node EKS. Không phải cụm nhận tiền thật.

AWS không có node miễn phí đủ cho overlay này. Một node `m6i.xlarge` (4 vCPU, 16 GB) ở AZ đầu tiên của `ap-southeast-1`, đĩa boot 50 GB. Ổ dữ liệu là `gp3`, từ 1 GB.

Một node không có bốn nhóm nút. Overlay giữ workload của prod, rồi:

- gộp mọi pod lên nhãn `pool=demo` và `topology.kubernetes.io/region=vn`
- một replica cho sequencer, edge, NATS, Redis, Postgres
- bỏ HPA, PrometheusRule, và pod giữ chỗ `edge-overprovisioning`
- HSM `dev` / `fake`

```bash
aws sts get-caller-identity
AWS_DEMO_CONFIRM=yes ./deploy/aws/eks-demo-up.sh
AWS_DEMO_CONFIRM=yes ./deploy/aws/eks-demo-down.sh
```

```bash
kubectl kustomize --load-restrictor LoadRestrictionsNone deploy/k8s/vn/overlays/prod-aws-demo | kubectl apply -f -
```

Secret `exchange-vn` trong overlay prod vẫn là giá trị mẫu. Đổi secret trước khi đưa dữ liệu thật vào node này.
