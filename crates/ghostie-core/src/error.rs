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
                Locale::ZhCn => format!("文件读写失败，请检查文件是否存在及读写权限（{err}）"),
                Locale::En => {
                    format!("File I/O error — check that the file exists and is writable ({err})")
                }
            },
            Self::Image(err) => match locale {
                Locale::ZhCn => format!("图片解码或编码失败，文件可能已损坏（{err}）"),
                Locale::En => {
                    format!("Failed to decode or encode image; the file may be corrupted ({err})")
                }
            },
            Self::Png(err) => match locale {
                Locale::ZhCn => format!("PNG 无损优化失败（{err}）"),
                Locale::En => format!("PNG lossless optimization failed ({err})"),
            },
            Self::UnsupportedFormat => locale
                .pick("暂不支持该图片格式", "This image format is not supported")
                .into(),
            Self::MissingOutputDir => locale
                .pick("请先指定输出文件夹", "Please choose an output folder first")
                .into(),
            Self::TargetExists(path) => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.display().to_string());
                match locale {
                    Locale::ZhCn => format!(
                        "输出路径已存在同名文件「{name}」，已跳过以防误覆盖。可在「高级选项」中开启「覆盖已存在的目标文件」"
                    ),
                    Locale::En => format!(
                        "\"{name}\" already exists at the output path and was skipped. Enable \"Overwrite Existing Output Files\" in Advanced Options to replace it"
                    ),
                }
            }
            Self::Animated => locale
                .pick(
                    "检测到动态图片（GIF / APNG / 动态 WebP），缩放或转换格式会丢失动画帧，已跳过。如需原样保留，请设为「保持原格式」且宽高填 0",
                    "Animated image detected (GIF / APNG / animated WebP) — resizing or format conversion would drop frames, so it was skipped. Use \"Keep Original\" format with 0×0 dimensions to keep it intact",
                )
                .into(),
            Self::TooLarge => locale
                .pick(
                    "图片尺寸超出处理上限（单边最大 32,768 px，总像素上限 1 亿），已跳过",
                    "Image exceeds processing limits (max 32,768 px per edge, 100M pixels total)",
                )
                .into(),
            Self::Config(err) => match locale {
                Locale::ZhCn => format!("保存配置失败（{err}）"),
                Locale::En => format!("Failed to save configuration ({err})"),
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
