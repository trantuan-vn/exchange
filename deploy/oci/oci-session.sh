# Shared OCI login for demo and prod setup scripts.
# Source this file. Missing access opens the browser for a temporary session.
# Call oci_session_revoke from an EXIT trap. Only a session created by this
# run is terminated. Tokens are not written into deploy/oci/state.

OCI_SETUP_PROFILE="${OCI_SETUP_PROFILE:-exchange-setup}"
OCI_SESSION_STARTED="${OCI_SESSION_STARTED:-0}"

# OCI CLI reads stdin when it is not a TTY and then prints nothing.
oci() { command oci "$@" </dev/null; }

oci_works() {
  oci iam region list --query 'data[0].name' --raw-output >/dev/null 2>&1
}

pick_oci_auth() {
  if [[ -n "${OCI_CLI_PROFILE:-}" ]] && oci_works; then
    return 0
  fi
  # Demo kubeconfig lấy token cụm bằng profile DEFAULT.
  # Ép security_token ở đây làm kubectl hỏng dù API key DEFAULT vẫn còn hạn.
  unset OCI_CLI_AUTH || true
  export OCI_CLI_PROFILE=DEFAULT
  if oci_works; then
    return 0
  fi
  export OCI_CLI_PROFILE=tuanta2021
  export OCI_CLI_AUTH=security_token
  if oci_works; then
    return 0
  fi
  return 1
}

need_oci() {
  if [[ "${OCI_SESSION_INHERITED:-}" == 1 ]]; then
    if oci_works; then
      return 0
    fi
    echo "Phiên OCI của lệnh gọi đã hết." >&2
    exit 10
  fi
  if pick_oci_auth; then
    return 0
  fi
  echo "NEED_OCI_AUTH"
  echo "Phiên OCI tạm thời hết hạn. Trình duyệt sẽ mở để đăng nhập tenancy tuanta2021."
  export OCI_CLI_PROFILE="$OCI_SETUP_PROFILE"
  export OCI_CLI_AUTH=security_token
  # session authenticate must keep stdin; the oci() wrapper closes it.
  command oci session authenticate \
    --region ap-singapore-1 \
    --tenancy-name tuanta2021 \
    --profile-name "$OCI_SETUP_PROFILE"
  OCI_SESSION_STARTED=1
  if oci_works; then
    echo "Đã lấy phiên OCI tạm thời."
    return 0
  fi
  echo "Chưa lấy được phiên OCI. Chạy lại lệnh này sau khi đăng nhập xong." >&2
  exit 10
}

# Keep kubectl usable after a temporary session is revoked, when DEFAULT still works.
pin_kubeconfig_default() {
  local file=$1
  local prev_profile="${OCI_CLI_PROFILE:-}"
  local prev_auth="${OCI_CLI_AUTH-}"
  [[ -f "$file" ]] || return 0
  unset OCI_CLI_AUTH || true
  export OCI_CLI_PROFILE=DEFAULT
  if oci_works; then
    python3 - "$file" <<'PY'
import re, sys
path = sys.argv[1]
text = open(path).read()
text2, n = re.subn(
    r"(name: OCI_CLI_PROFILE\n\s+value: )\S+",
    r"\1DEFAULT",
    text,
    count=1,
)
if n:
    open(path, "w").write(text2)
PY
  fi
  if [[ -n "$prev_profile" ]]; then
    export OCI_CLI_PROFILE="$prev_profile"
  fi
  if [[ -n "$prev_auth" ]]; then
    export OCI_CLI_AUTH="$prev_auth"
  else
    unset OCI_CLI_AUTH || true
  fi
}

oci_session_revoke() {
  if [[ "${OCI_SESSION_INHERITED:-}" == 1 ]]; then
    return 0
  fi
  if [[ "$OCI_SESSION_STARTED" -eq 1 ]]; then
    command oci --profile "$OCI_SETUP_PROFILE" session terminate </dev/null >/dev/null 2>&1 || true
    echo "Đã huỷ phiên OCI tạm."
    OCI_SESSION_STARTED=0
  fi
}
