//! The settings window on its own, over the config in the folder given:
//! `cargo run -p mouseflick-ui --example settings -- <folder> [language]`.
//! With a language (`en`, `zh-TW`, `zh-CN`), a folder that has no config yet
//! gets the one a new user starts with in that language.

use std::path::PathBuf;

use mouseflick_core::config::{Config, FILE_NAME};
use mouseflick_core::i18n::Language;

fn main() {
    let mut args = std::env::args_os().skip(1);
    let dir = PathBuf::from(args.next().expect("the folder of a config.toml"));
    if let Some(language) = args.next()
        && !dir.join(FILE_NAME).exists()
    {
        std::fs::create_dir_all(&dir).expect("a folder that can be written to");
        let language = Language::from_locale(&language.to_string_lossy());
        let mut config = Config::starter(language);
        config.preferences.language = Some(language);
        config.save(&dir.join(FILE_NAME)).expect("a config that can be written");
    }
    mouseflick_ui::run(dir);
}
