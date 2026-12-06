use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=res/rusttb.rc");
    println!("cargo:rerun-if-changed=res/rusttb.ico");
    println!("cargo:rerun-if-changed=res/rusttb.manifest");
    println!("cargo:rerun-if-env-changed=RUSTTB_XAML_DLL");
    println!("cargo:rustc-check-cfg=cfg(embed_xaml)");

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "windows" {
        embed_resource::compile("res/rusttb.rc", embed_resource::NONE)
            .manifest_required()
            .expect("kaynak dosyasi derlenemedi");
    }

    // XAML koprusu DLL'i exe icine gomulsun mu? (tek dosya dagitim)
    if let Ok(p) = std::env::var("RUSTTB_XAML_DLL") {
        let path = Path::new(&p);
        if path.is_file() {
            let abs = path.canonicalize().unwrap();
            println!("cargo:rerun-if-changed={}", abs.display());
            println!("cargo:rustc-cfg=embed_xaml");
            println!("cargo:rustc-env=RUSTTB_XAML_DLL_PATH={}", abs.display());
        } else {
            println!("cargo:warning=RUSTTB_XAML_DLL bulunamadi: {p}");
        }
    }
}
