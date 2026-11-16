//! Output paths, suffix / subfolder rules, and recursive image discovery.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::{ImageFormat, OptimizeOptions, OutputFormat, ResizeMode};

/// Pixel size after applying the resize boxes.
///
/// `0` keeps that side. One side of `0` keeps the aspect ratio. Both sides
/// set means those exact pixel dimensions.
pub fn target_size(width: u32, height: u32, target_w: u32, target_h: u32) -> (u32, u32) {
    ResizeMode::from_dimensions(target_w, target_h).target_size(width, height)
}

pub fn safe_subfolder(name: &str) -> Option<String> {
    let name = name.trim();
    if name.is_empty() || name == "." || name == ".." {
        return None;
    }
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | '\0' => '_',
            _ => c,
        })
        .collect();
    let cleaned = cleaned.trim().trim_matches('.').trim().to_string();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

pub fn safe_suffix(suffix: &str) -> String {
    suffix
        .trim()
        .chars()
        .map(|c| match c {
            '/' | '\\' | '\0' => '_',
            _ => c,
        })
        .collect()
}

pub fn resolve_format(input: ImageFormat, output: OutputFormat) -> ImageFormat {
    match output {
        OutputFormat::Original => input,
        OutputFormat::Png => ImageFormat::Png,
        OutputFormat::Webp => ImageFormat::Webp,
        OutputFormat::Avif => ImageFormat::Avif,
        OutputFormat::Jpeg => ImageFormat::Jpeg,
    }
}

/// Destination path for one input. `concrete` is the format that will be written.
pub fn output_path(
    input: &Path,
    options: &OptimizeOptions,
    concrete: ImageFormat,
) -> Result<PathBuf, crate::Error> {
    let parent = match options.save_mode {
        crate::SaveMode::Original => input
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf(),
        crate::SaveMode::Custom => {
            let directory = options.custom_directory.trim();
            if directory.is_empty() {
                return Err(crate::Error::MissingOutputDir);
            }
            PathBuf::from(directory)
        }
    };
    let parent = match options.effective_subfolder() {
        Some(name) => parent.join(name),
        None => parent,
    };

    let stem = input
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("image");
    let stem = match options.effective_suffix() {
        Some(suffix) => format!("{stem}{suffix}"),
        None => stem.to_string(),
    };

    let same_format = ImageFormat::from_path(input) == Some(concrete);
    let ext = if same_format {
        input
            .extension()
            .and_then(|e| e.to_str())
            .filter(|e| !e.is_empty())
            .unwrap_or_else(|| concrete.extension())
            .to_string()
    } else {
        concrete.extension().to_string()
    };

    Ok(parent.join(format!("{stem}.{ext}")))
}

/// Live examples shown next to the subfolder and suffix fields.
pub fn example_names(options: &OptimizeOptions) -> (String, String) {
    let ext = match options.output_format {
        OutputFormat::Original => "png",
        other => resolve_format(ImageFormat::Png, other).extension(),
    };
    let folder = safe_subfolder(&options.subfolder_name).unwrap_or_else(|| "subfolder".into());
    let sub = format!("/{folder}/example.{ext}");
    let suffix = safe_suffix(&options.suffix);
    let suffixed = format!("example{suffix}.{ext}");
    (sub, suffixed)
}

pub fn is_supported_image(path: &Path) -> bool {
    ImageFormat::from_path(path).is_some()
}

/// Files and folders. Folders are scanned recursively, following symlinks with cycle detection.
/// Which files a folder scan leaves out, so dropping a folder that was already
/// compressed does not feed Ghostie's own results back in (`a-min-min.png`).
///
/// The rules apply only to what a scan discovers inside folders. A file the
/// user dropped or picked by name is always imported.
#[derive(Debug, Clone, Default)]
pub struct ScanFilter {
    /// Skip files whose stem ends with this suffix (the current output suffix).
    pub skip_suffix: Option<String>,
    /// Skip folders with this name (the current output subfolder).
    pub skip_dir_name: Option<String>,
    /// Skip this folder (the current custom output folder).
    pub skip_dir: Option<PathBuf>,
}

