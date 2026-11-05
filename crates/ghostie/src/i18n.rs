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
    pub settings_compression_output: &'static str,
    pub settings_general: &'static str,
    pub presets_title: &'static str,
    pub new_preset_action: &'static str,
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
    subfolder_placeholder: "子文件夹名称",
    directory_placeholder: "选择输出目录",
    preset_name_placeholder: "输入预设名称",
    no_supported_images: "未找到支持的图片文件（支持 PNG、JPEG、WebP、AVIF、GIF、BMP、TIFF）",
    already_in_list: "所选图片已在列表中",
    clipboard_empty: "剪贴板中未找到图片或有效文件路径",
    prompt_pick_files: "选择图片或文件夹",
    prompt_pick_dir: "选择输出目录",
    select_output_dir_first: "请先指定输出文件夹",
    stopping_banner: "正在停止… 当前处理中的图片完成后将立即中止",
    worker_interrupted: "处理任务意外中断，请重试",
    stop: "停止",
    recompress: "重新处理",
    start_compress: "开始压缩",
    empty_summary: "拖入图片即可开始 · 全程本地处理",
    size_unchanged: "体积未变",
    settings_tooltip: "设置",
    settings_title: "设置",
    settings_compression_output: "压缩与输出",
    settings_general: "通用",
    presets_title: "预设",
    new_preset_action: "新建预设",
    close_settings: "关闭",
    appearance_section: "外观主题",
    theme_system: "跟随系统",
    theme_light: "浅色",
    theme_dark: "深色",
    language_section: "界面语言",
    lang_system: "跟随系统",
    about_footer: "幽灵压图 (Ghostie) · 本地图片压缩与优化工具",
    drop_title: "拖入图片或文件夹",
    add_files: "添加文件",
    paste: "粘贴",
    clear: "清空列表",
    remove_file_tooltip: "从列表中移除",
    drop_more_hint: "+ 继续拖入或点击添加图片",
    reading_dims: "读取中…",
    status_running: "处理中…",
    status_failed: "处理失败",
    status_cancelled: "已取消",
    status_pending: "待处理",
    status_probing: "读取信息…",
    mode_label: "预设",
    mode_balanced_desc: "兼顾速度与压缩率 · PNG 无损优化，适合日常使用",
    mode_smallest_desc: "6 级 + Zopfli 深度压缩并移除元数据 · 体积更小，耗时较长",
    mode_web_desc: "转为 WebP、宽度上限 1920px 并移除元数据 · 适合网页发布",
    mode_custom_desc: "自定义压缩预设",
    mode_customized_badge: "已修改",
    mode_reset_tooltip: "重置为预设默认参数",
    save_summary_prefix: "输出至",
    change_save_settings: "设置",
    edit_preset_tooltip: "重命名预设",
    reset_preset_action: "重置参数",
    delete_preset_action: "删除预设",
    new_preset_tooltip: "将当前参数另存为新预设",
    autosave_hint: "更改自动保存",
    compression_level_title: "PNG 优化等级",
    compression_level_subtitle: "无损压缩",
    compression_level_help: "仅对 PNG 输出生效（对应 oxipng 等级 1–6）。等级越高，尝试的扫描线滤波器与 DEFLATE 无损压缩组合越多，文件通常更小但耗时更长，像素画质完全不变。日常推荐等级 2–4。",
    level_fast: "1  速度优先",
    level_smallest: "压缩率优先  6",
    save_into_title: "输出位置",
    save_into_help: "设置输出文件的保存目录。若选择「原文件所在目录」且未启用子文件夹、文件名后缀或格式转换，输出文件将直接覆盖原文件。",
    saves_new_file: "另存为新文件，保留原图",
    overwrites_original: "将直接覆盖原文件",
    overwrite_confirm_title: "确认覆盖原文件？",
    overwrite_confirm_body: "未启用子文件夹或文件名后缀时，优化结果将直接覆盖原文件，此操作不可恢复。",
    overwrite_confirm_accept: "确认覆盖",
    overwrite_confirm_cancel: "保留 -min 后缀",
    save_original_mode: "原文件所在目录",
    save_custom_mode: "自定义目录",
    browse_dir: "浏览…",
    add_subfolder: "存入子文件夹",
    subfolder_help: "在输出目录下自动创建子文件夹存放处理结果，便于与原文件分开管理。",
    add_suffix: "添加文件名后缀",
    suffix_help: "在原文件名末尾追加后缀（如 photo-min.png），保存在原目录时也不会覆盖原文件。",
    output_format_title: "输出格式",
    output_format_help: "「保持原格式」不转换文件类型（PNG 执行无损优化；JPEG 在开启移除元数据时无损清理附加信息）。转为 WebP 或 AVIF 可显著缩减体积，适合网页分发；转为 JPEG 不支持透明通道，透明区域将合成为白底。",
    resize_title: "调整尺寸 (px)",
    resize_help: "按像素缩放输出图像，填 0 表示不限制该边。仅填写宽或高时按原图比例等比缩放；同时填写宽高时按精确尺寸输出。默认开启「仅缩小不放大」，避免小图被拉伸变糊。",
    keep_original_size_hint: "0 = 保持原尺寸",
    width_label: "宽",
    height_label: "高",
    resize_hint_both_zero: "保持原始尺寸 · 仅填单边可按比例缩放",
    resize_hint_one_side: "按原始宽高比等比缩放，另一边自动计算",
    resize_hint_exact: "按指定宽高精确输出（比例不同时画面可能拉伸）",
    advanced_title: "高级选项",
    strip_title: "移除元数据",
    strip_help: "移除图片中的非必要附加数据块（EXIF、文本注释、时间戳等）以减小体积。「安全」仅移除绝不影响画面渲染的信息，保留 ICC 色彩配置与照片方向（推荐）；「全部」还会移除 ICC/sRGB 等色彩配置，广色域图片可能出现色差。",
    interlace_title: "PNG 隔行扫描 (Adam7)",
    interlace_help: "仅对 PNG 输出生效。开启 Adam7 隔行扫描后，图片在慢速网络下可分 7 轮由粗到细渐进渲染，但通常会增加 25%–50% 的文件体积。保持「关闭」可移除隔行扫描以减小体积（推荐）。",
    zopfli_title: "Zopfli 深度压缩",
    zopfli_slow_badge: "耗时较长",
    zopfli_help: "仅对 PNG 输出生效。使用 Zopfli 算法对 DEFLATE 数据流进行穷举式无损压缩，通常可比常规高等级再缩减约 3%–5% 体积，但处理耗时显著增加。",
    alpha_title: "优化透明像素 (Alpha)",
    alpha_help: "仅对含透明通道的 PNG 生效。重写完全透明像素（Alpha = 0）中不可见的隐藏 RGB 值以提升 DEFLATE 压缩率，视觉外观完全一致。若用于游戏贴图等需读取透明区域原始 RGB 数据的场景，请保持关闭。",
    mtime_title: "保留文件修改时间",
    mtime_help: "将输出文件的最后修改时间（mtime）保持与原文件一致，便于在文件管理器或图库中按原始时间排序。",
    keep_bigger_title: "体积未减小时保留原图",
    keep_bigger_help: "仅对不缩放、不转换格式的原格式优化生效。若优化结果未能小于原文件，覆盖模式下保持原文件不动，另存模式下原样复制，避免体积反而变大（建议开启）。",
    threads_title: "并行线程数",
    threads_help: "设置批处理与 PNG 多线程压缩使用的 CPU 工作线程数。「自动」将调用全部逻辑核心以获得最快速度；若希望后台处理时降低系统占用，可调低线程数。",
    scanning_folders: "正在扫描文件夹…",
    status_copied: "该格式不支持无损压缩，已原样复制",
    status_not_smaller_untouched: "已是最优体积，原文件未修改",
    status_not_smaller_copied: "已是最优体积，已原样另存",
    quality_title: "编码画质",
    quality_help: "导出为 JPEG、WebP 或 AVIF 时的有损编码质量（1–100）。数值越低体积越小，但画面细节损失越明显。不同编码器的质量刻度不同，各格式会独立保存各自的参数。",
    quality_lossy_badge: "有损",
    quality_small: "1  体积更小",
    quality_sharp: "画质更高  100",
    shrink_only_title: "仅缩小不放大",
    shrink_only_help: "启用尺寸调整时，若原图尺寸已小于目标尺寸则保持原始分辨率，避免小图被插值放大导致模糊。",
    replace_existing_title: "覆盖已存在的目标文件",
    replace_existing_help: "输出路径下若已存在其他同名文件，开启后将直接覆盖；关闭时自动跳过并提示冲突，防止误覆盖已有文件。",
    overwrite_start_body: "本次批处理将直接覆盖原文件且不可恢复，确定继续吗？",
    overwrite_start_accept: "覆盖并开始",
    overwrite_start_cancel: "取消",
};

