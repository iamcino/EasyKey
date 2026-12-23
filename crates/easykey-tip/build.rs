fn main() {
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
