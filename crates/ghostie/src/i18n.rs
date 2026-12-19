//! User-friendly localized UI strings and formatting helpers for the desktop window.

use ghostie_core::{
    format_bytes, format_saved_percent, Locale, OptimizeOptions, OutputFormat, SaveMode,
};

pub struct UiStrings {
    pub preset_name_placeholder: &'static str,
    pub default_new_preset_name: &'static str,
    pub no_supported_images: &'static str,
    pub already_in_list: &'static str,
    pub permission_denied_import: &'static str,
    pub partial_permission_denied_import: &'static str,
    pub clipboard_empty: &'static str,
    pub clipboard_image_too_large: &'static str,
    pub select_output_dir_first: &'static str,
    pub invalid_dimension_reverted: &'static str,
    pub settings_writer_closed: &'static str,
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
    pub active_preset_label: &'static str,
    pub preset_actions: &'static str,
    pub output_format_desc: &'static str,
    pub strip_desc: &'static str,
    pub interlace_desc: &'static str,
    pub zopfli_desc: &'static str,
    pub alpha_desc: &'static str,
    pub mtime_desc: &'static str,
    pub keep_bigger_desc: &'static str,
    pub shrink_only_desc: &'static str,
    pub replace_existing_desc: &'static str,
    pub threads_desc: &'static str,
    pub section_compression: &'static str,
    pub section_size: &'static str,
    pub section_output: &'static str,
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
    pub add_folder: &'static str,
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
    pub mode_customized_badge: &'static str,
    pub mode_reset_tooltip: &'static str,
    pub save_summary_prefix: &'static str,
    pub change_save_settings: &'static str,
    pub edit_preset_tooltip: &'static str,
    pub reset_preset_action: &'static str,
    pub delete_preset_action: &'static str,
    pub delete_preset_confirm_body: &'static str,
    pub delete_preset_confirm_accept: &'static str,
    pub autosave_hint: &'static str,
    pub compression_level_title: &'static str,
    pub compression_level_subtitle: &'static str,
    pub compression_level_help: &'static str,
    pub png_only_badge: &'static str,
    pub level_fast: &'static str,
    pub level_smallest: &'static str,
    pub save_into_title: &'static str,
    pub save_into_help: &'static str,
    pub saves_new_file: &'static str,
    pub saves_custom_may_overwrite: &'static str,
    pub overwrites_original: &'static str,
    pub overwrites_same_format: &'static str,
    pub overwrite_confirm_title: &'static str,
    pub overwrite_confirm_body: &'static str,
    pub overwrite_confirm_accept: &'static str,
    pub cancel: &'static str,
    pub overwrite_cancelled_notice: &'static str,
    pub save_original_mode: &'static str,
    pub save_custom_mode: &'static str,
    pub browse_dir: &'static str,
    pub add_subfolder: &'static str,
    pub subfolder_help: &'static str,
    pub add_suffix: &'static str,
    pub suffix_help: &'static str,
    pub field_directory: &'static str,
    pub field_subfolder: &'static str,
    pub field_suffix: &'static str,
    pub field_width: &'static str,
    pub field_height: &'static str,
    pub invalid_dimension: &'static str,
    pub output_format_title: &'static str,
    pub output_format_help: &'static str,
    pub resize_title: &'static str,
    pub resize_help: &'static str,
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
    pub status_copied: &'static str,
    pub status_untouched: &'static str,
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
}

