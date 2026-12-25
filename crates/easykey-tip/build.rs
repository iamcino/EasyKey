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

/// The icons and the names that Windows shows for the file. The second icon is
/// for the keyboard under ENG.
fn describe_file() {
    const ICONS: [&str; 2] = ["../../assets/easykey.ico", "../../assets/easykey-e.ico"];
    for icon in ICONS {
        println!("cargo:rerun-if-changed={icon}");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    winresource::WindowsResource::new()
        .set_icon_with_id(ICONS[0], "1")
        .set_icon_with_id(ICONS[1], "2")
        .set("FileDescription", "EasyKey")
        .set("ProductName", "EasyKey")
        .set("LegalCopyright", "© Cino")
        .compile()
        .expect("Windows resources");
}
