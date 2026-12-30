fn main() {
    println!("cargo:rustc-check-cfg=cfg(embedded_setup)");
    for key in ["SEEBERG_MSI", "SEEBERG_PAWNIO", "SEEBERG_MSI_SHA256"] {
        println!("cargo:rerun-if-env-changed={key}");
    }
    if let (Ok(msi), Ok(pawn), Ok(_)) = (
        std::env::var("SEEBERG_MSI"),
        std::env::var("SEEBERG_PAWNIO"),
        std::env::var("SEEBERG_MSI_SHA256"),
    ) {
        println!("cargo:rustc-cfg=embedded_setup");
        println!("cargo:rerun-if-changed={msi}");
        println!("cargo:rerun-if-changed={pawn}");
    }
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=assets/app.manifest");
    for (binary, title) in [
        ("seeberg-temps", "Seeberg Temps"),
        ("seeberg-cpu", "Seeberg CPU"),
        ("seeberg-temps-setup", "Seeberg Temps Setup"),
    ] {
        if binary.ends_with("-setup") && std::env::var_os("CARGO_FEATURE_SETUP").is_none() {
            continue;
        }
        winresource::WindowsResource::new()
            .set_icon("assets/app.ico")
            .set_manifest_file("assets/app.manifest")
            .set("ProductName", "Seeberg Temps")
            .set("FileDescription", title)
            .set("CompanyName", "Hampus Seeberg")
            .set("OriginalFilename", &format!("{title}.exe"))
            .compile_for(binary)
            .expect("Windows SDK resource compiler");
    }
}
