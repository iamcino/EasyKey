fn main() {
    // Debug info lets the Slint testing backend find elements by their
    // accessible labels (the keyboard-reachability tests use it).
    let config = slint_build::CompilerConfiguration::new().with_debug_info(true);
    slint_build::compile_with_config("ui/app.slint", config).expect("compile ui/app.slint");
}
