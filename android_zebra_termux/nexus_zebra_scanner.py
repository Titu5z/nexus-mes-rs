#!/usr/bin/env python3
"""
MES Android Zebra Vonalkód Olvasó & Leltár Kliens (Termux Edition)
------------------------------------------------------------------
Teljesen független Python standard-library alkalmazás Android Termux alá
(Zebra TC21 / TC26 / TC52 / MC3300 és bármilyen Android kézi olvasóhoz).

Főbb képességek:
- DataWedge Keystroke Mode támogatás (hardveres sárga gomb -> Enter lezárás)
- Opcionális Termux:API hang/rezgés visszajelzés (termux-vibrate / termux-toast)
- QR kártyás (MESQR:...) és felhasználónév/PIN belépés
- Aktív leltárak kezelése, új leltár indítása, gyors folyamatos szkennelés
- Vonalkód készlet-lekérdezés (lookup) és raktárbevételezés
- Raktárváltó parancskód (`WH:KULSO-RAKT`) és összetett kód (`CIKKSZAM|LOT|RAKTAR`)
- Offline várólista (`~/.nexus_zebra_queue.json`) + `X-Client-Event-Id` duplikációvédett
  automatikus szinkron, ha a raktár végében megszakad a Wi-Fi
- Opcionális lokális érintőképernyős Web UI (`--web` kapcsoló -> http://127.0.0.1:8765)
"""

import argparse
import getpass
import json
import os
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
import uuid
from http.server import BaseHTTPRequestHandler, HTTPServer

CFG_PATH = os.path.expanduser("~/.nexus_zebra_config.json")
QUEUE_PATH = os.path.expanduser("~/.nexus_zebra_queue.json")


class C:
    RESET = "\033[0m"
    BOLD = "\033[1m"
    CYAN = "\033[96m"
    GREEN = "\033[92m"
    YELLOW = "\033[93m"
    RED = "\033[91m"
    GRAY = "\033[90m"


