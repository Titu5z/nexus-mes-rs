pub struct TourStep {
    pub title: &'static str,
    pub target_hint: &'static str,
    pub body: &'static str,
}

pub struct HelpArticle {
    pub category: &'static str,
    pub title: &'static str,
    pub keywords: &'static str,
    pub content: &'static str,
}

pub fn tour_steps_for_role(role: &str) -> Vec<TourStep> {
    match role {
        "MEO" => vec![
            TourStep {
                title: "1/4 • Beérkező MEO Ellenőrzési Kérések",
                target_hint: "Felső figyelmeztető sáv / [MEO] → 📞 Beérkező Kérések",
                body: "Amikor egy dolgozó vagy műszakvezető MEO ellenőrzést kér egy gyártási rendeléshez (GYR) vagy konkrét művelethez, minden MEO ellenőr azonnal élő jelzést kap. A [✋ Felveszem] gombbal jelezheted a többieknek, hogy elindultál ellenőrizni.",
            },
            TourStep {
                title: "2/4 • Próbaszerű Bevizsgálás & Tűrésmezős Jegyzőkönyv",
                target_hint: "[MEO] → 📝 Jegyzőkönyvezés / 🔍 Próbaszerű Bevizsgálás",
                body: "A felvett kérésből 1 kattintással a bevizsgálásra ugorhatsz. Add meg a mintaszámot, hibadarabot és a tűrésmezős mérőpontokat (automatikus OK/HIBA kiértékelés). A mentés automatikusan lezárja a MEO hívást is.",
            },
            TourStep {
                title: "3/4 • Zárolás / Karantén & Kapcsolódó Tételek",
                target_hint: "[MEO] → ⛔ Zárolások / Karantén",
                body: "Hiba esetén azonnal zárolható a termék, a GYR, a művelet vagy a sarzs. A 'Kapcsolódó tételek betöltése' funkcióval 1 lépésben kaszkádolhatod a zárolást a beépülő alkatrészekre és testvér gyártásokra is.",
            },
            TourStep {
                title: "4/4 • Selejt-ok Pareto & Nyomtatható Jegyzőkönyv",
                target_hint: "[MEO] → 📋 Napló, Pareto & Ticketek",
                body: "Elemezd a leggyakoribb selejtokokat Pareto diagramon, és exportálj nyomtatható HTML minőségi jegyzőkönyvet a vizsgálatokról.",
            },
        ],
        "ADMIN" => vec![
            TourStep {
                title: "1/5 • Központi Adminisztráció, QAD Import & Prioritás",
                target_hint: "Felső menü: [Admin] fül",
                body: "Kezeld az üzemrészeket, dolgozókat, minimumkészletet, műveleti sürgősséget (⚡ Sürgős) és a QAD / ERP összevont CSV/TSV importot próbafuttatással (Dry-Run).",
            },
            TourStep {
                title: "2/5 • Terminálok, IP-címek & QR Belépőkártyák",
                target_hint: "Admin -> Felhasználók & QR / Terminálok",
                body: "Az Admin látja az összes csatlakozott terminál IP-címét, elnevezheti a gépeket, 1 kattintással nyomtathat elveszett dolgozói QR kártyát vagy A4-es összesítő QR ívet.",
            },
            TourStep {
                title: "3/5 • OLM Üzemmódok & Szünetlevonás",
                target_hint: "Admin -> OLM, Szünet & Műszak",
                body: "Választhatsz Kikapcsolt, Figyelmeztető vagy Szigorú (OLM kicsekkoláskor automatikusan lezárja a beragadt munkákat) módok között, valamint megadhatod a központi PDF rajzmappát.",
            },
            TourStep {
                title: "4/5 • Megmásíthatatlan Audit Napló & Mentés",
                target_hint: "Admin -> Audit & Mentés",
                body: "Minden művelet SHA-256 hash-lánccal rögzül, és ütemezett SQLite WAL mentések készülnek a backups/ mappába.",
            },
            TourStep {
                title: "5/5 • Valós idejű Szinkron & MEO Hívás",
                target_hint: "Felső sáv: Élő WS & [📞 MEO Hívás]",
                body: "Minden változás és MEO ellenőrzési kérés azonnal szinkronizálódik WebSocketen minden csatlakoztatott terminálra.",
            },
        ],
        "SHIFT_LEAD" | "PLANNER" => vec![
            TourStep {
                title: "1/5 • Élő Üzemtérkép & Alaprajz Tervező",
                target_hint: "Felső menü: [Üzemtérkép] fül",
                body: "Kövesd az aktív gépeket, dolgozókat és anyagáramlást. Használd az Alaprajz Tervezőt, a 55%–260% nagyítást (Ctrl+Görgő) és bal egérgombos mozgatást.",
            },
            TourStep {
                title: "2/5 • Kapacitásterv, Prioritás & Digitális Műszakátadás",
                target_hint: "Üzemtérkép & Felügyelet panel",
                body: "Ellenőrizd a heti 40 órás üzemterheltséget, állíts be ⚡ Sürgős gyártásokat, és készítsd el / vedd át a DE→DU→EJ digitális műszakátadási naplót.",
            },
            TourStep {
                title: "3/5 • MEO Behívás & Minőségi Kontroll",
                target_hint: "Felső sáv: [📞 MEO Hívás] / [MEO]",
                body: "Bármelyik gyártási rendeléshez vagy művelethez kérhetsz azonnali MEO ellenőrzést; a műszerfalon látod, melyik MEO ellenőr vette fel és milyen eredménnyel zárta.",
            },
            TourStep {
                title: "4/5 • Öntanuló Taktidő & TMK PM Naptár",
                target_hint: "Üzemtérkép / Rajz-Raktár → TMK PM",
                body: "Hagyd jóvá a normától eltérő öntanuló taktidő-javaslatokat, és figyeld a TMK ütemezett megelőző karbantartási naptárat.",
            },
            TourStep {
                title: "5/5 • Hibaticketek & Minimumkészlet-riasztás",
                target_hint: "Műveletek / Raktár",
                body: "Kövesd a karbantartási / minőségi ticketeket (MTTR) és a piros minimumkészlet-riasztásokat.",
            },
        ],
        _ => vec![
            TourStep {
                title: "1/6 • OLM Belépés és Státusz",
                target_hint: "Felső sáv: OLM Jelvény [F12]",
                body: "Szigorú OLM módban munkafelvétel előtt szükséges az OLM belépés. Műszak végén az [OLM Kicsekkolás] gomb lezárja a jelenlétet. Másik terminálon belépve az előző munkamenet biztonságosan lezárul.",
            },
            TourStep {
                title: "2/6 • Munkaközi Keresés, Prioritás & Munkába vétel",
                target_hint: "Alsó Munkalista -> [↑ Felvesz (F2)]",
                body: "Szűrj GYR-re, megnevezésre vagy határidőre az oszlopokban. A ⚡ SÜRGŐS munkák mindig elöl vannak. MEO zárolás (⛔) esetén a felvétel tiltott.",
            },
            TourStep {
                title: "3/6 • MEO Ellenőrző Behívása (GYR / Művelet)",
                target_hint: "Műveletsor [📞] vagy Eszköztár [📞 MEO Hívás]",
                body: "Ha első darab, szúrópróba vagy gyanús hiba miatt MEO ellenőrt kérsz, kattints a [📞 MEO Hívás] gombra! Minden MEO-s azonnal értesül, és látod a képernyőn, ki indult el hozzád és mit jegyzőkönyvezett.",
            },
            TourStep {
                title: "4/6 • Külön Gépátszerelés (SMED)",
                target_hint: "Felső Aktív Munka -> [⚙ Átszerelés (F4)]",
                body: "Ha át kell állítani a gépet, indítsd el az Átszerelést! Ez elkülönítve méri az átállási időt, így nem rontja a darab-taktidőt.",
            },
            TourStep {
                title: "5/6 • Állásidő, Géphiba & Központi PDF Rajztár",
                target_hint: "[⏸ Állásidő (F5)], [🚨 Gép meghibásodott], [📐 Rajz]",
                body: "Géphiba vagy anyaghiány esetén indíts Állásidőt vagy azonnali vészjelzést. A Rajztárban a szerveren megosztott PDF rajzok is tallózhatók helyi másolás nélkül.",
            },
            TourStep {
                title: "6/6 • Lejelentés, LOT & Offline Üzemmód",
                target_hint: "Felső Aktív Munka -> [✓ Lejelentés (F9)]",
                body: "Add meg a jó és selejt darabot érintésbarát gombokkal. Ha megszakad a Wi-Fi/LAN, a terminál OFFLINE módban tovább dolgozik, majd automatikusan és duplikációmentesen szinkronizál.",
            },
        ],
    }
}

