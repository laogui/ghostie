use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.png");
    let assets = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("assets");
    let directory = assets.join("@ghostie-nsh");
    fs::create_dir_all(&directory).unwrap();
    fs::copy("assets/icon.png", directory.join("icon.png")).unwrap();
    println!(
        "cargo:rustc-env=GHOSTIE_NSH_DEV_ASSETS={}",
        assets.display()
    );
}
