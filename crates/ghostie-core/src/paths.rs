//! Output paths, suffix / subfolder rules, and recursive image discovery.

use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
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
    let cleaned: String = name
        .trim()
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '\0' => '_',
            _ => c,
        })
        .collect();
    let cleaned = cleaned.trim_matches(|c: char| c.is_whitespace() || c == '.');
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        return None;
    }
    let mut components = Path::new(cleaned).components();
    match (components.next(), components.next()) {
        (Some(std::path::Component::Normal(_)), None) => Some(cleaned.to_owned()),
        _ => None,
    }
}

pub fn safe_suffix(suffix: &str) -> String {
    suffix
        .trim()
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '\0' => '_',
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
            if options.custom_directory.trim().is_empty() {
                return Err(crate::Error::MissingOutputDir);
            }
            PathBuf::from(&options.custom_directory)
        }
    };
    let parent = if options.add_subfolder {
        match options.effective_subfolder() {
            Some(name) => parent.join(name),
            None if !options.subfolder_name.trim().is_empty() => {
                return Err(crate::Error::InvalidSubfolder);
            }
            None => parent,
        }
    } else {
        parent
    };

    let mut file_name = match input.file_stem().filter(|s| !s.is_empty()) {
        Some(stem) => stem.to_os_string(),
        None => OsString::from("image"),
    };
    if let Some(suffix) = options.effective_suffix() {
        file_name.push(&suffix);
    }

    let same_format = ImageFormat::from_path(input) == Some(concrete);
    let ext = if same_format {
        input
            .extension()
            .and_then(|e| e.to_str())
            .filter(|e| !e.is_empty())
            .unwrap_or_else(|| concrete.extension())
    } else {
        concrete.extension()
    };

    file_name.push(".");
    file_name.push(ext);
    Ok(parent.join(file_name))
}

/// Live examples shown next to the subfolder and suffix fields.
pub fn example_names(options: &OptimizeOptions) -> (String, String) {
    let ext = match options.output_format {
        OutputFormat::Original => "png",
        other => resolve_format(ImageFormat::Png, other).extension(),
    };
    let sub = match options.effective_subfolder() {
        Some(folder) => format!("/{folder}/example.{ext}"),
        None => format!("example.{ext}"),
    };
    let suffixed = match options.effective_suffix() {
        Some(suffix) => format!("example{suffix}.{ext}"),
        None => format!("example.{ext}"),
    };
    (sub, suffixed)
}

pub fn is_supported_image(path: &Path) -> bool {
    ImageFormat::from_path(path).is_some()
}

fn os_str_starts_with_dot(name: &OsStr) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        name.as_bytes().starts_with(b".")
    }
    #[cfg(not(unix))]
    {
        name.to_string_lossy().starts_with('.')
    }
}

fn os_str_contains_bytes(name: &OsStr, needle: &[u8]) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let bytes = name.as_bytes();
        !needle.is_empty() && bytes.windows(needle.len()).any(|w| w == needle)
    }
    #[cfg(not(unix))]
    {
        std::str::from_utf8(needle).is_ok_and(|s| name.to_string_lossy().contains(s))
    }
}

fn os_str_ends_with_suffix(stem: &OsStr, suffix: &str) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let bytes = stem.as_bytes();
        let suffix_bytes = suffix.as_bytes();
        bytes.len() > suffix_bytes.len() && bytes.ends_with(suffix_bytes)
    }
    #[cfg(not(unix))]
    {
        stem.to_str()
            .is_some_and(|st| st.len() > suffix.len() && st.ends_with(suffix))
    }
}

fn is_hidden_or_temp_file(path: &Path) -> bool {
    path.file_name().is_some_and(|name| {
        os_str_starts_with_dot(name) || os_str_contains_bytes(name, b".ghostie-tmp")
    })
}

fn canonical_parent_join(path: &Path) -> PathBuf {
    let Some(name) = path.file_name() else {
        return path.to_path_buf();
    };
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::canonicalize(parent)
        .map(|p| p.join(name))
        .unwrap_or_else(|_| path.to_path_buf())
}

/// Files and folders. Folders are scanned recursively without following nested symlinks.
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
    /// When scanning the custom output folder itself as a top-level drop, skip
    /// direct children whose stem ends with this output suffix.
    pub skip_suffix_in_dir: Option<(PathBuf, String)>,
}

/// Result of scanning dropped/picked paths for supported image files.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScanReport {
    pub files: Vec<PathBuf>,
    pub permission_denied: bool,
}

