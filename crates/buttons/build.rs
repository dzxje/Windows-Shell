fn main() {
    println!("cargo:rerun-if-changed=res");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("res/buttons.ico")
        .set_manifest_file("res/buttons.manifest")
        .set("ProductName", "Windows Shell")
        .set("FileDescription", "Windows Shell Buttons")
        .set("CompanyName", "dzxje")
        .set("OriginalFilename", "buttons.exe")
        .set("InternalName", "buttons")
        .set("LegalCopyright", "Smooth contributors and dzxje, GPL-3.0");
    if let Err(e) = r.compile() {
        println!("cargo:warning=no manifest: {e}");
    }
}