const ZH_CN: UiStrings = UiStrings {
    preset_name_placeholder: "输入预设名称",
    default_new_preset_name: "新预设",
    no_supported_images: "没有找到支持的图片",
    already_in_list: "这些图片已在列表中",
    permission_denied_import: "没有权限读取所选文件或文件夹",
    partial_permission_denied_import: "部分文件或文件夹没有读取权限，已跳过不可读路径",
    clipboard_empty: "剪贴板中未找到图片或有效文件路径",
    clipboard_image_too_large: "未能读取剪贴板图片（可能超出 48 MB 限制）",
    select_output_dir_first: "请先选择输出目录",
    invalid_dimension_reverted: "尺寸输入无效，已恢复为之前的有效值",
    settings_writer_closed: "设置保存任务已关闭",
    stopping_banner: "正在停止… 当前处理中的图片完成后将立即中止",
    worker_interrupted: "任务意外中断，请重试",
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
    threads_desc: "自动时使用全部核心",
    replace_existing_desc: "关闭时跳过同名文件",
    shrink_only_desc: "单边缩放保留小图原尺寸，精确尺寸需要放大时会报错",
    keep_bigger_desc: "压缩后没有变小就不替换",
    mtime_desc: "输出文件沿用原文件的修改时间",
    alpha_desc: "改写完全透明处的隐藏颜色，外观不变",
    zopfli_desc: "PNG 再小 3%–5%，耗时显著增加",
    interlace_desc: "可渐进显示，但体积增加 25%–50%",
    strip_desc: "色彩配置和照片方向始终保留",
    output_format_desc: "保持原格式，或统一转换",
    preset_actions: "预设操作",
    active_preset_label: "当前预设",
    section_compression: "压缩",
    section_size: "尺寸",
    section_output: "输出",
    new_preset_action: "新建预设…",
    close_settings: "关闭",
    appearance_section: "外观",
    theme_system: "跟随系统",
    theme_light: "浅色",
    theme_dark: "深色",
    language_section: "语言",
    lang_system: "跟随系统",
    about_footer: "幽灵压图 (Ghostie) · 本地图片压缩与优化工具",
    drop_title: "拖入图片或文件夹",
    add_files: "添加文件",
    add_folder: "添加文件夹",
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
    mode_customized_badge: "已修改",
    mode_reset_tooltip: "重置为预设默认参数",
    save_summary_prefix: "输出至",
    change_save_settings: "设置",
    edit_preset_tooltip: "重命名…",
    reset_preset_action: "恢复默认参数",
    delete_preset_action: "删除预设…",
    delete_preset_confirm_body: "预设中的参数会一并删除，此操作无法撤销。",
    delete_preset_confirm_accept: "删除",
    autosave_hint: "更改会自动保存到此预设",
    compression_level_title: "PNG 优化等级",
    compression_level_subtitle: "无损",
    compression_level_help: "仅对 PNG 输出生效（对应 oxipng 等级 1–6）。等级越高，尝试的扫描线滤波器与 DEFLATE 无损压缩组合越多，文件通常更小但耗时更长，像素画质完全不变。日常推荐等级 2–4。",
    png_only_badge: "仅 PNG",
    level_fast: "速度优先",
    level_smallest: "压缩率优先",
    save_into_title: "保存到",
    save_into_help: "设置输出文件的保存目录。若选择「原文件所在目录」且未启用子文件夹、文件名后缀或格式转换，输出文件将直接覆盖原文件。",
    saves_new_file: "另存为新文件，保留原图",
    saves_custom_may_overwrite: "另存至所选目录；若与原目录相同将覆盖原图",
    overwrites_original: "将直接覆盖原文件",
    overwrites_same_format: "同格式原文件将被覆盖",
    overwrite_confirm_title: "覆盖原图？",
    overwrite_confirm_body: "此设置可能替换源文件。此操作无法撤销，每次开始前都会再次确认。",
    overwrite_confirm_accept: "覆盖",
    cancel: "取消",
    overwrite_cancelled_notice: "已取消覆盖；恢复安全后缀",
    save_original_mode: "原文件所在文件夹",
    save_custom_mode: "自定义文件夹",
    browse_dir: "选择…",
    add_subfolder: "存入子文件夹",
    subfolder_help: "在输出目录下自动创建子文件夹存放处理结果，便于与原文件分开管理。",
    add_suffix: "添加文件名后缀",
    suffix_help: "在原文件名末尾追加后缀（如 photo-min.png），保存在原目录时也不会覆盖原文件。",
    field_directory: "输出目录",
    field_subfolder: "子文件夹名称",
    field_suffix: "文件名后缀",
    field_width: "宽度（像素）",
    field_height: "高度（像素）",
    invalid_dimension: "请输入 0–999999 的整数",
    output_format_title: "输出格式",
    output_format_help: "「保持原格式」不转换文件类型（PNG 执行无损优化；JPEG 与 WebP 在开启移除元数据时无损清理附加信息；AVIF 原样保留）。显式选择 JPEG 或 WebP 时，即使源文件已是该格式，也会按对应画质重新编码。AVIF 原图暂不能解码，不缩放时原样保留。转为 JPEG 不支持透明通道，透明区域将合成为白底。转为 AVIF 时暂不保留 ICC 色彩配置。",
    resize_title: "调整尺寸",
    resize_help: "按像素缩放输出图像，填 0 表示不限制该边。仅填写宽或高时按原图比例等比缩放；同时填写宽高时按精确尺寸输出。默认开启「仅缩小不放大」，避免小图被拉伸变糊。",
    resize_hint_both_zero: "填 0 保持原尺寸，只填一边则等比缩放",
    resize_hint_one_side: "按原图比例缩放，另一边自动计算",
    resize_hint_exact: "按指定宽高输出，比例不同时会拉伸",
    advanced_title: "高级",
    strip_title: "移除元数据",
    strip_help: "移除图片中的非必要附加数据块（EXIF、文本注释、时间戳等）以减小体积。「安全」和「全部」都保留 ICC、sRGB 等色彩配置与照片方向，广色域图片不会因此变色；「全部」会去掉更多不影响显示的附加信息。",
    interlace_title: "PNG 隔行扫描",
    interlace_help: "仅对 PNG 输出生效。开启 Adam7 隔行扫描后，图片在慢速网络下可分 7 轮由粗到细渐进渲染，但通常会增加 25%–50% 的文件体积。保持「关闭」可移除隔行扫描以减小体积（推荐）。",
    zopfli_title: "Zopfli 深度压缩",
    zopfli_slow_badge: "耗时较长",
    zopfli_help: "仅对 PNG 输出生效。使用 Zopfli 算法对 DEFLATE 数据流进行穷举式无损压缩，通常可比常规高等级再缩减约 3%–5% 体积，但处理耗时显著增加。",
    alpha_title: "优化透明像素",
    alpha_help: "仅对含透明通道的 PNG 生效。重写完全透明像素（Alpha = 0）中不可见的隐藏 RGB 值以提升 DEFLATE 压缩率，视觉外观完全一致。若用于游戏贴图等需读取透明区域原始 RGB 数据的场景，请保持关闭。",
    mtime_title: "保留修改时间",
    mtime_help: "将输出文件的最后修改时间（mtime）保持与原文件一致，便于在文件管理器或图库中按原始时间排序。",
    keep_bigger_title: "结果未变小时保留原图",
    keep_bigger_help: "对不缩放、不转换格式的优化生效，包括显式选择同格式后的重新编码。若结果未能小于原文件，覆盖模式下保持原文件不动，另存模式下原样复制。若需移除元数据，将优先完成清理，即使文件变大。",
    threads_title: "并行线程",
    threads_help: "设置批处理与 PNG 多线程压缩使用的 CPU 工作线程数。「自动」将调用全部逻辑核心以获得最快速度；若希望后台处理时降低系统占用，可调低线程数。",
    status_copied: "该格式不重新编码，已原样复制",
    status_untouched: "该格式不重新编码，原文件未改动",
    status_not_smaller_untouched: "已是最优体积，原文件未修改",
    status_not_smaller_copied: "已是最优体积，已原样另存",
    quality_title: "编码画质",
    quality_help: "导出为 JPEG、WebP 或 AVIF 时的有损编码质量（1–100）。数值越低体积越小，但画面细节损失越明显。不同编码器的质量刻度不同，各格式会独立保存各自的参数。",
    quality_lossy_badge: "有损",
    quality_small: "体积更小",
    quality_sharp: "画质更高",
    shrink_only_title: "仅缩小不放大",
    shrink_only_help: "仅填写宽或高时，小图保留原尺寸。同时填写宽高时，若任一边需要放大，该图片将处理失败。",
    replace_existing_title: "覆盖已有的输出文件",
    replace_existing_help: "输出路径下若已存在其他同名文件，开启后将直接覆盖；关闭时自动跳过并提示冲突，防止误覆盖已有文件。",
};

