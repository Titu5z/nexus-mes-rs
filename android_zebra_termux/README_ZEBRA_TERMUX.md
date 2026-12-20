# Android Zebra Vonalkód Olvasó & Leltár Kliens (Termux + Mobil Web UI)

Ez a modul kifejezetten **Android alapú Zebra ipari adatgyűjtő terminálokhoz** (`TC21`, `TC26`, `TC52`, `MC3300`, `ET40` stb.) készült, **külső internetkapcsolat és felhő nélkül**, tisztán helyi Wi-Fi (LAN) hálózaton működik együtt a `nexus-server.exe` központi szerverrel.

Kétféleképpen is használható — igény szerint:

---

## 1. opció: Natív Python alkalmazás Android Termux alatt (Ajánlott raktári használatra)

A [`nexus_zebra_scanner.py`](nexus_zebra_scanner.py) kizárólag Python 3 standard könyvtárakat használ (nincs `pip` csomagfüggőség, offline környezetben is gond nélkül indul).

### Telepítés Termuxban
1. Telepítsd a Termux alkalmazást (F-Droid / GitHub kiadásból) az Android Zebra készülékre.
2. Másold fel az `android_zebra_termux` mappát a készülékre, vagy futtasd:
   ```bash
   chmod +x install_termux.sh
   ./install_termux.sh
   ```
3. Indítás:
   ```bash
   python nexus_zebra_scanner.py --server http://192.168.1.50:8080 --device Zebra-TC21-01
   ```
   *(vagy telepítés után egyszerűen: `nexus-scan`)*

### Fő funkciók Termuxban
- **QR belépőkártya (`MESQR:...`) vagy felhasználónév/PIN** bejelentkezés (pl. `raktar` / `rak123`).
- **Leltár munkamenet választása vagy új nyitása** (`LELT-YYYYMMDD-XX`).
- **Gyors leltár szkennelő hurok**:
  - Kezeli a tételkód vonalkódokat (`VSZ-KSZ-600A`),
  - LOT/sarzs vonalkódokat (`LOT-2026-01`),
  - összetett kódokat (`VSZ-KSZ-600A|LOT-2026-01|KULSO-RAKT`),
  - valamint raktárváltó parancsvonalkódokat (`WH:KULSO-RAKT`, `WH:FOKESZLET`).
  - `:auto` paranccsal bekapcsolható a **gyors +1 darabos folyamatos csipogtatás** külön mennyiségbeütés nélkül.
- **Offline raktári puffer:** ha a raktár sarkában elmegy a Wi-Fi, a szkennelések lokálisan eltárolódnak (`~/.nexus_zebra_queue.json`), majd visszatéréskor `X-Client-Event-Id` duplikációvédelemmel szinkronizálódnak.
- **Haptikus visszajelzés:** ha a `Termux:API` csomag is fent van, sikeres és hibás olvasásnál eltérő rezgéssel jelez.

---

## 2. opció: Beépített Zebra Érintőképernyős Web App (`http://<SZERVER_IP>:8080/scanner`)

A `nexus-server.exe` beépítve kiszolgál egy sötét módú, nagy gombos mobil webes leltározót is a **`/scanner`** (és `/zebra`) címen. Bármely Zebra Chrome vagy Enterprise Browser azonnal megnyithatja, saját `localStorage` offline várólistával és hangjelzéssel rendelkezik.

---

## Zebra DataWedge Beállítás (Hardveres sárga olvasógombhoz)

A Zebra eszköz **DataWedge** alkalmazásában (vagy a `Profile0 (default)` profilban):
1. **Keystroke output** → **Enabled** (bekapcsolva).
2. **Basic data formatting** → **Send ENTER key** (bekapcsolva!) — így minden vonalkódolvasás automatikusan elküldi a sort mind a Termuxban, mind a `/scanner` webes felületen.
3. Ha `MESQR:...` QR-kódokat használtok, ellenőrizd, hogy a DataWedge **QR Code** dekóder engedélyezve legyen.
