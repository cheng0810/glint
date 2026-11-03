fn copy_tree(source: &std::path::Path, destination: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(destination)?;
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        let target = destination.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn main() {
    println!("cargo:rerun-if-changed=assets/codecs/heif");
    let output = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let profile = output.ancestors().nth(3).expect("Cargo profile directory");
    copy_tree(
        std::path::Path::new("assets/codecs/heif"),
        &profile.join("codecs/heif"),
    )
    .expect("Unable to package bundled HEIC decoder");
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
