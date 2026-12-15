# MES — Gyártásirányítási Rendszer (`Készítette: Titusz&AG`)

Natív Windows környezetre fejlesztett, internetkapcsolat nélkül (helyi hálózaton / LAN-on) is teljes körűen működő ipari **MES** (Manufacturing Execution System) és opcionális **OLM** (Online Munkaügyi Jelenlét) rendszer Rust nyelven (`Axum` + `SQLite WAL` + `egui/eframe`).

Részletes felhasználói és üzemeltetési leírás: **[docs/FELHASZNALOI_ES_UZEMELTETESI_KEZIKONYV.md](docs/FELHASZNALOI_ES_UZEMELTETESI_KEZIKONYV.md)**

---

## Üzemi felépítés (Alapértelmezett gyártopológia)

| Csarnok | Üzemek (`plants`) | Munkahely / Üzemrész (`workstations`) |
|---|---|---|
| **Fő Gyártócsarnok** (`CSARNOK-FO`) | **Befúvó** (`BEFUVO`) | `BEFUVO` — Befúvó |
| **Fő Gyártócsarnok** (`CSARNOK-FO`) | **Idom** (`IDOM`) | `IDOM` — Idom |
| **Fő Gyártócsarnok** (`CSARNOK-FO`) | **Légkezelő** (`LEGKEZELO`) | `LEGKEZELO` — Légkezelő |
| **Fő Gyártócsarnok** (`CSARNOK-FO`) | **Doboz** (`DOBOZ`) | `DOBOZ` — Doboz |
| **Fő Gyártócsarnok** (`CSARNOK-FO`) | **Klímagerenda** (`KLIMA`) | `KLIMA` — Klímagerenda |
| **Fő Gyártócsarnok** (`CSARNOK-FO`) | **Hangcsillapítás** (`HANG`) | `HANG` — Hangcsillapítás |
| **Fő Gyártócsarnok** (`CSARNOK-FO`) | **Raklapozó** (`RAKLAP`) | `RAKLAP` — Raklapozó |
| **Fő Gyártócsarnok** (`CSARNOK-FO`) | **TMK Karbantartás** (`TMK`) | `TMK` — TMK Karbantartás |
| **Irodaház / Adminisztráció** (`CSARNOK-IRODA`) | **Iroda & Vezetőség** (`IRODA`) | `IRODA` — Iroda |
| **Kinti Csarnok (Külső Raktár)** (`CSARNOK-KULSO`) | **Külső Raktár** (`KULSO-RAKT`) | `KULSO-RAKT` — Külső Raktár |

Az üzemek, csarnokok, gépcsoportok és szünetek az Admin felületen szabadon bővíthetők, átnevezhetők, törölhetők/inaktiválhatók, a folyamattérkép elrendezése pedig egérrel húzva menthető.

---

## Fő funkciók és modulok

- **Teljesen magyar nyelvű felület & 45 választható színséma:** `North-Abyss/ui-themes` ihletésű 45 téma élő előnézettel és Admin oldali központi alapértelmezett mentéssel (WebSocketen szinkronizálva minden kliensre), Kompakt/Szellős móddal. Minden adattáblázat oszlopfejléce húzással átméretezhető (dupla kattintással visszaállítható).
- **Dolgozói Lejelentő Terminál:**
  - Többpéldányos asztali kliens; QR belépőkártyás (`MESQR:...`) és RFID gyors belépés.
  - Globális (ékezetfüggetlen) és oszloponkénti kereső/szűrő a műveleti listában (GYR, művelet, tételkód, megnevezés, gép/üzem, **teljesítési határidő**, státusz/megjegyzés), **kész / rendelt darabszám haladás** és valós idejű frissítés (WebSocket + 5 mp háttér-szinkron).
  - Üzemrészhez/csarnokhoz/összes üzemhez kötött munkalistázás, többkezes (csapatos) munkavégzés, SMED átszerelés-mérés, érintésbarát darabszám-léptetők (`-10`, `-1`, `+1`, `+10`, `Max`).
  - **Teljes Offline Üzemmód & Egyeztetés:** hálózati szakadás esetén a terminál a helyi gyorsítótárból (`offline_cache.json`) tovább működik (belépés, munkafelvétel, állásidő, átszerelés, lejelentés, hibajegy), az eseményeket `offline_queue.json`-ba menti, majd a kapcsolat visszatérésekor **automatikusan és duplikációmentesen (`X-Client-Event-Id`) szinkronizál** a szerverrel.
  - **Nincs beragadó felhasználó:** ha ugyanaz a dolgozó egy másik terminálon lép be, az előző terminálon a munkamenet azonnal lezárul és figyelmeztetést kap.
  - **Szerveroldali IP-nyilvántartás & Terminál Elnevezés:** az Admin látja az összes csatlakozott terminál IP-címét, elnevezheti a gépeket, és a terminálok valós időben átveszik a nevüket.
  - 1-kattintásos **Gép meghibásodott** vészjelzés, **MEO Behívás (`📞 MEO Hívás`)** adott GYR-hez vagy művelethez valós idejű státuszkövetéssel, magyar nyelvű hibabejelentő ablak és szerepkör-specifikus **Súgó (`F1`)** + interaktív túra.