/// Result of scanning dropped/picked paths for supported image files.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScanReport {
    pub files: Vec<PathBuf>,
    pub permission_denied: bool,
}

impl ScanFilter {
    pub fn from_options(options: &OptimizeOptions) -> Self {
        let skip_dir = (options.save_mode == crate::SaveMode::Custom)
            .then(|| options.custom_directory.trim())
            .filter(|dir| !dir.is_empty())
            .map(|dir| fs::canonicalize(dir).unwrap_or_else(|_| PathBuf::from(dir)));
        Self {
            skip_suffix: options.effective_suffix(),
            skip_dir_name: options.effective_subfolder(),
            skip_dir,
        }
    }

    fn skips_dir(&self, dir: &Path) -> bool {
        let name = dir.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        if name.starts_with('.') {
            return true;
        }
        if self.skip_dir_name.as_deref() == Some(name) {
            return true;
        }
        self.skip_dir
            .as_ref()
            .is_some_and(|skip| fs::canonicalize(dir).is_ok_and(|dir| &dir == skip))
    }

    fn skips_file(&self, file: &Path) -> bool {
        let Some(suffix) = &self.skip_suffix else {
            return false;
        };
        file.file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(|stem| stem.len() > suffix.len() && stem.ends_with(suffix.as_str()))
    }
}

/// Scan files and folders with the default filter (hidden folders skipped).
pub fn collect_image_files(paths: &[PathBuf]) -> Vec<PathBuf> {
    collect_image_files_filtered(paths, &ScanFilter::default(), None)
}

/// Scan files and folders. `cancel` stops a long scan early.
pub fn collect_image_files_filtered(
    paths: &[PathBuf],
    filter: &ScanFilter,
    cancel: Option<&std::sync::atomic::AtomicBool>,
) -> Vec<PathBuf> {
    collect_image_files_report(paths, filter, cancel).files
}

/// Scan files and folders, recording whether any directory/file was unreadable due to permissions.
pub fn collect_image_files_report(
    paths: &[PathBuf],
    filter: &ScanFilter,
    cancel: Option<&std::sync::atomic::AtomicBool>,
) -> ScanReport {
    let mut report = ScanReport::default();
    let mut seen = HashSet::new();
    let mut visited_dirs = HashSet::new();
    for path in paths {
        collect_one(
            path,
            filter,
            true,
            cancel,
            &mut report,
            &mut seen,
            &mut visited_dirs,
        );
    }
    report.files.sort();
    report
}

fn collect_one(
    path: &Path,
    filter: &ScanFilter,
    top_level: bool,
    cancel: Option<&std::sync::atomic::AtomicBool>,
    report: &mut ScanReport,
    seen: &mut HashSet<PathBuf>,
    visited_dirs: &mut HashSet<PathBuf>,
) {
    if cancel.is_some_and(|c| c.load(std::sync::atomic::Ordering::Relaxed)) {
        return;
    }
    let meta = match fs::metadata(path) {
        Ok(meta) => meta,
        Err(err) => {
            if err.kind() == std::io::ErrorKind::PermissionDenied {
                report.permission_denied = true;
            }
            return;
        }
    };
    if meta.is_dir() {
        if !top_level && filter.skips_dir(path) {
            return;
        }
        let dir_key = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if !visited_dirs.insert(dir_key) {
            return;
        }
        let rd = match fs::read_dir(path) {
            Ok(rd) => rd,
            Err(err) => {
                if err.kind() == std::io::ErrorKind::PermissionDenied {
                    report.permission_denied = true;
                }
                return;
            }
        };
        let mut children: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        children.sort();
        for child in children {
            collect_one(&child, filter, false, cancel, report, seen, visited_dirs);
        }
        return;
    }
    if !meta.is_file() || !is_supported_image(path) {
        return;
    }
    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
        if name.starts_with('.') || name.contains(".ghostie-tmp") {
            return;
        }
    }
    if !top_level && filter.skips_file(path) {
        return;
    }
    let key = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if seen.insert(key.clone()) {
        report.files.push(key);
    }
}