const EN: UiStrings = UiStrings {
    preset_name_placeholder: "Preset name",
    default_new_preset_name: "New preset",
    no_supported_images: "No supported images found",
    already_in_list: "These images are already in the list",
    permission_denied_import: "Permission denied while reading the selected files or folders",
    partial_permission_denied_import: "Some files or folders could not be read due to permissions and were skipped",
    clipboard_empty: "No image or valid file path found in clipboard",
    clipboard_image_too_large: "Could not read clipboard image (it may exceed the 48 MB limit)",
    select_output_dir_first: "Choose an output folder first",
    invalid_dimension_reverted: "Invalid dimension input; restored previous valid value",
    settings_writer_closed: "Settings writer closed",
    stopping_banner: "Stopping… Waiting for in-progress images to finish",
    worker_interrupted: "Task interrupted. Please retry.",
    stop: "Stop",
    recompress: "Reprocess",
    start_compress: "Compress",
    empty_summary: "Drop images to begin · Processed locally",
    size_unchanged: "Unchanged",
    settings_tooltip: "Settings",
    settings_title: "Settings",
    settings_compression_output: "Compression and output",
    settings_general: "General",
    presets_title: "Presets",
    threads_desc: "Auto uses all cores",
    replace_existing_desc: "When off, files with the same name are skipped",
    shrink_only_desc: "Keep smaller images at their size. Exact dimensions that require enlargement will fail.",
    keep_bigger_desc: "Results that are not smaller are discarded",
    mtime_desc: "Output files keep the source modified date",
    alpha_desc: "Rewrites hidden color under full transparency",
    zopfli_desc: "3–5% smaller PNGs, much slower",
    interlace_desc: "Loads progressively, but 25–50% larger",
    strip_desc: "Color profiles and orientation are always kept",
    output_format_desc: "Keep each format, or convert all",
    preset_actions: "Preset actions",
    active_preset_label: "Active preset",
    section_compression: "Compression",
    section_size: "Size",
    section_output: "Output",
    new_preset_action: "New preset…",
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
    add_folder: "Add Folder",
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
    mode_customized_badge: "Modified",
    mode_reset_tooltip: "Reset preset to defaults",
    save_summary_prefix: "Output to",
    change_save_settings: "Settings",
    edit_preset_tooltip: "Rename…",
    reset_preset_action: "Restore defaults",
    delete_preset_action: "Delete preset…",
    delete_preset_confirm_body: "Its settings are removed too. This can't be undone.",
    delete_preset_confirm_accept: "Delete",
    autosave_hint: "Changes save to this preset automatically",
    compression_level_title: "PNG optimization level",
    compression_level_subtitle: "Lossless",
    compression_level_help: "PNG output only (oxipng levels 1–6). Higher levels evaluate more scanline filters and lossless DEFLATE trials for smaller files at the cost of speed, with zero pixel quality loss. Levels 2–4 are recommended for daily use.",
    png_only_badge: "PNG only",
    level_fast: "Faster",
    level_smallest: "Smaller",
    save_into_title: "Save to",
    save_into_help: "Choose where processed files are written. Selecting \"Source Folder\" without a subfolder, filename suffix, or format conversion will overwrite original files in place.",
    saves_new_file: "Saves a new file, keeps originals",
    saves_custom_may_overwrite: "Saves to selected folder; replaces originals if same as source folder",
    overwrites_original: "Overwrites original files",
    overwrites_same_format: "Overwrites same-format originals",
    overwrite_confirm_title: "Replace originals?",
    overwrite_confirm_body: "These settings may replace source files. This cannot be undone. Each batch requires confirmation.",
    overwrite_confirm_accept: "Replace",
    cancel: "Cancel",
    overwrite_cancelled_notice: "Replacement cancelled; safe suffix restored",
    save_original_mode: "Source folder",
    save_custom_mode: "Custom folder",
    browse_dir: "Choose…",
    add_subfolder: "Save in subfolder",
    subfolder_help: "Automatically creates a subfolder inside the output directory to keep processed files separate from your originals.",
    add_suffix: "Add filename suffix",
    suffix_help: "Appends a suffix to the filename stem (e.g. photo-min.png) so files saved in the source folder do not overwrite originals.",
    field_directory: "Output folder",
    field_subfolder: "Subfolder name",
    field_suffix: "Filename suffix",
    field_width: "Width in pixels",
    field_height: "Height in pixels",
    invalid_dimension: "Enter a whole number from 0 to 999999",
    output_format_title: "Output format",
    output_format_help: "\"Keep Original\" preserves each file's format (lossless optimization for PNG; lossless metadata stripping for JPEG and WebP when enabled; AVIF is kept as-is). Choosing JPEG or WebP re-encodes at that format's quality even when the source is already that format. AVIF inputs cannot be decoded yet, so they are kept as-is unless resized. Converting to JPEG flattens transparency onto white. Converting to AVIF does not keep the ICC profile yet.",
    resize_title: "Resize",
    resize_help: "Scale output dimensions in pixels (0 leaves an edge unconstrained). Set only width or height to scale proportionally; set both for exact dimensions. \"Downscale Only\" is enabled by default to avoid upscaling smaller images.",
    resize_hint_both_zero: "0 keeps the original size, one side scales proportionally",
    resize_hint_one_side: "Scales proportionally, the other side follows",
    resize_hint_exact: "Exact size, stretches if the ratio differs",
    advanced_title: "Advanced",
    strip_title: "Strip metadata",
    strip_help: "Strips non-essential metadata (EXIF, comments, timestamps, and similar) to reduce file size. Both \"Safe\" and \"All\" keep color information (ICC, sRGB, and related chunks) and photo orientation, so wide-gamut images do not shift; \"All\" removes more metadata that does not affect display.",
    interlace_title: "PNG interlacing",
    interlace_help: "PNG output only. Enables 7-pass Adam7 interlacing for progressive rendering over slow connections, which typically increases file size by 25–50%. Leave \"Off\" to remove interlacing for smaller files (recommended).",
    zopfli_title: "Zopfli compression",
    zopfli_slow_badge: "Very Slow",
    zopfli_help: "PNG output only. Uses the exhaustive Zopfli DEFLATE encoder for roughly 3–5% extra lossless size reduction over standard compression, at the cost of much longer processing time.",
    alpha_title: "Optimize transparent pixels",
    alpha_help: "Transparent PNG output only. Alters hidden RGB values of fully transparent pixels (alpha = 0) to improve DEFLATE compressibility with identical visual appearance. Leave off for game textures or pipelines that read raw RGB channels from transparent areas.",
    mtime_title: "Keep modification time",
    mtime_help: "Preserves the source file's last-modified timestamp (mtime) on the output file so chronological sorting remains unchanged.",
    keep_bigger_title: "Keep original if not smaller",
    keep_bigger_help: "Applies when optimizing without resizing or changing format, including a same-format re-encode. If the result is not smaller, in-place files are left untouched and saved copies retain the original bytes. Requested metadata removal takes priority even if the file grows.",
    threads_title: "Worker threads",
    threads_help: "Number of CPU worker threads used for batch processing and parallel PNG optimization. \"Auto\" uses all logical cores for maximum speed; pick a lower count to reduce background CPU usage.",
    status_copied: "Not re-encoded · Copied as-is",
    status_untouched: "Not re-encoded · Original untouched",
    status_not_smaller_untouched: "Already optimal · Original untouched",
    status_not_smaller_copied: "Already optimal · Original copied as-is",
    quality_title: "Encoding quality",
    quality_help: "Lossy encoding quality (1–100) when exporting to JPEG, WebP, or AVIF. Lower values produce smaller files with more visible compression artifacts. Because quality scales vary across encoders, each format saves its own value.",
    quality_lossy_badge: "Lossy",
    quality_small: "Smaller file",
    quality_sharp: "Higher quality",
    shrink_only_title: "Downscale only",
    shrink_only_help: "With one dimension set, smaller images keep their size. With both set, processing fails for any image that needs enlargement on either axis.",
    replace_existing_title: "Replace existing output files",
    replace_existing_help: "Overwrite an existing file at the destination path (other than the source itself). When off, conflicting files are skipped with a warning to prevent accidental data loss.",
};

