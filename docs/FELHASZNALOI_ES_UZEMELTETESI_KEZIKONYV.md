<div align="center">

<img src="assets/logo_rust_mes.png" alt="MES Rust Logo" width="110" />

# MES Felhasználói és Üzemeltetési Kézikönyv

*Natív Windows Rust alapú Gyártásirányítási Rendszer · Készítette: **Titusz&AG***

</div>

---

## 1. Architektúra és hálózati működés (Internet nélkül, LAN-on)

A rendszer 3 Rust csomagból áll (`crates/`):
1. **`nexus-core`**: Közös adatmodellek (`models.rs`), RBAC jogosultságok (`permissions.rs`), titkosítás és SHA-256 audit lánc (`crypto.rs`), QR-kód generáló (`qr.rs`), öntanuló taktidő (`takt.rs`) és a 45 színséma katalógusa (`themes.rs`).
2. **`nexus-server`**: Önálló központi Windows szerver (`Axum` HTTP/WebSocket + `SQLite` WAL). Kizárólag a szerver kommunikál az adatbázissal, a titkosított trezorral (`vault/`), az ERP Watch Folderrel (`erp_inbox/`, `erp_outbox/`), az OLM kapurendszerrel és az opcionális AI motorral.
3. **`nexus-client`**: Natív Windows asztali terminál (`eframe` / `egui`). Tetszőleges számú munkaállomáson indítható a helyi hálózaton keresztül (`http://<SZERVER_LAN_IP>:8080`).

### Szerver indítása és konfiguráció (`config.toml`)
```toml
[server]
host = "0.0.0.0"
port = 8080
database_url = "sqlite://data/nexus_mes.db?mode=rwc"
vault_dir = "vault"
master_key_file = "vault/master.key"
jwt_secret_file = "vault/jwt.secret"
jwt_expiry_hours = 16
```
Indítás: `start_server.bat` vagy `target\release\nexus-server.exe`.
A szerver automatikusan kilistázza az aktuális helyi hálózati (LAN) IP-címeit az Üzemtérkép tetején, így a kliensek könnyedén becsatlakoztathatók internet nélkül is.

---

## 2. Gyártopológia (Csarnokok, Üzemek, Munkahelyek)

A gyár alapértelmezett elrendezése három fő egységből áll:
1. **`CSARNOK-FO` — Fő Szerelőcsarnok**
   - `SZS` (**Szekrényszerelés**), `AE` (**Áramellátó Egység**), `KSZ` (**Kábelszerelés**), `VB` (**Vezérlőblokk**), `SGY` (**Sínrendszer Gyártás**), `VTE` (**Védelmi Tesztelő**), `CSO` (**Csomagoló & Raklapozó**)
   - `TMK` (**TMK Karbantartás** — karbantartók műhelye és munkahelye)
2. **`CSARNOK-IRODA` — Irodaház / Adminisztráció**
   - `IRODA` (**Iroda & Vezetőség** — Admin, Technológus, **MEO Minőségellenőr (`meo-01`)** és Irodai Dolgozók üzemrésze)
3. **`CSARNOK-KULSO` — Kinti Csarnok (Külső Raktár)**
   - `KULSO-RAKT` (**Külső Raktár**)

*Megjegyzés:* A bejelentkező képernyő "Munkahely / Üzemrész" listájában közvetlenül ezek a magyar nevek jelennek meg (`Szekrényszerelés`, `Áramellátó Egység`, `Kábelszerelés`, `Vezérlőblokk`, `Sínrendszer Gyártás`, `Védelmi Tesztelő`, `Csomagoló & Raklapozó`, `TMK Karbantartás`, `Iroda`, `Külső Raktár`). Az Adminisztráció → *Üzemek & Gépcsoportok* és *Felhasználók & QR* oldalakon minden üzemrész, szerepkör (`ADMIN`, `TMK`, `OFFICE`, `SHIFT_LEAD`, `OPERATOR`, `PLANNER`, `WAREHOUSE`, `HR_OLM`) és egyedi jogosultság szabadon módosítható.

---

## 3. Felhasználói kézikönyv szerepkörönként