/// Where a pasted clipboard image is saved: the custom output folder when
/// one is set, otherwise Pictures/Compressed. Never the system temp folder,
/// where results would be hard to find and may be cleaned up.
pub fn paste_directory(options: &OptimizeOptions) -> PathBuf {
    let custom = options.custom_directory.trim();
    if options.save_mode == crate::SaveMode::Custom && !custom.is_empty() {
        PathBuf::from(custom)
    } else {
        PathBuf::from(crate::default_custom_directory())
    }
}

/// `paste-YYYYMMDD-HHMMSS-<n>.png` (UTC), unique per call within a process.
pub fn paste_file_name(unix_millis: u128, unique: u64) -> String {
    let secs = (unix_millis / 1000) as i64;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "paste-{y:04}{m:02}{d:02}-{:02}{:02}{:02}-{unique}.png",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// Days since 1970-01-01 to a proleptic Gregorian date (Howard Hinnant).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub fn format_bytes(bytes: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    const KB: f64 = 1024.0;
    let n = bytes as f64;
    if bytes >= 1024 * 1024 {
        format!("{:.2} MB", n / MB)
    } else if bytes >= 1024 {
        let kb = n / KB;
        if kb >= 10.0 {
            format!("{} KB", kb.round() as u64)
        } else {
            format!("{kb:.1} KB")
        }
    } else {
        format!("{bytes} B")
    }
}

