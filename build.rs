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

/// Glint for Linux contains the decoder, built from the bundled sources.
fn link_heif_decoder() {
    let folder = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("heif");
    let built = std::process::Command::new("native/heif/build-linux.sh")
        .arg(&folder)
        .status()
        .is_ok_and(|status| status.success());
    assert!(
        built,
        "Unable to build the HEIC decoder. It needs CMake and a C++ compiler."
    );
    let compiler = std::env::var("CXX").unwrap_or("c++".into());
    let runtime = std::process::Command::new(compiler)
        .arg("-print-file-name=libstdc++.a")
        .output()
        .expect("Unable to run the C++ compiler");
    let runtime = std::path::PathBuf::from(String::from_utf8(runtime.stdout).unwrap().trim());
    for path in [
        folder.join("lib").as_path(),
        runtime.parent().expect("libstdc++.a was not found"),
    ] {
        println!("cargo:rustc-link-search=native={}", path.display());
    }
    for library in ["photoviewer_heif", "heif", "de265", "stdc++"] {
        println!("cargo:rustc-link-lib=static={library}");
    }
}

fn main() {
    let for_windows = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    println!("cargo:rerun-if-changed=assets/codecs/heif");
    println!("cargo:rerun-if-changed=native/heif");
    println!("cargo:rerun-if-env-changed=CXX");
    if for_windows {
        let output = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
        let profile = output.ancestors().nth(3).expect("Cargo profile directory");
        copy_tree(
            std::path::Path::new("assets/codecs/heif"),
            &profile.join("codecs/heif"),
        )
        .expect("Unable to package bundled HEIC decoder");
    } else {
        link_heif_decoder();
    }
    println!("cargo:rerun-if-changed=lang");
    let configuration = slint_build::CompilerConfiguration::new()
        .with_bundled_translations("lang")
        .with_default_translation_context(slint_build::DefaultTranslationContext::None);
    slint_build::compile_with_config("ui/main.slint", configuration)
        .expect("Unable to compile Glint UI");
    println!("cargo:rerun-if-changed=assets/icons/app.ico");
    if for_windows {
        winresource::WindowsResource::new()
            .set_icon("assets/icons/app.ico")
            .set("ProductName", "Glint")
            .set("FileDescription", "Glint")
            .compile()
            .expect("Unable to embed Windows resources. Install Windows SDK or MinGW-w64 resource tools.");
    }
}
