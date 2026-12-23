fn main() {
    // Slint builds components on the stack; a settings window with many
    // pages can pass the 1 MB Windows main-thread default (cino-ui
    // UPGRADING.md, 0.13).
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
            println!("cargo:rustc-link-arg-bins=/STACK:8388608");
            if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64") {
                println!("cargo:rustc-link-arg-bins=/CETCOMPAT");
            }
        } else {
            println!("cargo:rustc-link-arg-bins=-Wl,--stack,8388608");
        }
    }
    let config = slint_build::CompilerConfiguration::new()
        .with_library_paths(cino_ui::library_paths())
        .with_edition((1, 19))
        .with_debug_info(true);
    slint_build::compile_with_config("ui/app.slint", config).unwrap();
    describe_file();
}

/// The icon and the names that Windows shows for the file.
fn describe_file() {
    println!("cargo:rerun-if-changed=../../assets/easykey.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    winresource::WindowsResource::new()
        .set_icon("../../assets/easykey.ico")
        .set("FileDescription", "EasyKey")
        .set("ProductName", "EasyKey")
        .set("LegalCopyright", "© Cino")
        .compile()
        .expect("Windows resources");
}
