//! Embeds the app icon into the Windows executable.
//!
//! GPUI's Windows backend loads the titlebar / taskbar icon from the module's
//! icon resource with id 1 (`LoadImageW(..., PCWSTR(1), ...)`), so a plain
//! `cargo build` window has no icon until the ICO is linked in.

fn main() {
    println!("cargo:rerun-if-changed=../../assets/icon.ico");

    #[cfg(windows)]
    {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("../../assets/icon.ico");
        resource
            .compile()
            .expect("failed to embed assets/icon.ico into the executable");
    }
}
