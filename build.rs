//! سكربت بناء صفري بدون تبعيات خارجية:
//! يدمج أيقونة `assets/mumli.ico` ومعلومات الإصدار `VERSIONINFO` داخل `Mumli.exe` على ويندوز
//! باستخدام `windres` (MinGW على لينكس/ويندوز) أو `rc.exe` (MSVC على Windows CI).

use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/mumli.rc");
    println!("cargo:rerun-if-changed=assets/mumli.ico");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let rc_path = manifest.join("assets").join("mumli.rc");
    if !rc_path.is_file() {
        return;
    }
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    if target_env == "gnu" {
        let obj = out_dir.join("mumli_res.o");
        let windres_candidates = ["x86_64-w64-mingw32-windres", "windres"];
        for bin in windres_candidates {
            let status = Command::new(bin)
                .current_dir(&manifest)
                .args(["-i"])
                .arg(&rc_path)
                .args(["-o"])
                .arg(&obj)
                .args(["-O", "coff"])
                .status();
            if let Ok(st) = status
                && st.success()
                && obj.is_file()
            {
                println!("cargo:rustc-link-arg-bins={}", obj.display());
                return;
            }
        }
        println!("cargo:warning=windres غير متوفر — لم تُدمج الأيقونة داخل Mumli.exe");
    } else if target_env == "msvc" {
        let res = out_dir.join("mumli_res.res");
        if let Some(rc_exe) = find_msvc_rc() {
            let status = Command::new(rc_exe)
                .current_dir(&manifest)
                .args(["/nologo", "/fo"])
                .arg(&res)
                .arg(&rc_path)
                .status();
            if let Ok(st) = status
                && st.success()
                && res.is_file()
            {
                println!("cargo:rustc-link-arg-bins={}", res.display());
                return;
            }
        }
        println!("cargo:warning=rc.exe غير متوفر — لم تُدمج الأيقونة داخل Mumli.exe");
    }
}

fn find_msvc_rc() -> Option<PathBuf> {
    if let Ok(st) = Command::new("rc.exe").arg("/?").output()
        && !st.stdout.is_empty()
    {
        return Some(PathBuf::from("rc.exe"));
    }
    let kits = PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin");
    if !kits.is_dir() {
        return None;
    }
    let mut versions: Vec<PathBuf> = std::fs::read_dir(&kits)
        .ok()?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .filter(|p| p.is_dir())
        .collect();
    versions.sort();
    for v in versions.into_iter().rev() {
        let cand = v.join("x64").join("rc.exe");
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}