### A) Dolgozó / Operátor (`Terminál`)

<div align="center">
<img src="assets/screen_01_login.png" alt="Bejelentkezés QR és üzemrész-választóval" width="48%" />
<img src="assets/screen_02_terminal.png" alt="Dolgozói Lejelentő Terminál" width="48%" />
</div>

1. **Bejelentkezés:** Munkahely kiválasztása után felhasználónév + jelszó/PIN megadásával, VAGY jelszó nélkül a kézi vonalkód/QR-olvasóval a **`MESQR:...`** belépőkártya leolvasásával.
2. **Munkahelyváltás műszak közben:** A felső sáv munkahely-választójával a dolgozó átléphet másik üzemrészbe/gépcsoporthoz; a rendszer azonnal csak az ott végezhető műveleteket kínálja fel (vagy a teljes csarnok munkáit a szűrőkapcsolóval).
3. **Munkahelyváltás, Keresés, Határidők, Haladás & Táblázatok:**
   - A műveleti táblázat felett **globális (ékezetfüggetlen) és oszloponkénti kereső** található (GYR szám, művelet, tételkód, **megnevezés**, üzem/gép, **teljesítési határidő**, státusz/megjegyzés).
   - A táblázat minden sorában látszik a **teljesítési határidő** és az aktuális **haladás** (`Kész / Rendelt db`, százalék, nyitott db, selejt), amely 5 másodpercenként és minden WebSocket-eseményre valós időben frissül.
   - A program minden táblázatánál az oszlopfejlécek jobb szélét elhúzva szabadon állítható az **oszlopszélesség** (dupla kattintással visszaáll az alapméret).
4. **Munkavégzés, SMED, Állásidő & Offline működés:**
   - **Felvesz (`F2`)** vagy **Csapattal felvesz**: egyedül vagy szabad kollegákkal közösen.
   - **Átszerelés (`F4`)**: külön méri az átállási időt, nem torzítja a darab-taktidőt.
   - **Állásidő (`F5`)**: szünetelteti a stoppert; műszaki állás esetén közvetlenül indítható a **`Gép meghibásodott`** vészjelzés is.
   - **MEO Első Darab (`🧪 MEO`)**: kulcsműveleteknél MEO ellenőr vagy műszakvezető PIN/QR-kódjával hagyható jóvá az első darab.
   - **Lejelentés (`F9`) & Offline Szinkron:** `-10`, `-1`, `+1`, `+10`, `Max` érintésbarát gombokkal, selejt és beépülő LOT/DBJ bontással. Hálózati szakadás vagy szerver-újraindítás idején a terminál **OFFLINE ÜZEMMÓDBAN** tovább dolgozik a helyi gyorsítótárból (`offline_cache.json` + `offline_queue.json`), majd a kapcsolat visszatérésekor automatikusan és duplikációmentesen (`X-Client-Event-Id`) szinkronizál a szerverrel.
5. **Nincs beragadó felhasználó (egypéldányos belépés):**
   - Ha a dolgozó átmegy egy másik terminálra és ott belép, a rendszer automatikusan kijelentkezteti az előző terminálból, ahol egyértelmű értesítés jelenik meg arról, hogy melyik terminálon és IP-címen lépett be.

### B) Műszakvezető & Jogosultsággal Rendelkezők (`Üzemtérkép & Alaprajz Tervező` / `Rajz/Raktár`)

<div align="center">
<img src="assets/screen_03_uzemterkep.png" alt="Élő SCADA Üzemtérkép és Alaprajz" width="48%" />
<img src="assets/screen_05_rajz_raktar.png" alt="Rajztár és Raktár nézet" width="48%" />
</div>

