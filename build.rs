use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=assets/deskfade.ico");
    println!("cargo:rerun-if-env-changed=WindowsSdkDir");
    let sdk = env::var_os("WindowsSdkDir")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env::var_os("ProgramFiles(x86)").expect("Windows SDK required"))
                .join("Windows Kits/10")
        });
    let rc = fs::read_dir(sdk.join("bin"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path().join("x64/rc.exe"))
        .filter(|p| p.is_file())
        .max()
        .unwrap_or_else(|| "rc.exe".into());
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let version = env!("CARGO_PKG_VERSION");
    let numbers = version.replace('.', ",");
    let source = out.join("deskfade.rc");
    let resource = out.join("deskfade.res");
    fs::write(
        &source,
        format!(
            r#"
1 ICON "assets/deskfade.ico"
1 VERSIONINFO
FILEVERSION {numbers},0
PRODUCTVERSION {numbers},0
FILEOS 0x40004
FILETYPE 1
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904B0"
  BEGIN
   VALUE "FileDescription", "DeskFade"
   VALUE "ProductName", "DeskFade"
   VALUE "FileVersion", "{version}"
   VALUE "ProductVersion", "{version}"
   VALUE "OriginalFilename", "deskfade.exe"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x409, 1200
 END
END
"#
        ),
    )
    .unwrap();
    assert!(Command::new(rc)
        .args(["/nologo", "/fo"])
        .arg(&resource)
        .arg(source)
        .status()
        .expect("Install the Windows SDK resource compiler")
        .success());
    println!("cargo:rustc-link-arg={}", resource.display());
}
