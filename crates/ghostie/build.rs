use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.png");
    println!("cargo:rerun-if-changed=../../assets/icon.ico");
    let assets = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("assets");
    let directory = assets.join("@ghostie");
    fs::create_dir_all(&directory).unwrap();
    fs::copy("assets/icon.png", directory.join("icon.png")).unwrap();
    println!("cargo:rustc-env=GHOSTIE_DEV_ASSETS={}", assets.display());

    // The Windows title-bar icon comes from the executable resource. `nsh package`
    // embeds one in its runner, then the packager replaces that runner with this binary.
    #[cfg(windows)]
    {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("../../assets/icon.ico");
        resource
            .compile()
            .expect("failed to embed assets/icon.ico into the executable");
    }
}
