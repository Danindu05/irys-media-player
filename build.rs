fn main() {
    // The project file selects the edition and the entry point; the Fluent
    // style provides the native-feeling context menu and scroll views, and
    // follows the colour scheme chosen at runtime through `Palette`.
    let config = slint_build::CompilerConfiguration::new().with_style("fluent".into());
    slint_build::compile_with_config("slint-project.json", config).expect("the Slint UI failed to compile");

    #[cfg(windows)]
    windows_resources();
}

/// Irys.exe's icon, version information and manifest.
#[cfg(windows)]
fn windows_resources() {
    println!("cargo:rerun-if-changed=assets/logo/irys.ico");
    println!("cargo:rerun-if-changed=data/windows/irys.manifest");
    winresource::WindowsResource::new()
        .set_icon("assets/logo/irys.ico")
        .set_manifest_file("data/windows/irys.manifest")
        .set("ProductName", "Irys Player")
        .set("FileDescription", "Irys Player")
        .set("InternalName", "Irys")
        .set("OriginalFilename", "Irys.exe")
        .set("LegalCopyright", "Copyright © 2026 the Irys Player contributors, GPL-3.0-or-later")
        .compile()
        .expect("the Windows resources failed to compile");
}
