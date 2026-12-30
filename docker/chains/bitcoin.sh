#!/bin/bash
# Keeps the local regtest chain across a hard stop of Docker.
#
# Bitcoin Core writes each block to blocks/blk*.dat at once but keeps the block index and
# the UTXO set in memory until a periodic flush or a clean shutdown. After a hard stop the
# node can come back at an older height, and custodyd would reverse deposits.
#
# This wrapper rebuilds the index from the block files after any unclean stop. The rebuild
# runs on a private loopback port, so custodyd never reads a half-built chain.
set -u

DATA="${BITCOIN_DATA:-/home/bitcoin/.bitcoin}"
NET="$DATA/regtest"
CLEAN="$NET/durable.clean"
TIP="$NET/durable.tip"

log() { echo "durable-bitcoin: $*"; }

if [ "$(id -u)" = "0" ]; then
  mkdir -p "$DATA"
  chmod 700 "$DATA"
  chown -R bitcoin:bitcoin "$DATA"
  exec gosu bitcoin bash "$0" "$@"
fi

ARGS=("$@" "-datadir=$DATA" "-persistmempool=1" "-listen=0")
AUTH=()
PRIVATE=("-datadir=$DATA" "-persistmempool=1" "-listen=0")
for arg in "$@"; do
  case "$arg" in
    -rpcuser=* | -rpcpassword=*) AUTH+=("$arg"); PRIVATE+=("$arg") ;;
    # These accumulate instead of overriding, so the private run must not get them.
    -rpcbind=* | -rpcallowip=* | -rpcport=* | -printtoconsole*) ;;
    *) PRIVATE+=("$arg") ;;
  esac
done

PORT=18443
PID=""
STOPPING=0

cli() { bitcoin-cli -datadir="$DATA" -regtest -rpcport="$PORT" "${AUTH[@]}" "$@"; }

on_term() {
  STOPPING=1
  [ -n "$PID" ] && kill -TERM "$PID" 2>/dev/null
}
trap on_term TERM INT

# Wait for bitcoind even when a signal interrupts `wait`.
reap() {
  local rc
  wait "$PID"
  rc=$?
  while kill -0 "$PID" 2>/dev/null; do
    wait "$PID"
    rc=$?
  done
  PID=""
  return "$rc"
}

# Start bitcoind and wait until blocks and mempool are fully loaded.
start() {
  bitcoind "$@" &
  PID=$!
  until cli getmempoolinfo 2>/dev/null | grep -q '"loaded": true'; do
    if ! kill -0 "$PID" 2>/dev/null; then
      reap
      return 1
    fi
    sleep 0.2
  done
}

stop() {
  kill -TERM "$PID" 2>/dev/null
  reap
}

record_tip() {
  local height hash
  height=$(cli getblockcount) || return 1
  hash=$(cli getblockhash "$height") || return 1
  echo "$height $hash" > "$TIP.tmp" && sync "$TIP.tmp" && mv "$TIP.tmp" "$TIP"
}

# Stay up without serving, so the reason remains in the log and nothing reads a short chain.
halt() {
  log "ERROR: $*"
  log "not serving RPC. Inspect $NET; remove $TIP only if the shorter chain is intended."
  while [ "$STOPPING" = 0 ]; do
    sleep 5 &
    wait $!
  done
  exit 1
}

if [ ! -f "$CLEAN" ] && [ -f "$NET/blocks/blk00000.dat" ]; then
  log "no clean shutdown recorded; rebuilding the block index from block files"
  PORT=18543
  start "${PRIVATE[@]}" -reindex -rpcport="$PORT" -disablewallet -printtoconsole=0 || {
    log "rebuild failed; see $NET/debug.log"
    exit 1
  }
  [ "$STOPPING" = 1 ] && { reap; exit 0; }
  height=$(cli getblockcount)
  if [ -f "$TIP" ]; then
    read -r want_height want_hash < "$TIP"
    have=$(cli getblockhash "$want_height" 2>/dev/null)
    if [ "$have" != "$want_hash" ]; then
      stop
      halt "rebuilt chain ends at $height and lacks block $want_height ($want_hash)"
    fi
  fi
  record_tip
  stop || { log "rebuild did not shut down cleanly"; exit 1; }
  log "rebuilt chain at height $height"
  PORT=18443
fi
[ "$STOPPING" = 1 ] && exit 0

# Open every wallet, which also puts its unconfirmed transactions back in the mempool.
WALLETS=()
for w in "$NET"/wallets/*/wallet.dat; do
  [ -f "$w" ] && WALLETS+=("-wallet=$(basename "$(dirname "$w")")")
done

rm -f "$CLEAN"
sync "$DATA"
start "${ARGS[@]}" "${WALLETS[@]}" || { log "bitcoind failed to start"; exit 1; }
log "serving at height $(cli getblockcount)"

last_tip=""
last_pool=""
while kill -0 "$PID" 2>/dev/null; do
  tip=$(cli getbestblockhash 2>/dev/null)
  if [ -n "$tip" ] && [ "$tip" != "$last_tip" ]; then
    if record_tip; then
      last_tip=$tip
    fi
  fi
  pool=$(cli getrawmempool 2>/dev/null | md5sum)
  if [ -n "$tip" ] && [ "$pool" != "$last_pool" ] && cli savemempool > /dev/null 2>&1; then
    last_pool=$pool
  fi
  sleep 1 &
  wait $!
done

reap
rc=$?
if [ "$rc" = 0 ]; then
  touch "$CLEAN"
  sync -f "$DATA"
  log "clean shutdown"
else
  log "bitcoind exited with $rc; the index will be rebuilt on the next start"
fi
exit "$rc"