- **Minőségbiztosítás (MEO), Behívási Munkafolyamat, Karantén / Zárolás, LOT Nyomon Követés & Kompetenciák:**
  - **Dedikált MEO (Quality Control) Belépés & Irodai Szerepkör (`meo-01` / `MEO`, `IRODA`):** saját `[MEO]` MEO / Minőség munkaterület:
    - **MEO Ellenőrzési Kérések / Behívás (`OPEN -> CLAIMED -> COMPLETED`):** bármely dolgozó, műszakvezető vagy admin kérhet MEO ellenőrzést konkrét művelethez vagy teljes gyártási rendeléshez (`GYR`) sürgősségi szinttel (`Normál` / `Sürgős` / `Kritikus`). A jelzés WebSocketen azonnal felugrik **minden** MEO ellenőr képernyőjén; egyikük a **`✋ Felveszem`** gombbal jelzi a többieknek és a kérő dolgozónak, hogy elindult ellenőrizni, majd a vizsgálat mentése automatikusan **jegyzőkönyvezi és lezárja** a kérést.
    - **Próbaszerű bevizsgálás, Első darab (FAI), Tűrésmezős Mérési Jegyzőkönyv & Selejt Pareto:** tételenkénti/műveletenkénti ellenőrzési pontok névleges érték + alsó/felső tűréshatárral (`OK` / `HIBA` kiértékelés), szúrópróba mintaszámmal, **Selejt-ok Pareto diagrammal**, nyomtatható HTML jegyzőkönyv exporttal, valamint hiba esetén 1 kattintással automatikusan **`QUALITY` hibaticket** nyitása és zárolás.
    - **Zárolás / Karantén & Kapcsolódó Tételek Kaszkádolása:** zárolható adott **Termék (Cikk)**, adott **Gyártás (GYR)**, **Művelet**, **Sarzs / LOT**, és 1 kattintással lekérhetők/kijelölhetők a **kapcsolódó termékek, beépülő alkatrészek (BOM), testvér gyártások vagy tetszőleges további tételek**. Az aktív zárolás valós időben blokkolja a termelési munkafelvételt és a jó-darab lejelentést a MEO feloldásáig!
  - **Teljes Sarzs / LOT & Gyártási Nyomon Követés** (raktármozgások + gyártási lejelentések láncolva) + **Alapanyag Minimumkészlet-riasztás (`min_stock_qty`)** a Raktárban és a Műszerfalon.
  - **TMK Ütemezett Megelőző Karbantartási Naptár (PM):** nap- vagy gyártási ciklusszám-alapú tervek (`OK` / `KÖZELGŐ` / `ESEDÉKES`), 1-kattintásos leigazolással és TMK hibajegy-létrehozással.
  - **Szerszámkalibráció & Ciklusszámláló** (`Megfelelő`, `Kalibráció lejárt`, `Ciklusszám elérve`).
  - **Operátori Kompetencia-mátrix**: képesítéshez kötött munkakezdés (`require_competency`).
- **OLM Munkaügyi Integráció & Kapurendszer Webhook:**
  - Bejövő kapuesemény API (`POST /api/v1/olm/gate-event`, `X-OLM-API-Key` fejléccel): belépéskor automatikus OLM jelenlét, kilépéskor a bennragadt munkák automatikus lezárása `0` jó darabbal és értesítéssel.
  - Műszakszünetek automatikus időlevonása és műszakvezetői állásidő-jóváhagyás.
