fn main() {
    // Icon embedding is Windows-only; winresource is a
    // target-cfg build-dependency so Linux builds never see it.
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/kasane.ico");
        if let Err(e) = res.compile() {
            println!("cargo:warning=failed to embed exe icon: {e}");
        }
    }
    println!("cargo:rerun-if-changed=../../assets/kasane.ico");
}
