use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn find_rc_exe() -> Option<PathBuf> {
    if let Ok(path_var) = env::var("PATH") {
        for dir in env::split_paths(&path_var) {
            let cand = dir.join("rc.exe");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    let kits = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    if kits.is_dir() {
        let mut versions: Vec<PathBuf> = fs::read_dir(kits)
            .ok()?
            .filter_map(|e| e.ok().map(|x| x.path()))
            .filter(|p| p.is_dir())
            .collect();
        versions.sort();
        for ver in versions.into_iter().rev() {
            let cand = ver.join("x64").join("rc.exe");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let ico_path = manifest_dir.join("docs").join("winisland.ico");
    println!("cargo:rerun-if-changed={}", ico_path.display());

    let manifest_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity version="2.0.2.0" processorArchitecture="amd64" name="ShayanTxT.WinIsland" type="win32"/>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
      <activeCodePage xmlns="http://schemas.microsoft.com/SMI/2019/WindowsSettings">UTF-8</activeCodePage>
    </windowsSettings>
  </application>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
</assembly>
"#;
    let app_manifest = out_dir.join("app.manifest");
    fs::write(&app_manifest, manifest_xml).unwrap();

    let ico_esc = ico_path.display().to_string().replace('\\', "\\\\");
    let man_esc = app_manifest.display().to_string().replace('\\', "\\\\");
    let rc_content = format!(
        "1 ICON \"{ico_esc}\"\n1 24 \"{man_esc}\"\n"
    );
    let rc_path = out_dir.join("winisland.rc");
    let res_path = out_dir.join("winisland.res");
    fs::write(&rc_path, rc_content).unwrap();

    if let Some(rc) = find_rc_exe() {
        let status = Command::new(rc)
            .arg("/nologo")
            .arg("/fo")
            .arg(&res_path)
            .arg(&rc_path)
            .status();
        if let Ok(st) = status
            && st.success()
            && res_path.is_file()
        {
            println!("cargo:rustc-link-arg-bins={}", res_path.display());
        }
    }
}
