fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    #[cfg(windows)]
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico")
            .set("ProductName", "LineLeaf")
            .set(
                "FileDescription",
                "Fast, minimal Markdown and JSONL table editor and reader",
            )
            .set("OriginalFilename", "lineleaf.exe")
            .set("InternalName", "lineleaf")
            .set("LegalCopyright", "Copyright David Kaufmann");
        res.compile()
            .expect("failed to compile Windows icon and version resources");
    }
}