impl ScanFilter {
    pub fn from_options(options: &OptimizeOptions) -> Self {
        match options.save_mode {
            crate::SaveMode::Custom => {
                let skip_dir = (!options.custom_directory.trim().is_empty()).then(|| {
                    let base = PathBuf::from(&options.custom_directory);
                    let target = match options.effective_subfolder() {
                        Some(sub) => base.join(sub),
                        None => base,
                    };
                    fs::canonicalize(&target).unwrap_or(target)
                });
                let skip_suffix_in_dir = skip_dir.clone().zip(options.effective_suffix());
                Self {
                    skip_suffix: None,
                    skip_dir_name: None,
                    skip_dir,
                    skip_suffix_in_dir,
                }
            }
            crate::SaveMode::Original => Self {
                skip_suffix: options.effective_suffix(),
                skip_dir_name: options.effective_subfolder(),
                skip_dir: None,
                skip_suffix_in_dir: None,
            },
        }
    }

    fn skips_dir(&self, dir: &Path) -> bool {
        let Some(name) = dir.file_name() else {
            return false;
        };
        if os_str_starts_with_dot(name) {
            return true;
        }
        if self
            .skip_dir_name
            .as_deref()
            .is_some_and(|skip| name == OsStr::new(skip))
        {
            return true;
        }
        self.skip_dir
            .as_ref()
            .is_some_and(|skip| fs::canonicalize(dir).is_ok_and(|dir| &dir == skip))
    }

