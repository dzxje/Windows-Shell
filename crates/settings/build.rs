fn main() {
    println!("cargo:rerun-if-changed=res");
    let mut r = winresource::WindowsResource::new();
    r.set_manifest_file("res/settings.manifest").set("ProductName", "Windows Shell").set("FileDescription", "Cài đặt").set("OriginalFilename", "settings.exe");
    if let Err(e) = r.compile() {
        println!("cargo:warning=no manifest: {e}");
    }
}