const EN: UiStrings = UiStrings {
    window_title: "Ghostie",
    subfolder_placeholder: "Subfolder name",
    directory_placeholder: "Choose output folder",
    preset_name_placeholder: "Preset name",
    no_supported_images: "No supported images found (PNG, JPEG, WebP, AVIF, GIF, BMP, TIFF)",
    already_in_list: "Selected images are already in the queue",
    clipboard_empty: "No image or valid file path found in clipboard",
    prompt_pick_files: "Select Images or Folders",
    prompt_pick_dir: "Select Output Folder",
    select_output_dir_first: "Please choose an output folder first",
    stopping_banner: "Stopping… Waiting for in-progress images to finish",
    worker_interrupted: "Processing was interrupted. Please try again",
    stop: "Stop",
    recompress: "Reprocess",
    start_compress: "Compress",
    empty_summary: "Drop images to begin · Processed locally",
    size_unchanged: "Unchanged",
    settings_tooltip: "Settings",
    settings_title: "Settings",
    settings_compression_output: "Compression & Output",
    settings_general: "General",
    presets_title: "Presets",
    new_preset_action: "New Preset",
    close_settings: "Close",
    appearance_section: "Appearance",
    theme_system: "System",
    theme_light: "Light",
    theme_dark: "Dark",
    language_section: "Language",
    lang_system: "System",
    about_footer: "Ghostie · Local Image Compression & Optimization",
    drop_title: "Drop images or folders here",
    add_files: "Add Files",
    paste: "Paste",
    clear: "Clear List",
    remove_file_tooltip: "Remove from list",
    drop_more_hint: "+ Drop more images or click to add",
    reading_dims: "Reading…",
    status_running: "Optimizing…",
    status_failed: "Failed",
    status_cancelled: "Cancelled",
    status_pending: "Queued",
    status_probing: "Reading…",
    mode_label: "Preset",
    mode_balanced_desc: "Balanced speed & compression · Lossless PNG for everyday use",
    mode_smallest_desc: "Level 6 + Zopfli & metadata stripping · Maximum savings, slower",
    mode_web_desc: "WebP output, max 1920px width & stripped metadata · Web-ready",
    mode_custom_desc: "Custom optimization preset",
    mode_customized_badge: "Modified",
    mode_reset_tooltip: "Reset preset to defaults",
    save_summary_prefix: "Output to",
    change_save_settings: "Settings",
    edit_preset_tooltip: "Rename preset",
    reset_preset_action: "Reset Defaults",
    delete_preset_action: "Delete Preset",
    new_preset_tooltip: "Save current settings as a new preset",
    autosave_hint: "Changes saved automatically",
    compression_level_title: "PNG Optimization Level",
    compression_level_subtitle: "Lossless",
    compression_level_help: "PNG output only (oxipng levels 1–6). Higher levels evaluate more scanline filters and lossless DEFLATE trials for smaller files at the cost of speed, with zero pixel quality loss. Levels 2–4 are recommended for daily use.",
    level_fast: "1  Faster",
    level_smallest: "Higher compression  6",
    save_into_title: "Output Location",
    save_into_help: "Choose where processed files are written. Selecting \"Source Folder\" without a subfolder, filename suffix, or format conversion will overwrite original files in place.",
    saves_new_file: "Saves as new file · Keeps originals",
    overwrites_original: "Overwrites original files",
    overwrite_confirm_title: "Overwrite original files?",
    overwrite_confirm_body: "Without a subfolder or filename suffix, processed images will overwrite your original files in place. This cannot be undone.",
    overwrite_confirm_accept: "Allow Overwrite",
    overwrite_confirm_cancel: "Keep -min Suffix",
    save_original_mode: "Source Folder",
    save_custom_mode: "Custom Folder",
    browse_dir: "Browse…",
    add_subfolder: "Save in subfolder",
    subfolder_help: "Automatically creates a subfolder inside the output directory to keep processed files separate from your originals.",
    add_suffix: "Add filename suffix",
    suffix_help: "Appends a suffix to the filename stem (e.g. photo-min.png) so files saved in the source folder do not overwrite originals.",
    output_format_title: "Output Format",
    output_format_help: "\"Keep Original\" preserves each file's format (lossless optimization for PNG; lossless metadata stripping for JPEG when enabled). Converting to WebP or AVIF greatly reduces size for web delivery; converting to JPEG flattens transparency onto white.",
    resize_title: "Resize (px)",
    resize_help: "Scale output dimensions in pixels (0 leaves an edge unconstrained). Set only width or height to scale proportionally; set both for exact dimensions. \"Downscale Only\" is enabled by default to avoid upscaling smaller images.",
    keep_original_size_hint: "0 = Original size",
    width_label: "W",
    height_label: "H",
    resize_hint_both_zero: "Keeping original dimensions · Set width or height to scale proportionally",
    resize_hint_one_side: "Scaling proportionally · Other edge calculated from aspect ratio",
    resize_hint_exact: "Resizing to exact width × height (may distort if aspect ratio differs)",
    advanced_title: "Advanced Options",
    strip_title: "Strip Metadata",
    strip_help: "Strips non-essential metadata chunks (EXIF, comments, timestamps, etc.) to reduce file size. \"Safe\" removes only data that never affects rendering while keeping ICC color profiles and orientation (recommended); \"All\" removes all ancillary chunks including ICC/sRGB profiles, which may shift colors.",
    interlace_title: "PNG Interlacing (Adam7)",
    interlace_help: "PNG output only. Enables 7-pass Adam7 interlacing for progressive rendering over slow connections, which typically increases file size by 25–50%. Leave \"Off\" to remove interlacing for smaller files (recommended).",
    zopfli_title: "Zopfli Compression",
    zopfli_slow_badge: "Very Slow",
    zopfli_help: "PNG output only. Uses the exhaustive Zopfli DEFLATE encoder for roughly 3–5% extra lossless size reduction over standard compression, at the cost of much longer processing time.",
    alpha_title: "Optimize Transparent Pixels",
    alpha_help: "Transparent PNG output only. Alters hidden RGB values of fully transparent pixels (alpha = 0) to improve DEFLATE compressibility with identical visual appearance. Leave off for game textures or pipelines that read raw RGB channels from transparent areas.",
    mtime_title: "Preserve Modification Time",
    mtime_help: "Preserves the source file's last-modified timestamp (mtime) on the output file so chronological sorting remains unchanged.",
    keep_bigger_title: "Keep Original If Not Smaller",
    keep_bigger_help: "Applies when optimizing without resizing or format conversion. If the optimized output is not smaller than the source, in-place files are left untouched and saved copies retain the original bytes (recommended).",
    threads_title: "Worker Threads",
    threads_help: "Number of CPU worker threads used for batch processing and parallel PNG optimization. \"Auto\" uses all logical cores for maximum speed; pick a lower count to reduce background CPU usage.",
    scanning_folders: "Scanning folders…",
    status_copied: "No lossless optimization for this format · Copied as-is",
    status_not_smaller_untouched: "Already optimal · Original untouched",
    status_not_smaller_copied: "Already optimal · Original copied as-is",
    quality_title: "Encoding Quality",
    quality_help: "Lossy encoding quality (1–100) when exporting to JPEG, WebP, or AVIF. Lower values produce smaller files with more visible compression artifacts. Because quality scales vary across encoders, each format saves its own value.",
    quality_lossy_badge: "Lossy",
    quality_small: "1  Smaller file",
    quality_sharp: "Higher quality  100",
    shrink_only_title: "Downscale Only",
    shrink_only_help: "When resizing, images smaller than the target dimensions retain their original resolution instead of being upscaled and blurred.",
    replace_existing_title: "Overwrite Existing Output Files",
    replace_existing_help: "Overwrite an existing file at the destination path (other than the source itself). When off, conflicting files are skipped with a warning to prevent accidental data loss.",
    overwrite_start_body: "This batch will overwrite your original files in place and cannot be undone. Continue?",
    overwrite_start_accept: "Overwrite & Start",
    overwrite_start_cancel: "Cancel",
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
        Locale::En => format!("Custom Preset {count}"),
    }
}

