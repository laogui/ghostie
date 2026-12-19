//! Error type shared by the pipeline and config code, with localized messages.

use std::fmt;

use crate::{current_locale, ImageFormat, Locale};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    Io(#[from] std::io::Error),
    Image(#[from] image::ImageError),
    Png(#[from] oxipng::PngError),
    UnsupportedFormat,
    MissingOutputDir,
    /// Subfolder is enabled with an invalid directory name (e.g. `.` or `..`).
    InvalidSubfolder,
    /// Destination resolved to the source file without explicit overwrite confirmation.
    UnconfirmedOverwrite,
    /// The target exists and is not this image's own source.
    TargetExists(std::path::PathBuf),
    /// Output filename collides with another item in the same batch.
    BatchConflict,
    /// Resizing or converting would drop frames of an animated image.
    Animated,
    /// Resizing or converting would drop pages 2..N of a multi-page TIFF.
    MultiPageTiff,
    /// Decoding AVIF inputs for resize/conversion is not supported in this build.
    AvifDecodeUnsupported,
    /// Re-encoding to a legacy container (GIF / BMP / TIFF) is not supported.
    ReencodeUnsupported(ImageFormat),
    /// The source file or pixel dimensions exceed the decode budget.
    TooLarge,
    /// Target output dimensions exceed the encode/resize budget.
    OutputTooLarge,
    /// Target output dimensions exceed a format-specific edge limit (e.g. WebP 16,383 px).
    FormatOutputTooLarge {
        format: ImageFormat,
        max_edge: u32,
    },
    /// Exact width×height resize would enlarge at least one side while `shrink_only` is enabled.
    ResizeShrinkOnlyConflict {
        src_w: u32,
        src_h: u32,
        dst_w: u32,
        dst_h: u32,
    },
    /// The JPEG container structure is malformed or truncated.
    CorruptJpeg,
    /// The RIFF WebP container structure is malformed or truncated.
    CorruptWebp,
    /// WebP encoder received an unexpectedly short RGBA8 buffer.
    InvalidWebpBuffer,
    /// Pixel buffer setup or resampling failed.
    Resize(String),
    /// Processing was stopped via a cancellation token before completion.
    Cancelled,
    /// In-place source file changed on disk while optimization was running.
    SourceModified,
    Config(String),
    /// Existing config file could not be read; saving is blocked to protect original bytes.
    ConfigReadOnly(String),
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
            Self::InvalidSubfolder => locale
                .pick(
                    "子文件夹名称无效（不能为 .、.. 或仅包含点号和空白），请修改后再试",
                    "Invalid subfolder name (cannot be '.', '..', or only dots and spaces); please change it and try again",
                )
                .into(),
            Self::UnconfirmedOverwrite => locale
                .pick(
                    "输出路径解析为原图本身，因未确认覆盖原图已中止写入",
                    "Output path resolved to the source file itself; write aborted without overwrite confirmation",
                )
                .into(),
            Self::TargetExists(path) => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.display().to_string());
                match locale {
                    Locale::ZhCn => format!(
                        "输出路径已存在同名文件「{name}」，已跳过以防误覆盖。可在「高级」中开启「覆盖已有的输出文件」"
                    ),
                    Locale::En => format!(
                        "\"{name}\" already exists at the output path and was skipped. Enable \"Replace existing output files\" in Advanced to replace it"
                    ),
                }
            }
            Self::BatchConflict => locale
                .pick(
                    "批处理中存在输出文件名冲突，为防互相覆盖已跳过。请启用「添加文件名后缀」或更换输出目录",
                    "Output filename collides with another file in this batch and was skipped. Enable \"Add filename suffix\" or choose a different output folder",
                )
                .into(),
            Self::Animated => locale
                .pick(
                    "检测到动态图片（GIF / APNG / 动态 WebP），缩放或转换格式会丢失动画帧，已跳过。如需原样保留，请设为「保持原格式」且宽高填 0",
                    "Animated image detected (GIF / APNG / animated WebP) — resizing or format conversion would drop frames, so it was skipped. Use \"Keep Original\" format with 0×0 dimensions to keep it intact",
                )
                .into(),
            Self::MultiPageTiff => locale
                .pick(
                    "检测到多页 TIFF 文件，缩放或转换格式会丢失后续页面，已跳过。如需原样保留，请设为「保持原格式」且宽高填 0",
                    "Multi-page TIFF detected — resizing or format conversion would drop pages 2+, so it was skipped. Use \"Keep Original\" format with 0×0 dimensions to keep it intact",
                )
                .into(),
            Self::AvifDecodeUnsupported => locale
                .pick(
                    "当前版本暂不支持解码 AVIF 原图进行缩放或转为其他格式（支持将其他格式导出为 AVIF）。不缩放时会原样复制。",
                    "Decoding AVIF inputs for resizing or converting to another format is not supported (exporting other formats to AVIF is supported). Without a resize, the file is copied as-is.",
                )
                .into(),
            Self::ReencodeUnsupported(format) => {
                let label = format.label();
                match locale {
                    Locale::ZhCn => format!(
                        "暂不支持重新编码为 {label} 格式，请在「输出格式」中选择 PNG、WebP、AVIF 或 JPEG。"
                    ),
                    Locale::En => format!(
                        "Re-encoding to {label} is not supported. Choose PNG, WebP, AVIF, or JPEG in Output Format."
                    ),
                }
            }
            Self::TooLarge => locale
                .pick(
                    "图片大小或尺寸超出处理上限（文件最大 512 MB，单边最大 32,768 px，总像素上限 1 亿），已跳过",
                    "Image exceeds processing limits (max 512 MB file size, 32,768 px per edge, 100M pixels total)",
                )
                .into(),
            Self::OutputTooLarge => locale
                .pick(
                    "目标尺寸超出处理上限（单边最大 32,768 px，总像素上限 1 亿）",
                    "Target dimensions exceed processing limits (max 32,768 px per edge, 100M pixels total)",
                )
                .into(),
            Self::FormatOutputTooLarge { format, max_edge } => {
                let label = format.label();
                let limit = if *max_edge >= 1000 {
                    format!("{},{:03}", max_edge / 1000, max_edge % 1000)
                } else {
                    max_edge.to_string()
                };
                match locale {
                    Locale::ZhCn => format!(
                        "目标尺寸超出 {label} 格式限制（单边最大 {limit} px）"
                    ),
                    Locale::En => format!(
                        "Target dimensions exceed {label} format limit (max {limit} px per edge)"
                    ),
                }
            }
            Self::ResizeShrinkOnlyConflict {
                src_w,
                src_h,
                dst_w,
                dst_h,
            } => match locale {
                Locale::ZhCn => format!(
                    "目标精确尺寸 {dst_w}×{dst_h} 会放大原图（{src_w}×{src_h}），与「仅缩小不放大」冲突。请调整目标尺寸，或在「高级」中关闭「仅缩小不放大」"
                ),
                Locale::En => format!(
                    "Exact target size {dst_w}×{dst_h} would enlarge the source ({src_w}×{src_h}) while \"Downscale only\" is enabled. Adjust the dimensions or disable \"Downscale only\" in Advanced"
                ),
            },
            Self::CorruptJpeg => locale
                .pick("JPEG 文件结构损坏", "The JPEG file structure is corrupted")
                .into(),
            Self::CorruptWebp => locale
                .pick("WebP 文件结构损坏", "The WebP file structure is corrupted")
                .into(),
            Self::InvalidWebpBuffer => locale
                .pick("WebP 像素缓冲长度不正确", "Invalid WebP pixel buffer length")
                .into(),
            Self::Resize(detail) => match locale {
                Locale::ZhCn => format!("缩放失败（{detail}）"),
                Locale::En => format!("Resize failed ({detail})"),
            },
            Self::Cancelled => locale.pick("已取消处理", "Optimization cancelled").into(),
            Self::SourceModified => locale
                .pick(
                    "源文件在处理过程中被外部修改，为防止覆盖最新内容已中止写入",
                    "Source file was modified externally during optimization; write aborted to preserve newer data",
                )
                .into(),
            Self::Config(err) => match locale {
                Locale::ZhCn => format!("保存配置失败（{err}）"),
                Locale::En => format!("Failed to save configuration ({err})"),
            },
            Self::ConfigReadOnly(err) => match locale {
                Locale::ZhCn => format!("原有配置文件无法读取（{err}），已暂停自动保存以保护原配置"),
                Locale::En => format!("Could not read existing configuration ({err}); auto-save is paused to protect the original file"),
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn target_exists_localized_messages_match_ui_setting_labels() {
        let err = Error::TargetExists(PathBuf::from("/tmp/photo-min.png"));
        let zh = err.localized_message(Locale::ZhCn);
        assert!(zh.contains("「高级」"), "unexpected zh message: {zh}");
        assert!(
            zh.contains("「覆盖已有的输出文件」"),
            "unexpected zh message: {zh}"
        );
        let en = err.localized_message(Locale::En);
        assert!(en.contains("in Advanced "), "unexpected en message: {en}");
        assert!(
            en.contains("\"Replace existing output files\""),
            "unexpected en message: {en}"
        );
    }
}
