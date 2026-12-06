use chrono::Utc;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
use tokio::time::{timeout, Duration};

pub async fn probe_printer_tcp(ip: &str, port: u16) -> bool {
    let addr = format!("{ip}:{port}");
    matches!(
        timeout(Duration::from_millis(800), TcpStream::connect(&addr)).await,
        Ok(Ok(_))
    )
}

pub async fn send_zpl_to_network_printer(
    printer_ip: &str,
    port: u16,
    zpl_payload: &str,
) -> Result<(), String> {
    let addr = format!("{printer_ip}:{port}");
    let mut stream = timeout(Duration::from_secs(3), TcpStream::connect(&addr))
        .await
        .map_err(|_| format!("Nyomtató időtúllépés: {addr}"))?
        .map_err(|e| format!("Kapcsolódási hiba ({addr}): {e}"))?;

    stream
        .write_all(zpl_payload.as_bytes())
        .await
        .map_err(|e| format!("Nyomtatási írási hiba: {e}"))?;
    stream.flush().await.ok();
    Ok(())
}

pub fn build_job_label_zpl(
    gyr_number: &str,
    gyr_id: &str,
    op_number: i32,
    op_name: &str,
    item_code: &str,
    item_name: &str,
    qty: f64,
    lot_ref: &str,
    operator_code: &str,
    copies: u32,
) -> String {
    let ts = Utc::now().format("%Y-%m-%d %H:%M").to_string();
    let qr_data = format!(
        "GYR:{gyr_number}|ID:{gyr_id}|OP:{op_number}|ITEM:{item_code}|QTY:{qty}|LOT:{lot_ref}"
    );
    let safe_copies = copies.clamp(1, 50);

    format!(
        "^XA\n\
         ^CI28\n\
         ^PW812\n\
         ^LL406\n\
         ^FO30,25^A0N,34,34^FDMES FELKESZ CIMKE^FS\n\
         ^FO30,68^GB750,2,2^FS\n\
         ^FO30,85^A0N,28,28^FDGYR: {gyr_number} ({gyr_id})  MUV: {op_number} - {op_name}^FS\n\
         ^FO30,125^A0N,26,26^FDTETEL: {item_code}^FS\n\
         ^FO30,160^A0N,24,24^FD{item_name}^FS\n\
         ^FO30,205^A0N,38,38^FDMENNYISEG: {qty:.1} db^FS\n\
         ^FO30,255^A0N,24,24^FDLOT/REF: {lot_ref}^FS\n\
         ^FO30,290^A0N,22,22^FDOPERATOR: {operator_code}  DATUM: {ts}^FS\n\
         ^FO560,95^BQN,2,6^FDQA,{qr_data}^FS\n\
         ^PQ{safe_copies}\n\
         ^XZ\n"
    )
}

#[allow(clippy::too_many_arguments)]
pub fn build_pallet_label_zpl(
    pallet_code: &str,
    customer_name: &str,
    gyr_numbers: &str,
    items_summary: &str,
    total_qty: f64,
    operator_code: &str,
    copies: u32,
) -> String {
    let ts = Utc::now().format("%Y-%m-%d %H:%M").to_string();
    let safe_copies = copies.clamp(1, 50);
    let qr_data = format!("PALLET:{pallet_code}|GYR:{gyr_numbers}|QTY:{total_qty:.0}|CUST:{customer_name}");

    format!(
        "^XA\n\
         ^CI28\n\
         ^PW812\n\
         ^LL520\n\
         ^FO30,22^A0N,38,38^FDRaklap-osszesito / RAKLAPOZAS^FS\n\
         ^FO30,68^GB750,3,3^FS\n\
         ^FO30,85^A0N,30,30^FDRAKLAP ID: {pallet_code}^FS\n\
         ^FO30,125^A0N,26,26^FDVEVO / CEL: {customer_name}^FS\n\
         ^FO30,162^A0N,24,24^FDGYR-EK: {gyr_numbers}^FS\n\
         ^FO30,198^A0N,24,24^FDTETELEK: {items_summary}^FS\n\
         ^FO30,248^A0N,42,42^FDOSSZ MENNY.: {total_qty:.1} db^FS\n\
         ^FO30,310^A0N,22,22^FDCSOMAGOLTA: {operator_code} | {ts}^FS\n\
         ^FO555,105^BQN,2,6^FDQA,{qr_data}^FS\n\
         ^PQ{safe_copies}\n\
         ^XZ\n"
    )
}
