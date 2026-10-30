//! User-friendly localized UI strings and formatting helpers for the desktop window.

use ghostie_core::{format_bytes, format_saved_percent, Locale};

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
    pub drop_more_hint: &'static str,
    pub reading_dims: &'static str,
    pub status_running: &'static str,
    pub status_kept_original: &'static str,
    pub status_failed: &'static str,
    pub status_cancelled: &'static str,
    pub status_pending: &'static str,
    pub status_probing: &'static str,
    pub builtin_badge: &'static str,
    pub rename_short: &'static str,
    pub rename_tooltip: &'static str,
    pub delete_preset_tooltip: &'static str,
    pub new_preset_tooltip: &'static str,
    pub autosave_hint: &'static str,
    pub compression_level_title: &'static str,
    pub compression_level_help: &'static str,
    pub level_fast: &'static str,
    pub level_smallest: &'static str,
    pub save_into_title: &'static str,
    pub save_into_help: &'static str,
    pub saves_new_file: &'static str,
    pub overwrites_original: &'static str,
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
}

const ZH_CN: UiStrings = UiStrings {
    window_title: "幽灵压图",
    subfolder_placeholder: "文件夹名称",
    directory_placeholder: "选择保存文件夹",
    preset_name_placeholder: "输入预设名称",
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
    empty_summary: "拖入图片即可开始 · 本地处理，不上传网络",
    size_unchanged: "体积未变",
    settings_tooltip: "外观与语言",
    appearance_section: "外观主题",
    theme_system: "跟随系统",
    theme_light: "浅色模式",
    theme_dark: "深色模式",
    language_section: "界面语言",
    lang_system: "跟随系统",
    about_footer: "幽灵压图 (Ghostie) · 本地无损图片压缩工具",
    drop_title: "把图片或文件夹拖到这里",
    add_files: "添加图片",
    paste: "粘贴",
    clear: "清空列表",
    drop_more_hint: "还可以继续拖入更多图片",
    reading_dims: "读取中…",
    status_running: "正在压缩…",
    status_kept_original: "已是最佳大小，保留原图",
    status_failed: "处理失败",
    status_cancelled: "已取消",
    status_pending: "等待处理",
    status_probing: "正在读取…",
    builtin_badge: "默认",
    rename_short: "改名",
    rename_tooltip: "修改预设名称",
    delete_preset_tooltip: "删除此预设",
    new_preset_tooltip: "将当前设置保存为新预设",
    autosave_hint: "设置会自动保存",
    compression_level_title: "压缩强度",
    compression_level_help: "数字越大，软件花越多时间寻找更小的体积。PNG 全程不伤画质；转为 JPG、WebP 或 AVIF 时等级越高体积越小。日常推荐 2～3。",
    level_fast: "1  速度最快",
    level_smallest: "体积最小  6",
    save_into_title: "保存位置",
    save_into_help: "选择压缩后的图片存在哪里。如果保存在「原图所在文件夹」且不加子文件夹或后缀，新图片会直接替换原图。",
    saves_new_file: "另存为新文件，不改原图",
    overwrites_original: "注意：将直接替换原图",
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
    advanced_title: "更多设置",
    strip_title: "清理附加信息",
    strip_help: "清理图片里隐藏的拍摄设备、时间、软件备注等信息以减小体积。「常规」只删不影响画面的信息（推荐）；「彻底」还会移除色彩配置，极少数图片颜色可能微变。",
    interlace_title: "网页渐进加载",
    interlace_help: "开启后，PNG 图片在网页上加载时会从模糊逐渐变清晰，但文件体积通常会变大一点。日常使用建议关闭。",
    zopfli_title: "深度极限压缩",
    zopfli_slow_badge: "较慢",
    zopfli_help: "使用深度算法（Zopfli）反复尝试，再多压榨出一点点 PNG 空间。依然 100% 无损画质，但速度会慢很多。",
    alpha_title: "优化透明区域",
    alpha_help: "清理透明背景里肉眼看不见的多余颜色数据，让透明 PNG 更小，显示效果完全不变。",
    mtime_title: "保留原修改日期",
    mtime_help: "让压缩后的图片保持和原图一样的「修改日期」，在文件夹里按时间排序时不会乱序。",
    keep_bigger_title: "无法再减小时保留原图",
    keep_bigger_help: "如果原图已经压无可压、重新处理反而变大，则自动保留原图，绝不越压越大（建议保持开启）。",
    threads_title: "同时处理数量",
    threads_help: "同时处理多少张图片。「自动」会发挥电脑全部性能以最快速度完成；如果压缩时电脑其他软件变卡，可以改小数字。",
};

