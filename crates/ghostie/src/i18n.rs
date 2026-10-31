//! User-friendly localized UI strings and formatting helpers for the desktop window.

use ghostie_core::{
    format_bytes, format_saved_percent, safe_subfolder, safe_suffix, Locale, OptimizeOptions,
    OutputFormat, SaveMode,
};

pub struct UiStrings {
    pub window_title: &'static str,
    pub subfolder_placeholder: &'static str,
    pub directory_placeholder: &'static str,
    pub preset_name_placeholder: &'static str,
    pub no_supported_images: &'static str,
    pub already_in_list: &'static str,
    pub clipboard_empty: &'static str,
    pub prompt_pick_files: &'static str,
    pub prompt_pick_dir: &'static str,
    pub select_output_dir_first: &'static str,
    pub stopping_banner: &'static str,
    pub worker_interrupted: &'static str,
    pub stop: &'static str,
    pub recompress: &'static str,
    pub start_compress: &'static str,
    pub empty_summary: &'static str,
    pub size_unchanged: &'static str,
    pub settings_tooltip: &'static str,
    pub settings_title: &'static str,
    pub close_settings: &'static str,
    pub appearance_section: &'static str,
    pub theme_system: &'static str,
    pub theme_light: &'static str,
    pub theme_dark: &'static str,
    pub language_section: &'static str,
    pub lang_system: &'static str,
    pub about_footer: &'static str,
    pub drop_title: &'static str,
    pub add_files: &'static str,
    pub paste: &'static str,
    pub clear: &'static str,
    pub remove_file_tooltip: &'static str,
    pub drop_more_hint: &'static str,
    pub reading_dims: &'static str,
    pub status_running: &'static str,
    pub status_failed: &'static str,
    pub status_cancelled: &'static str,
    pub status_pending: &'static str,
    pub status_probing: &'static str,
    pub mode_label: &'static str,
    pub mode_balanced_desc: &'static str,
    pub mode_smallest_desc: &'static str,
    pub mode_web_desc: &'static str,
    pub mode_custom_desc: &'static str,
    pub mode_customized_badge: &'static str,
    pub mode_reset_tooltip: &'static str,
    pub save_summary_prefix: &'static str,
    pub change_save_settings: &'static str,
    pub edit_preset_tooltip: &'static str,
    pub reset_preset_action: &'static str,
    pub delete_preset_action: &'static str,
    pub new_preset_tooltip: &'static str,
    pub autosave_hint: &'static str,
    pub compression_level_title: &'static str,
    pub compression_level_subtitle: &'static str,
    pub compression_level_help: &'static str,
    pub level_fast: &'static str,
    pub level_smallest: &'static str,
    pub save_into_title: &'static str,
    pub save_into_help: &'static str,
    pub saves_new_file: &'static str,
    pub overwrites_original: &'static str,
    pub overwrite_confirm_title: &'static str,
    pub overwrite_confirm_body: &'static str,
    pub overwrite_confirm_accept: &'static str,
    pub overwrite_confirm_cancel: &'static str,
    pub save_original_mode: &'static str,
    pub save_custom_mode: &'static str,
    pub browse_dir: &'static str,
    pub add_subfolder: &'static str,
    pub subfolder_help: &'static str,
    pub add_suffix: &'static str,
    pub suffix_help: &'static str,
    pub output_format_title: &'static str,
    pub output_format_help: &'static str,
    pub resize_title: &'static str,
    pub resize_help: &'static str,
    pub keep_original_size_hint: &'static str,
    pub width_label: &'static str,
    pub height_label: &'static str,
    pub resize_hint_both_zero: &'static str,
    pub resize_hint_one_side: &'static str,
    pub resize_hint_exact: &'static str,
    pub advanced_title: &'static str,
    pub strip_title: &'static str,
    pub strip_help: &'static str,
    pub interlace_title: &'static str,
    pub interlace_help: &'static str,
    pub zopfli_title: &'static str,
    pub zopfli_slow_badge: &'static str,
    pub zopfli_help: &'static str,
    pub alpha_title: &'static str,
    pub alpha_help: &'static str,
    pub mtime_title: &'static str,
    pub mtime_help: &'static str,
    pub keep_bigger_title: &'static str,
    pub keep_bigger_help: &'static str,
    pub threads_title: &'static str,
    pub threads_help: &'static str,
    pub scanning_folders: &'static str,
    pub status_copied: &'static str,
    pub status_not_smaller_untouched: &'static str,
    pub status_not_smaller_copied: &'static str,
    pub quality_title: &'static str,
    pub quality_help: &'static str,
    pub quality_lossy_badge: &'static str,
    pub quality_small: &'static str,
    pub quality_sharp: &'static str,
    pub shrink_only_title: &'static str,
    pub shrink_only_help: &'static str,
    pub replace_existing_title: &'static str,
    pub replace_existing_help: &'static str,
    pub overwrite_start_body: &'static str,
    pub overwrite_start_accept: &'static str,
    pub overwrite_start_cancel: &'static str,
}