/// Negative means the file got smaller (`-64.5%`), matching the mockup.
pub fn format_saved_percent(original: u64, new_size: u64) -> String {
    if original == 0 || original == new_size {
        return "0%".into();
    }
    let pct = (original as f64 - new_size as f64) / original as f64 * 100.0;
    if pct > 0.0 {
        format!("-{pct:.1}%")
    } else {
        format!("+{:.1}%", -pct)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{OutputFormat, SaveMode};

    fn opts() -> OptimizeOptions {
        OptimizeOptions::default()
    }

    #[test]
    fn resize_rules() {
        assert_eq!(target_size(4000, 2000, 1920, 0), (1920, 960));
        assert_eq!(target_size(4000, 2000, 0, 500), (1000, 500));
        assert_eq!(target_size(4000, 2000, 0, 0), (4000, 2000));
        assert_eq!(target_size(100, 50, 40, 40), (40, 40));
    }

    #[test]
    fn suffix_and_subfolder_join_under_custom_dir() {
        let mut options = opts();
        options.save_mode = SaveMode::Custom;
        options.custom_directory = "/out".into();
        options.add_subfolder = true;
        options.subfolder_name = "web".into();
        options.add_suffix = true;
        options.suffix = "-min".into();
        options.output_format = OutputFormat::Webp;
        let path = output_path(Path::new("/in/hero.png"), &options, ImageFormat::Webp).unwrap();
        assert_eq!(path, PathBuf::from("/out/web/hero-min.webp"));
    }

    #[test]
    fn default_options_append_min_suffix_next_to_source() {
        let path = output_path(Path::new("/pics/a.png"), &opts(), ImageFormat::Png).unwrap();
        assert_eq!(path, PathBuf::from("/pics/a-min.png"));
    }

    #[test]
    fn original_directory_without_suffix_keeps_the_source_path() {
        let mut options = opts();
        options.add_suffix = false;
        let path = output_path(Path::new("/pics/a.png"), &options, ImageFormat::Png).unwrap();
        assert_eq!(path, PathBuf::from("/pics/a.png"));
    }

    #[test]
    fn subfolder_cannot_escape_the_output_directory() {
        let mut options = opts();
        options.add_subfolder = true;
        options.subfolder_name = "../secret".into();
        options.add_suffix = true;
        options.suffix = "-min".into();
        let path = output_path(Path::new("/pics/a.png"), &options, ImageFormat::Png).unwrap();
        assert_eq!(path, PathBuf::from("/pics/_secret/a-min.png"));
    }

    #[test]
    fn unchecked_suffix_does_not_rename() {
        let mut options = opts();
        options.add_suffix = false;
        options.suffix = "-min".into();
        let path = output_path(Path::new("/pics/a.png"), &options, ImageFormat::Png).unwrap();
        assert_eq!(path, PathBuf::from("/pics/a.png"));
    }

    #[test]
    fn example_names_follow_the_fields() {
        let mut options = opts();
        options.subfolder_name = "web".into();
        options.suffix = "-min".into();
        options.output_format = OutputFormat::Webp;
        let (sub, suffix) = example_names(&options);
        assert_eq!(sub, "/web/example.webp");
        assert_eq!(suffix, "example-min.webp");
    }

    #[test]
    fn collect_scans_folders_and_skips_other_files() {
        let dir = std::env::temp_dir().join(format!("ghostie-scan-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("nested")).unwrap();
        fs::write(dir.join("a.png"), b"png").unwrap();
        fs::write(dir.join("notes.txt"), b"nope").unwrap();
        fs::write(dir.join("nested").join("b.JPEG"), b"jpg").unwrap();
        fs::write(dir.join(".hidden.png"), b"nope").unwrap();
        let found = collect_image_files(std::slice::from_ref(&dir));
        let names: Vec<_> = found
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["a.png".to_string(), "b.JPEG".to_string()]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn folder_scan_skips_previous_outputs_and_hidden_folders() {
        let dir = std::env::temp_dir().join(format!("ghostie-scan-filter-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("web")).unwrap();
        fs::create_dir_all(dir.join(".cache")).unwrap();
        fs::write(dir.join("a.png"), b"png").unwrap();
        fs::write(dir.join("a-min.png"), b"png").unwrap();
        fs::write(dir.join("web").join("b.png"), b"png").unwrap();
        fs::write(dir.join(".cache").join("c.png"), b"png").unwrap();
        let mut options = opts();
        options.add_subfolder = true;
        options.subfolder_name = "web".into();
        let filter = ScanFilter::from_options(&options);
        let found = collect_image_files_filtered(std::slice::from_ref(&dir), &filter, None);
        let names: Vec<_> = found
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["a.png".to_string()]);
        // A file named explicitly is always imported.
        let explicit = collect_image_files_filtered(&[dir.join("a-min.png")], &filter, None);
        assert_eq!(explicit.len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn collect_follows_symlink_folders_and_breaks_cycles() {
        use std::os::unix::fs::symlink;

        let dir = std::env::temp_dir().join(format!("ghostie-scan-sym-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let target = dir.join("real");
        let deep = target.join("level1").join("level2");
        fs::create_dir_all(&deep).unwrap();
        fs::write(deep.join("deep.png"), b"png").unwrap();

        let link_root = dir.join("linked-root");
        symlink(&target, &link_root).unwrap();
        symlink(&target, deep.join("cycle")).unwrap();
        symlink(dir.join("missing"), target.join("broken")).unwrap();

        let found = collect_image_files(std::slice::from_ref(&link_root));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].file_name().unwrap(), "deep.png");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn paste_names_carry_a_utc_timestamp() {
        // 2026-10-31 05:45:07 UTC
        assert_eq!(
            paste_file_name(1_793_425_507_000, 3),
            "paste-20261031-054507-3.png"
        );
    }

    #[test]
    fn saved_percent_matches_the_mockup_sign() {
        assert_eq!(format_saved_percent(1000, 355), "-64.5%");
        assert_eq!(format_saved_percent(1000, 1000), "0%");
        assert_eq!(format_saved_percent(100, 110), "+10.0%");
        assert_eq!(format_bytes(1024 * 1024 * 5), "5.00 MB");
    }
}
