// The unpackaged XAML FontFamily URI resolves beside the running executable.
fn main() {
    println!("cargo:rerun-if-changed=fonts");
    if std::env::var_os("CARGO_FEATURE_WINUI3").is_none() {
        return;
    }
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let profile = out.ancestors().nth(3).unwrap();
    for dir in [profile.to_path_buf(), profile.join("examples")] {
        let fonts = dir.join("fonts");
        std::fs::create_dir_all(&fonts).unwrap();
        for file in std::fs::read_dir("fonts").unwrap() {
            let file = file.unwrap();
            std::fs::copy(file.path(), fonts.join(file.file_name())).unwrap();
        }
    }
}
