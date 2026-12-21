#!/usr/bin/env bash
# WireGuard di prova sul Rocky che fa girare Note Spese (da root).
#
#   ./wireguard-prova.sh server                 una volta: chiavi, wg0, firewall
#   ./wireguard-prova.sh telefono <nome> <n>    un dispositivo: profilo + QR
#                                               (n = 2..254, indirizzo nel tunnel)
#
# Rete dell'ufficio 168.68.88.0/24, server Note Spese 168.68.88.227:8081.
# Rete del tunnel 10.47.20.0/24 (non 10.88.x: è la rete predefinita di Podman).
set -euo pipefail

IP_PUBBLICO="METTI.QUI.IP.PUBBLICO"   # IP fisso dell'ufficio
PORTA_WG=51820                        # già inoltrata dal router a questo server
RETE_UFFICIO="168.68.88.0/24"
TUNNEL="10.47.20"
DIR=/etc/wireguard

umask 077
mkdir -p "$DIR/dispositivi"

case "${1:-}" in
server)
    command -v wg >/dev/null || dnf install -y wireguard-tools
    [ -f "$DIR/server.key" ] || wg genkey > "$DIR/server.key"
    wg pubkey < "$DIR/server.key" > "$DIR/server.pub"
    cat > "$DIR/wg0.conf" <<EOF
[Interface]
Address = $TUNNEL.1/24
ListenPort = $PORTA_WG
PrivateKey = $(cat "$DIR/server.key")
EOF
    # porta di WireGuard; il tunnel entra nella zona "internal" con la 8081 aperta
    firewall-cmd --permanent --add-port=$PORTA_WG/udp
    firewall-cmd --permanent --zone=internal --add-interface=wg0
    firewall-cmd --permanent --zone=internal --add-port=8081/tcp
    # per la prova basta questo: il server WireGuard è la stessa macchina di
    # Note Spese. Per raggiungere altre macchine dell'ufficio (la VM WireGuard
    # su Proxmox) serviranno ip_forward e una policy di firewalld con masquerade.
    firewall-cmd --reload
    systemctl enable --now wg-quick@wg0
    wg show
    ;;
telefono)
    NOME="${2:?nome del dispositivo, es. angelo-telefono}"
    N="${3:?numero 2..254, es. 2}"
    wg genkey > "$DIR/dispositivi/$NOME.key"
    wg pubkey < "$DIR/dispositivi/$NOME.key" > "$DIR/dispositivi/$NOME.pub"
    cat >> "$DIR/wg0.conf" <<EOF

[Peer]
# $NOME
PublicKey = $(cat "$DIR/dispositivi/$NOME.pub")
AllowedIPs = $TUNNEL.$N/32
EOF
    cat > "$DIR/dispositivi/$NOME.conf" <<EOF
[Interface]
PrivateKey = $(cat "$DIR/dispositivi/$NOME.key")
Address = $TUNNEL.$N/32

[Peer]
PublicKey = $(cat "$DIR/server.pub")
Endpoint = $IP_PUBBLICO:$PORTA_WG
# solo l'ufficio passa nel tunnel, internet resta diretto
AllowedIPs = $RETE_UFFICIO, $TUNNEL.0/24
PersistentKeepalive = 25
EOF
    # aggiunge il dispositivo senza far cadere gli altri
    wg syncconf wg0 <(wg-quick strip wg0)
    echo "Profilo: $DIR/dispositivi/$NOME.conf"
    if command -v qrencode >/dev/null; then
        qrencode -t ansiutf8 < "$DIR/dispositivi/$NOME.conf"
    else
        echo "Per il QR: dnf install -y epel-release && dnf install -y qrencode"
    fi
    ;;
*)
    sed -n '2,10p' "$0"
    exit 1
    ;;
esac
