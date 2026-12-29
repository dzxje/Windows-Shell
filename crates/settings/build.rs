fn main() {
    println!("cargo:rerun-if-changed=res");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("res/settings.ico")
        .set_manifest_file("res/settings.manifest")
        .set("ProductName", "Windows Shell")
        .set("FileDescription", "Cài đặt")
        .set("CompanyName", "dzxje")
        .set("OriginalFilename", "settings.exe")
        .set("InternalName", "settings")
        .set("LegalCopyright", "Smooth contributors and dzxje, GPL-3.0");
    if let Err(e) = r.compile() {
        println!("cargo:warning=no manifest: {e}");
    }
}