const ZH_CN: UiStrings = UiStrings {
    window_title: "幽灵压图",
    subfolder_placeholder: "文件夹名称",
    directory_placeholder: "选择保存文件夹",
    preset_name_placeholder: "输入模式名称",
    no_supported_images: "未找到支持的图片（支持 PNG、JPG、WebP、GIF、BMP、TIFF）",
    already_in_list: "这些图片已经在列表里了",
    clipboard_empty: "剪贴板里没有找到图片或文件",
    prompt_pick_files: "选择图片或文件夹",
    prompt_pick_dir: "选择保存文件夹",
    select_output_dir_first: "请先选择图片保存的文件夹",
    stopping_banner: "正在停止… 当前正在处理的图片完成后就会停下",
    worker_interrupted: "处理意外中断，请点击重试",
    stop: "停止",
    recompress: "重新压缩",
    start_compress: "开始压缩",
    empty_summary: "先把图片拖进来 · 本地处理，不上传网络",
    size_unchanged: "体积未变",
    settings_tooltip: "压缩与保存设置",
    settings_title: "压缩与保存设置",
    close_settings: "关闭",
    appearance_section: "外观主题",
    theme_system: "跟随系统",
    theme_light: "浅色",
    theme_dark: "深色",
    language_section: "界面语言",
    lang_system: "跟随系统",
    about_footer: "幽灵压图 (Ghostie) · 本地无损图片压缩工具",
    drop_title: "把图片或文件夹拖到这里",
    add_files: "继续添加",
    paste: "粘贴",
    clear: "清空",
    remove_file_tooltip: "从列表中移除",
    drop_more_hint: "+ 继续拖入或点击添加更多图片",
    reading_dims: "读取中…",
    status_running: "正在压缩…",
    status_failed: "处理失败",
    status_cancelled: "已取消",
    status_pending: "待压缩",
    status_probing: "正在读取…",
    mode_label: "模式",
    mode_balanced_desc: "速度与体积兼顾 · 不损画质，日常推荐",
    mode_smallest_desc: "尽最大努力压缩 PNG · 体积更小，速度较慢",
    mode_web_desc: "转为 WebP、缩至 1920px 宽并清理照片信息 · 适合发网页",
    mode_custom_desc: "自定义压缩模式",
    mode_customized_badge: "已调整",
    mode_reset_tooltip: "恢复此模式的默认参数",
    save_summary_prefix: "保存到",
    change_save_settings: "更改",
    edit_preset_tooltip: "编辑模式名称",
    reset_preset_action: "恢复默认参数",
    delete_preset_action: "删除此模式",
    new_preset_tooltip: "将当前设置保存为新模式",
    autosave_hint: "设置会自动保存",
    compression_level_title: "PNG 优化力度",
    compression_level_subtitle: "无损，不影响画质",
    compression_level_help: "只作用于 PNG：往右调会花更多时间寻找更小的体积，画质始终不变。转成 JPG、WebP 或 AVIF 时的画质在「画质」里单独设置。日常推荐 2～3。",
    level_fast: "1  更快",
    level_smallest: "更小  6",
    save_into_title: "保存位置",
    save_into_help: "选择压缩后的图片存在哪里。如果保存在「原图所在文件夹」且不加子文件夹或后缀，新图片会直接替换原图。",
    saves_new_file: "另存为新文件，不改原图",
    overwrites_original: "将直接替换原图",
    overwrite_confirm_title: "确认直接替换原图？",
    overwrite_confirm_body: "关闭后缀和子文件夹后，压缩结果会直接覆盖原图片，无法恢复原文件。",
    overwrite_confirm_accept: "确认替换原图",
    overwrite_confirm_cancel: "保留 -min 后缀",
    save_original_mode: "原图所在文件夹",
    save_custom_mode: "指定文件夹",
    browse_dir: "浏览…",
    add_subfolder: "存入子文件夹",
    subfolder_help: "在保存位置下自动新建一个文件夹来放压缩后的图片，避免和原图混在一起。",
    add_suffix: "文件名加后缀",
    suffix_help: "在原文件名末尾加上一段文字（例如变成 photo-min.png），这样保存在同一文件夹也不会覆盖原图。",
    output_format_title: "输出格式",
    output_format_help: "「保持原格式」不改变文件类型（PNG 保持无损）。转为 WebP 或 AVIF 能大幅缩减体积，非常适合发网页；转为 JPEG 会把透明背景变成白底。",
    resize_title: "修改尺寸 (像素)",
    resize_help: "需要把大图缩小再保存时填写。只填「宽」或只填「高」，另一边会自动按比例计算，画面不变形；两边都填则强制改为该尺寸。填 0 表示保持原尺寸。",
    keep_original_size_hint: "填 0 表示保持原尺寸",
    width_label: "宽",
    height_label: "高",
    resize_hint_both_zero: "当前保持原图尺寸 · 只填一边可自动等比例缩放",
    resize_hint_one_side: "已开启等比例缩放，另一边将自动计算",
    resize_hint_exact: "将按输入的宽高强制缩放（比例不一致时可能变形）",
    advanced_title: "高级选项",
    strip_title: "删除照片信息（拍摄地点、相机等）",
    strip_help: "清理图片里隐藏的拍摄设备、时间、地点等信息以减小体积。「删大部分」只删不影响画面的信息（推荐）；「全部删除」还会移除色彩配置。",
    interlace_title: "网页中先模糊后清晰地显示",
    interlace_help: "开启后，PNG 图片在网页上加载时会从模糊逐渐变清晰，但文件体积通常会变大一点。日常使用建议关闭。",
    zopfli_title: "再压一点（很慢）",
    zopfli_slow_badge: "较慢",
    zopfli_help: "使用深度算法（Zopfli）反复尝试，再多压榨出一点点 PNG 空间。依然 100% 无损画质，但速度会慢很多。",
    alpha_title: "进一步压缩透明背景",
    alpha_help: "清理透明背景里肉眼看不见的多余颜色数据，让透明 PNG 更小，显示效果完全不变。",
    mtime_title: "保留原修改日期",
    mtime_help: "让压缩后的图片保持和原图一样的「修改日期」，在文件夹里按时间排序时不会乱序。",
    keep_bigger_title: "压不小就保持原样",
    keep_bigger_help: "如果原图已经压无可压、重新处理反而变大，则自动保留原图，绝不越压越大（建议保持开启）。",
    threads_title: "同时处理几张（自动即可）",
    threads_help: "同时处理多少张图片。「自动」会发挥电脑全部性能以最快速度完成；如果压缩时电脑其他软件变卡，可以改小数字。",
    scanning_folders: "正在扫描文件夹…",
    status_copied: "此格式没有可无损优化的部分，已原样复制",
    status_not_smaller_untouched: "没能变小，原图未改动",
    status_not_smaller_copied: "没能变小，已把原图另存一份",
    quality_title: "画质",
    quality_help: "转成 JPG、WebP 或 AVIF 时使用。数值越低文件越小，画面细节损失越多。不同格式的同一数值画质并不相同，各格式分别记住自己的设置。",
    quality_lossy_badge: "有损",
    quality_small: "1  更小",
    quality_sharp: "更清晰  100",
    shrink_only_title: "只缩小不放大",
    shrink_only_help: "开启后，比目标尺寸还小的图片保持原尺寸，不会被放大变糊。",
    replace_existing_title: "替换已存在的文件",
    replace_existing_help: "保存位置已有同名文件（且不是原图本身）时直接替换。关闭时会跳过并提示，避免误删以前的文件。",
    overwrite_start_body: "这一批图片会直接覆盖原文件，无法恢复。确定开始吗？",
    overwrite_start_accept: "覆盖并开始",
    overwrite_start_cancel: "先不开始",
};