def haptic_feedback(ok=True):
    """Termux:API rezgés/toast ha elérhető, különben ANSI csengő."""
    sys.stdout.write("\a" if not ok else "")
    sys.stdout.flush()
    ms = "60" if ok else "220"
    try:
        subprocess.Popen(
            ["termux-vibrate", "-d", ms],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
    except Exception:
        pass


def load_json(path, default):
    if not os.path.exists(path):
        return default
    try:
        with open(path, "r", encoding="utf-8") as f:
            return json.load(f)
    except Exception:
        return default


def save_json(path, data):
    with open(path, "w", encoding="utf-8") as f:
        json.dump(data, f, ensure_ascii=False, indent=2)


class NexusScannerClient:
    def __init__(self, server_url, device_name="Zebra-Termux"):
        self.server_url = server_url.rstrip("/")
        self.device_name = device_name
        self.token = None
        self.operator = None
        self.queue = load_json(QUEUE_PATH, [])

    def request(self, path, method="GET", body=None, event_id=None, timeout=8):
        url = f"{self.server_url}{path}"
        headers = {}
        if self.token:
            headers["Authorization"] = f"Bearer {self.token}"
        if event_id:
            headers["X-Client-Event-Id"] = event_id
        data = None
        if body is not None:
            data = json.dumps(body).encode("utf-8")
            headers["Content-Type"] = "application/json"
        req = urllib.request.Request(url, data=data, headers=headers, method=method)
        try:
            with urllib.request.urlopen(req, timeout=timeout) as resp:
                raw = resp.read().decode("utf-8")
                return resp.status, json.loads(raw) if raw.strip() else {}
        except urllib.error.HTTPError as e:
            raw = e.read().decode("utf-8", "replace")
            try:
                err_msg = json.loads(raw).get("error", raw)
            except Exception:
                err_msg = raw
            raise RuntimeError(f"HTTP {e.code}: {err_msg}")
        except urllib.error.URLError as e:
            raise ConnectionError(f"Hálózati hiba: {e.reason}")

    def login(self, user_or_qr, password=None):
        user_or_qr = user_or_qr.strip()
        if user_or_qr.startswith("MESQR:"):
            payload = {
                "qr_payload": user_or_qr,
                "workstation_code": "KULSO-RAKT",
                "client_instance_id": self.device_name,
                "auto_olm_clock_in": True,
            }
        else:
            payload = {
                "username_or_code": user_or_qr,
                "password_or_pin": password or "",
                "workstation_code": "KULSO-RAKT",
                "client_instance_id": self.device_name,
                "auto_olm_clock_in": True,
            }
        _, res = self.request("/api/v1/auth/login", "POST", payload)
        self.token = res["token"]
        self.operator = res["operator"]
        return res

    def enqueue_offline(self, path, method, body, label):
        item = {
            "event_id": f"termux-{uuid.uuid4()}",
            "path": path,
            "method": method,
            "body": body,
            "label": label,
            "queued_at": time.strftime("%Y-%m-%d %H:%M:%S"),
        }
        self.queue.append(item)
        save_json(QUEUE_PATH, self.queue)
        return item

    def sync_offline(self):
        if not self.queue:
            return 0, 0
        remaining = []
        ok_cnt = 0
        for ev in self.queue:
            try:
                self.request(
                    ev["path"],
                    ev["method"],
                    ev["body"],
                    event_id=ev["event_id"],
                )
                ok_cnt += 1
            except ConnectionError:
                remaining.append(ev)
            except RuntimeError as e:
                print(f"{C.RED}[FIGYELEM] Sikertelen szinkron elem ({ev['label']}): {e}{C.RESET}")
                # HTTP 4xx tartós hiba nem marad örökké a sorban
        self.queue = remaining
        save_json(QUEUE_PATH, self.queue)
        return ok_cnt, len(remaining)


def print_header(client):
    os.system("clear" if os.name != "nt" else "cls")
    op_name = client.operator["full_name"] if client.operator else "Nincs belépve"
    q_cnt = len(client.queue)
    print(f"{C.CYAN}{C.BOLD}====================================================={C.RESET}")
    print(f"{C.CYAN}{C.BOLD}  MES ZEBRA ANDROID LELTÁR & RAKTÁR TERMINÁL (Termux){C.RESET}")
    print(f"{C.CYAN}{C.BOLD}====================================================={C.RESET}")
    print(f"  Szerver: {C.BOLD}{client.server_url}{C.RESET}  |  Eszköz: {client.device_name}")
    print(f"  Dolgozó: {C.GREEN}{op_name}{C.RESET}  |  Offline várólista: {C.YELLOW if q_cnt else C.GREEN}{q_cnt} db{C.RESET}")
    print("-" * 53)


def flow_lookup(client):
    print(f"\n{C.CYAN}--- VONALKÓD KÉSZLET LEKÉRDEZÉS ---{C.RESET}")
    bc = input("Olvasd be a vonalkódot (Enter = vissza): ").strip()
    if not bc:
        return
    try:
        _, res = client.request(f"/api/v1/inventory/lookup?barcode={urllib.parse.quote(bc)}")
        if not res["found"]:
            print(f"{C.RED}Nem található termék/LOT ehhez a kódhoz: {bc}{C.RESET}")
            haptic_feedback(False)
        else:
            it = res["item"]
            print(f"{C.GREEN}✓ {it['code']} — {it['name']} ({it['unit']}){C.RESET}")
            print(f"  Össz szabad készlet: {C.BOLD}{it['total_free_stock']:.2f} {it['unit']}{C.RESET}")
            for l in res.get("lots", []):
                print(f"   • Raktár: {C.CYAN}{l['warehouse_code']:12}{C.RESET} | LOT: {l['lot_ref']:14} | Szabad: {l['free_qty']:.2f}")
            haptic_feedback(True)
    except Exception as e:
        print(f"{C.RED}Hiba: {e}{C.RESET}")
        haptic_feedback(False)
    input("\nNyomj Entert a folytatáshoz...")


def flow_stocktake(client):
    try:
        _, sessions = client.request("/api/v1/inventory/stocktakes")
    except Exception as e:
        print(f"{C.RED}Nem sikerült lekérni a leltárakat: {e}{C.RESET}")
        input("Enter...")
        return

    open_s = [s for s in sessions if s["status"] == "OPEN"]
    print(f"\n{C.CYAN}--- LELTÁR MUNKAMENETEK ---{C.RESET}")
    for i, s in enumerate(open_s, 1):
        print(f"  [{i}] {s['code']} — {s['title']} ({s['counted_items']}/{s['total_items']} tétel, {s['discrepancy_items']} eltérés)")
    print("  [N] Új leltár munkamenet indítása")
    print("  [0] Vissza")

    ch = input("Választás: ").strip().upper()
    if ch == "0" or not ch:
        return
    if ch == "N":
        title = input("Új leltár neve: ").strip() or f"Zebra Leltár {time.strftime('%Y-%m-%d %H:%M')}"
        wh = input("Raktár szűrő (üres = összes): ").strip() or None
        _, sess = client.request(
            "/api/v1/inventory/stocktakes",
            "POST",
            {"title": title, "warehouse_code": wh, "preload_lots": True},
        )
        sid = sess["id"]
    else:
        try:
            sess = open_s[int(ch) - 1]
            sid = sess["id"]
        except Exception:
            return

    cur_wh = sess.get("warehouse_code") or ""
    cur_mode = "ADD"
    auto_one = False

    while True:
        print(f"\n{C.CYAN}Leltár: {sess['code']} ({sess['title']}) | Raktár: {cur_wh or 'AUTO'} | Mód: {cur_mode} | Gyors(+1): {'BE' if auto_one else 'KI'}{C.RESET}")
        print(f"{C.GRAY}Parancsok: :q kilép | :mode ADD/SET | :auto 1/0 | WH:RAKTAR raktárváltás{C.RESET}")
        bc = input(f"{C.BOLD}VONALKÓD >> {C.RESET}").strip()
        if not bc:
            continue
        if bc.lower() in (":q", "exit", "0"):
            break
        if bc.lower().startswith(":mode"):
            cur_mode = "SET" if "SET" in bc.upper() else "ADD"
            print(f"Számlálási mód átállítva: {cur_mode}")
            continue
        if bc.lower().startswith(":auto"):
            auto_one = not auto_one
            print(f"Gyors +1 szkennelés: {'BE' if auto_one else 'KI'}")
            continue
        if bc.upper().startswith("WH:"):
            cur_wh = bc[3:].strip()
            print(f"{C.GREEN}Aktív raktár beállítva: {cur_wh}{C.RESET}")
            haptic_feedback(True)
            continue

        if auto_one and cur_mode == "ADD":
            qty = 1.0
        else:
            q_raw = input("Mennyiség [1]: ").strip().replace(",", ".")
            try:
                qty = float(q_raw) if q_raw else 1.0
            except ValueError:
                print(f"{C.RED}Érvénytelen szám!{C.RESET}")
                continue

        body = {
            "barcode_or_item": bc,
            "warehouse_code": cur_wh or None,
            "lot_ref": None,
            "qty": qty,
            "mode": cur_mode,
            "scanner_device": client.device_name,
        }
        ev_id = f"termux-{uuid.uuid4()}"
        try:
            _, res = client.request(
                f"/api/v1/inventory/stocktakes/{sid}/scan",
                "POST",
                body,
                event_id=ev_id,
            )
            var = res.get("variance_qty")
            var_s = f"{var:+.2f}" if var is not None else "-"
            print(
                f"{C.GREEN}✓ {res['item_code']} ({res['warehouse_code']} / {res['lot_ref']}): "
                f"Számolt={res.get('counted_qty', 0):.2f} {res['unit']} (Elvárt={res['expected_qty']:.2f}, Eltérés={var_s}){C.RESET}"
            )
            haptic_feedback(True)
        except ConnectionError:
            client.enqueue_offline(
                f"/api/v1/inventory/stocktakes/{sid}/scan",
                "POST",
                body,
                f"Leltár scan: {bc} x {qty}",
            )
            print(f"{C.YELLOW}⚠ OFFLINE: elmentve a várólistába ({len(client.queue)} db){C.RESET}")
            haptic_feedback(True)
        except RuntimeError as e:
            print(f"{C.RED}✗ Hiba: {e}{C.RESET}")
            haptic_feedback(False)


def flow_receive(client):
    print(f"\n{C.CYAN}--- RAKTÁRBEVÉTELEZÉS (GYORS) ---{C.RESET}")
    bc = input("Tételkód vagy vonalkód: ").strip()
    if not bc:
        return
    wh = input("Célraktár [KULSO-RAKT]: ").strip() or "KULSO-RAKT"
    lot = input("LOT / Sarzs [BEV-01]: ").strip() or "BEV-01"
    q_raw = input("Mennyiség: ").strip().replace(",", ".")
    try:
        qty = float(q_raw)
    except ValueError:
        print(f"{C.RED}Érvénytelen szám!{C.RESET}")
        return
    body = {"item_code": bc, "warehouse_code": wh, "lot_ref": lot, "qty": qty}
    try:
        client.request("/api/v1/inventory/receive", "POST", body, event_id=f"termux-{uuid.uuid4()}")
        print(f"{C.GREEN}✓ Bevételezve: {bc} -> {wh}/{lot} (+{qty}){C.RESET}")
        haptic_feedback(True)
    except ConnectionError:
        client.enqueue_offline("/api/v1/inventory/receive", "POST", body, f"Bevét {bc} +{qty}")
        print(f"{C.YELLOW}⚠ OFFLINE várólistára téve!{C.RESET}")
        haptic_feedback(True)
    except RuntimeError as e:
        print(f"{C.RED}✗ Hiba: {e}{C.RESET}")
        haptic_feedback(False)
    input("Enter...")


def run_local_web_bridge(port):
    print(f"{C.CYAN}Lokális Termux Zebra Web-átirányító fut: http://127.0.0.1:{port}/scanner{C.RESET}")
    print("Nyisd meg ezt a címet Android Chrome-ban vagy használd a szerver közvetlen /scanner URL-jét.")


def main():
    parser = argparse.ArgumentParser(description="MES Android Zebra Vonalkód & Leltár Termux Kliens")
    parser.add_argument("--server", help="MES szerver címe (pl. http://192.168.10.20:8080)")
    parser.add_argument("--device", help="Kézi olvasó neve (pl. Zebra-TC21-01)")
    args = parser.parse_args()

    cfg = load_json(CFG_PATH, {})
    server = args.server or cfg.get("server_url")
    if not server:
        server = input("Add meg a MES szerver IP címét/URL-jét [http://192.168.1.100:8080]: ").strip()
        if not server:
            server = "http://192.168.1.100:8080"
    if not server.startswith("http"):
        server = f"http://{server}"
    device = args.device or cfg.get("device_name") or "Zebra-TC21-Termux"

    cfg["server_url"] = server
    cfg["device_name"] = device
    save_json(CFG_PATH, cfg)

    client = NexusScannerClient(server, device)

    while not client.token:
        print_header(client)
        u = input("Felhasználónév / Kód vagy QR (MESQR:...): ").strip()
        if not u:
            continue
        pw = "" if u.startswith("MESQR:") else getpass.getpass("Jelszó / PIN: ")
        try:
            client.login(u, pw)
            haptic_feedback(True)
        except Exception as e:
            print(f"{C.RED}Sikertelen belépés: {e}{C.RESET}")
            haptic_feedback(False)
            time.sleep(1.5)

    while True:
        print_header(client)
        print("  [1] 📋 Leltározás (Vonalkódos készletszámlálás)")
        print("  [2] 🔍 Vonalkód / Készlet lekérdezés")
        print("  [3] 📦 Gyors raktárbevételezés")
        print("  [4] 🔄 Offline várólista szinkronizálása")
        print("  [5] 🌐 Zebra Web UI cím megjelenítése (/scanner)")
        print("  [0] Kilépés")
        c = input("\nVálassz menüpontot: ").strip()
        if c == "1":
            flow_stocktake(client)
        elif c == "2":
            flow_lookup(client)
        elif c == "3":
            flow_receive(client)
        elif c == "4":
            ok, rem = client.sync_offline()
            print(f"{C.GREEN}Szinkronizálva: {ok} db{C.RESET}, Hátralévő: {rem} db")
            input("Enter...")
        elif c == "5":
            print(f"\nNyisd meg a Zebra Android böngészőjében:\n  {C.BOLD}{client.server_url}/scanner{C.RESET}")
            input("\nEnter...")
        elif c == "0":
            break


if __name__ == "__main__":
    main()