    fn skips_file(&self, file: &Path) -> bool {
        if let Some(suffix) = &self.skip_suffix {
            if file
                .file_stem()
                .is_some_and(|stem| os_str_ends_with_suffix(stem, suffix))
            {
                return true;
            }
        }
        if let Some((dir, suffix)) = &self.skip_suffix_in_dir {
            let parent_matches = file
                .parent()
                .and_then(|p| fs::canonicalize(p).ok())
                .is_some_and(|parent| &parent == dir);
            if parent_matches
                && file
                    .file_stem()
                    .is_some_and(|stem| os_str_ends_with_suffix(stem, suffix))
            {
                return true;
            }
        }
        false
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
    let sym_meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(err) => {
            if err.kind() == std::io::ErrorKind::PermissionDenied {
                report.permission_denied = true;
            }
            return;
        }
    };
    let is_symlink = sym_meta.file_type().is_symlink();
    // Recursive folder scans never follow symlinks (PRD IMP-02): prevents
    // symlink cycles, escaping the scanned folder, and bypassing filters.
    if !top_level && is_symlink {
        return;
    }
    let meta = if is_symlink {
        match fs::metadata(path) {
            Ok(meta) => meta,
            Err(err) => {
                if err.kind() == std::io::ErrorKind::PermissionDenied {
                    report.permission_denied = true;
                }
                return;
            }
        }
    } else {
        sym_meta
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
    if is_hidden_or_temp_file(path) {
        return;
    }
    if !top_level && filter.skips_file(path) {
        return;
    }
    let key = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if is_symlink && is_hidden_or_temp_file(&key) {
        return;
    }
    if seen.insert(key.clone()) {
        let entry = if is_symlink {
            canonical_parent_join(path)
        } else {
            key
        };
        report.files.push(entry);
    }
}

/// Where a pasted clipboard image is saved: the custom output folder when
/// one is set, otherwise Pictures/Compressed. Never the system temp folder,
/// where results would be hard to find and may be cleaned up.
pub fn paste_directory(options: &OptimizeOptions) -> PathBuf {
    if options.save_mode == crate::SaveMode::Custom && !options.custom_directory.trim().is_empty() {
        PathBuf::from(&options.custom_directory)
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
        options.add_subfolder = true;
        options.subfolder_name = "web".into();
        options.add_suffix = true;
        options.suffix = "-min".into();
        options.output_format = OutputFormat::Webp;
        let (sub, suffix) = example_names(&options);
        assert_eq!(sub, "/web/example.webp");
        assert_eq!(suffix, "example-min.webp");

        options.add_subfolder = false;
        options.add_suffix = false;
        let (sub_off, suffix_off) = example_names(&options);
        assert_eq!(sub_off, "example.webp");
        assert_eq!(suffix_off, "example.webp");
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

    #[test]
    fn custom_save_mode_scan_filter_imports_unrelated_web_and_suffix_files_and_skips_output_subfolder(
    ) {
        let dir =
            std::env::temp_dir().join(format!("ghostie-scan-custom-web-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);

        // Case 1: Built-in Web preset (SaveMode::Custom, subfolder "web", suffix "-min")
        // must NOT skip unrelated `web/` folders or `*-min.png` files in a dropped source tree.
        let site = dir.join("site");
        fs::create_dir_all(site.join("web")).unwrap();
        fs::write(site.join("web").join("hero.png"), b"png").unwrap();
        fs::write(site.join("logo-min.png"), b"png").unwrap();

        let web_filter = ScanFilter::from_options(&OptimizeOptions::web());
        let found = collect_image_files_filtered(std::slice::from_ref(&site), &web_filter, None);
        let mut names: Vec<_> = found
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(
            names,
            vec!["hero.png".to_string(), "logo-min.png".to_string()]
        );

        // Case 2: SaveMode::Custom with subfolder skips ONLY `custom_directory/subfolder`,
        // not the entire `custom_directory` when scanning its parent.
        let root = dir.join("root");
        let photos = root.join("photos");
        let export = photos.join("export");
        fs::create_dir_all(&export).unwrap();
        fs::write(photos.join("raw.png"), b"png").unwrap();
        fs::write(export.join("done.png"), b"png").unwrap();

        let mut custom_opts = opts();
        custom_opts.save_mode = SaveMode::Custom;
        custom_opts.custom_directory = photos.to_string_lossy().into_owned();
        custom_opts.add_subfolder = true;
        custom_opts.subfolder_name = "export".into();
        let custom_filter = ScanFilter::from_options(&custom_opts);
        let found_root =
            collect_image_files_filtered(std::slice::from_ref(&root), &custom_filter, None);
        let root_names: Vec<_> = found_root
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(root_names, vec!["raw.png".to_string()]);

        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn recursive_scan_skips_nested_file_and_dir_symlinks_and_explicit_file_symlink_stays_local() {
        use std::os::unix::fs::symlink;

        let dir =
            std::env::temp_dir().join(format!("ghostie-scan-nested-sym-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let external = dir.join("external");
        let ext_sub = external.join("ext-dir");
        let proj = dir.join("proj");
        fs::create_dir_all(&ext_sub).unwrap();
        fs::create_dir_all(&proj).unwrap();

        let ext_file = external.join("master.png");
        let ext_hidden = external.join(".secret.png");
        let ext_min = external.join("photo-min.png");
        fs::write(&ext_file, b"png").unwrap();
        fs::write(&ext_hidden, b"png").unwrap();
        fs::write(&ext_min, b"png").unwrap();
        fs::write(ext_sub.join("outside.png"), b"png").unwrap();
        fs::write(proj.join("local.png"), b"png").unwrap();

        // Nested symlinks inside `proj`: file symlink, hidden-target symlink, suffix-target symlink, dir symlink.
        let file_link = proj.join("icon.png");
        let hidden_link = proj.join("alias-hidden.png");
        let min_link = proj.join("alias-min.png");
        let dir_link = proj.join("linked-sub");
        symlink(&ext_file, &file_link).unwrap();
        symlink(&ext_hidden, &hidden_link).unwrap();
        symlink(&ext_min, &min_link).unwrap();
        symlink(&ext_sub, &dir_link).unwrap();

        let filter = ScanFilter::from_options(&opts());
        let found = collect_image_files_filtered(std::slice::from_ref(&proj), &filter, None);
        let names: Vec<_> = found
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            vec!["local.png".to_string()],
            "nested file and directory symlinks must be skipped during recursive folder scan"
        );

        // Explicitly passed file symlink must NOT resolve to external target path (prevents target overwrite/escape).
        let explicit =
            collect_image_files_filtered(std::slice::from_ref(&file_link), &filter, None);
        assert_eq!(explicit.len(), 1);
        assert_eq!(explicit[0].file_name().unwrap(), "icon.png");
        assert_ne!(
            explicit[0],
            fs::canonicalize(&ext_file).unwrap(),
            "explicit file symlink must keep its link path rather than resolving to external target"
        );

        // Explicitly passed symlink pointing to a hidden file must not bypass hidden-file filter.
        let explicit_hidden =
            collect_image_files_filtered(std::slice::from_ref(&hidden_link), &filter, None);
        assert!(
            explicit_hidden.is_empty(),
            "explicit symlink to hidden target must be skipped: {explicit_hidden:?}"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn colons_are_sanitized_in_subfolder_and_suffix() {
        for raw in ["D:escape", "C:"] {
            let cleaned = safe_subfolder(raw).expect("non-empty sanitized subfolder");
            assert!(
                !cleaned.contains(':'),
                "safe_subfolder({raw:?}) still contains colon: {cleaned:?}"
            );
        }
        for raw in [":escape", ":min"] {
            let cleaned = safe_suffix(raw);
            assert!(
                !cleaned.contains(':'),
                "safe_suffix({raw:?}) still contains colon: {cleaned:?}"
            );
        }

        let mut options = opts();
        options.save_mode = SaveMode::Custom;
        options.custom_directory = "/out".into();
        options.add_subfolder = true;
        options.subfolder_name = "D:escape".into();
        options.add_suffix = true;
        options.suffix = ":min".into();
        let dest = output_path(Path::new("/in/d.png"), &options, ImageFormat::Png).unwrap();
        assert!(dest.starts_with("/out"), "escaped parent: {dest:?}");
        assert!(
            !dest.to_string_lossy().contains(':'),
            "colon survived in output_path: {dest:?}"
        );
    }

    #[test]
    fn empty_or_invalid_subfolder_example_matches_output_path() {
        for raw in ["", "   ", ".", "..", "..."] {
            let mut options = opts();
            options.add_subfolder = true;
            options.subfolder_name = raw.into();
            let (sub, _) = example_names(&options);
            assert_eq!(
                sub, "example.png",
                "subfolder_name={raw:?} should not fabricate a fake subfolder"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_unix_filenames_keep_distinct_stems_and_respect_filters() {
        use std::ffi::OsString;
        use std::os::unix::ffi::{OsStrExt, OsStringExt};

        let dir = std::env::temp_dir().join(format!("ghostie-non-utf8-{}", std::process::id()));
        let a = dir.join(OsString::from_vec(b"a_\xff.png".to_vec()));
        let b = dir.join(OsString::from_vec(b"b_\xff.png".to_vec()));
        let hidden = dir.join(OsString::from_vec(b".hidden_\xff.png".to_vec()));
        let tmp = dir.join(OsString::from_vec(b"x.ghostie-tmp-\xff.png".to_vec()));
        let prev = dir.join(OsString::from_vec(b"a_\xff-min.png".to_vec()));
        let hidden_dir = dir.join(OsString::from_vec(b".cache_\xff".to_vec()));

        // output_path preserves raw stem bytes so non-UTF-8 files stay distinct (works on all Unix, incl. macOS APFS).
        let out_a = output_path(&a, &opts(), ImageFormat::Png).unwrap();
        let out_b = output_path(&b, &opts(), ImageFormat::Png).unwrap();
        assert_ne!(out_a, out_b);
        assert_eq!(out_a.file_name().unwrap().as_bytes(), b"a_\xff-min.png");
        assert_eq!(out_b.file_name().unwrap().as_bytes(), b"b_\xff-min.png");

        // ScanFilter and hidden/temp predicates handle non-UTF-8 names without falling back to empty/false.
        let filter = ScanFilter::from_options(&opts());
        assert!(filter.skips_dir(&hidden_dir));
        assert!(filter.skips_file(&prev));
        assert!(!filter.skips_file(&a));
        assert!(is_hidden_or_temp_file(&hidden));
        assert!(is_hidden_or_temp_file(&tmp));
        assert!(!is_hidden_or_temp_file(&a));

        // On filesystems that allow non-UTF-8 directory entries (e.g. Linux ext4/tmpfs),
        // also exercise the full on-disk folder scan end-to-end.
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        if fs::write(&a, b"png").is_ok() {
            fs::create_dir_all(&hidden_dir).unwrap();
            fs::write(&b, b"png").unwrap();
            fs::write(&hidden, b"png").unwrap();
            fs::write(&tmp, b"png").unwrap();
            fs::write(&prev, b"png").unwrap();
            fs::write(hidden_dir.join("inside.png"), b"png").unwrap();

            let found = collect_image_files_filtered(std::slice::from_ref(&dir), &filter, None);
            let found_names: Vec<Vec<u8>> = found
                .iter()
                .map(|p| p.file_name().unwrap().as_bytes().to_vec())
                .collect();
            assert_eq!(
                found_names,
                vec![b"a_\xff.png".to_vec(), b"b_\xff.png".to_vec()]
            );
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
