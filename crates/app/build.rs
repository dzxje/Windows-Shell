//! Gives the program its icons, its manifest and what Explorer says about it.
fn main() {
    println!("cargo:rerun-if-changed=res");
    let mut r = winresource::WindowsResource::new();
    // Numbered as in `smooth_platform::one::Kind::icon`; the first is that of the program.
    for (icon, id) in [("shell", "1"), ("files", "2"), ("tasks", "3"), ("settings", "4"), ("buttons", "5")] {
        r.set_icon_with_id(&format!("res/{icon}.ico"), id);
    }
    r.set_manifest_file("res/app.manifest")
        .set("ProductName", "Windows Shell")
        .set("FileDescription", "Windows Shell")
        .set("CompanyName", "dzxje")
        .set("OriginalFilename", "WindowsShell.exe")
        .set("InternalName", "WindowsShell")
        .set("LegalCopyright", "Smooth contributors and dzxje, GPL-3.0");
    if let Err(e) = r.compile() {
        // The program works without it, for those who build without the resource compiler.
        println!("cargo:warning=no icon: {e}");
    }
}
