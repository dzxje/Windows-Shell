//! Gives the program its icon, its manifest and what Explorer says about it.
fn main() {
    println!("cargo:rerun-if-changed=res");
    println!("cargo:rerun-if-changed=../shell/res/smooth.ico");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("../shell/res/smooth.ico")
        .set_manifest_file("res/files.manifest")
        .set("ProductName", "Smooth Files")
        .set("FileDescription", "Smooth Files")
        .set("CompanyName", "Smooth contributors")
        .set("OriginalFilename", "files.exe")
        .set("InternalName", "files")
        .set("LegalCopyright", "Smooth contributors, GPL-3.0");
    if let Err(e) = r.compile() {
        // The program works without it, for those who build without the resource compiler.
        println!("cargo:warning=no icon: {e}");
    }
}
