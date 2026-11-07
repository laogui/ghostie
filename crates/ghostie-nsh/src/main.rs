//! Independent migration candidate; the GPUI binary remains the release entry.
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
use nsh_platform_linux as platform;
#[cfg(target_os = "macos")]
use nsh_platform_macos as platform;
#[cfg(target_os = "windows")]
use nsh_platform_windows as platform;

fn main() -> impl std::process::Termination {
    platform::set_ui_sets(vec![nsh_base::registry(), ghostie_nsh::registry()]);
    let executable = std::env::current_exe().expect("executable path");
    let directory = executable.parent().expect("executable directory");
    #[cfg(target_os = "macos")]
    let assets = directory.join("../Resources/nsh/assets");
    #[cfg(not(target_os = "macos"))]
    let assets = directory.join("nsh/assets");
    platform::run_app(
        platform::AppSource::Rust(
            platform::Root::of::<ghostie_nsh::App>().app_id("com.ghostie.nsh-preview"),
        ),
        platform::AppOptions {
            asset_base: Some(platform::AssetBase::Directories(vec![
                assets,
                std::path::PathBuf::from(env!("GHOSTIE_NSH_DEV_ASSETS")),
            ])),
            app_id: "com.ghostie.nsh-preview".into(),
            title: "Ghostie NSH Preview".into(),
            size: (580, 660),
            ..Default::default()
        },
    )
}
