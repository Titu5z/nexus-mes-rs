# MES Felhasználói és Üzemeltetési Kézikönyv (`Készítette: Titusz&AG`)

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
1. **`CSARNOK-FO` — Fő Gyártócsarnok**
   - `BEFUVO` (**Befúvó**), `IDOM` (**Idom**), `LEGKEZELO` (**Légkezelő**), `DOBOZ` (**Doboz**), `KLIMA` (**Klímagerenda**), `HANG` (**Hangcsillapítás**), `RAKLAP` (**Raklapozó**)
   - `TMK` (**TMK Karbantartás** — karbantartók műhelye és munkahelye)
2. **`CSARNOK-IRODA` — Irodaház / Adminisztráció**
   - `IRODA` (**Iroda & Vezetőség** — Admin, Technológus és Irodai Dolgozók üzemrésze)
3. **`CSARNOK-KULSO` — Kinti Csarnok (Külső Raktár)**
   - `KULSO-RAKT` (**Külső Raktár**)

*Megjegyzés:* A bejelentkező képernyő "Munkahely / Üzemrész" listájában közvetlenül ezek a magyar nevek jelennek meg (`Befúvó`, `Idom`, `Légkezelő`, `Doboz`, `Klímagerenda`, `Hangcsillapítás`, `Raklapozó`, `TMK Karbantartás`, `Iroda`, `Külső Raktár`). Az Adminisztráció → *Üzemek & Gépcsoportok* és *Felhasználók & QR* oldalakon minden üzemrész, szerepkör (`ADMIN`, `TMK`, `OFFICE`, `SHIFT_LEAD`, `OPERATOR`, `PLANNER`, `WAREHOUSE`, `HR_OLM`) és egyedi jogosultság szabadon módosítható.

---

## 3. Felhasználói kézikönyv szerepkörönként

### A) Dolgozó / Operátor (`Terminál`)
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

### B) Műszakvezető (`Üzemtérkép` & `Rajz/Raktár`)
- **Élő Üzemtérkép:** Valós időben mutatja a Fő Gyártócsarnok és a Külső Raktár állapotát, a futó folyamatokat, a csapatlétszámot és az animált anyagáramlást. Az *"Elrendezés szerkesztése"* móddal a csomópontok elhúzhatók és véglegesen menthetők.
- **Műszakvezetői Tábla:** Üzeme dolgozóinak aktuális, nyitott és lejelentett munkái egy helyen, állásidő-jóváhagyással (`/api/v1/mes/downtimes/:id/approve`), MEO/Szerszám és Taktidő jóváhagyással.

### C) Rendszer Admin (`Admin`)
A bal oldali Admin oldalsávból érhető el:
1. **Felhasználók & QR:** Szerepkörök (RBAC), dolgozók, egyedi jogosultságok, **Zebra ZPL QR-belépőkártyák** generálása/nyomtatása és token visszavonás.
2. **Terminálok & IP-címek:** Minden csatlakozott kliens valós IP-címének, online státuszának és utolsó dolgozójának listázása. Az Admin itt nevezheti el a terminálokat (pl. *Idom Zikniző #1*), amelyeket a kliensek azonnal és tartósan átvesznek (`mes_client_id.txt`).
3. **Üzemek & Gépcsoportok:** Üzemek, csarnokok, munkahelyek (párhuzamos munka / kötelező kompetencia kapcsoló), állásidő/selejt ok-kódok és ZPL/IPP nyomtatók teljes CRUD-ja.
3. **Kompetencia & Szerszám:** Operátori minősítések lejárattal és szerszám/mérőeszköz kalibrációs naplóval.
4. **Termékek, GYR & DBJ / CSV Adatcsere:** Teljes QAD/ERP cikktörzs, műveletterv, anyagjegyzék, Próbafuttatás + Upsert CSV be/kivitel (`UTF-8-SIG` / `Windows-1250`).
5. **OLM, Szünet & Műszak:** 3-módú OLM (`DISABLED`, `OPTIONAL_SOFT`, `STRICT_AUTO_KICKOUT`), automatikusan levont fizetett/fizetetlen szünetek, OLM API kulcsok és kapuszimulátor.
6. **Mentés, ERP & Frissítő:**
   - Kézi és ütemezett SQLite biztonsági mentés (`backups/`, utolsó 10 mentés megtartásával).
   - ERP Watch Folder (`erp_inbox/` -> `processed/`, `erp_outbox/`).
   - **LAN Kliens Frissítő:** Új `nexus-client.exe` publikálása SHA-256 ellenőrzéssel és 1-kattintásos visszaállítással; minden bejelentkezett kliens felső sávján azonnal megjelenik a *Frissítés* gomb.
7. **Audit & Szerver Napló:** Megmásíthatatlan SHA-256 láncolt audit napló hitelesítő + élő `logs/mes_server.log` néző.
8. **Színsémák & Megjelenés:** 45 előre kalibrált téma azonnali kipróbálással és központi *Alapértelmezettként ment* gombbal (amely WebSocketen frissíti a gyári alapértelmezést).
9. **AI Asszisztens:** Helyi offline `.gguf` modell (`llama-server` / `llama-cli.exe`) vagy opcionális OpenRouter API bekötése; külön jogosultsággal a műszakvezetők is kérdezhetik saját üzemükről, Admin módban pedig Dev-AI javaslatok tesztelhetők (`cargo test && cargo build --release`) és teríthetők LAN-on.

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
   .\release_es_push.ps1 -Version "v3.2.0" -Message "TMK, Iroda, Terminál IP/elnevezés, oszlopszűrők, offline szinkron" -CreateGitHubRelease
   ```
   Ez leellenőrzi a teszteket, lefordítja a `release` exe-ket, commitol, pushol GitHub-ra, és opcionálisan GitHub Release-t is létrehoz a `nexus-server.exe` és `nexus-client.exe` binárisokkal.
