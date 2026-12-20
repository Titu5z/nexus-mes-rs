pub const PERM_OLM_CLOCK_IN_OUT: &str = "olm.clock_in_out";
pub const PERM_OLM_VIEW_ALL: &str = "olm.view_all";
pub const PERM_OLM_FORCE_CHECKOUT: &str = "olm.force_checkout";
pub const PERM_OLM_EDIT_ATTENDANCE: &str = "olm.edit_attendance";
pub const PERM_MES_JOB_START_REPORT: &str = "mes.job_start_report";
pub const PERM_MES_DOWNTIME_LOG: &str = "mes.downtime_log";
pub const PERM_MES_SETUP_SMED: &str = "mes.setup_smed";
pub const PERM_MES_OVERRIDE_OTHER_JOB: &str = "mes.override_other_job";
pub const PERM_MES_VIEW_DRAWINGS_DOCS: &str = "mes.view_drawings_docs";
pub const PERM_MES_PRINT_LABEL: &str = "mes.print_label";
pub const PERM_TICKET_CREATE: &str = "ticket.create";
pub const PERM_TICKET_MANAGE: &str = "ticket.manage";
pub const PERM_ERP_MANAGE_WORKORDERS: &str = "erp.manage_workorders";
pub const PERM_INV_STOCK_MOVE: &str = "inv.stock_move";
pub const PERM_INV_NEGATIVE_STOCK: &str = "inv.manage_negative_stock";
pub const PERM_INV_STOCKTAKE: &str = "inv.stocktake";
pub const PERM_SHIFT_ASSIGN_DAILY_TASKS: &str = "shift.assign_daily_tasks";
pub const PERM_TAKT_APPROVE: &str = "takt.approve";
pub const PERM_MEO_INSPECT: &str = "meo.inspect";
pub const PERM_MEO_QUARANTINE: &str = "meo.quarantine";
pub const PERM_STATS_VIEW_OWN: &str = "stats.view_own";
pub const PERM_STATS_VIEW_PLANT: &str = "stats.view_plant";
pub const PERM_MAP_VIEW: &str = "map.view";
pub const PERM_MAP_EDIT: &str = "map.edit";
pub const PERM_USERS_VIEW: &str = "users.view";
pub const PERM_ADMIN_USERS_ROLES: &str = "admin.users_and_roles";
pub const PERM_ADMIN_CSV: &str = "admin.csv_import_export";
pub const PERM_ADMIN_FULL_SYSTEM: &str = "admin.full_system";

pub fn all_permissions_catalog() -> Vec<(&'static str, &'static str)> {
    vec![
        (PERM_OLM_CLOCK_IN_OUT, "OLM Saját ki-/belépés"),
        (PERM_OLM_VIEW_ALL, "OLM Összes jelenlét megtekintése"),
        (PERM_OLM_FORCE_CHECKOUT, "OLM Kényszerített kiléptetés"),
        (PERM_OLM_EDIT_ATTENDANCE, "OLM Jelenlét korrekció"),
        (PERM_MES_JOB_START_REPORT, "MES Munkába vétel és lejelentés"),
        (PERM_MES_DOWNTIME_LOG, "MES Állásidő indítás/zárás"),
        (PERM_MES_SETUP_SMED, "MES Gépátszerelés (SMED) mérés"),
        (PERM_MES_OVERRIDE_OTHER_JOB, "MES Más munkájának/csapatának kezelése"),
        (PERM_MES_VIEW_DRAWINGS_DOCS, "Rajztár és DBJ megtekintése"),
        (PERM_MES_PRINT_LABEL, "Hálózati címkenyomtatás"),
        (PERM_TICKET_CREATE, "Hibaticket létrehozása"),
        (PERM_TICKET_MANAGE, "Hibaticketek kezelése / lezárása"),
        (PERM_ERP_MANAGE_WORKORDERS, "Termékek, GYR és Műveletterv kezelése"),
        (PERM_INV_STOCK_MOVE, "Raktárközi mozgás és készletbevétel"),
        (PERM_INV_NEGATIVE_STOCK, "Negatív raktárkészlet engedélyezése termékenként"),
        (PERM_INV_STOCKTAKE, "Leltározás és vonalkódos készletszámlálás (Zebra / Asztali)"),
        (PERM_SHIFT_ASSIGN_DAILY_TASKS, "Napi dolgozói feladatterv összeállítása (opcionális)"),
        (PERM_TAKT_APPROVE, "Öntanuló taktidő javaslatok jóváhagyása"),
        (PERM_MEO_INSPECT, "MEO Minőségellenőrzés, elsődarab és szúrópróba jóváhagyás"),
        (PERM_MEO_QUARANTINE, "MEO Termék / Gyártás / LOT zárolása (karantén) és feloldása"),
        (PERM_STATS_VIEW_OWN, "Saját statisztikák megtekintése"),
        (PERM_STATS_VIEW_PLANT, "Üzemi, csarnok és dolgozói statisztikák"),
        (PERM_MAP_VIEW, "Üzemtérkép és gyári alaprajz megtekintése"),
        (PERM_MAP_EDIT, "Gyári alaprajz & térkép szerkesztése (Tervező)"),
        (PERM_USERS_VIEW, "Felhasználók és aktív állapotuk megtekintése"),
        (PERM_ADMIN_USERS_ROLES, "Felhasználók és szerepkörök/jogosultságok szerkesztése"),
        (PERM_ADMIN_CSV, "CSV Import / Export"),
        (PERM_ADMIN_FULL_SYSTEM, "Teljes rendszeradminisztráció"),
    ]
}

