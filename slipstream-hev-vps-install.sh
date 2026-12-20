#!/usr/bin/env bash
set -Eeuo pipefail

# Slipstream + HEV SOCKS5 Server installer for Ubuntu 22.04/24.04
# Builds Slipstream from Mygod/slipstream-rust and HEV SOCKS5 Server from heiher.

SLIPSTREAM_REPO="${SLIPSTREAM_REPO:-https://github.com/Mygod/slipstream-rust.git}"
HEV_REPO="${HEV_REPO:-https://github.com/heiher/hev-socks5-server.git}"
BUILD_ROOT="/usr/local/src/tunnel-stack"
SLIPSTREAM_BIN="/usr/local/bin/slipstream-server"
HEV_BIN="/usr/local/bin/hev-socks5-server"
SLIPSTREAM_USER="slipstream"
HEV_USER="hevproxy"
SLIPSTREAM_DIR="/etc/slipstream"
HEV_DIR="/etc/hev-socks5-server"
SLIPSTREAM_CONFIG="${SLIPSTREAM_DIR}/server.env"
HEV_CONFIG="${HEV_DIR}/server.yml"

log(){ printf '\n[INFO] %s\n' "$*"; }
warn(){ printf '\n[WARN] %s\n' "$*" >&2; }
die(){ printf '\n[ERROR] %s\n' "$*" >&2; exit 1; }

[[ ${EUID} -eq 0 ]] || die "Run as root: sudo bash $0"
[[ -r /etc/os-release ]] || die "Cannot identify Linux distribution."
. /etc/os-release
[[ "${ID:-}" == ubuntu ]] || die "This installer currently supports Ubuntu only. Detected: ${PRETTY_NAME:-unknown}"
case "${VERSION_ID:-}" in 22.04|24.04) ;; *) die "Supported Ubuntu versions are 22.04 and 24.04. Detected: ${VERSION_ID:-unknown}" ;; esac

command -v systemctl >/dev/null || die "systemd is required."

if [[ "${1:-}" == "status" ]]; then
  systemctl --no-pager --full status slipstream-server.service hev-socks5-server.service || true
  exit 0
fi

if [[ "${1:-}" == "logs" ]]; then
  journalctl -u slipstream-server -u hev-socks5-server -n 150 --no-pager
  exit 0
fi

if [[ "${1:-}" == "uninstall" ]]; then
  read -r -p "Remove both services and binaries? Configuration and keys will be retained. [y/N] " ans
  [[ "$ans" =~ ^[Yy]$ ]] || exit 0
  systemctl disable --now slipstream-server hev-socks5-server 2>/dev/null || true
  rm -f /etc/systemd/system/slipstream-server.service /etc/systemd/system/hev-socks5-server.service
  rm -f "$SLIPSTREAM_BIN" "$HEV_BIN"
  systemctl daemon-reload
  log "Services and binaries removed. Configurations and TLS keys remain in $SLIPSTREAM_DIR and $HEV_DIR."
  exit 0
fi

log "Detected ${PRETTY_NAME}. Installing build dependencies."
export DEBIAN_FRONTEND=noninteractive
apt-get update
apt-get install -y --no-install-recommends \
  ca-certificates curl git build-essential make cmake pkg-config clang \
  libssl-dev openssl iproute2 iptables ufw

# Install current stable Rust using rustup if it is not already present.
if ! command -v rustup >/dev/null 2>&1; then
  log "Installing Rust toolchain."
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
fi
export PATH="/root/.cargo/bin:$PATH"
rustup toolchain install stable --profile minimal
rustup default stable
command -v cargo >/dev/null || die "Cargo installation failed."

read -r -p "Tunnel DNS domain (for example ns.example.com): " DOMAIN
[[ "$DOMAIN" =~ ^[A-Za-z0-9.-]+$ && "$DOMAIN" == *.* && "$DOMAIN" != .* && "$DOMAIN" != *. ]] || die "Enter a valid DNS name such as ns.example.com."
read -r -p "Slipstream UDP listen port [53]: " DNS_PORT
DNS_PORT="${DNS_PORT:-53}"
[[ "$DNS_PORT" =~ ^[0-9]+$ ]] && (( DNS_PORT >= 1 && DNS_PORT <= 65535 )) || die "Invalid UDP port."
read -r -p "HEV SOCKS5 local port [1080]: " SOCKS_PORT
SOCKS_PORT="${SOCKS_PORT:-1080}"
[[ "$SOCKS_PORT" =~ ^[0-9]+$ ]] && (( SOCKS_PORT >= 1024 && SOCKS_PORT <= 65535 )) || die "SOCKS port must be between 1024 and 65535."
read -r -p "HEV SOCKS5 workers [4]: " WORKERS
WORKERS="${WORKERS:-4}"
[[ "$WORKERS" =~ ^[0-9]+$ ]] && (( WORKERS >= 1 && WORKERS <= 64 )) || die "Workers must be between 1 and 64."

