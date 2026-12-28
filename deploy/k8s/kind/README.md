# Kind local — hai sổ lab

Cụm này chạy namespace `exchange-internal` và `exchange-vn` ở dạng lab (một replica, Postgres và ClickHouse trong cụm). File cụm chỉ dùng cho kind. Manifest workload nằm ở `deploy/k8s/internal` và `deploy/k8s/vn`.

Overlay prod (`deploy/k8s/vn/overlays/prod`) không apply lên cụm này. Cụm prod cần bốn nhóm nút và không chạy từ máy lab.

```bash
kind delete cluster --name exchange-s5
kind create cluster --config deploy/k8s/kind/cluster.yaml

kind load docker-image \
  exchange-backend:internal exchange-frontend:internal \
  exchange-frontend-admin:internal exchange-bots:internal \
  exchange-backend:vn exchange-frontend:vn \
  exchange-frontend-admin:vn exchange-bots:vn \
  --name exchange --nodes exchange-worker

kubectl apply -f https://raw.githubusercontent.com/kubernetes/ingress-nginx/controller-v1.12.1/deploy/static/provider/kind/deploy.yaml
kubectl apply -k deploy/k8s/kind
```

Host kind, phân giải về `127.0.0.1`:

| Sổ       | UI                        | API                           | Admin                         |
| -------- | ------------------------- | ----------------------------- | ----------------------------- |
| internal | http://internal.localhost | http://api.internal.localhost | http://ops.internal.localhost |
| vn       | http://vn.localhost       | http://api.vn.localhost       | http://ops.vn.localhost       |

Cụm thật, sau khi đã có Ingress controller và ảnh trên registry:

```bash
kubectl apply -k deploy/k8s/internal
kubectl apply -k deploy/k8s/vn
```

Sổ `vn` đã scale dùng `deploy/k8s/vn/overlays/prod`, không dùng overlay kind.
