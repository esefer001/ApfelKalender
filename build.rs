//! Bettet Icon und Versionsangaben in die .exe-Dateien ein (nur unter Windows).

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/ApfelKalender.ico");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/ApfelKalender.ico")
            .set("ProductName", "ApfelKalender")
            .set("FileDescription", "ApfelKalender");
        // Ohne Windows SDK (rc.exe) soll der Build trotzdem durchlaufen
        if let Err(e) = res.compile() {
            println!("cargo:warning=Icon konnte nicht eingebettet werden: {e}");
        }
    }
}
