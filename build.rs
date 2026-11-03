fn main() {
    slint_build::compile("ui/main.slint").expect("Unable to compile PhotoViewer UI");
    println!("cargo:rerun-if-changed=assets/icons/app.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("assets/icons/app.ico")
            .set("ProductName", "PhotoViewer")
            .set("FileDescription", "PhotoViewer")
            .compile()
            .expect("Unable to embed Windows resources. Install Windows SDK or MinGW-w64 resource tools.");
    }
}
