fn main() {
    println!("cargo:rerun-if-changed=assets/Rustify.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/Rustify.ico");
        res.set("ProductName", "Rustify");
        res.set("FileDescription", "Rustify");
        if let Err(e) = res.compile() {
            println!("cargo:warning=Windows icon not embedded: {e}");
        }
    }
}