- **Gyári Alaprajz & Térkép Tervező + Élő Üzemtérkép:** Jogosultsághoz (`map.view` / `map.edit`) kötött építészeti térképtervező: falak/vonalak, zónák/dobozok, ajtók, ablakok, vészkijáratok, zsilipek, gépek, élő státuszú terminál-pozíciók és szabad elnevezések rácsra igazítással, valós idejű SCADA folyamattérképpel egy rétegben. A nézet **korlátolt mértékben kicsinyíthető és nagyítható (`55% – 260%`, `🔍 - / 100% / 🔍 +` vagy `Ctrl+Görgő`)**, valamint **bal egérgomb hosszan nyomva tartásával / húzásával mozgatható**.
- **Öngyógyító Alapértelmezett Műveleti Mintaadatbázis:** Indításkor automatikusan pótolja a hiányzó alapértelmezett QAD gyártási rendeléseket, műveleteket (`IDOM`, `BEFUVO`, `LEGKEZELO`, `DOBOZ`, `KLIMA`, `HANG`, `RAKLAP`, `TMK`), műszakokat, állás/selejt okokat, raktári LOT-okat és minta műszaki rajzot a meglévő egyedi alaprajz és beállítások módosítása nélkül.
- **Központi Szerveroldali PDF Rajztár:** A műszaki rajzok (`PDF`, `SVG`, `PNG`, `JPG`) egy központi szerveren megosztott mapparendszerben (`drawings_shared_dir`, pl. `\\SZERVER\Rajzok` vagy `vault/shared_drawings`) tárolódnak — a terminálokra **nem kell őket rámásolni**, minden kliens a szerveren keresztül tallózhatja és nyithatja meg őket.
- **Hálózati Nyomtatók, Raklap Címke, Dolgozói QR Nyomtatás & A4 Csoportos QR Ív:** Zebra ZPL (`RAW TCP 9100`) és `IPP` nyomtatók valós idejű Watchdog állapotfigyelése; félkész és **Raklap-összesítő ZPL címke** nyomtatása; elveszett vagy otthon hagyott belépőkártya esetén az Admin 1 kattintással azonnali QR kártyát nyomtathat bármely hálózati nyomtatóra (`POST /api/v1/admin/operators/:code/print-qr`), valamint **A4 nyomtatható HTML/SVG QR belépőkártya ív** exportálható az összes aktív dolgozóról (`/api/v1/admin/operators/qr-sheet`).
- **Üzemtérkép, Műszakvezetői Felügyelet, Kapacitásterv, Digitális Műszakátadás & Öntanuló Taktidő:**
  - Interaktív SCADA folyamattérkép animált adatáramlással, csarnok/üzem alapú elrendezés-mentéssel, LAN IP automatikus felismeréssel.
  - Műszakvezetői összkép saját üzeme dolgozóiról, **Gyártási Prioritási Sorrend (`⚡ Sürgős`)**, **Heti Üzemterheltség / Kapacitásterv** (40 órás kapacitás), **Digitális Műszakátadási Napló (`DE -> DU -> EJ` + átvételi aláírás)**, OEE/MTTR/MTBF mutatók, Pareto, 24h hőtérkép, Zoom/Pan Rajztár.
- **Nagyfokú Stabilitás, Biztonság, Automata Mentés, ERP & AI Konzol:**
  - Automatikus 5 perces és tiszta leállítási `SQLite WAL Checkpoint`, `Argon2id` jelszó/PIN hash, `AES-256-GCM` PII titkosítás, megmásíthatatlan `SHA-256` Audit Napló, `logs/server_crash.log` / `logs/client_crash.log` hibanaplózás, 64 MB HTTP testlimit és 7 napos idempotencia-tisztítás.
  - Ütemezett SQLite `VACUUM INTO` mentés (`backups/`) és **QAD / ERP összevont CSV/TSV import** (`wo_lot`, `wo_nbr`, `wo_part`, `wr_op`, stb.; `;` / `\t` / `,` automatikus elválasztó-felismeréssel, próbafuttatással és `erp_inbox/` -> `processed/`, `erp_outbox/` automatikus mappafigyeléssel).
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
| **Rendszer Admin** | `admin` | `admin123` | `0000` | `IRODA` |
| **Irodai Dolgozó** | `iroda-01` | `iroda123` | `6666` | `IRODA` |
| **MEO Minőségellenőr** | `meo-01` | `meo123` | `5555` | `IRODA` |
| **Technológus** | `tervezo` | `terv123` | `2222` | `IRODA` |
| **TMK Karbantartó** | `tmk-01` | `tmk123` | `4444` | `TMK` |
| **Műszakvezető** | `vezeto` | `vezeto123` | `1111` | `IDOM` |
| **Operátor 1** | `kg-78` | `1234` | `7878` | `IDOM` |
| **Operátor 2** | `kg-51` | `1234` | `5151` | `BEFUVO` |
| **Raktáros** | `raktar` | `rak123` | `3333` | `KULSO-RAKT` |

---

## Verziókövetés és GitHub Kiadás

Új verzió kiadásához használd a projekt gyökerében található `release_es_push.ps1` segédszkriptet (automatikusan lefuttatja a teszteket, fordítja a release exe-ket, commitol, verzió-tag-et tesz és publikál GitHub-ra + LAN frissítő mappába is másolható):

```powershell
.\release_es_push.ps1 -Version "v3.7.0" -Message "MEO behívás és ellenőrzési kérés munkafolyamat (GYR/művelet -> minden MEO-s riasztása -> felvétel -> jegyzőkönyvezés) és bővített Súgó" -CreateGitHubRelease
```