const EN: UiStrings = UiStrings {
    window_title: "Ghostie",
    subfolder_placeholder: "Folder name",
    directory_placeholder: "Choose output folder",
    preset_name_placeholder: "Mode name",
    no_supported_images: "No supported images found (supports PNG, JPG, WebP, GIF, BMP, TIFF)",
    already_in_list: "These images are already in the list",
    clipboard_empty: "No image or file found in clipboard",
    prompt_pick_files: "Select Images or Folders",
    prompt_pick_dir: "Select Output Folder",
    select_output_dir_first: "Please choose an output folder first",
    stopping_banner: "Stopping… Finishing the images currently in progress",
    worker_interrupted: "Processing was interrupted. Please try again",
    stop: "Stop",
    recompress: "Compress Again",
    start_compress: "Compress",
    empty_summary: "Drop images to begin · Processed locally on your device",
    size_unchanged: "Unchanged",
    settings_tooltip: "Compression & Save Settings",
    settings_title: "Compression & Save Settings",
    close_settings: "Close",
    appearance_section: "Appearance",
    theme_system: "System",
    theme_light: "Light",
    theme_dark: "Dark",
    language_section: "Language",
    lang_system: "System",
    about_footer: "Ghostie · Local Lossless Image Optimizer",
    drop_title: "Drop images or folders here",
    add_files: "Add More",
    paste: "Paste",
    clear: "Clear",
    remove_file_tooltip: "Remove from list",
    drop_more_hint: "+ Drop more images or click to add",
    reading_dims: "Reading…",
    status_running: "Compressing…",
    status_failed: "Failed",
    status_cancelled: "Cancelled",
    status_pending: "Ready",
    status_probing: "Reading…",
    mode_label: "Mode",
    mode_balanced_desc: "Fast & lossless · Great for everyday images",
    mode_smallest_desc: "Maximum PNG savings · Smaller files, slower",
    mode_web_desc: "WebP, max 1920px wide & strips metadata · Ready for websites",
    mode_custom_desc: "Custom compression mode",
    mode_customized_badge: "Modified",
    mode_reset_tooltip: "Reset this mode to its default settings",
    save_summary_prefix: "Save to",
    change_save_settings: "Change",
    edit_preset_tooltip: "Edit mode name",
    reset_preset_action: "Reset to Defaults",
    delete_preset_action: "Delete Mode",
    new_preset_tooltip: "Save current settings as a new mode",
    autosave_hint: "Settings saved automatically",
    compression_level_title: "PNG Effort",
    compression_level_subtitle: "Lossless, no quality change",
    compression_level_help: "PNG only: slide right to spend more time finding a smaller file. Quality never changes. Quality for JPG, WebP, and AVIF is set separately under Quality.",
    level_fast: "1  Faster",
    level_smallest: "Smaller  6",
    save_into_title: "Save Location",
    save_into_help: "Choose where optimized images are saved. Saving to \"Same as Source\" without a subfolder or filename suffix will replace your original files.",
    saves_new_file: "Saves as new file · Keeps original",
    overwrites_original: "Replaces original files",
    overwrite_confirm_title: "Replace original files?",
    overwrite_confirm_body: "Without a filename suffix or subfolder, compressed images will overwrite your original files and cannot be undone.",
    overwrite_confirm_accept: "Replace Originals",
    overwrite_confirm_cancel: "Keep -min Suffix",
    save_original_mode: "Same as Source",
    save_custom_mode: "Custom Folder",
    browse_dir: "Browse…",
    add_subfolder: "Put in subfolder",
    subfolder_help: "Automatically creates a subfolder for optimized images so they stay separate from your originals.",
    add_suffix: "Add filename suffix",
    suffix_help: "Adds text to the end of the filename (e.g. photo-min.png) so optimized files don't overwrite your originals.",
    output_format_title: "Output Format",
    output_format_help: "\"Keep Original\" preserves the file type (lossless for PNG). Converting to WebP or AVIF greatly reduces file size for the web; converting to JPEG fills transparent areas with white.",
    resize_title: "Resize (px)",
    resize_help: "Enter a width or height to shrink large images. Fill only one box to scale proportionally without stretching; fill both for exact dimensions. Leave at 0 to keep original size.",
    keep_original_size_hint: "0 = Keep original size",
    width_label: "W",
    height_label: "H",
    resize_hint_both_zero: "Keeping original size · Fill width or height to scale proportionally",
    resize_hint_one_side: "Scaling proportionally to keep aspect ratio",
    resize_hint_exact: "Resizing to exact width × height (may stretch image)",
    advanced_title: "Advanced Options",
    strip_title: "Remove photo info (location, camera, etc.)",
    strip_help: "Removes hidden info like camera details, GPS location, and comments to save space. \"Most\" keeps color profiles intact; \"All\" strips everything.",
    interlace_title: "Fade in from blurry to sharp on web",
    interlace_help: "Allows PNG images to fade in progressively while loading on websites, but usually makes the file slightly larger. Recommended: Off.",
    zopfli_title: "Squeeze a bit more (very slow)",
    zopfli_slow_badge: "Slow",
    zopfli_help: "Spends extra time (using Zopfli) squeezing out the last few percent of PNG size. Still 100% lossless, but much slower.",
    alpha_title: "Further compress transparent background",
    alpha_help: "Cleans up invisible color data inside fully transparent areas to make transparent PNGs smaller without changing how they look.",
    mtime_title: "Keep original modification date",
    mtime_help: "Keeps the original file's \"Date Modified\" so your images stay in the same order when sorted by date.",
    keep_bigger_title: "Keep original if it can't get smaller",
    keep_bigger_help: "If an image is already well-optimized and re-compressing would make it larger, automatically keep the original file instead.",
    threads_title: "How many to process at once (Auto is fine)",
    threads_help: "How many images to process in parallel. \"Auto\" uses your full CPU speed; pick a smaller number if your computer feels slow while compressing.",
    scanning_folders: "Scanning folders…",
    status_copied: "Nothing to optimize losslessly in this format · Copied as is",
    status_not_smaller_untouched: "Not smaller · Original left untouched",
    status_not_smaller_copied: "Not smaller · Saved a copy of the original",
    quality_title: "Quality",
    quality_help: "Used when saving as JPG, WebP, or AVIF. Lower values make smaller files with more visible loss. The same number looks different in each format, so each format remembers its own setting.",
    quality_lossy_badge: "Lossy",
    quality_small: "1  Smaller",
    quality_sharp: "Sharper  100",
    shrink_only_title: "Shrink Only",
    shrink_only_help: "Images already smaller than the target size keep their size instead of being enlarged and blurred.",
    replace_existing_title: "Replace Existing Files",
    replace_existing_help: "Replace a file with the same name at the save location (other than the original itself). When off, such images are skipped with a notice so older files are never lost.",
    overwrite_start_body: "This batch will overwrite the original files, which cannot be undone. Start anyway?",
    overwrite_start_accept: "Overwrite and Start",
    overwrite_start_cancel: "Not Now",
};

