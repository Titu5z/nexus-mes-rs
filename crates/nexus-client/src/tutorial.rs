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
        "ADMIN" => vec![
            TourStep {
                title: "1/4 • Központi Adminisztráció és CSV Motor",
                target_hint: "Felső menü: [Admin] fül",
                body: "Az Admin fülön minden törzsadat (Csarnok, Gépcsoport, Dolgozó, Műszak/Szünet, Állásidő, Nyomtató) kezelhető. A CSV Motorral Excelből (; vagy , elválasztóval) Dry-Run előnézettel importálhatsz.",
            },
            TourStep {
                title: "2/4 • OLM Üzemmódok és Védelem",
                target_hint: "Admin -> Rendszerbeállítások",
                body: "Választhatsz a DISABLED (csak MES), OPTIONAL_SOFT (figyelmeztet), vagy STRICT_AUTO_KICKOUT (OLM kicsekkoláskor automatikusan lezárja a beragadt munkákat és kidobja a klienst) módok között.",
            },
            TourStep {
                title: "3/4 • Megmásíthatatlan Audit Napló",
                target_hint: "Admin -> Audit Napló",
                body: "Minden művelet (belépés, lejelentés, taktidő jóváhagyás, nyomtatás) SHA-256 hash-lánccal rögzül. A 'Lánc integritás ellenőrzése' gomb azonnal kiszűri az utólagos módosítást.",
            },
            TourStep {
                title: "4/4 • Több Kliens Szinkronizáció",
                target_hint: "Felső sáv: Élő WS indikátor",
                body: "Több Windows kliens is futhat párhuzamosan ugyanabban a csarnokban. Minden változás azonnal szinkronizálódik WebSocketen keresztül.",
            },
        ],
        "SHIFT_LEAD" | "PLANNER" => vec![
            TourStep {
                title: "1/4 • Élő Üzemi Folyamattérkép",
                target_hint: "Felső menü: [Üzemtérkép & KPI] fül",
                body: "Kattints bármelyik gépcsoport csomópontjára a térképen! Jobb oldalon azonnal megjelenik az aktív operátor, a futó GYR, a napi OEE és a nyitott hibaticketek.",
            },
            TourStep {
                title: "2/4 • Öntanuló Taktidő Jóváhagyás",
                target_hint: "Üzemtérkép & KPI -> Taktidő Javaslatok",
                body: "A rendszer méri a tiszta nettó darabidőt (szünet, állásidő és SMED nélkül). Ha eltérés van, 'PENDING_APPROVAL' javaslatot ad, amit itt fogadhatsz el vagy utasíthatsz el.",
            },
            TourStep {
                title: "3/4 • OLM Anomáliák és Beragadt Munkák",
                target_hint: "Műveletek / OLM -> OLM Jelenlét",
                body: "Ha egy operátor lejelentés nélkül csekkol ki, a rendszer automatikusan lezárja a munkát, elmenti az időt, és piros anomáliát jelez ezen a panelen.",
            },
            TourStep {
                title: "4/4 • Hibaticketek és MTTR/MTBF",
                target_hint: "Műveletek / OLM -> Hibaticketek",
                body: "Kövesd nyomon a karbantartási és minőségi ticketeket. A megoldáskor a rendszer automatikusan kiszámítja a javítási időt (MTTR).",
            },
        ],
        _ => vec![
            TourStep {
                title: "1/5 • OLM Belépés és Státusz",
                target_hint: "Felső sáv: OLM Jelvény [F12]",
                body: "Szigorú OLM módban munkafelvétel előtt szükséges az OLM belépés. Műszak végén az [OLM Kicsekkolás] gomb lezárja a jelenlétet.",
            },
            TourStep {
                title: "2/5 • Munkába vétel a Listából",
                target_hint: "Alsó Munkalista -> [↑ Munkába vétel (F2)]",
                body: "Szűrj GYR számra, tételkódra vagy gépcsoportra az alsó táblázatban, majd kattints a [↑ Munkába vétel] gombra. Több dolgozó is csatlakozhat ugyanarra a műveletre.",
            },
            TourStep {
                title: "3/5 • Külön Gépátszerelés (SMED)",
                target_hint: "Felső Aktív Munka -> [⚙ Átszerelés (F4)]",
                body: "Ha át kell állítani a gépet, indítsd el az Átszerelést! Ez elkülönítve méri az átállási időt, így nem rontja a darab-taktidőt.",
            },
            TourStep {
                title: "4/5 • Állásidő és Rajztár",
                target_hint: "[⏸ Állásidő (F5)] és Középső Eszköztár",
                body: "Géphiba vagy anyaghiány esetén indíts Állásidőt a 17 ok-kód egyikével. A Rajztár gombbal nagyítható műszaki rajzot nyithatsz meg letöltés nélkül.",
            },
            TourStep {
                title: "5/5 • Lejelentés és Beépülők (LOT)",
                target_hint: "Felső Aktív Munka -> [✓ Lejelentés (F9)]",
                body: "Add meg az elkészült és selejt mennyiséget! A rendszer kiszámítja a beépülő anyagokat, és engedi több LOT/REF tételből a lekönyvelést.",
            },
        ],
    }
}

