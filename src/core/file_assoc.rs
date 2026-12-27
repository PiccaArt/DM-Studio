//! Registrasi asosiasi file proyek `.dmps` beserta ikon aplikasinya di Windows Explorer
//! melalui `HKEY_CURRENT_USER\Software\Classes` (tidak membutuhkan hak Administrator).
//!
//! Modul ini tidak boleh bergantung pada `egui`.

use crate::core::project::PROJECT_EXTENSION;

/// Mendaftarkan ekstensi `.dmps` ke Windows agar menampilkan ikon DM Studio di File Explorer
/// dan otomatis membuka proyek saat diklik ganda.
pub fn register_dmps_file_association() -> Result<(), String> {
    #[cfg(windows)]
    {
        win32_impl::register_extension(PROJECT_EXTENSION)
    }
    #[cfg(not(windows))]
    {
        let _ = PROJECT_EXTENSION;
        Ok(())
    }
}

#[cfg(windows)]
mod win32_impl {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;

    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, REG_SZ, RegCloseKey, RegCreateKeyW, RegSetValueExW,
    };
    use windows_sys::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};

    const PROG_ID: &str = "DMStudio.Project";

    fn to_wide_null(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    fn set_hkcu_default_string(subkey: &str, value: &str) -> Result<(), String> {
        let subkey_w = to_wide_null(subkey);
        let value_w = to_wide_null(value);
        let mut hkey: HKEY = ptr::null_mut();

        let status = unsafe { RegCreateKeyW(HKEY_CURRENT_USER, subkey_w.as_ptr(), &mut hkey) };
        if status != 0 {
            return Err(format!(
                "Gagal membuka kunci registry \"{subkey}\" (kode {status})."
            ));
        }

        let byte_len = (value_w.len() * std::mem::size_of::<u16>()) as u32;
        let set_res = unsafe {
            RegSetValueExW(
                hkey,
                ptr::null(),
                0,
                REG_SZ,
                value_w.as_ptr().cast::<u8>(),
                byte_len,
            )
        };

        unsafe {
            RegCloseKey(hkey);
        }

        if set_res != 0 {
            return Err(format!(
                "Gagal menulis nilai registry untuk \"{subkey}\" (kode {set_res})."
            ));
        }
        Ok(())
    }

    pub fn register_extension(ext: &str) -> Result<(), String> {
        let exe_path = std::env::current_exe()
            .map_err(|err| format!("Gagal membaca lokasi aplikasi saat ini: {err}"))?;
        let exe_str = exe_path.to_string_lossy();

        // 1. Daftarkan ekstensi `.dmps` -> ProgID `DMStudio.Project`
        set_hkcu_default_string(&format!(r"Software\Classes\.{ext}"), PROG_ID)?;

        // 2. Deskripsi ramah di kolom "Type" File Explorer
        set_hkcu_default_string(
            &format!(r"Software\Classes\{PROG_ID}"),
            "Proyek DM Studio (.dmps)",
        )?;

        // 3. Ikon file `.dmps`: gunakan ikon khusus ekstensi yang tertanam di dm_studio.exe
        //    (Resource ID 2 = index 1, berasal dari `assets/extention.png` -> `dmps_file.ico`).
        set_hkcu_default_string(
            &format!(r"Software\Classes\{PROG_ID}\DefaultIcon"),
            &format!("\"{exe_str}\",1"),
        )?;

        // 4. Perintah saat pengguna klik ganda file `.dmps` di File Explorer
        set_hkcu_default_string(
            &format!(r"Software\Classes\{PROG_ID}\shell\open\command"),
            &format!("\"{exe_str}\" \"%1\""),
        )?;

        // 5. Beri tahu Windows Explorer agar langsung menyegarkan cache ikon `.dmps`
        unsafe {
            SHChangeNotify(
                SHCNE_ASSOCCHANGED as i32,
                SHCNF_IDLIST,
                ptr::null(),
                ptr::null(),
            );
        }

        Ok(())
    }
}
