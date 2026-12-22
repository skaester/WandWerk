fn main() {
    // Update-Quelle: „besitzer/repo“ aus der Umgebung (GitHub Actions) oder dem Git-Remote, nicht im Quelltext
    let remote = || {
        let o = std::process::Command::new("git").args(["remote", "get-url", "origin"]).output().ok()?;
        let url = String::from_utf8_lossy(&o.stdout).trim().to_string();
        let rest = url.split("github.com").nth(1)?.trim_start_matches([':', '/']).trim_end_matches('/').trim_end_matches(".git").to_string();
        (rest.split('/').count() == 2).then_some(rest)
    };
    if let Some(r) = std::env::var("WANDWERK_REPO").ok().filter(|r| !r.is_empty()).or_else(remote) {
        println!("cargo:rustc-env=WANDWERK_REPO={r}");
    }
    println!("cargo:rerun-if-env-changed=WANDWERK_REPO");
    println!("cargo:rerun-if-changed=.git/config");
    println!("cargo:rerun-if-changed=res");

    // Symbol, Versionsinfo und Manifest nur in Windows-Builds einbetten
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut r = winresource::WindowsResource::new();
        if std::env::var("HOST").is_ok_and(|h| !h.contains("windows")) {
            r.set_toolkit_path("/usr/bin").set_windres_path("x86_64-w64-mingw32-windres").set_ar_path("x86_64-w64-mingw32-ar");
        }
        r.set_icon("res/wandwerk.ico")
            .set_manifest_file("res/wandwerk.manifest")
            .set("FileDescription", "WandWerk – Hintergrundbilder für jedes Monitor-Setup")
            .set("ProductName", "WandWerk")
            .set("LegalCopyright", "");
        r.compile().expect("Windows-Ressourcen");
    }
}