pub fn offline_help_articles() -> Vec<HelpArticle> {
    vec![
        HelpArticle {
            category: "MES & Lejelentés",
            title: "Hogyan működik a szerver-szinkronizált stopper?",
            keywords: "stopper időmérés szerver szünet levonás",
            content: "A munkába vétel pillanatát a központi szerver rögzíti UTC időbélyeggel. Kliens újraindítás vagy másik terminálra váltás esetén is pontos marad. A beállított műszakszüneteket és az állásidőket a rendszer automatikusan levonja a nettó darabidőből.",
        },
        HelpArticle {
            category: "SMED Átszerelés",
            title: "Miért mérjük külön a gépátszerelést?",
            keywords: "smed átszerelés átállás f4",
            content: "Az [⚙ Átszerelés (F4)] gomb külön rekordban (setup_logs) méri a gépátállást. Így a beállítási idő nem torzítja a darab-taktidőt, és külön SMED hatékonysági statisztika készül belőle.",
        },
        HelpArticle {
            category: "Öntanuló Taktidő",
            title: "Hogyan tanul a rendszer és miért kér jóváhagyást?",
            keywords: "taktidő norma öntanuló javaslat jóváhagyás",
            content: "A motor minden normál lejelentésből kiszűri a kiugró értékeket (IQR + trimmelt átlag). Ha a valós átlag a beállított küszöbnél (pl. ±10%) jobban eltér, PENDING_APPROVAL javaslatot készít, amelyet csak a Műszakvezető vagy Admin hagyhat jóvá.",
        },
        HelpArticle {
            category: "OLM Munkaügy",
            title: "Mit tesz az OLM Auto-Kickout (beragadás-védelem)?",
            keywords: "olm belépés kicsekkolás beragadás kidobás f12",
            content: "STRICT_AUTO_KICKOUT módban ha a dolgozó nyitott munkával vagy állásidővel kicsekkol, a szerver atomikus tranzakcióban lezárja a munkát, elmenti az addig eltelt időt, anomália riasztást küld a vezetőnek, és WebSocketen azonnal kilépteti a munkaállomás kliensét.",
        },
        HelpArticle {
            category: "Nyomtatás & ZPL",
            title: "Hálózati címkenyomtatás (TCP 9100 ZPL / IPP)",
            keywords: "nyomtató zebra zpl 9100 ipp címke qr",
            content: "A szerver közvetlen TCP socketen küldi a Zebra ZPL parancsokat (QR-kóddal, GYR-rel, LOT-tal) a gyári nyomtatóknak. Ha egy nyomtató offline, a kliens megmutatja a generált ZPL előnézetet is.",
        },
        HelpArticle {
            category: "Admin & CSV",
            title: "Univerzális CSV Import (Dry-Run és Magyar Excel támogatás)",
            keywords: "csv import export sablon dry-run windows-1250",
            content: "A CSV motor automatikusan felismeri az UTF-8-SIG és Windows-1250 kódolást, valamint a pontosvessző (;) és vessző (,) elválasztót. Minden feltöltés előtt futtatható Dry-Run validáció, amely sorra pontosan jelzi az esetleges hibákat.",
        },
        HelpArticle {
            category: "Biztonság & Audit",
            title: "AES-256-GCM titkosítás és SHA-256 Audit lánc",
            keywords: "titkosítás aes argon2 audit sha256 biztonság",
            content: "A jelszavak Argon2id hash-sel, a dolgozói személyes adatok, nyomtató jelszavak, ticketek és megjegyzések AES-256-GCM titkosítással tárolódnak. Az audit napló minden sora az előző sor SHA-256 lenyomatához láncolódik.",
        },
    ]
}