if ss -H -lun "sport = :${DNS_PORT}" | grep -q .; then
  die "UDP port ${DNS_PORT} is already in use. Stop the conflicting DNS service or choose another port."
fi

log "Creating service accounts and directories."
getent passwd "$SLIPSTREAM_USER" >/dev/null || useradd --system --home "$SLIPSTREAM_DIR" --shell /usr/sbin/nologin "$SLIPSTREAM_USER"
getent passwd "$HEV_USER" >/dev/null || useradd --system --home "$HEV_DIR" --shell /usr/sbin/nologin "$HEV_USER"
install -d -o root -g "$SLIPSTREAM_USER" -m 0750 "$SLIPSTREAM_DIR"
install -d -o root -g "$HEV_USER" -m 0750 "$HEV_DIR"
install -d -m 0755 "$BUILD_ROOT"

log "Building Slipstream server from ${SLIPSTREAM_REPO}."
if [[ -d "$BUILD_ROOT/slipstream-rust/.git" ]]; then
  git -C "$BUILD_ROOT/slipstream-rust" fetch --depth 1 origin
  git -C "$BUILD_ROOT/slipstream-rust" reset --hard FETCH_HEAD
else
  git clone --depth 1 "$SLIPSTREAM_REPO" "$BUILD_ROOT/slipstream-rust"
fi
(
  cd "$BUILD_ROOT/slipstream-rust"
  cargo build --release -p slipstream-server
)
SLIPSTREAM_BUILT="$BUILD_ROOT/slipstream-rust/target/release/slipstream-server"
[[ -x "$SLIPSTREAM_BUILT" ]] || die "Slipstream server binary was not produced."
install -o root -g root -m 0755 "$SLIPSTREAM_BUILT" "$SLIPSTREAM_BIN"

log "Building HEV SOCKS5 Server from ${HEV_REPO}."
if [[ -d "$BUILD_ROOT/hev-socks5-server/.git" ]]; then
  git -C "$BUILD_ROOT/hev-socks5-server" fetch --depth 1 origin
  git -C "$BUILD_ROOT/hev-socks5-server" reset --hard FETCH_HEAD
else
  git clone --depth 1 --recursive "$HEV_REPO" "$BUILD_ROOT/hev-socks5-server"
fi
git -C "$BUILD_ROOT/hev-socks5-server" submodule update --init --recursive
(
  cd "$BUILD_ROOT/hev-socks5-server"
  make
)
HEV_BUILT="$BUILD_ROOT/hev-socks5-server/bin/hev-socks5-server"
[[ -x "$HEV_BUILT" ]] || die "HEV SOCKS5 server binary was not produced. Check the upstream build output."
install -o root -g root -m 0755 "$HEV_BUILT" "$HEV_BIN"

log "Creating or retaining TLS certificate and private key."
CERT_FILE="${SLIPSTREAM_DIR}/server.crt"
KEY_FILE="${SLIPSTREAM_DIR}/server.key"
CERT_MATCH=false
if [[ -s "$CERT_FILE" && -s "$KEY_FILE" ]]; then
  if openssl x509 -in "$CERT_FILE" -noout -ext subjectAltName 2>/dev/null | grep -Fq "DNS:${DOMAIN}"; then
    CERT_MATCH=true
  fi
fi
if [[ "$CERT_MATCH" != true ]]; then
  openssl req -x509 -newkey rsa:2048 -sha256 -days 825 -nodes \
    -keyout "$KEY_FILE" -out "$CERT_FILE" \
    -subj "/CN=${DOMAIN}" -addext "subjectAltName=DNS:${DOMAIN}"
fi
chown root:"$SLIPSTREAM_USER" "$CERT_FILE" "$KEY_FILE"
chmod 0640 "$CERT_FILE" "$KEY_FILE"

log "Writing HEV SOCKS5 configuration."
cat > "$HEV_CONFIG" <<YAML
main:
  workers: ${WORKERS}
  port: ${SOCKS_PORT}
  listen-address: '127.0.0.1'
  udp-port: 0
misc:
  limit-nofile: 65535
  log-level: info