- **Élő Üzemtérkép & Gyári Alaprajz Tervező (`map.view` / `map.edit`):**
  - Valós időben mutatja a Fő Gyártócsarnok, az Irodaház és a Külső Raktár állapotát, a futó folyamatokat és az animált anyagáramlást.
  - A **`🏗 Alaprajz & Térkép Tervező`** kapcsolóval (`map.edit` jogosultsággal bárki számára engedélyezhető!) komplett gyári alaprajz rajzolható és menthető a szerverre: **falak / közlekedővonalak (`LINE`)**, **zónák / dobozok (`BOX`)**, **ajtók / kapuk (`DOOR`)**, **ablakok (`WINDOW`)**, **vészkijáratok (`EMERGENCY_EXIT`)**, **zsilipek (`AIRLOCK`)**, **gépek helye (`MACHINE`)**, **terminálok helye (`TERMINAL` — élő Online/Offline fénypöttyel összeköthető)** és **szabad elnevezések (`LABEL`)**, `10 px`-es rácshoz igazítással és `90°` forgatással.
  - **Korlátolt Nagyítás & Mozgatás:** Az Üzemtérkép és Alaprajz **`55% – 260%`** között nagyítható/kicsinyíthető (`🔍 -`, `100% ⌖` alaphelyzet, `🔍 +`, vagy `Ctrl + Egérgörgő`), valamint **a bal egérgomb hosszan nyomva tartásával és húzásával szabadon mozgatható** bármely ponton.
  - Az *"Üzemi csomópontok mozgatása"* opcióval a csomópontok is elhúzhatók és véglegesen menthetők.
- **Központi Szerveroldali PDF Rajztár (`Rajz/Raktár → 📐 Rajztár`):**
  - A **`📂 Hálózati Megosztott Mappa (PDF)`** fülön a dolgozók közvetlenül a szerveren keresztül tallózhatják a beállított központi megosztott mapparendszert (`drawings_shared_dir`, pl. `\\SZERVER\Rajzok` vagy `vault/shared_drawings`), mappákban lépkedhetnek, cikkszám/fájlnév alapján szűrhetnek, és 1 kattintással megnyithatják a `PDF`, `SVG`, `PNG` vagy `JPG` rajzokat anélkül, hogy bármelyik fájlt lokálisan fel kellene másolni a kliens gépekre.
- **Műszakvezetői Tábla (`Műszerfal`):** Üzeme dolgozóinak aktuális, nyitott és lejelentett munkái egy helyen, **opcionális Napi Műszakvezetői Feladatterv-összeállítóval** (`📋 Napi Feladatterv (Opc.)`), állásidő-jóváhagyással (`/api/v1/mes/downtimes/:id/approve`), **Heti Üzemterheltség & Kapacitásterv** (40 órás kapacitás kihasználtság + átszerelési órák), **Digitális Műszakátadási Napló (`DE -> DU -> EJ` automatikus összesítővel és átvételi aláírással)**, **Alapanyag Minimumkészlet-riasztás**, valamint MEO/Szerszám és Taktidő jóváhagyással.
- **Raktárkezelés, Leltározás & Android Zebra Olvasó (`Rajz/Raktár → 📱 Leltár & Zebra Olvasó`):** Leltár munkamenetek indítása készlet-előtöltéssel, eltéréskimutatás és automatikus korrekciókönyvelés, **Termux Python Zebra kliens** (`android_zebra_termux/nexus_zebra_scanner.py` offline várólistával) + beépített **`/scanner`** mobil érintőképernyős Web UI Zebra DataWedge vonalkódolvasáshoz (részletek: [`android_zebra_termux/README_ZEBRA_TERMUX.md`](../android_zebra_termux/README_ZEBRA_TERMUX.md)).

### B/2. MEO Minőségellenőr (`[MEO]` — Irodához tartozva: `meo-01` / `meo123` / PIN `5555`)

<div align="center">
<img src="assets/screen_04_meo.png" alt="MEO Beérkező Kérések és Minőségellenőrzés" width="84%" />
</div>

