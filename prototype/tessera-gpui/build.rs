fn main() {
    // build.rs runs with cwd = crate root (prototype/tessera-gpui);
    // the canonical icon lives at the repo root: ../../assets/app.ico
    println!("cargo:rerun-if-changed=../../assets/app.ico");
    #[cfg(target_os = "windows")]
    if std::path::Path::new("assets/app.rc").exists() {
        println!("cargo:rerun-if-changed=assets/app.rc");
        // Link into every artifact (bin + cdylib) so the plain exe and
        // the sandbox client DLL both carry the icon group; the bundle
        // bootstrap exe keeps whatever icon CEF ships (honest limit).
        let _ = embed_resource::compile_for_everything("assets/app.rc", embed_resource::NONE);
    }
}
