//! Build script untuk menyematkan 2 ikon Windows dan metadata resmi `VERSIONINFO`
//! ke dalam biner Windows (`DM Studio.exe`):
//! - Resource ID 1 (index 0): `assets/dm_studio.ico` (ikon aplikasi `.exe`)
//! - Resource ID 2 (index 1): `assets/dmps_file.ico` (ikon khusus file proyek `.dmps`)
//! - `VS_VERSION_INFO`: Versi `5.0.1.0`, `PT. Diamond Inti Solusindo`, `DM Studio`.
//!
//! Menggunakan `rc.exe` dari Windows SDK tanpa dependensi tambahan.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/dm_studio.ico");
    println!("cargo:rerun-if-changed=assets/dmps_file.ico");
    println!("cargo:rerun-if-changed=build.rs");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let Ok(manifest_dir) = env::var("CARGO_MANIFEST_DIR") else {
        return;
    };
    let Ok(out_dir) = env::var("OUT_DIR") else {
        return;
    };

    let assets_dir = Path::new(&manifest_dir).join("assets");
    let app_ico = assets_dir.join("dm_studio.ico");
    let ext_ico = assets_dir.join("dmps_file.ico");
    if !app_ico.is_file() {
        return;
    }

    let Some(rc_exe) = find_rc_exe() else {
        println!("cargo:warning=rc.exe tidak ditemukan; ikon & VERSIONINFO Windows dilewati.");
        return;
    };

    let rc_file = Path::new(&out_dir).join("dm_studio_icon.rc");
    let res_file = Path::new(&out_dir).join("dm_studio_icon.res");

    let app_ico_escaped = app_ico.to_string_lossy().replace('\\', "/");
    let mut rc_content = format!("1 ICON \"{app_ico_escaped}\"\r\n");
    if ext_ico.is_file() {
        let ext_ico_escaped = ext_ico.to_string_lossy().replace('\\', "/");
        rc_content.push_str(&format!("2 ICON \"{ext_ico_escaped}\"\r\n"));
    }

    // Metadata resmi Windows (muncul di Properties -> Details pada DM Studio.exe)
    rc_content.push_str(
        r#"
1 VERSIONINFO
FILEVERSION 5,0,1,0
PRODUCTVERSION 5,0,1,0
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904b0"
        BEGIN
            VALUE "CompanyName", "PT. Diamond Inti Solusindo\0"
            VALUE "FileDescription", "DM Studio - Editor Cetak Foto\0"
            VALUE "FileVersion", "5.0.1.0\0"
            VALUE "InternalName", "DM Studio\0"
            VALUE "LegalCopyright", "Copyright (C) 2025 - 2026 PT. Diamond Inti Solusindo\0"
            VALUE "OriginalFilename", "DM Studio.exe\0"
            VALUE "ProductName", "DM Studio\0"
            VALUE "ProductVersion", "5.0.1\0"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x409, 1200
    END
END
"#,
    );

    if fs::write(&rc_file, rc_content).is_err() {
        return;
    }

    let status = Command::new(rc_exe)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res_file)
        .arg(&rc_file)
        .status();

    if let Ok(st) = status
        && st.success()
        && res_file.is_file()
    {
        println!("cargo:rustc-link-arg-bins={}", res_file.display());
    }
}

fn find_rc_exe() -> Option<PathBuf> {
    if Command::new("rc.exe").arg("/?").output().is_ok() {
        return Some(PathBuf::from("rc.exe"));
    }

    let kits_bin = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let entries = fs::read_dir(kits_bin).ok()?;
    let mut candidates: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path().join("x64").join("rc.exe"))
        .filter(|p| p.is_file())
        .collect();
    candidates.sort();
    candidates.pop()
}