const EN: UiStrings = UiStrings {
    window_title: "Ghostie",
    subfolder_placeholder: "Folder name",
    directory_placeholder: "Choose output folder",
    preset_name_placeholder: "Preset name",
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
    empty_summary: "Drop images to start · Processed locally on your device",
    size_unchanged: "Unchanged",
    settings_tooltip: "Appearance & Language",
    appearance_section: "Appearance",
    theme_system: "System",
    theme_light: "Light",
    theme_dark: "Dark",
    language_section: "Language",
    lang_system: "System",
    about_footer: "Ghostie · Local Lossless Image Optimizer",
    drop_title: "Drop images or folders here",
    add_files: "Add Images",
    paste: "Paste",
    clear: "Clear",
    drop_more_hint: "Drop more images anytime to add them",
    reading_dims: "Reading…",
    status_running: "Compressing…",
    status_kept_original: "Already optimal · Kept original",
    status_failed: "Failed",
    status_cancelled: "Cancelled",
    status_pending: "Waiting",
    status_probing: "Reading…",
    builtin_badge: "Default",
    rename_short: "Rename",
    rename_tooltip: "Rename this preset",
    delete_preset_tooltip: "Delete this preset",
    new_preset_tooltip: "Save current settings as a new preset",
    autosave_hint: "Settings saved automatically",
    compression_level_title: "Compression Effort",
    compression_level_help: "Higher levels spend more time finding a smaller file size. PNG compression is always 100% lossless; for JPG, WebP, and AVIF, higher levels compress more aggressively. Level 2–3 is best for daily use.",
    level_fast: "1  Fastest",
    level_smallest: "Smallest  6",
    save_into_title: "Save Location",
    save_into_help: "Choose where optimized images are saved. Saving to \"Same as Source\" without a subfolder or filename suffix will replace your original files.",
    saves_new_file: "Saves as new file · Keeps original",
    overwrites_original: "Replaces original files",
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
    advanced_title: "More Options",
    strip_title: "Clean Up Extra Info",
    strip_help: "Removes hidden info like camera details and software comments to save space. \"Safe\" only removes info that won't affect how the image looks; \"All\" also removes color profiles.",
    interlace_title: "Progressive Loading",
    interlace_help: "Allows PNG images to fade in from blurry to sharp while loading on websites, but usually makes the file slightly larger. Recommended: Off.",
    zopfli_title: "Deep Compression",
    zopfli_slow_badge: "Slow",
    zopfli_help: "Spends extra time (using Zopfli) squeezing out the last few percent of PNG size. Still 100% lossless, but much slower.",
    alpha_title: "Optimize Transparency",
    alpha_help: "Cleans up invisible color data inside fully transparent areas to make transparent PNGs smaller without changing how they look.",
    mtime_title: "Keep File Date",
    mtime_help: "Keeps the original file's \"Date Modified\" so your images stay in the same order when sorted by date.",
    keep_bigger_title: "Keep Original if Larger",
    keep_bigger_help: "If an image is already well-optimized and re-compressing would make it larger, automatically keep the original file instead.",
    threads_title: "Parallel Tasks",
    threads_help: "How many images to process at once. \"Auto\" uses your full CPU speed; pick a smaller number if your computer feels slow while compressing.",
};

pub fn tr(locale: Locale) -> &'static UiStrings {
    match locale {
        Locale::ZhCn => &ZH_CN,
        Locale::En => &EN,
    }
}

pub fn new_preset_name(locale: Locale, count: usize) -> String {
    match locale {
        Locale::ZhCn => format!("自定义预设 {count}"),
        Locale::En => format!("Preset {count}"),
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
        Locale::ZhCn => {
            format!("点击此处选择文件 · 或按 {paste_hint} 直接粘贴 · 拖入后自动开始压缩")
        }
        Locale::En => {
            format!("Click to choose files · Press {paste_hint} to paste · Compresses automatically on drop")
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
        locale.pick("在访达中查看", "Show in Finder")
    } else if cfg!(target_os = "windows") {
        locale.pick("打开所在文件夹", "Show in Explorer")
    } else {
        locale.pick("打开所在文件夹", "Show in File Manager")
    }
}