pub fn default_roles() -> Vec<(&'static str, &'static str, Vec<&'static str>)> {
    vec![
        (
            "ADMIN",
            "Rendszer Adminisztrátor",
            vec![PERM_ADMIN_FULL_SYSTEM],
        ),
        (
            "SHIFT_LEAD",
            "Műszakvezető / Csoportvezető",
            vec![
                PERM_OLM_CLOCK_IN_OUT,
                PERM_OLM_VIEW_ALL,
                PERM_OLM_FORCE_CHECKOUT,
                PERM_MES_JOB_START_REPORT,
                PERM_MES_DOWNTIME_LOG,
                PERM_MES_SETUP_SMED,
                PERM_MES_OVERRIDE_OTHER_JOB,
                PERM_MES_VIEW_DRAWINGS_DOCS,
                PERM_MES_PRINT_LABEL,
                PERM_TICKET_CREATE,
                PERM_TICKET_MANAGE,
                PERM_ERP_MANAGE_WORKORDERS,
                PERM_INV_STOCK_MOVE,
                PERM_INV_NEGATIVE_STOCK,
                PERM_INV_STOCKTAKE,
                PERM_SHIFT_ASSIGN_DAILY_TASKS,
                PERM_TAKT_APPROVE,
                PERM_MEO_INSPECT,
                PERM_MEO_QUARANTINE,
                PERM_STATS_VIEW_OWN,
                PERM_STATS_VIEW_PLANT,
                PERM_MAP_VIEW,
                PERM_MAP_EDIT,
                PERM_USERS_VIEW,
            ],
        ),
        (
            "OPERATOR",
            "Termelési Operátor",
            vec![
                PERM_OLM_CLOCK_IN_OUT,
                PERM_MES_JOB_START_REPORT,
                PERM_MES_DOWNTIME_LOG,
                PERM_MES_SETUP_SMED,
                PERM_MES_VIEW_DRAWINGS_DOCS,
                PERM_MES_PRINT_LABEL,
                PERM_TICKET_CREATE,
                PERM_STATS_VIEW_OWN,
                PERM_MAP_VIEW,
            ],
        ),
        (
            "PLANNER",
            "Termeléstervező / Technológus",
            vec![
                PERM_OLM_CLOCK_IN_OUT,
                PERM_MES_VIEW_DRAWINGS_DOCS,
                PERM_MES_PRINT_LABEL,
                PERM_ERP_MANAGE_WORKORDERS,
                PERM_TAKT_APPROVE,
                PERM_TICKET_CREATE,
                PERM_STATS_VIEW_OWN,
                PERM_STATS_VIEW_PLANT,
                PERM_MAP_VIEW,
                PERM_USERS_VIEW,
                PERM_ADMIN_CSV,
            ],
        ),
        (
            "WAREHOUSE",
            "Raktáros / Logisztika",
            vec![
                PERM_OLM_CLOCK_IN_OUT,
                PERM_MES_VIEW_DRAWINGS_DOCS,
                PERM_MES_PRINT_LABEL,
                PERM_INV_STOCK_MOVE,
                PERM_INV_STOCKTAKE,
                PERM_TICKET_CREATE,
                PERM_STATS_VIEW_OWN,
                PERM_MAP_VIEW,
            ],
        ),
        (
            "HR_OLM",
            "HR / Munkaügy (OLM)",
            vec![
                PERM_OLM_CLOCK_IN_OUT,
                PERM_OLM_VIEW_ALL,
                PERM_OLM_FORCE_CHECKOUT,
                PERM_OLM_EDIT_ATTENDANCE,
                PERM_STATS_VIEW_OWN,
                PERM_STATS_VIEW_PLANT,
                PERM_MAP_VIEW,
                PERM_USERS_VIEW,
            ],
        ),
        (
            "TMK",
            "TMK Karbantartó",
            vec![
                PERM_OLM_CLOCK_IN_OUT,
                PERM_MES_JOB_START_REPORT,
                PERM_MES_DOWNTIME_LOG,
                PERM_MES_SETUP_SMED,
                PERM_MES_VIEW_DRAWINGS_DOCS,
                PERM_MES_PRINT_LABEL,
                PERM_TICKET_CREATE,
                PERM_TICKET_MANAGE,
                PERM_STATS_VIEW_OWN,
                PERM_STATS_VIEW_PLANT,
                PERM_MAP_VIEW,
                PERM_USERS_VIEW,
            ],
        ),
        (
            "OFFICE",
            "Irodai Dolgozó / Ügyintéző",
            vec![
                PERM_OLM_CLOCK_IN_OUT,
                PERM_OLM_VIEW_ALL,
                PERM_MES_VIEW_DRAWINGS_DOCS,
                PERM_ERP_MANAGE_WORKORDERS,
                PERM_TICKET_CREATE,
                PERM_MEO_INSPECT,
                PERM_STATS_VIEW_OWN,
                PERM_STATS_VIEW_PLANT,
                PERM_MAP_VIEW,
                PERM_USERS_VIEW,
            ],
        ),
        (
            "MEO",
            "MEO Minőségellenőr (Iroda)",
            vec![
                PERM_OLM_CLOCK_IN_OUT,
                PERM_MES_VIEW_DRAWINGS_DOCS,
                PERM_MES_PRINT_LABEL,
                PERM_TICKET_CREATE,
                PERM_TICKET_MANAGE,
                PERM_MEO_INSPECT,
                PERM_MEO_QUARANTINE,
                PERM_STATS_VIEW_OWN,
                PERM_STATS_VIEW_PLANT,
                PERM_MAP_VIEW,
                PERM_USERS_VIEW,
            ],
        ),
    ]
}
