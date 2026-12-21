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
        // Path bases differ by design: rerun-if-changed is crate-root
        // relative (build.rs cwd), the .rc ICON path is rc-file relative
        // (assets/app.rc -> ../../../assets/app.ico). Do not "align" them.
        match embed_resource::compile_for_everything("assets/app.rc", embed_resource::NONE) {
            embed_resource::CompilationResult::Ok
            | embed_resource::CompilationResult::NotWindows
            | embed_resource::CompilationResult::NotAttempted(_) => {}
            embed_resource::CompilationResult::Failed(err) => {
                panic!("icon resource compilation failed: {err}");
            }
        }
    }
}
