//! Native desktop UI with framework-independent application rules.
mod bindings;
mod components;
#[path = "../../ghostie/src/i18n.rs"]
pub mod i18n;
mod icons;
mod jobs;
mod model;
mod palette;
#[cfg(test)]
mod tests;
mod views;

use bindings::Ui;
use nsh_core::{keymap::When, prelude::*};
use std::path::PathBuf;

#[native_module("ghostie-preview/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
    registry.assets(assets!());
}
/// Separate candidate configuration until release acceptance is complete.
pub fn candidate_config_path() -> PathBuf {
    std::env::var_os("GHOSTIE_NSH_CONFIG")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            ghostie_core::config_dir()
                .with_file_name("ghostie-nsh-preview")
                .join("config.json")
        })
}
#[component]
pub fn App() -> impl IntoElement {
    let path = candidate_config_path();
    render(ghostie_core::load_config_from(&path), Some(path))
}
fn render(config: ghostie_core::AppConfig, path: Option<PathBuf>) -> impl IntoElement {
    set_tokens(nsh_base::tokens_of(Some(include_str!("theme.json"))).expect("valid bundled theme"));
    let ui = Ui::new(config, path);
    on_key_with(
        "mod+v",
        KeyOptions {
            when: When::NotEditing,
            ..Default::default()
        },
        move |_| ui.paste(),
    );
    on_key_with(
        "mod+enter",
        KeyOptions {
            when: When::NotEditing,
            ..Default::default()
        },
        move |_| ui.primary(false),
    );
    views::root(ui)
}
