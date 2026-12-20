<div align="center">

<img src="docs/assets/hero_banner.png" alt="MES — Rust Edition Banner" width="100%" />

<br />

[![Rust](https://img.shields.io/badge/Rust-2021_Edition-CE422B?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Backend](https://img.shields.io/badge/Server-Axum_%2B_Tokio_%2B_WS-1E293B?style=for-the-badge&logo=rust&logoColor=38BDF8)](crates/nexus-server)
[![UI](https://img.shields.io/badge/Desktop_UI-egui_%2F_eframe-0F766E?style=for-the-badge)](crates/nexus-client)
[![Database](https://img.shields.io/badge/Database-SQLite_WAL-0369A1?style=for-the-badge&logo=sqlite&logoColor=white)](crates/nexus-server/migrations)
[![Security](https://img.shields.io/badge/Security-Argon2id_%2B_AES--256--GCM-7C3AED?style=for-the-badge)](crates/nexus-core/src/crypto.rs)
[![Platform](https://img.shields.io/badge/Platform-Windows_x64_LAN_Offline-0284C7?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/Titu5z/nexus-mes-rs/releases/latest)

**Internetkapcsolat nélkül (teljesen zárt helyi hálózaton / LAN-on) is 100%-osan működő, natív Windows ipari MES (Manufacturing Execution System) és opcionális OLM (Online Munkaügyi Jelenlét) rendszer — tiszta Rust alapokon.**

*Készítette: **Titusz&AG** · Részletes leírás: [**Felhasználói és Üzemeltetési Kézikönyv →**](docs/FELHASZNALOI_ES_UZEMELTETESI_KEZIKONYV.md)*

[Képernyőképek](#vizuális-áttekintés) · [Rust Architektúra](#rust-architektúra) · [Fő Funkciók](#fő-funkciók-és-modulok) · [Gyártopológia](#üzemi-felépítés-alapértelmezett-gyártopológia) · [Telepítés & Fordítás](#rendszerkövetelmények-és-fordítás-windows) · [Próba Fiókok](#alapértelmezett-próba-fiókok)

</div>

---

## Miért Rust? (Technológiai és Üzemi Előnyök)

<table>
<tr>
<td width="160" align="center" valign="middle">
<img src="docs/assets/logo_rust_mes.png" alt="MES Rust Logo" width="136" />
</td>
<td valign="middle">

Az **MES Rust Edition** nem böngészős webapp vagy nehézkes virtuális gépben futó Java/Electron csomag: a szerver (`nexus-server.exe`) és a csarnoki terminál (`nexus-client.exe`) is **natív, memória-biztos Rust gépi kódra** fordul.

- **Zéró futásidejű szemétgyűjtés (Zero-GC):** Nincs megakadás vagy fagyás a csarnoki érintőképernyőkön (`60 FPS` `eframe`/`egui` GPU-gyorsított felület).
- **Internetmentes LAN működés + Valós idejű szinkron:** Azonnali kétirányú WebSocket értesítések, SQLite `WAL` párhuzamos írás/olvasás és automatikus kliensoldali **Offline várólista + idempotens egyeztetés**.
- **Ipari szintű adatvédelem:** `Argon2id` jelszó/PIN tárolás, `AES-256-GCM` PII és megjegyzés-titkosítás, valamint `SHA-256` hash-láncú, megmásíthatatlan audit napló.
- **Két darab hordozható `.exe`:** Nincs külső adatbázis-szerver, nincs IIS/Docker-kényszer — elég a `nexus-server.exe` és a terminálokon a `nexus-client.exe`.

</td>
</tr>
</table>

---

## Rust Architektúra

```mermaid
flowchart LR
    subgraph Csarnok ["Csarnoki Terminálok & Iroda (nexus-client.exe · egui/eframe)"]
        T1["Dolgozói Terminál<br/>Stopper · Offline Cache · QR"]
        T2["Műszakvezető & TMK<br/>Üzemtérkép · Alaprajz · PM"]
        T3["MEO Minőségellenőr<br/>Behívások · Tűrés · Zárolás"]
    end

    subgraph Server ["Központi Rust Szerver (nexus-server.exe · Axum + Tokio)"]
        API["REST API + WebSocket Hub<br/>Idempotencia · RBAC"]
        SVC["MES · MEO · OLM · Takt<br/>QAD CSV/TSV Watchdog"]
        SEC["CryptoVault<br/>Argon2id · AES-256-GCM · SHA-256"]
        DB[("SQLite WAL<br/>data/nexus_mes.db")]
    end

    subgraph Gyar ["Helyi Hálózati Perifériák"]
        PRN["Zebra ZPL Nyomtatók<br/>TCP 9100 / IPP"]
        PDF["Megosztott PDF Rajzmappa<br/>drawings_shared_dir"]
        ERP["QAD / ERP Mappák<br/>erp_inbox/ & erp_outbox/"]
    end

    T1 <-->|"HTTP + WS + Offline Queue"| API
    T2 <-->|"HTTP + WS"| API
    T3 <-->|"MEO Live Riasztás"| API
    API --> SVC
    SVC --> SEC
    SVC <--> DB
    SVC -->|"RAW ZPL / QR / Raklap"| PRN
    SVC -->|"Szerveroldali PDF Tallózó"| PDF
    SVC <-->|"Automata Szinkron"| ERP
```

### Workspace felépítése (`crates/`)

| Csomag | Feladat | Főbb modulok |
|---|---|---|
| [`crates/nexus-core`](crates/nexus-core) | Közös típusok és kriptográfia | `models.rs`, `permissions.rs`, `crypto.rs` (`AES-256-GCM`, `SHA-256`), `qr.rs`, `takt.rs`, `themes.rs` (45 színséma) |
| [`crates/nexus-server`](crates/nexus-server) | Központi Windows szerver | `Axum` API + `WsHub`, `SQLite WAL`, `mes_service`, `quality_service`, `olm_service`, `csv_engine` (QAD/ERP), `printer_service`, `watchdog` |
| [`crates/nexus-client`](crates/nexus-client) | Natív asztali terminál | `operator_view`, `dashboard_view` + `floor_map`, `meo_view`, `operations_view`, `admin_view`, `offline_queue`, `tutorial` (`F1` Súgó) |

---

## Vizuális Áttekintés

<table>
<tr>
<td width="50%" valign="top">

**1. Bejelentkezés · Üzemrész, QR/RFID & OLM**
<img src="docs/assets/screen_01_login.png" alt="Bejelentkező képernyő" width="100%" />
<sub>Valós idejű szerver-elérés ellenőrzés, üzemrész-választó, `MESQR:...` / RFID kártyás gyorsbelépés és automatikus OLM beléptetés.</sub>

</td>
<td width="50%" valign="top">

**2. Dolgozói Lejelentő Terminál & MEO Behívás**
<img src="docs/assets/screen_02_terminal.png" alt="Dolgozói Lejelentő Terminál" width="100%" />
<sub>Szerver-szinkronizált stopper, SMED átszerelés, DBJ készletfigyelés, élő MEO kérés-állapotsor és állítható szélességű műveleti lista.</sub>

</td>
</tr>
<tr>
<td width="50%" valign="top">

**3. Élő SCADA Üzemtérkép & Alaprajz Tervező**
<img src="docs/assets/screen_03_uzemterkep.png" alt="Élő Üzemtérkép és Alaprajz" width="100%" />
<sub>Animált anyagáramlás, csarnokok és gépek valós idejű állapota, `55%–260%` zoom, bal gombos mozgatás, vészkijáratok, zsilipek és kapuk.</sub>

</td>
<td width="50%" valign="top">

**4. MEO Beérkező Kérések, Tűrés & Zárolás**
<img src="docs/assets/screen_04_meo.png" alt="MEO Minőségellenőrzés és Behívások" width="100%" />
<sub>Minden MEO-snak felugró élő ellenőrzési kérés (`OPEN → CLAIMED → COMPLETED`), 1-kattintásos felvétel, tűrésmezős mérés és kaszkádolt zárolás.</sub>

</td>
</tr>
<tr>
<td width="50%" valign="top">

**5. Központi PDF Rajztár, Raktár/LOT & TMK PM**
<img src="docs/assets/screen_05_rajz_raktar.png" alt="Rajztár és Raktár nézet" width="100%" />
<sub>Helyi másolás nélküli központi PDF/SVG/PNG rajzböngésző zoommal, LOT nyomon követés, minimumkészlet-riasztás és TMK karbantartási naptár.</sub>

</td>
<td width="50%" valign="top">

**6. Rendszer Admin, RBAC & A4 QR Kártyaív**
<img src="docs/assets/screen_06_admin.png" alt="Admin Központ" width="100%" />
<sub>Teljes RBAC szerepkör-mátrix, A4 csoportos QR belépőkártya export, IP-alapú terminál elnevezés, QAD összevont CSV/TSV import és Audit lánc.</sub>

</td>
</tr>
<tr>
<td colspan="2" valign="top">

**7. Beépített Kategóriás Súgó (`F1`) & Interaktív Lépésről-Lépésre Túra**
<div align="center">
<img src="docs/assets/screen_07_sugo.png" alt="MES Súgó és Tutorial Központ" width="76%" />
</div>
<sub>Az `F1` billentyűvel bármikor megnyitható offline súgó szerepkör-specifikus túrával, kulcsszavas keresővel és gyorsbillentyű-listával.</sub>

</td>
</tr>
</table>

---

## Üzemi felépítés (Alapértelmezett gyártopológia)

| Csarnok | Üzemek (`plants`) | Munkahely / Üzemrész (`workstations`) |
|---|---|---|
| **Fő Szerelőcsarnok** (`CSARNOK-FO`) | **Szekrényszerelés** (`SZS`) | `SZS` — Szekrényszerelés |
| **Fő Szerelőcsarnok** (`CSARNOK-FO`) | **Áramellátó Egység** (`AE`) | `AE` — Áramellátó Egység |
| **Fő Szerelőcsarnok** (`CSARNOK-FO`) | **Kábelszerelés** (`KSZ`) | `KSZ` — Kábelszerelés |
| **Fő Szerelőcsarnok** (`CSARNOK-FO`) | **Vezérlőblokk** (`VB`) | `VB` — Vezérlőblokk |
| **Fő Szerelőcsarnok** (`CSARNOK-FO`) | **Sínrendszer Gyártás** (`SGY`) | `SGY` — Sínrendszer Gyártás |
| **Fő Szerelőcsarnok** (`CSARNOK-FO`) | **Védelmi Tesztelő** (`VTE`) | `VTE` — Védelmi Tesztelő |
| **Fő Szerelőcsarnok** (`CSARNOK-FO`) | **Csomagoló & Raklapozó** (`CSO`) | `CSO` — Csomagoló & Raklapozó |
| **Fő Szerelőcsarnok** (`CSARNOK-FO`) | **TMK Karbantartás** (`TMK`) | `TMK` — TMK Karbantartás |
| **Irodaház / Adminisztráció** (`CSARNOK-IRODA`) | **Iroda & Vezetőség** (`IRODA`) | `IRODA` — Iroda |
| **Kinti Csarnok (Külső Raktár)** (`CSARNOK-KULSO`) | **Külső Raktár** (`KULSO-RAKT`) | `KULSO-RAKT` — Külső Raktár |

Az üzemek, csarnokok, gépcsoportok és szünetek az Admin felületen szabadon bővíthetők, átnevezhetők, inaktiválhatók, a folyamattérkép elrendezése pedig egérrel húzva menthető.

---

## Fő funkciók és modulok

- **Teljesen magyar nyelvű felület & 45 választható színséma:** `North-Abyss/ui-themes` ihletésű 45 téma élő előnézettel és Admin oldali központi alapértelmezett mentéssel (WebSocketen szinkronizálva minden kliensre), Kompakt/Szellős móddal. Minden adattáblázat oszlopfejléce húzással átméretezhető (dupla kattintással visszaállítható).
- **Dolgozói Lejelentő Terminál:**
  - Többpéldányos asztali kliens; QR belépőkártyás (`MESQR:...`) és RFID gyors belépés.
  - Globális (ékezetfüggetlen) és oszloponkénti kereső/szűrő a műveleti listában (GYR, művelet, tételkód, megnevezés, gép/üzem, **teljesítési határidő**, státusz/megjegyzés), **kész / rendelt darabszám haladás** és valós idejű frissítés (WebSocket + 5 mp háttér-szinkron).
  - Üzemrészhez/csarnokhoz/összes üzemhez kötött munkalistázás, többkezes (csapatos) munkavégzés, SMED átszerelés-mérés, érintésbarát darabszám-léptetők (`-10`, `-1`, `+1`, `+10`, `Max`).
  - **Teljes Offline Üzemmód & Egyeztetés:** hálózati szakadás esetén a terminál a helyi gyorsítótárból (`offline_cache.json`) tovább működik, az eseményeket `offline_queue.json`-ba menti, majd a kapcsolat visszatérésekor **automatikusan és duplikációmentesen (`X-Client-Event-Id`) szinkronizál**.
  - **Nincs beragadó felhasználó:** ha ugyanaz a dolgozó egy másik terminálon lép be, az előző terminálon a munkamenet azonnal lezárul és figyelmeztetést kap.
  - **Szerveroldali IP-nyilvántartás & Terminál Elnevezés:** az Admin látja az összes csatlakozott terminál IP-címét, elnevezheti a gépeket, és a terminálok valós időben átveszik a nevüket.
  - 1-kattintásos **Gép meghibásodott** vészjelzés, **MEO Behívás (`📞 MEO Hívás`)** adott GYR-hez vagy művelethez valós idejű státuszkövetéssel, valamint szerepkör-specifikus **Súgó (`F1`)** + interaktív túra.
- **Minőségbiztosítás (MEO), Behívási Munkafolyamat, Karantén / Zárolás, LOT Nyomon Követés & Kompetenciák:**
  - **Dedikált MEO (Quality Control) Belépés & Irodai Szerepkör (`meo-01` / `MEO`, `IRODA`):**
    - **MEO Ellenőrzési Kérések / Behívás (`OPEN -> CLAIMED -> COMPLETED`):** bármely dolgozó, műszakvezető vagy admin kérhet MEO ellenőrzést konkrét művelethez vagy teljes gyártási rendeléshez (`GYR`) sürgősségi szinttel (`Normál` / `Sürgős` / `Kritikus`). A jelzés WebSocketen azonnal megjelenik **minden** MEO ellenőr képernyőjén; egyikük a **`✋ Felveszem`** gombbal lefoglalja, majd a vizsgálat mentése automatikusan **jegyzőkönyvezi és lezárja** a kérést.
    - **Próbaszerű bevizsgálás, Első darab (FAI), Tűrésmezős Mérési Jegyzőkönyv & Selejt Pareto:** ellenőrzési pontok névleges érték + min/max tűréshatárral (`OK` / `HIBA` kiértékelés), **Selejt-ok Pareto diagrammal**, nyomtatható HTML jegyzőkönyv exporttal, valamint hiba esetén 1 kattintással automatikusan **`QUALITY` hibaticket** nyitása és zárolás.
    - **Zárolás / Karantén & Kapcsolódó Tételek Kaszkádolása:** zárolható adott **Termék (Cikk)**, **Gyártás (GYR)**, **Művelet**, **Sarzs / LOT**, plusz 1 kattintással kijelölhetők a **kapcsolódó BOM alkatrészek és testvér gyártások**. Az aktív zárolás valós időben blokkolja a munkafelvételt és jó-darab lejelentést.
  - **Teljes Sarzs / LOT & Gyártási Nyomon Követés** + **Alapanyag Minimumkészlet-riasztás (`min_stock_qty`)** + **Leltározás (`Stocktake`) & Android Zebra Olvasó (`Termux` + `/scanner`)**:
    - Készlet-előtöltött vagy ad-hoc leltár munkamenetek (`LELT-YYYYMMDD-XX`), `ADD` / `SET` számlálás, automatikus eltérés-kimutatás (`STOCKTAKE_ADJ` korrekciós könyveléssel).
    - Natív **Android Zebra Termux Python alkalmazás** ([`android_zebra_termux/nexus_zebra_scanner.py`](android_zebra_termux/nexus_zebra_scanner.py)) offline várólistával és idempotens szinkronnal, valamint beépített `/scanner` érintőképernyős mobil webes felülettel Zebra DataWedge támogatással.
  - **TMK Ütemezett Megelőző Karbantartási Naptár (PM):** nap- vagy ciklusszám-alapú tervek (`OK` / `KÖZELGŐ` / `ESEDÉKES`), 1-kattintásos leigazolással és hibajegy-indítással.
  - **Szerszámkalibráció** és **Operátori Kompetencia-mátrix**.
- **OLM Munkaügyi Integráció & Kapurendszer Webhook:**
  - Bejövő kapuesemény API (`POST /api/v1/olm/gate-event`, `X-OLM-API-Key` fejléccel), műszakszünetek automatikus levonása és műszakvezetői állásidő-jóváhagyás.
- **Gyári Alaprajz & Térkép Tervező + Élő Üzemtérkép:**
  - Jogosultsághoz (`map.view` / `map.edit`) kötött építészeti térképtervező: falak/vonalak, zónák, ajtók, ablakok, vészkijáratok, zsilipek, gépek, élő státuszú terminálok és szabad elnevezések; `55%–260%` zoom és bal gombos mozgatás.
- **Központi Szerveroldali PDF Rajztár & Öngyógyító Mintaadatbázis:**
  - A műszaki rajzok (`PDF`, `SVG`, `PNG`, `JPG`) megosztott szervermappából (`drawings_shared_dir`) tallózhatók helyi kliensmásolás nélkül.
- **Hálózati Nyomtatók, Raklap Címke, QR Nyomtatás & A4 Csoportos Ív:**
  - Zebra ZPL (`RAW TCP 9100`) és `IPP` Watchdog, félkész és **Raklap-összesítő ZPL címke**, 1-kattintásos elveszett QR kártya újranyomtatás és **A4 HTML/SVG csoportos QR ív**.
- **Műszakvezetői Felügyelet, Opcionális Napi Feladatterv, Kapacitásterv, Digitális Műszakátadás & QAD / ERP Szinkron:**
  - **Opcionális Napi Műszakvezetői Feladatterv:** a műszakvezetők igény szerint összeállíthatják adott terület dolgozóinak aznapi feladatait (sorrenddel, céldarabszámmal, megjegyzéssel); a dolgozói terminálon 1 kattintással indítható, és ki is kapcsolható — nélküle minden dolgozó továbbra is szabadon választhat műveletet.
  - **Gyártási Prioritási Sorrend (`⚡ Sürgős`)**, **Heti Üzemterheltség / Kapacitásterv** (40 órás kapacitás), **Digitális Műszakátadási Napló (`DE -> DU -> EJ` + átvételi aláírás)**, Öntanuló Taktidő, ütemezett `VACUUM INTO` mentés (`backups/`), **QAD / ERP összevont CSV/TSV import** (`erp_inbox/` -> `erp_outbox/`), LAN kliensfrissítő és opcionális **AI Üzemi Asszisztens**.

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
- Szerver: `target\release\nexus-server.exe` (indításhoz: `start_server.bat`)
- Kliens: `target\release\nexus-client.exe` (többpéldányos demó: `start_multi_clients_demo.bat`)

---

## Alapértelmezett próba fiókok

| Szerepkör | Felhasználónév | Jelszó | PIN | Alap üzem |
|---|---|---|---|---|
| **Rendszer Admin** | `admin` | `admin123` | `0000` | `IRODA` |
| **Irodai Dolgozó** | `iroda-01` | `iroda123` | `6666` | `IRODA` |
| **MEO Minőségellenőr** | `meo-01` | `meo123` | `5555` | `IRODA` |
| **Technológus** | `tervezo` | `terv123` | `2222` | `IRODA` |
| **TMK Karbantartó** | `tmk-01` | `tmk123` | `4444` | `TMK` |
| **Műszakvezető** | `vezeto` | `vezeto123` | `1111` | `SZS` |
| **Operátor 1** | `kg-78` | `1234` | `7878` | `SZS` |
| **Operátor 2** | `kg-51` | `1234` | `5151` | `AE` |
| **Raktáros** | `raktar` | `rak123` | `3333` | `KULSO-RAKT` |

---

## Verziókövetés és GitHub Kiadás

Új verzió kiadásához használd a projekt gyökerében található [`release_es_push.ps1`](release_es_push.ps1) segédszkriptet (lefuttatja a teszteket, fordítja a release binárisokat, commitol, taggel és publikál GitHub-ra):

```powershell
.\release_es_push.ps1 -Version "v3.10.0" -Message "Kiadási megjegyzés" -CreateGitHubRelease
```
