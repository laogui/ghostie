//! Error type shared by the pipeline and config code, with localized messages.

use std::fmt;

use crate::{current_locale, Locale};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    Io(#[from] std::io::Error),
    Image(#[from] image::ImageError),
    Png(#[from] oxipng::PngError),
    UnsupportedFormat,
    MissingOutputDir,
    /// The target exists and is not this image's own source.
    TargetExists(std::path::PathBuf),
    /// Resizing or converting would drop frames of an animated image.
    Animated,
    /// The source is larger than the decode budget.
    TooLarge,
    Config(String),
    Message(String),
}

impl Error {
    pub fn localized_message(&self, locale: Locale) -> String {
        match self {
            Self::Io(err) => match locale {
                Locale::ZhCn => format!("文件读写失败，请检查文件是否存在或有权限访问（{err}）"),
                Locale::En => format!("Could not read or write file ({err})"),
            },
            Self::Image(err) => match locale {
                Locale::ZhCn => format!("无法读取或处理这张图片，文件可能已损坏（{err}）"),
                Locale::En => {
                    format!("Could not process this image; the file may be corrupted ({err})")
                }
            },
            Self::Png(err) => match locale {
                Locale::ZhCn => format!("PNG 压缩失败（{err}）"),
                Locale::En => format!("PNG optimization failed ({err})"),
            },
            Self::UnsupportedFormat => locale
                .pick("暂不支持这种图片格式", "This image format is not supported")
                .into(),
            Self::MissingOutputDir => locale
                .pick(
                    "请先选择一个用于保存图片的文件夹",
                    "Please choose a folder to save your images first",
                )
                .into(),
            Self::TargetExists(path) => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.display().to_string());
                match locale {
                    Locale::ZhCn => format!(
                        "保存位置已有同名文件「{name}」，为防覆盖已跳过。可在高级设置中开启「替换已存在的文件」"
                    ),
                    Locale::En => format!(
                        "\"{name}\" already exists at the save location, so it was skipped. Turn on \"Replace existing files\" in Advanced to overwrite it"
                    ),
                }
            }
            Self::Animated => locale
                .pick(
                    "这是动图，缩放或转换格式会丢失动画，已跳过。请保持原格式且宽高设为 0",
                    "This image is animated; resizing or converting would drop its frames, so it was skipped. Keep the original format and 0×0 size",
                )
                .into(),
            Self::TooLarge => locale
                .pick(
                    "图片太大了（单边最大 32,768 像素，总像素不超过 1 亿），已跳过",
                    "This image is too large (max 32,768 px per side, 100M pixels total)",
                )
                .into(),
            Self::Config(err) => match locale {
                Locale::ZhCn => format!("设置保存失败（{err}）"),
                Locale::En => format!("Could not save settings ({err})"),
            },
            Self::Message(msg) => msg.clone(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.localized_message(current_locale()))
    }
}
