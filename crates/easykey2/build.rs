fn main() {
    // Slint builds components on the stack; a settings window with many
    // pages can pass the 1 MB Windows main-thread default (cino-ui
    // UPGRADING.md, 0.13).
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
            println!("cargo:rustc-link-arg-bins=/STACK:8388608");
        } else {
            println!("cargo:rustc-link-arg-bins=-Wl,--stack,8388608");
        }
    }
    let config = slint_build::CompilerConfiguration::new()
        .with_library_paths(cino_ui::library_paths())
        .with_edition((1, 19))
        .with_debug_info(true);
    slint_build::compile_with_config("ui/app.slint", config).unwrap();
}
