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
