fn main() {
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        // The linker wants the four functions of a COM server left out of the
        // import library. Rust cannot say so, and nobody links with this DLL.
        println!("cargo:rustc-cdylib-link-arg=/IGNORE:4104");
        // Apps with Windows' shadow stack on may refuse a DLL without this.
        if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64") {
            println!("cargo:rustc-cdylib-link-arg=/CETCOMPAT");
        }
    }
    describe_file();
}

/// The icon and the names that Windows shows for the file.
fn describe_file() {
    const ICON: &str = "../../assets/easykey.ico";
    println!("cargo:rerun-if-changed={ICON}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    winresource::WindowsResource::new()
        .set_icon(ICON)
        .set("FileDescription", "EasyKey")
        .set("ProductName", "EasyKey")
        .set("LegalCopyright", "© Cino")
        .compile()
        .expect("Windows resources");
}
