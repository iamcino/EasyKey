use std::path::{Path, PathBuf};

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
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let package = match std::env::var_os("EASYKEY_PAYLOAD_DIR") {
        Some(dir) => {
            let dir = PathBuf::from(dir);
            println!("cargo:rerun-if-changed={}", dir.display());
            let mut names = Vec::new();
            collect_package_files(&dir, &dir, &mut names);
            names.sort();
            let files: String = names
                .iter()
                .enumerate()
                .map(|(index, (name, path))| {
                    println!("cargo:rerun-if-changed={}", path.display());
                    let file = std::fs::read(path)
                        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
                    // A numeric build-output name avoids collisions across
                    // nested runtime resource folders.
                    let packed = out.join(format!("{index:05}.packed"));
                    std::fs::write(&packed, pack(&file)).unwrap();
                    let size = file.len();
                    format!(
                        "({name:?}, Packed {{ bytes: include_bytes!({packed:?}), size: {size} }}),"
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

/// The self-contained Windows App Runtime needs its relative resource
/// directories intact. The older three-file package remains flat.
fn collect_package_files(root: &Path, dir: &Path, entries: &mut Vec<(String, PathBuf)>) {
    for item in std::fs::read_dir(dir).expect("package directory") {
        let item = item.expect("package entry");
        let path = item.path();
        let kind = item.file_type().expect("package file type");
        if kind.is_dir() {
            collect_package_files(root, &path, entries);
        } else if kind.is_file() {
            let relative = path.strip_prefix(root).expect("inside package directory");
            let name = relative
                .components()
                .map(|component| component.as_os_str().to_str().expect("UTF-8 package name"))
                .collect::<Vec<_>>()
                .join("/");
            entries.push((name, path));
        } else {
            panic!("unexpected package entry: {}", path.display());
        }
    }
}

#[cfg(windows)]
fn pack(file: &[u8]) -> Vec<u8> {
    easykey_install::win::packed::pack(file).expect("the compression in Windows")
}

#[cfg(not(windows))]
fn pack(_: &[u8]) -> Vec<u8> {
    panic!("an installer is built on Windows")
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