pub fn tr(locale: Locale) -> &'static UiStrings {
    match locale {
        Locale::ZhCn => &ZH_CN,
        Locale::En => &EN,
    }
}

pub fn save_settings_failed(locale: Locale, err: &impl std::fmt::Display) -> String {
    match locale {
        Locale::ZhCn => format!("设置保存失败: {err}"),
        Locale::En => format!("Could not save settings: {err}"),
    }
}

pub fn config_load_failed(locale: Locale, err: &str) -> String {
    if err == ghostie_core::FUTURE_CONFIG {
        return match locale {
            Locale::ZhCn => "配置来自更高版本的 Ghostie，本次设置更改不会保存。".into(),
            Locale::En => {
                "A newer version of Ghostie created these settings. Changes will not be saved."
                    .into()
            }
        };
    }
    match locale {
        Locale::ZhCn => format!("原有配置文件无法读取（{err}），已暂停自动保存以保护原配置"),
        Locale::En => {
            format!("Could not read existing configuration ({err}); auto-save is paused to protect the original file")
        }
    }
}

pub fn duplicate_preset_name(locale: Locale, name: &str) -> String {
    match locale {
        Locale::ZhCn => format!("预设名称「{name}」已存在，请换一个名称"),
        Locale::En => format!("A preset named \"{name}\" already exists; choose a different name"),
    }
}

