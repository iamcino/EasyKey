use std::path::{Path, PathBuf};

fn main() {
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/STACK:8388608");
        // The installer runs from the Downloads folder: load Windows DLLs
        // from System32 only, never from beside it.
        println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    } else if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rustc-link-arg-bins=-Wl,--stack,8388608");
    }
    let config = slint_build::CompilerConfiguration::new()
        .with_library_paths(cino_ui::library_paths())
        .with_edition((1, 19));
    slint_build::compile_with_config("ui/setup.slint", config).unwrap();
    write_package();
    describe_file();
}

/// `tools/package.py` builds and signs the shell and the text service, then
/// builds this crate with `EASYKEY_PAYLOAD_DIR` set. Without it the result
/// can uninstall but has nothing to install.
fn write_package() {
    println!("cargo:rerun-if-env-changed=EASYKEY_PAYLOAD_DIR");
    println!("cargo:rerun-if-env-changed=EASYKEY_PACKAGE_VERSION");
    let version = std::env::var("EASYKEY_PACKAGE_VERSION")
        .unwrap_or_else(|_| std::env::var("CARGO_PKG_VERSION").unwrap());
    let package = match std::env::var_os("EASYKEY_PAYLOAD_DIR") {
        Some(dir) => {
            let dir = PathBuf::from(dir);
            let bytes = |name: &str| {
                let path = std::path::absolute(dir.join(name)).unwrap();
                assert!(Path::new(&path).is_file(), "missing {}", path.display());
                println!("cargo:rerun-if-changed={}", path.display());
                format!("include_bytes!({path:?})")
            };
            format!(
                "Some(Package {{ version: {version:?}, shell: {}, tip: {} }})",
                bytes("easykey2.exe"),
                bytes("easykey2-tip.dll")
            )
        }
        None => "None".to_string(),
    };
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("package.rs");
    std::fs::write(
        out,
        format!("const PACKAGE: Option<Package<'static>> = {package};\n"),
    )
    .unwrap();
}

/// The icon and the names that Windows shows for the file.
fn describe_file() {
    println!("cargo:rerun-if-changed=../../assets/easykey.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    winresource::WindowsResource::new()
        .set_icon("../../assets/easykey.ico")
        .set("FileDescription", "EasyKey Setup")
        .set("ProductName", "EasyKey")
        .set("LegalCopyright", "© Cino")
        .compile()
        .expect("Windows resources");
}