pub fn tr(locale: Locale) -> &'static UiStrings {
    match locale {
        Locale::ZhCn => &ZH_CN,
        Locale::En => &EN,
    }
}

pub fn new_preset_name(locale: Locale, count: usize) -> String {
    match locale {
        Locale::ZhCn => format!("自定义模式 {count}"),
        Locale::En => format!("Mode {count}"),
    }
}

pub fn clipboard_read_failed(locale: Locale, err: &impl std::fmt::Display) -> String {
    match locale {
        Locale::ZhCn => format!("无法读取剪贴板内容（{err}）"),
        Locale::En => format!("Could not read clipboard ({err})"),
    }
}

pub fn file_picker_failed(locale: Locale, err: &impl std::fmt::Debug) -> String {
    match locale {
        Locale::ZhCn => format!("无法打开文件选择窗口（{err:?}）"),
        Locale::En => format!("Could not open file picker ({err:?})"),
    }
}

pub fn dir_picker_failed(locale: Locale, err: &impl std::fmt::Debug) -> String {
    match locale {
        Locale::ZhCn => format!("无法打开文件夹选择窗口（{err:?}）"),
        Locale::En => format!("Could not open folder picker ({err:?})"),
    }
}

pub fn drop_subtitle(locale: Locale, paste_hint: &str) -> String {
    match locale {
        Locale::ZhCn => format!("点击选择文件 · 或按 {paste_hint} 粘贴"),
        Locale::En => format!("Click to choose files · Press {paste_hint} to paste"),
    }
}