/// Accurate summary of the active options when a built-in preset has been modified
/// (or for a custom preset), matching the actual output format and lossy/lossless mode.
pub fn active_options_desc(locale: Locale, options: &OptimizeOptions) -> String {
    let mut parts: Vec<String> = Vec::new();
    match options.output_format {
        OutputFormat::Original => {
            let zopfli = if options.zopfli { " + Zopfli" } else { "" };
            parts.push(match locale {
                Locale::ZhCn => format!(
                    "保持原格式 · PNG {} 级{zopfli}无损优化",
                    options.compression_level
                ),
                Locale::En => format!(
                    "Keep original format · Lossless PNG level {}{zopfli}",
                    options.compression_level
                ),
            });
        }
        OutputFormat::Png => {
            let zopfli = if options.zopfli { " + Zopfli" } else { "" };
            parts.push(match locale {
                Locale::ZhCn => format!(
                    "转为 PNG · {} 级{zopfli}无损优化",
                    options.compression_level
                ),
                Locale::En => format!(
                    "Convert to PNG · Lossless level {}{zopfli}",
                    options.compression_level
                ),
            });
        }
        OutputFormat::Jpeg => {
            parts.push(match locale {
                Locale::ZhCn => format!("导出为 JPEG · 画质 {}（有损）", options.jpeg_quality),
                Locale::En => format!("JPEG output · Quality {} (lossy)", options.jpeg_quality),
            });
        }
        OutputFormat::Webp => {
            parts.push(match locale {
                Locale::ZhCn => format!("导出为 WebP · 画质 {}（有损）", options.webp_quality),
                Locale::En => format!("WebP output · Quality {} (lossy)", options.webp_quality),
            });
        }
        OutputFormat::Avif => {
            parts.push(match locale {
                Locale::ZhCn => format!("导出为 AVIF · 画质 {}（有损）", options.avif_quality),
                Locale::En => format!("AVIF output · Quality {} (lossy)", options.avif_quality),
            });
        }
    }
    match (options.resize_width, options.resize_height) {
        (0, 0) => {}
        (w, 0) => parts.push(match locale {
            Locale::ZhCn => format!("宽上限 {w}px"),
            Locale::En => format!("max width {w}px"),
        }),
        (0, h) => parts.push(match locale {
            Locale::ZhCn => format!("高上限 {h}px"),
            Locale::En => format!("max height {h}px"),
        }),
        (w, h) => parts.push(match locale {
            Locale::ZhCn => format!("尺寸 {w}×{h}px"),
            Locale::En => format!("{w}×{h}px"),
        }),
    }
    if options.strip != ghostie_core::StripMode::None {
        parts.push(match locale {
            Locale::ZhCn => "移除元数据".into(),
            Locale::En => "strip metadata".into(),
        });
    }
    parts.join(" · ")
}

