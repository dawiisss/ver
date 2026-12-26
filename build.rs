fn main() {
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