pub fn clipboard_read_failed(locale: Locale, err: &impl std::fmt::Display) -> String {
    match locale {
        Locale::ZhCn => format!("读取剪贴板失败（{err}）"),
        Locale::En => format!("Failed to read clipboard ({err})"),
    }
}

pub fn file_picker_failed(locale: Locale, err: &impl std::fmt::Debug) -> String {
    match locale {
        Locale::ZhCn => format!("无法打开文件选择框（{err:?}）"),
        Locale::En => format!("Failed to open file picker ({err:?})"),
    }
}

pub fn dir_picker_failed(locale: Locale, err: &impl std::fmt::Debug) -> String {
    match locale {
        Locale::ZhCn => format!("无法打开目录选择框（{err:?}）"),
        Locale::En => format!("Failed to open folder picker ({err:?})"),
    }
}

pub fn drop_subtitle(locale: Locale, paste_hint: &str) -> String {
    match locale {
        Locale::ZhCn => format!("点击选择文件 · 或按 {paste_hint} 粘贴"),
        Locale::En => format!("Click to select files · Press {paste_hint} to paste"),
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
        Locale::ZhCn => format!("共 {count} 张待处理{size}"),
        Locale::En => {
            if count == 1 {
                format!("1 image queued{size}")
            } else {
                format!("{count} images queued{size}")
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
            Locale::ZhCn => format!(" · 导出为 {}", other.label_in(locale)),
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
                        "直接覆盖原文件".into()
                    } else {
                        format!("原文件同目录{format_note}")
                    }
                }
                (None, false, Locale::En) => {
                    if overwrites {
                        "Overwrites original files".into()
                    } else {
                        format!("Source folder{format_note}")
                    }
                }
                (None, true, Locale::ZhCn) => {
                    format!("原文件同目录，追加后缀 {suffix}{format_note}")
                }
                (None, true, Locale::En) => {
                    format!("Source folder, suffix {suffix}{format_note}")
                }
                (Some(sub), false, Locale::ZhCn) => {
                    format!("原文件同目录 /{sub}/{format_note}")
                }
                (Some(sub), false, Locale::En) => {
                    format!("Source folder /{sub}/{format_note}")
                }
                (Some(sub), true, Locale::ZhCn) => {
                    format!("原文件同目录 /{sub}/，追加后缀 {suffix}{format_note}")
                }
                (Some(sub), true, Locale::En) => {
                    format!("Source folder /{sub}/, suffix {suffix}{format_note}")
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
                    Locale::ZhCn => format!("，追加后缀 {suffix}"),
                    Locale::En => format!(", suffix {suffix}"),
                }
            } else {
                String::new()
            };
            let text = match locale {
                Locale::ZhCn => {
                    format!("目录「{dir_short}{sub_part}」{suffix_part}{format_note}")
                }
                Locale::En => format!("\"{dir_short}{sub_part}\"{suffix_part}{format_note}"),
            };
            (text, false)
        }
    }
}