pub fn delete_preset_confirm_title(locale: Locale, name: &str) -> String {
    match locale {
        Locale::ZhCn => format!("删除“{name}”？"),
        Locale::En => format!("Delete “{name}”?"),
    }
}

pub fn clipboard_read_failed(locale: Locale, err: &impl std::fmt::Display) -> String {
    match locale {
        Locale::ZhCn => format!("读取剪贴板失败（{err}）"),
        Locale::En => format!("Failed to read clipboard ({err})"),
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
    let subfolder = options.effective_subfolder();
    let suffix = options.effective_suffix().unwrap_or_default();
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
            let overwrites = options.overwrites_originals();
            let text = match (subfolder, has_suffix, locale) {
                (None, false, Locale::ZhCn) => {
                    if options.output_format == OutputFormat::Original {
                        "直接覆盖原文件".into()
                    } else {
                        format!("{}{format_note}", tr(locale).overwrites_same_format)
                    }
                }
                (None, false, Locale::En) => {
                    if options.output_format == OutputFormat::Original {
                        "Overwrites original files".into()
                    } else {
                        format!("{}{format_note}", tr(locale).overwrites_same_format)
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
            let dir = options.custom_directory.as_str();
            let dir_short = if dir.trim().is_empty() {
                "…"
            } else {
                std::path::Path::new(dir)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or(dir)
            };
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

#[derive(Clone, Copy, Debug)]
pub struct BatchSummary {
    pub running: bool,
    pub succeeded: usize,
    pub failed: usize,
    pub cancelled: usize,
    pub total: usize,
    pub original: u64,
    pub produced: u64,
}

fn size_delta_text(locale: Locale, original: u64, produced: u64) -> String {
    match locale {
        Locale::ZhCn => {
            if original >= produced {
                format!("共节省 {}", format_bytes(original - produced))
            } else {
                format!("共增加 {}", format_bytes(produced - original))
            }
        }
        Locale::En => {
            if original >= produced {
                format!("Saved {}", format_bytes(original - produced))
            } else {
                format!("+{}", format_bytes(produced - original))
            }
        }
    }
}

pub fn summary_text(locale: Locale, s: BatchSummary) -> String {
    if s.failed == 0 && s.cancelled == 0 {
        let change = size_delta_text(locale, s.original, s.produced);
        return match locale {
            Locale::ZhCn => format!("已完成 {} / {} · {change}", s.succeeded, s.total),
            Locale::En => format!("{} / {} done · {change}", s.succeeded, s.total),
        };
    }

    let mut parts = Vec::new();
    match locale {
        Locale::ZhCn => {
            if s.succeeded > 0 {
                parts.push(format!("成功 {}", s.succeeded));
            }
            if s.failed > 0 {
                parts.push(format!("失败 {}", s.failed));
            }
            if s.cancelled > 0 {
                parts.push(format!("取消 {}", s.cancelled));
            }
        }
        Locale::En => {
            if s.succeeded > 0 {
                parts.push(format!("{} succeeded", s.succeeded));
            }
            if s.failed > 0 {
                parts.push(format!("{} failed", s.failed));
            }
            if s.cancelled > 0 {
                parts.push(format!("{} cancelled", s.cancelled));
            }
        }
    }

    let sep = match locale {
        Locale::ZhCn => "，",
        Locale::En => ", ",
    };
    let counts = parts.join(sep);
    let prefix = if !s.running && s.cancelled > 0 {
        match locale {
            Locale::ZhCn => format!("已停止 · {counts}"),
            Locale::En => format!("Stopped · {counts}"),
        }
    } else if s.running {
        let done = s.succeeded + s.failed + s.cancelled;
        format!("{done} / {} · {counts}", s.total)
    } else {
        counts
    };

    if s.succeeded > 0 {
        let change = size_delta_text(locale, s.original, s.produced);
        format!("{prefix} · {change}")
    } else {
        prefix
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