1. **Beérkező MEO Kérések / Behívás (`📞 Beérkező Kérések` — `/api/v1/meo/calls`):**
   - Bármely dolgozó, műszakvezető vagy admin küldhet MEO ellenőrzési kérést a felső **`📞 MEO Hívás`** gombbal, a dolgozói eszköztárból vagy bármely műveleti sor **`📞`** ikonjáról — választható konkrét **művelet a GYR-en belül** vagy a **teljes Gyártási Rendelés (`GYR`)**, sürgősségi szinttel (`Normál`, `⚡ Sürgős`, `🔥 Kritikus`) és gyors ok-sablonokkal.
   - Az új kérés WebSocketen valós időben megjelenik **az összes MEO ellenőr képernyőjén** (felső figyelmeztető sáv + bal sáv `[MEO] • N` jelvény).
   - Egyikük a **`✋ Felveszem (Elindulok ellenőrizni)`** gombbal lefoglalja a kérést (más MEO-s ilyenkor nem veszi fel duplán; szükség esetén **`↩ Visszaadás közösbe`** lehetséges), a kérő dolgozó pedig azonnal látja, ki indult el ellenőrizni.
   - A **`📝 Jegyzőkönyvezés & MEO feladatok`** gomb összekapcsolja a felvett kérést a bevizsgálással: a MEO elmentett tűrésmezős jegyzőkönyve / jóváhagyása / zárolása automatikusan **jegyzőkönyvezve lezárja** a kérést (`COMPLETED`).
2. **Próbaszerű bevizsgálás & Tűrésmezős Jegyzőkönyv (`🔍 Bevizsgálás & Jegyzőkönyv`):** Tetszőleges termék / GYR műveletén végezhető **Próbaszerű szúrópróba**, **Első darab (FAI)** vagy **Végátvétel** (mintadarabszám, hibadarab, **előre definiált tűrésmezős mérőpontok névleges/min/max határokkal** + automatikus `OK/HIBA` kiértékelés, mért érték, tűrési megjegyzés). A naplóban elérhető a **Selejt-ok Pareto diagram** és **nyomtatható HTML minőségi jegyzőkönyv export**; megtagadáskor 1 kattintással automatikusan nyitható **`QUALITY` hibaticket** és elrendelhető azonnali zárolás.
3. **Zárolások / Karantén & Kapcsolódó tételek (`⛔ Zárolások / Karantén`):**
   - Zárolható teljes **Termék (Cikk)**, adott **Gyártás (GYR)**, **Művelet** vagy **Sarzs / LOT**.
   - A **`🔍 Kapcsolódó tételek betöltése`** gomb automatikusan felajánlja az érintett beépülő BOM alkatrészeket, a zárolt alkatrészt beépítő késztermékeket, testvér GYR-eket és raktári sarzsokat (plusz tetszőleges extra tétel is hozzáadható), így 1 lépésben kaszkádolva zárolhatók.
   - Aktív zárolás esetén a csarnoki terminálokon piros **`⛔ MEO ZÁROLVA`** jelvény jelenik meg, és a szerver a munkafelvételt valamint a jó-darab lejelentést is tiltja a **`🔓 Feloldás`** gomb megnyomásáig.

### C) Rendszer Admin (`Admin`) & Beépített Súgó (`F1`)

<div align="center">
<img src="assets/screen_06_admin.png" alt="Admin Központ és RBAC" width="48%" />
<img src="assets/screen_07_sugo.png" alt="MES Súgó és Tutorial Központ" width="48%" />
</div>

