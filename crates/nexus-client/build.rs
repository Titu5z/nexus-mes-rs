use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=../../icon.ico");
    println!("cargo:rerun-if-changed=../../icon.png");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let ico_path = manifest_dir.join("..").join("..").join("icon.ico");
    if !ico_path.exists() {
        println!("cargo:warning=icon.ico not found at {}", ico_path.display());
        return;
    }

    let ico_norm = fs::canonicalize(&ico_path)
        .unwrap_or(ico_path)
        .to_string_lossy()
        .replace('\\', "/");
    let ico_clean = ico_norm.trim_start_matches("//?/").to_string();

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR missing"));
    let rc_path = out_dir.join("app_icon.rc");
    let res_obj = out_dir.join("app_icon.o");

    let rc_content = format!("1 ICON \"{ico_clean}\"\n");
    if fs::write(&rc_path, rc_content).is_ok() {
        let status = Command::new("windres")
            .arg(&rc_path)
            .arg("-O")
            .arg("coff")
            .arg("-o")
            .arg(&res_obj)
            .status();
        match status {
            Ok(s) if s.success() => {
                println!("cargo:rustc-link-arg={}", res_obj.display());
            }
            Ok(s) => {
                println!("cargo:warning=windres exited with {s}, exe icon skipped");
            }
            Err(e) => {
                println!("cargo:warning=windres not available ({e}), exe icon skipped");
            }
        }
    }
}
