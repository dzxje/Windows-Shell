//! The manifest matters here: without it Windows may take a program called setup for one that needs an administrator, and the
//! task dialog is not there.
fn main() {
    println!("cargo:rerun-if-changed=res");
    println!("cargo:rerun-if-changed=../shell/res/smooth.ico");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("../shell/res/smooth.ico")
        .set_manifest_file("res/setup.manifest")
        .set("ProductName", "Windows Shell")
        .set("FileDescription", "Windows Shell Setup")
        .set("CompanyName", "Smooth contributors")
        .set("OriginalFilename", "setup.exe")
        .set("InternalName", "setup")
        .set("LegalCopyright", "Smooth contributors, GPL-3.0");
    if let Err(e) = r.compile() {
        assert!(std::env::var("HOST").is_ok_and(|h| !h.contains("windows")), "setup.exe does not work without its manifest: {e}");
        println!("cargo:warning=no manifest: {e}");
    }
}