pub fn help_categories() -> &'static [&'static str] {
    &[
        "Összes",
        "MEO Behívás & Minőség",
        "Terminál & Offline",
        "Vezető, TMK & Térkép",
        "Nyomtatás, QR & Raktár",
        "Admin, QAD & Biztonság",
    ]
}

pub fn offline_help_articles() -> Vec<HelpArticle> {
    vec![
        HelpArticle {
            category: "MEO Behívás & Minőség",
            title: "MEO Ellenőrzési Kérés (Behívás) küldése GYR-hez vagy Művelethez",
            keywords: "meo hívás behívás kérés jelzés ellenőrzés gyr művelet felvétel jegyzőkönyv",
            content: "Bármely dolgozó, műszakvezető vagy admin küldhet élő MEO jelzést a felső [📞 MEO Hívás] gombbal, a dolgozói eszköztárból vagy közvetlenül a műveleti táblázat [📞] gombjával. Választható konkrét MŰVELET vagy TELJES GYR (gyártási rendelés), sürgősség (Normál / Sürgős / Kritikus) és ok. A kérés valós időben megjelenik MINDEN MEO-s képernyőjén. Amint egy MEO ellenőr rákattint a [✋ Felveszem] gombra, a többi MEO-s és a kérő dolgozó is látja ki indult el, majd a vizsgálat mentésekor (vagy a kérés lezárásakor) az állapot automatikusan JEGYZŐKÖNYVEZVE státuszra vált.",
        },
        HelpArticle {
            category: "MEO Behívás & Minőség",
            title: "Tűrésmezős Mérési Jegyzőkönyv, Selejt Pareto & HTML Export",
            keywords: "meo tűrés mérőpont névleges min max pareto selejt html jegyzőkönyv",
            content: "A [MEO] fülön tételenként/műveletenként előre rögzíthetők tűréspontok (névleges érték, alsó és felső tűréshatár, mértékegység). Vizsgálatkor a rendszer automatikusan kiértékeli a mért értékeket (OK / TŰRÉSEN KÍVÜL). A Napló fülön látható a Selejt-ok Pareto diagram és 1 kattintással nyomtatható/menthető HTML minőségi jegyzőkönyv.",
        },
        HelpArticle {
            category: "MEO Behívás & Minőség",
            title: "MEO Zárolás / Karantén & Kapcsolódó Tételek Kaszkádolása",
            keywords: "meo zárolás karantén kaszkád bom gpr gyártás blokkolás feloldás",
            content: "Minőségi hiba esetén zárolható adott Termék (Cikk), Gyártás (GYR), Művelet vagy Sarzs/LOT. A 'Kapcsolódó tételek betöltése' gombbal a beépülő alkatrészek és érintett testvér gyártások is egy kattintással zárolhatók. Aktív zárolás mellett a csarnoki terminál piros ⛔ MEO ZÁROLVA jelzést mutat, és blokkolja a munkafelvételt valamint a lejelentést a feloldásig.",
        },
        HelpArticle {
            category: "Terminál & Offline",
            title: "Keresés az oszlopokban, Állítható táblázat & Prioritási sorrend",
            keywords: "keresés szűrő megnevezés oszlop szélesség sürgős prioritás határidő",
            content: "A munkalistában van globális (ékezetfüggetlen) és külön oszloponkénti kereső (GYR, művelet, cikk, megnevezés, gép/üzem, határidő, megjegyzés). Minden táblázat oszlopszélén húzással állítható a szélesség (dupla kattintás visszaállítja). A ⚡ SÜRGŐS munkák mindig a lista tetején jelennek meg.",
        },
        HelpArticle {
            category: "Terminál & Offline",
            title: "Szerver-szinkronizált stopper, SMED Átszerelés & Offline Egyeztetés",
            keywords: "stopper időmérés smed átszerelés offline várólista szinkron",
            content: "A stopper szerver UTC időbélyeg alapján mér (szünet és állásidő levonással); az [⚙ Átszerelés (F4)] elkülönítve méri a beállítási időt. Hálózatkiesés esetén a terminál a helyi gyorsítótárból (offline_cache.json) tovább működik, és visszatérő kapcsolatkor duplikációmentesen (X-Client-Event-Id) szinkronizál.",
        },
        HelpArticle {
            category: "Vezető, TMK & Térkép",
            title: "Digitális Műszakátadási Napló (DE → DU → EJ) & Heti Kapacitásterv",
            keywords: "műszakátadás napló kapacitás terheltség műszakvezető",
            content: "A Műszerfalon (Üzemtérkép fül) 1 kattintással generálható a műszakátadási napló, amely automatikusan összesíti a nyitott/félkész munkákat, aktív MEO zárolásokat, hibajegyeket és az előző 8 óra jó/selejt darabszámát; a következő műszak aláírással veszi át. A Kapacitásterv kártya üzemrészenként mutatja a terheltséget a 40 órás heti kapacitáshoz képest.",
        },
        HelpArticle {
            category: "Vezető, TMK & Térkép",
            title: "TMK Ütemezett Megelőző Karbantartási Naptár (PM)",
            keywords: "tmk karbantartás pm naptár ciklus ütemezett ticket",
            content: "A Rajz/Raktár → MEO/Szerszám & TMK nézetben nap- vagy gyártási ciklusszám-alapú (DAYS / CYCLES) karbantartási tervek kezelhetők (RENDBEN / KÖZELGŐ / ESEDÉKES). Az elvégzett karbantartás leigazolható, vagy közvetlenül TMK hibajegy indítható belőle.",
        },
        HelpArticle {
            category: "Vezető, TMK & Térkép",
            title: "Élő Üzemtérkép & Gyári Alaprajz Tervező (Zoom / Mozgatás)",
            keywords: "térkép alaprajz zoom nagyítás kicsinyítés mozgatás scada",
            content: "A térképen falak, zónák, ajtók, ablakok, vészkijáratok, zsilipek, gépek és élő terminálok rajzolhatók (map.edit jogosultsággal). A nézet 55%–260% között nagyítható (Ctrl+Görgő vagy gombok), és a bal egérgomb hosszan nyomva tartásával / húzásával szabadon mozgatható.",
        },
        HelpArticle {
            category: "Vezető, TMK & Térkép",
            title: "Opcionális Napi Műszakvezetői Feladatterv",
            keywords: "feladatterv napi kiosztás műszakvezető opcionális dolgozó",
            content: "Az Üzemtérkép → Üzemi Felügyelet → Napi Feladatterv (Opc.) fülön a műszakvezető összeállíthatja adott terület dolgozóinak aznapi sorrendi feladatait (művelettel vagy egyedi leírással és céldarabszámmal). A funkció teljesen opcionális: ha nincs kiosztott terv (vagy ki van kapcsolva), a dolgozók ugyanúgy szabadon vehetnek fel bármely nyitott műveletet.",
        },
        HelpArticle {
            category: "Nyomtatás, QR & Raktár",
            title: "Leltározás & Android Zebra Vonalkód-olvasó (Termux + Web UI)",
            keywords: "leltár zebra android termux vonalkód szkennelés korrekció raktár",
            content: "A Rajz/Raktár → 📱 Leltár & Zebra Olvasó fülön indítható készlet-előtöltött vagy üres leltár munkamenet. Androidos Zebra adatgyűjtővel közvetlenül csatlakozhatsz a Termux Python appal (android_zebra_termux/nexus_zebra_scanner.py, offline várólistával) vagy a szerver beépített /scanner érintőképernyős oldalán. Lezáráskor a eltérések 1 kattintással könyvelhetők.",
        },
        HelpArticle {
            category: "Nyomtatás, QR & Raktár",
            title: "Hálózati Címkenyomtatás (TCP 9100), Raklap Címke & A4 QR Ív",
            keywords: "nyomtató zebra zpl 9100 ipp raklap címke qr kártya a4",
            content: "A szerver közvetlen TCP socketen küldi a Zebra ZPL címkéket (félkész és Raklap-összesítő ZPL címke). Az Admin → Felhasználók & QR alatt 1 kattintással nyomtatható elveszett dolgozói QR kártya, vagy exportálható az összes aktív dolgozó A4-es nyomtatható QR belépőkártya-íve.",
        },
        HelpArticle {
            category: "Nyomtatás, QR & Raktár",
            title: "Alapanyag Minimumkészlet-riasztás, LOT Követés & Központi PDF Rajztár",
            keywords: "készlet raktár minimum riasztás lot sarzs rajztár pdf megosztott",
            content: "A cikkeknél beállított min_stock_qty küszöb alá eső alapanyagokról élő piros riasztás jelenik meg a Raktárban és a Műszerfalon. A Rajztárban a központi megosztott mappa (drawings_shared_dir) PDF és képfájljai közvetlenül a szerveren keresztül tallózhatók helyi kliensmásolás nélkül.",
        },
        HelpArticle {
            category: "Admin, QAD & Biztonság",
            title: "QAD / ERP Összevont CSV/TSV Import & Automata Watchdog",
            keywords: "qad erp csv tsv import wo_lot wr_op watchdog dry-run",
            content: "Az Admin → CSV Motor → QAD Összevont Import felületen egyetlen fájlból tölthetők be a cikkek, gyártási rendelések és műveletek (wo_lot, wo_nbr, wo_part, wr_op, wr_wkctr stb. oszlopokkal). Automatikusan felismeri a pontosvessző (;), tab (TSV) és vessző (,) elválasztót, az erp_inbox/ figyelő pedig ütemezetten is feldolgozza.",
        },
        HelpArticle {
            category: "Admin, QAD & Biztonság",
            title: "OLM Auto-Kickout, Egypéldányos Belépés & Titkosított Audit",
            keywords: "olm belépés kicsekkolás beragadás aes argon2 sha256 biztonság terminál",
            content: "Ha egy dolgozó másik terminálon jelentkezik be, az előző munkamenet automatikusan lezárul (nincs beragadó felhasználó). OLM STRICT módban kicsekkoláskor a nyitott munkák lezárásra kerülnek. Minden PII adat AES-256-GCM titkosítással, az audit napló pedig SHA-256 láncolással védett.",
        },
    ]
}
