//! Native Windows resources, compiled with the Windows SDK already used for linking.
#![forbid(unsafe_code)]
use std::{env, fs, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/Tracknest.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::copy("assets/Tracknest.ico", out.join("Tracknest.ico")).unwrap();
    let version = env!("CARGO_PKG_VERSION");
    let numbers = version.split('-').next().unwrap().replace('.', ",");
    let rc = format!(
        r#"1 ICON "Tracknest.ico"
1 VERSIONINFO
 FILEVERSION {numbers},0
 PRODUCTVERSION {numbers},0
 FILEFLAGSMASK 0x3fL
 FILEFLAGS 0x02L
 FILEOS 0x40004L
 FILETYPE 0x1L
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904b0"
  BEGIN
   VALUE "ProductName", "Tracknest Studio\0"
   VALUE "FileDescription", "Tracknest\0"
   VALUE "FileVersion", "{version}\0"
   VALUE "ProductVersion", "{version}\0"
   VALUE "InternalName", "Tracknest\0"
   VALUE "OriginalFilename", "Tracknest.exe\0"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x0409, 1200
 END
END
"#
    );
    fs::write(out.join("Tracknest.rc"), rc).unwrap();
    let ok = Command::new("rc.exe")
        .args(["/nologo", "/fo", "Tracknest.res", "Tracknest.rc"])
        .current_dir(&out)
        .status()
        .expect("Run from Developer PowerShell with the Windows SDK");
    assert!(ok.success(), "Windows resource compilation failed");
    println!(
        "cargo:rustc-link-arg-bin=Tracknest={}",
        out.join("Tracknest.res").display()
    );
}
