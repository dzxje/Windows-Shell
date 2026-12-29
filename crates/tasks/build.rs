fn main() {
    println!("cargo:rerun-if-changed=res");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("res/tasks.ico")
        .set_manifest_file("res/tasks.manifest")
        .set("ProductName", "Windows Shell")
        .set("FileDescription", "Tác vụ")
        .set("CompanyName", "dzxje")
        .set("OriginalFilename", "tasks.exe")
        .set("InternalName", "tasks")
        .set("LegalCopyright", "Smooth contributors and dzxje, GPL-3.0");
    if let Err(e) = r.compile() {
        println!("cargo:warning=no manifest: {e}");
    }
}