A bal oldali Admin oldalsávból érhető el (valamint bármely nézetből az **`F1`** billentyűvel nyitható meg a kategóriás Súgó és interaktív túra):
1. **Felhasználók & QR (Azonnali Nyomtatással + A4 Csoportos Ív):** Szerepkörök (RBAC), dolgozók, egyedi jogosultságok (`map.view`, `map.edit`, stb.), **Zebra ZPL QR-belépőkártyák** generálása, PNG mentés, ZPL másolás, token visszavonás, **1-kattintásos azonnali nyomtatás bármely hálózati nyomtatóra**, valamint **összes aktív dolgozó A4 nyomtatható HTML/SVG QR belépőkártya export** (`/api/v1/admin/operators/qr-sheet`).
2. **Terminálok & IP-címek:** Minden csatlakozott kliens valós IP-címének, online státuszának és utolsó dolgozójának listázása. Az Admin itt nevezheti el a terminálokat (pl. *Szekrényszerelő Terminál #1*), amelyeket a kliensek azonnal és tartósan átveszik (`mes_client_id.txt`).
3. **Üzemek, Gépcsoportok & Hálózati Nyomtatók:** Üzemek, csarnokok, munkahelyek (párhuzamos munka / kötelező kompetencia kapcsoló), állásidő/selejt ok-kódok és **Hálózati Nyomtatók** teljes kezelése (lásd 4/B fejezet).
4. **Kompetencia, Szerszám & TMK PM Naptár:** Operátori minősítések lejárattal, szerszám/mérőeszköz kalibrációs napló, valamint **TMK ütemezett megelőző karbantartási naptár (PM)** (`DAYS` vagy `CYCLES` intervallummal, 1-kattintásos leigazolással és hibajegy-indítással).
5. **Termékek, GYR, Prioritás & QAD/CSV Adatcsere:** Teljes QAD/ERP cikktörzs (beleértve az **alapanyag minimumkészlet-küszöböt — `min_stock_qty`**), műveletterv, **gyártási prioritási sorrend (`⚡ Sürgős` / `Normál`)**, anyagjegyzék, Próbafuttatás + Upsert CSV/TSV **QAD összevont import** (`wo_lot`, `wo_nbr`, `wo_part`, `wr_op`, stb.; `UTF-8-SIG` / `Windows-1250`).
6. **OLM, Szünet, Műszak & Központi PDF Rajzmappa:** 3-módú OLM (`DISABLED`, `OPTIONAL_SOFT`, `STRICT_AUTO_KICKOUT`), automatikusan levont fizetett/fizetetlen szünetek, OLM API kulcsok, kapuszimulátor, valamint a **központi hálózati megosztott PDF rajzmappa (`drawings_shared_dir`)** beállítása és élő elérhetőség-ellenőrzése.
7. **Mentés, ERP & Frissítő:**
   - Kézi és ütemezett SQLite biztonsági mentés (`backups/`, utolsó 10 mentés megtartásával).
   - ERP Watch Folder (`erp_inbox/` -> `processed/`, `erp_outbox/`).
   - **LAN Kliens Frissítő:** Új `nexus-client.exe` publikálása SHA-256 ellenőrzéssel és 1-kattintásos visszaállítással; minden bejelentkezett kliens felső sávján azonnal megjelenik a *Frissítés* gomb.
8. **Audit & Szerver Napló:** Megmásíthatatlan SHA-256 láncolt audit napló hitelesítő + élő `logs/mes_server.log` néző.
9. **Színsémák & Megjelenés:** 45 előre kalibrált téma azonnali kipróbálással és központi *Alapértelmezettként ment* gombbal (amely WebSocketen frissíti a gyári alapértelmezést).
10. **AI Asszisztens:** Helyi offline `.gguf` modell (`llama-server` / `llama-cli.exe`) vagy opcionális OpenRouter API bekötése; külön jogosultsággal a műszakvezetők is kérdezhetik saját üzemükről, Admin módban pedig Dev-AI javaslatok tesztelhetők (`cargo test && cargo build --release`) és teríthetők LAN-on.

---

## 4/B. Hálózati Nyomtatók Elérése és Beállítása (Zebra ZPL / IPP)

1. **Felvétel és beállítás (`Admin → Üzemek & Gépcsoportok`):**
   - Add meg a nyomtató nevét (pl. `Zebra ZT411 — Fő Csarnok`), **IP-címét** (pl. `192.168.10.45`), **TCP portját** (Zebra RAW nyomtatóknál alapértelmezetten **`9100`**, IPP esetén `631`), protokollját (`RAW_ZPL_9100` vagy `IPP_PDF`) és az alapértelmezett munkahelyet.
   - A szerver **Watchdog** szolgáltatása 30 másodpercenként TCP próbával (`800 ms` timeout) ellenőrzi az összes aktív nyomtatót, és WebSocketen azonnal frissíti az `Online` / `Offline` státuszt, valamint az **Üzem teszt** (`Probe`) gombbal manuálisan is ellenőrizhető az elérés.
2. **Használat a termelésben és belépőkártyáknál:**
   - **Félkész & Raklap-összesítő Címke:** A dolgozói `Terminál` nézetben a *🖨 Félkész címke nyomtatás*, a `Rajz/Raktár → Raktár` nézetben pedig a **`📦 Raklap-összesítő ZPL címke`** gombbal GYR-kódokkal, vevővel, cikkszámmal, mennyiséggel és QR-kóddal ellátott ZPL címke küldhető közvetlenül TCP `9100`-on a kiválasztott nyomtatóra.
   - **Elveszett / otthon hagyott dolgozói QR kártya azonnali újranyomtatása:** `Admin → Felhasználók & QR` → a dolgozó mellett `📱 QR` → nyomtató és példányszám kiválasztása → **`🖨 QR kártya azonnali nyomtatása`**. Ha a dolgozó végleg elhagyta a kártyáját, a `🔄 Új QR token (Régi tiltása)` gomb azonnali hatállyal érvényteleníti a régit.
3. **Tűzfal / hálózati követelmény:**
   - A `nexus-server.exe`-t futtató gépről legyen nyitva kimenő TCP `9100` (RAW ZPL) vagy `631` (IPP) irány a címkenyomtatók alhálózata felé. A terminál klienseknek **nem kell** nyomtatóillesztőt telepíteniük, mivel a nyomtatási csomagot közvetlenül a központi szerver küldi ki a nyomtató IP-címére.

---

## 4/C. Rendszerstabilitási Mechanizmusok

- **SQLite WAL + Automatikus & Leállási Checkpoint:** A Watchdog 5 percenként, valamint a szerver szabályos leállításkor (`Ctrl+C`) lefuttatja a `PRAGMA wal_checkpoint(TRUNCATE)` utasítást, megelőzve a naplófájl túlburjánzását és biztosítva az adatintegritást.
- **Öngyógyító Minta Törzsadatok:** Ha az adatbázisban hiányoznak az alapértelmezett műszakok, állásidő/selejt okok vagy gyártási műveletek, a szerver indításkor automatikusan pótolja őket a meglévő egyedi alaprajz, felhasználók és beállítások sértetlenül hagyása mellett.
- **Pánik-védelem és Hibanaplózás:** Mind a szerver (`logs/server_crash.log`), mind a kliens (`logs/client_crash.log`) rögzíti az esetleges váratlan hibákat.
- **Idempotens Offline Visszajátszás & 64 MB Testkorlát:** A kliensek offline várólistája egyedi `X-Client-Event-Id` fejléccel küldi fel a lemaradt műveleteket, így gyenge Wi-Fi esetén sem történhet dupla könyvelés (a régi kulcsok 7 nap után automatikusan tisztulnak).

---

## 4. OLM Kapurendszer API (Webhook)

```http
POST /api/v1/olm/gate-event
X-OLM-API-Key: <admin_feluleten_beallitott_kulcs>
Content-Type: application/json

{
  "operator_code": "kg-78",
  "event_type": "CHECK_OUT",
  "gate_id": "FOKAPU-01"
}
```
- `CHECK_IN`: Belépteti a dolgozót az OLM rendszerbe, így azonnal felveheti a munkát.
- `CHECK_OUT`: Kilépteti a dolgozót; ha nyitott munkája maradt, automatikusan lezárja `0` darabbal, megjegyzi anomáliaként, és valós idejű riasztást küld.

---

## 5. GitHub Verziókövetés és Folyamatos Frissítés

1. Mivel a `data/`, `vault/`, `backups/`, `logs/` és `target/` mappák a `.gitignore`-ban vannak, a GitHub repóba **soha nem kerülnek ki** éles adatok vagy titkosító kulcsok.
2. Minden új fejlesztés után futtasd a `release_es_push.ps1` szkriptet:
   ```powershell
   .\release_es_push.ps1 -Version "v3.10.0" -Message "Opcionális napi műszakvezetői feladatterv, raktári leltározás és Android Zebra Termux + Web scanner" -CreateGitHubRelease
   ```
   Ez leellenőrzi a teszteket, lefordítja a `release` exe-ket, commitol, pushol GitHub-ra, és opcionálisan GitHub Release-t is létrehoz a `nexus-server.exe` és `nexus-client.exe` binárisokkal.