pub fn start_compress_with_count(locale: Locale, count: usize) -> String {
    if count == 0 {
        return tr(locale).start_compress.into();
    }
    match locale {
        Locale::ZhCn => format!("开始压缩 {count} 张"),
        Locale::En => {
            if count == 1 {
                "Compress 1 Image".into()
            } else {
                format!("Compress {count} Images")
            }
        }
    }
}

pub fn stop_with_progress(locale: Locale, done: usize, total: usize) -> String {
    if total == 0 {
        return tr(locale).stop.into();
    }
    match locale {
        Locale::ZhCn => format!("停止 ({done}/{total})"),
        Locale::En => format!("Stop ({done}/{total})"),
    }
}

pub fn pending_summary_text(locale: Locale, count: usize, total_bytes: u64) -> String {
    let size = if total_bytes > 0 {
        format!(" · {}", format_bytes(total_bytes))
    } else {
        String::new()
    };
    match locale {
        Locale::ZhCn => format!("共 {count} 张待压缩{size}"),
        Locale::En => {
            if count == 1 {
                format!("1 image ready{size}")
            } else {
                format!("{count} images ready{size}")
            }
        }
    }
}

pub fn save_summary_line(locale: Locale, options: &OptimizeOptions) -> (String, bool) {
    let subfolder = options
        .add_subfolder
        .then(|| safe_subfolder(&options.subfolder_name))
        .flatten();
    let suffix = if options.add_suffix {
        safe_suffix(&options.suffix)
    } else {
        String::new()
    };
    let has_suffix = !suffix.is_empty();
    let format_note = match options.output_format {
        OutputFormat::Original => String::new(),
        other => match locale {
            Locale::ZhCn => format!(" · 转为 {}", other.label_in(locale)),
            Locale::En => format!(" · as {}", other.label_in(locale)),
        },
    };

    match options.save_mode {
        SaveMode::Original => {
            let overwrites = subfolder.is_none()
                && !has_suffix
                && options.output_format == OutputFormat::Original;
            let text = match (subfolder, has_suffix, locale) {
                (None, false, Locale::ZhCn) => {
                    if overwrites {
                        "直接替换原图".into()
                    } else {
                        format!("原图旁边{format_note}")
                    }
                }
                (None, false, Locale::En) => {
                    if overwrites {
                        "Replaces original files".into()
                    } else {
                        format!("Next to original{format_note}")
                    }
                }
                (None, true, Locale::ZhCn) => format!("原图旁边，文件名加 {suffix}{format_note}"),
                (None, true, Locale::En) => {
                    format!("Next to original, adds {suffix}{format_note}")
                }
                (Some(sub), false, Locale::ZhCn) => {
                    format!("原图旁 /{sub}/ 文件夹{format_note}")
                }
                (Some(sub), false, Locale::En) => {
                    format!("In /{sub}/ next to original{format_note}")
                }
                (Some(sub), true, Locale::ZhCn) => {
                    format!("原图旁 /{sub}/，文件名加 {suffix}{format_note}")
                }
                (Some(sub), true, Locale::En) => {
                    format!("In /{sub}/, adds {suffix}{format_note}")
                }
            };
            (text, overwrites)
        }
        SaveMode::Custom => {
            let dir = options.custom_directory.trim();
            let dir_short = std::path::Path::new(dir)
                .file_name()
                .and_then(|n| n.to_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(if dir.is_empty() { "…" } else { dir });
            let sub_part = subfolder.map(|s| format!("/{s}")).unwrap_or_default();
            let suffix_part = if has_suffix {
                match locale {
                    Locale::ZhCn => format!("，加 {suffix}"),
                    Locale::En => format!(", adds {suffix}"),
                }
            } else {
                String::new()
            };
            let text = match locale {
                Locale::ZhCn => {
                    format!("文件夹「{dir_short}{sub_part}」{suffix_part}{format_note}")
                }
                Locale::En => format!("Folder \"{dir_short}{sub_part}\"{suffix_part}{format_note}"),
            };
            (text, false)
        }
    }
}

pub fn file_list_header(locale: Locale, running: bool, processed: usize, total: usize) -> String {
    match (locale, running) {
        (Locale::ZhCn, true) => format!("正在压缩 · 已完成 {processed} / {total} 张"),
        (Locale::ZhCn, false) => format!("共 {total} 张图片"),
        (Locale::En, true) => format!("Compressing · {processed} of {total} done"),
        (Locale::En, false) => {
            if total == 1 {
                "1 image".into()
            } else {
                format!("{total} images")
            }
        }
    }
}

pub fn summary_text(
    locale: Locale,
    done: usize,
    total: usize,
    original: u64,
    produced: u64,
) -> String {
    match locale {
        Locale::ZhCn => {
            let change = if original >= produced {
                format!("共节省 {}", format_bytes(original - produced))
            } else {
                format!("共增加 {}", format_bytes(produced - original))
            };
            format!("已完成 {done} / {total} · {change}")
        }
        Locale::En => {
            let change = if original >= produced {
                format!("Saved {}", format_bytes(original - produced))
            } else {
                format!("Increased by {}", format_bytes(produced - original))
            };
            format!("Done {done} / {total} · {change}")
        }
    }
}

pub fn size_change_label(locale: Locale, original: u64, produced: u64) -> String {
    let percent = format_saved_percent(original, produced);
    if original == 0 || original == produced {
        tr(locale).size_unchanged.into()
    } else if produced < original {
        let trimmed = percent.trim_start_matches('-');
        match locale {
            Locale::ZhCn => format!("减小 {trimmed}"),
            Locale::En => format!("Saved {trimmed}"),
        }
    } else {
        let trimmed = percent.trim_start_matches('+');
        match locale {
            Locale::ZhCn => format!("增大 {trimmed}"),
            Locale::En => format!("+{trimmed} larger"),
        }
    }
}

pub fn row_meta_line(locale: Locale, dims: &str, original: &str) -> String {
    match locale {
        Locale::ZhCn => format!("{dims} · 原大小 {original}"),
        Locale::En => format!("{dims} · Original {original}"),
    }
}

pub fn reveal_label(locale: Locale) -> &'static str {
    if cfg!(target_os = "macos") {
        locale.pick("在访达中显示", "Show in Finder")
    } else if cfg!(target_os = "windows") {
        locale.pick("打开所在文件夹", "Show in Explorer")
    } else {
        locale.pick("打开所在文件夹", "Show in File Manager")
    }
}
