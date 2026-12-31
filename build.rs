fn main() {
    if std::env::var("TARGET").unwrap() == "x86_64-pc-windows-gnu" {
        let path = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("icon.o");
        assert!(std::process::Command::new("x86_64-w64-mingw32-windres")
            .arg("app.rc")
            .arg(&path)
            .status()
            .unwrap()
            .success());
        println!("cargo:rustc-link-arg={}", path.display());
    }
}
