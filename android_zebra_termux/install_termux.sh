#!/data/data/com.termux/files/usr/bin/bash
set -e
echo "=== MES Android Zebra Termux Telepítő ==="
pkg update -y
pkg install -y python
# Opcionális Termux API a rezgéses visszajelzéshez (ha a Termux:API APK is telepítve van):
pkg install -y termux-api || true

mkdir -p "$HOME/bin"
cp -f nexus_zebra_scanner.py "$HOME/bin/nexus-scan"
chmod +x "$HOME/bin/nexus-scan"

echo ""
echo "Telepítés kész!"
echo "Indítás bárhonnan:  nexus-scan --server http://<SZERVER_IP>:8080"
echo "Vagy közvetlenül:    python nexus_zebra_scanner.py"