pub fn file_list_header(locale: Locale, running: bool, processed: usize, total: usize) -> String {
    match (locale, running) {
        (Locale::ZhCn, true) => format!("正在处理 · 已完成 {processed} / {total} 张"),
        (Locale::ZhCn, false) => format!("共 {total} 张图片"),
        (Locale::En, true) => format!("Optimizing · {processed} of {total} done"),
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
                format!("+{}", format_bytes(produced - original))
            };
            format!("{done} / {total} done · {change}")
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
            Locale::En => format!("−{trimmed}"),
        }
    } else {
        let trimmed = percent.trim_start_matches('+');
        match locale {
            Locale::ZhCn => format!("增大 {trimmed}"),
            Locale::En => format!("+{trimmed}"),
        }
    }
}

pub fn row_meta_line(locale: Locale, dims: &str, original: &str) -> String {
    match locale {
        Locale::ZhCn => format!("{dims} · 原始体积 {original}"),
        Locale::En => format!("{dims} · Original {original}"),
    }
}

pub fn reveal_label(locale: Locale) -> &'static str {
    if cfg!(target_os = "macos") {
        locale.pick("在访达中显示", "Show in Finder")
    } else if cfg!(target_os = "windows") {
        locale.pick("在资源管理器中显示", "Show in Explorer")
    } else {
        locale.pick("在文件管理器中显示", "Show in File Manager")
    }
}