YAML
chown root:"$HEV_USER" "$HEV_CONFIG"
chmod 0640 "$HEV_CONFIG"

log "Writing Slipstream configuration."
cat > "$SLIPSTREAM_CONFIG" <<ENV
DOMAIN='${DOMAIN}'
DNS_PORT='${DNS_PORT}'
CERT_FILE='${CERT_FILE}'
KEY_FILE='${KEY_FILE}'
SOCKS_PORT='${SOCKS_PORT}'
ENV
chown root:"$SLIPSTREAM_USER" "$SLIPSTREAM_CONFIG"
chmod 0640 "$SLIPSTREAM_CONFIG"

log "Creating systemd services."
cat > /etc/systemd/system/hev-socks5-server.service <<UNIT
[Unit]
Description=HEV SOCKS5 Server with UDP-over-TCP support
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
User=${HEV_USER}
Group=${HEV_USER}
ExecStart=${HEV_BIN} ${HEV_CONFIG}
Restart=on-failure
RestartSec=3
LimitNOFILE=65535
NoNewPrivileges=true
PrivateTmp=true
ProtectSystem=strict
ProtectHome=true

[Install]
WantedBy=multi-user.target
UNIT

cat > /etc/systemd/system/slipstream-server.service <<UNIT
[Unit]
Description=Slipstream DNS Tunnel Server
After=network-online.target hev-socks5-server.service
Wants=network-online.target
Requires=hev-socks5-server.service

[Service]
Type=simple
User=${SLIPSTREAM_USER}
Group=${SLIPSTREAM_USER}
EnvironmentFile=${SLIPSTREAM_CONFIG}
ExecStart=${SLIPSTREAM_BIN} --dns-listen-host=0.0.0.0 --dns-listen-port=${DNS_PORT} --target-address=127.0.0.1:${SOCKS_PORT} --domain=${DOMAIN} --cert=${CERT_FILE} --key=${KEY_FILE} --reset-seed=${SLIPSTREAM_DIR}/reset-seed
Restart=on-failure
RestartSec=3
LimitNOFILE=65535
AmbientCapabilities=CAP_NET_BIND_SERVICE
CapabilityBoundingSet=CAP_NET_BIND_SERVICE
NoNewPrivileges=true
PrivateTmp=true
ProtectSystem=strict
ProtectHome=true
ReadWritePaths=${SLIPSTREAM_DIR}

[Install]
WantedBy=multi-user.target
UNIT

systemctl daemon-reload
systemctl enable --now hev-socks5-server.service
systemctl enable --now slipstream-server.service

log "Configuring host firewall for UDP ${DNS_PORT}."
if command -v ufw >/dev/null && ufw status | grep -q 'Status: active'; then
  ufw allow "${DNS_PORT}/udp" || true
else
  iptables -C INPUT -p udp --dport "$DNS_PORT" -j ACCEPT 2>/dev/null || iptables -I INPUT -p udp --dport "$DNS_PORT" -j ACCEPT
  if command -v netfilter-persistent >/dev/null; then netfilter-persistent save || true; fi
  warn "If your VPS provider has a separate cloud firewall, also allow inbound UDP ${DNS_PORT}."
fi

sleep 2
if ! systemctl is-active --quiet hev-socks5-server; then
  journalctl -u hev-socks5-server -n 60 --no-pager || true
  die "HEV SOCKS5 service did not start."
fi
if ! systemctl is-active --quiet slipstream-server; then
  journalctl -u slipstream-server -n 60 --no-pager || true
  die "Slipstream service did not start."
fi

cat <<INFO

============================================================
INSTALLATION COMPLETED
============================================================
Ubuntu:             ${PRETTY_NAME}
Tunnel domain:      ${DOMAIN}
Slipstream UDP:     ${DNS_PORT}
HEV SOCKS5:         127.0.0.1:${SOCKS_PORT}
HEV UDP relay:      UDP-over-TCP extension supported

Services:
  systemctl status hev-socks5-server
  systemctl status slipstream-server
  journalctl -u hev-socks5-server -u slipstream-server -f

Management:
  bash $0 status
  bash $0 logs
  bash $0 uninstall

IMPORTANT:
1. Create/verify an NS or A record so ${DOMAIN} resolves to this VPS as required by your DNS setup.
2. Allow inbound UDP ${DNS_PORT} in your VPS provider firewall.
3. Configure the Android client to use this same domain and the matching certificate.
4. Set HEV client UDP mode to TCP to use HEV's FWD UDP extension.
5. This installer does not alter SSH, DNS resolver, or existing firewall defaults.
============================================================
INFO
