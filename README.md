# MES — Gyártásirányítási Rendszer (`Készítette: Titusz&AG`)

Natív Windows környezetre fejlesztett, internetkapcsolat nélkül (helyi hálózaton / LAN-on) is teljes körűen működő ipari **MES** (Manufacturing Execution System) és opcionális **OLM** (Online Munkaügyi Jelenlét) rendszer Rust nyelven (`Axum` + `SQLite WAL` + `egui/eframe`).

Részletes felhasználói és üzemeltetési leírás: **[docs/FELHASZNALOI_ES_UZEMELTETESI_KEZIKONYV.md](docs/FELHASZNALOI_ES_UZEMELTETESI_KEZIKONYV.md)**

---

## Üzemi felépítés (Alapértelmezett gyártopológia)

| Csarnok | Üzemek (`plants`) | Példa gépcsoportok (`workstations`) |
|---|---|---|
| **Fő Gyártócsarnok** (`CSARNOK-FO`) | **Befúvó** (`BEFUVO`) | `BEF-01` — Befúvó Szerelősor #1 |
| **Fő Gyártócsarnok** (`CSARNOK-FO`) | **Idom** (`IDOM`) | `IDM-LO`, `IDM-HE`, `IDM-ZI` — Lemezolló, Hengerítés, Ziknizés |
| **Fő Gyártócsarnok** (`CSARNOK-FO`) | **Légkezelő** (`LEGKEZELO`) | `LEG-01` — Légkezelő Összeszerelő |
| **Fő Gyártócsarnok** (`CSARNOK-FO`) | **Doboz** (`DOBOZ`) | `DOB-01` — Doboz Gyártósor |
| **Fő Gyártócsarnok** (`CSARNOK-FO`) | **Klímagerenda** (`KLIMA`) | `KLI-BO` — Klímagerenda Bordázó |
| **Fő Gyártócsarnok** (`CSARNOK-FO`) | **Hangcsillapítás** (`HANG`) | `HNG-01` — Hangcsillapító Gyártósor |
| **Fő Gyártócsarnok** (`CSARNOK-FO`) | **Raklapozó** (`RAKLAP`) | `RAK-01` — Raklapozó Állomás |
| **Kinti Csarnok (Külső Raktár)** (`CSARNOK-KULSO`) | **Külső Raktár** (`KULSO-RAKT`) | `KULSO-RAKT` — Külső Raktár Átadó |

Az üzemek, csarnokok, gépcsoportok és szünetek az Admin felületen szabadon bővíthetők, átnevezhetők, törölhetők/inaktiválhatók, a folyamattérkép elrendezése pedig egérrel húzva menthető.

---

## Fő funkciók és modulok

- **Teljesen magyar nyelvű felület & 45 választható színséma:** `North-Abyss/ui-themes` ihletésű 45 téma élő előnézettel és Admin oldali központi alapértelmezett mentéssel (WebSocketen szinkronizálva minden kliensre), Kompakt/Szellős móddal.
- **Dolgozói Lejelentő Terminál:**
  - Többpéldányos asztali kliens; QR belépőkártyás (`MESQR:...`) és RFID gyors belépés.
  - Üzemrészhez/csarnokhoz kötött munkalistázás, többkezes (csapatos) munkavégzés, SMED átszerelés-mérés, érintésbarát darabszám-léptetők (`-10`, `-1`, `+1`, `+10`, `Max`).
  - Hálózati hiba esetén **helyi offline sor (`offline_queue.json`)**, amely visszakapcsolódáskor automatikusan szinkronizál.
  - 1-kattintásos **Gép meghibásodott** vészjelzés + magyar nyelvű hibabejelentő ablak.
