fn main() {
    // A mismatched tag would keep offering the same update after a restart.
    println!("cargo:rerun-if-env-changed=VER_RELEASE_TAG");
    if let Ok(tag) = std::env::var("VER_RELEASE_TAG") {
        assert_eq!(
            tag,
            concat!("v", env!("CARGO_PKG_VERSION")),
            "Release tag must match Cargo.toml"
        );
    }

    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=data/io.github.dawiisss.ver.ico");
        let mut res = winresource::WindowsResource::new();
        res.set_icon("data/io.github.dawiisss.ver.ico");
        res.set("ProductName", "VER - Very Easy Remote Manager");
        res.set(
            "FileDescription",
            "Very Easy Remote Manager (RDP, XRDP, VNC, SSH, SPICE)",
        );
        res.compile()
            .expect("Failed to compile Windows icon/version resources");
    }
}
