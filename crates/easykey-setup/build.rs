use easykey_install::package::file_sha256;
use easykey_install::packed::pack;
use std::path::PathBuf;

fn main() {
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/STACK:8388608");
        // The installer runs from the Downloads folder: load Windows DLLs
        // from System32 only, never from beside it.
        println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
        if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64") {
            println!("cargo:rustc-link-arg-bins=/CETCOMPAT");
        }
    } else if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rustc-link-arg-bins=-Wl,--stack,8388608");
    }
    let config = slint_build::CompilerConfiguration::new()
        .with_library_paths(cino_ui::library_paths())
        .with_edition((1, 19));
    slint_build::compile_with_config("ui/setup.slint", config).unwrap();
    let version = std::env::var("EASYKEY_PACKAGE_VERSION")
        .unwrap_or_else(|_| std::env::var("CARGO_PKG_VERSION").unwrap());
    write_package(&version);
    describe_file(&version);
}

/// `tools/package.py` builds and signs the shell and the text service, then
/// builds this crate with `EASYKEY_PAYLOAD_DIR` set. Without it the result
/// can uninstall but has nothing to install.
fn write_package(version: &str) {
    println!("cargo:rerun-if-env-changed=EASYKEY_PAYLOAD_DIR");
    println!("cargo:rerun-if-env-changed=EASYKEY_PACKAGE_VERSION");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let package = match std::env::var_os("EASYKEY_PAYLOAD_DIR") {
        Some(dir) => {
            let dir = PathBuf::from(dir);
            let mut names: Vec<String> = std::fs::read_dir(&dir)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            let files: String = names
                .iter()
                .map(|name| {
                    let path = dir.join(name);
                    println!("cargo:rerun-if-changed={}", path.display());
                    let file = std::fs::read(&path)
                        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
                    let packed = out.join(format!("{name}.packed"));
                    let (bytes, code) = pack(&file).unwrap();
                    std::fs::write(&packed, bytes).unwrap();
                    let size = file.len();
                    let sha256 = file_sha256(&path).unwrap();
                    format!(
                        "({name:?}, Packed {{ bytes: include_bytes!({packed:?}), size: {size}, \
                         sha256: {sha256:?}, code: Code::{code:?} }}),"
                    )
                })
                .collect();
            format!("Some(Package {{ version: {version:?}, files: &[{files}] }})")
        }
        None => "None".to_string(),
    };
    std::fs::write(
        out.join("package.rs"),
        format!("const PACKAGE: Option<Package<'static>> = {package};\n"),
    )
    .unwrap();
}

/// The icon and the names that Windows shows for the file.
fn describe_file(version: &str) {
    println!("cargo:rerun-if-changed=../../assets/easykey.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    winresource::WindowsResource::new()
        // The updater can read the exact package version without running it.
        .append_rc_content(&format!(
            r#"EASYKEY_PACKAGE_VERSION RCDATA {{ "{version}" }}"#
        ))
        .set_icon("../../assets/easykey.ico")
        .set("FileDescription", "EasyKey Setup")
        .set("ProductName", "EasyKey")
        .set("LegalCopyright", "© Cino")
        .compile()
        .expect("Windows resources");
}