- **Minőségbiztosítás, LOT Nyomon Követés & Kompetenciák:**
  - **MEO Első Darab Ellenőrzés (FAI)** PIN/QR jóváhagyással kulcsműveletekhez.
  - **Teljes Sarzs / LOT & Gyártási Nyomon Követés** (raktármozgások + gyártási lejelentések láncolva).
  - **Szerszámkalibráció & Ciklusszámláló** (`Megfelelő`, `Kalibráció lejárt`, `Ciklusszám elérve`).
  - **Operátori Kompetencia-mátrix**: képesítéshez kötött munkakezdés (`require_competency`).
- **OLM Munkaügyi Integráció & Kapurendszer Webhook:**
  - Bejövő kapuesemény API (`POST /api/v1/olm/gate-event`, `X-OLM-API-Key` fejléccel): belépéskor automatikus OLM jelenlét, kilépéskor a bennragadt munkák automatikus lezárása `0` jó darabbal és értesítéssel.
  - Műszakszünetek automatikus időlevonása és műszakvezetői állásidő-jóváhagyás.
- **Üzemtérkép, Műszakvezetői Felügyelet & Öntanuló Taktidő:**
  - Interaktív SCADA folyamattérkép animált adatáramlással, csarnok/üzem alapú elrendezés-mentéssel, LAN IP automatikus felismeréssel.
  - Műszakvezetői összkép saját üzeme dolgozóiról, OEE/MTTR/MTBF mutatók, Pareto, 24h hőtérkép, Zebra ZPL (TCP 9100) QR címkenyomtatás, Zoom/Pan Rajztár.
- **Biztonság, Automata Mentés, ERP Watch Folder, LAN Frissítő & AI Konzol:**
  - `Argon2id` jelszó/PIN hash, `AES-256-GCM` PII titkosítás, megmásíthatatlan `SHA-256` Audit Napló + `logs/mes_server.log`.
  - Ütemezett SQLite `VACUUM INTO` mentés (`backups/`) és QAD/ERP CSV mappafigyelő (`erp_inbox/` -> `erp_outbox/`).
  - Helyi hálózati kliensfrissítő (`updates/nexus-client.exe` + SHA-256 ellenőrzés + 1-kattintásos visszaállítás).
  - Kapcsolható **AI Üzemi Asszisztens** (helyi `.gguf` modell vagy OpenRouter API, valós DB-kontextussal + Admin jóváhagyású Dev-AI build/terítés kapuval).

---

## Rendszerkövetelmények és Fordítás (Windows)

```powershell
# Rust (GNU MinGW-w64 toolchain ajánlott Windows-on):
rustup default stable-x86_64-pc-windows-gnu

# Tesztek futtatása:
cargo test --workspace

# Kiadási (release) binárisok fordítása:
cargo build --release --workspace
```

Kiadási fájlok:
- Szerver: `target\release\nexus-server.exe`
- Kliens: `target\release\nexus-client.exe`

---

## Alapértelmezett próba fiókok

| Szerepkör | Felhasználónév | Jelszó | PIN | Alap üzem |
|---|---|---|---|---|
| **Rendszer Admin** | `admin` | `admin123` | `0000` | `IDOM` |
| **Műszakvezető** | `vezeto` | `vezeto123` | `1111` | `IDOM` |
| **Operátor 1** | `kg-78` | `1234` | `7878` | `IDOM` |
| **Operátor 2** | `kg-51` | `1234` | `5151` | `BEFUVO` |
| **Technológus** | `tervezo` | `terv123` | `2222` | `LEGKEZELO` |
| **Raktáros** | `raktar` | `rak123` | `3333` | `KULSO-RAKT` |

---

## Verziókövetés és GitHub Kiadás

Új verzió kiadásához használd a projekt gyökerében található `release_es_push.ps1` segédszkriptet (automatikusan lefuttatja a teszteket, fordítja a release exe-ket, commitol, verzió-tag-et tesz és publikál GitHub-ra + LAN frissítő mappába is másolható):

```powershell
.\release_es_push.ps1 -Version "v3.1.0" -Message "Új verzió leírása"
```
