//! Output paths, suffix / subfolder rules, and recursive image discovery.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::{ImageFormat, OptimizeOptions, OutputFormat};

/// Pixel size after applying the resize boxes.
///
/// `0` keeps that side. One side of `0` keeps the aspect ratio. Both sides
/// set means those exact pixel dimensions.
pub fn target_size(width: u32, height: u32, target_w: u32, target_h: u32) -> (u32, u32) {
    if width == 0 || height == 0 {
        return (width.max(1), height.max(1));
    }
    match (target_w, target_h) {
        (0, 0) => (width, height),
        (0, th) => {
            let th = th.max(1);
            let nw = ((width as u64 * th as u64) / height as u64).clamp(1, u32::MAX as u64) as u32;
            (nw, th)
        }
        (tw, 0) => {
            let tw = tw.max(1);
            let nh = ((height as u64 * tw as u64) / width as u64).clamp(1, u32::MAX as u64) as u32;
            (tw, nh)
        }
        (tw, th) => (tw.max(1), th.max(1)),
    }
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
    let parent = if options.add_subfolder {
        match safe_subfolder(&options.subfolder_name) {
            Some(name) => parent.join(name),
            None => parent,
        }
    } else {
        parent
    };

    let stem = input
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("image");
    let stem = if options.add_suffix {
        format!("{stem}{}", safe_suffix(&options.suffix))
    } else {
        stem.to_string()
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

/// Files and folders. Folders are scanned recursively. Symlinks are skipped.
pub fn collect_image_files(paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for path in paths {
        collect_one(path, &mut out, &mut seen);
    }
    out.sort();
    out
}

fn collect_one(path: &Path, out: &mut Vec<PathBuf>, seen: &mut HashSet<PathBuf>) {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return;
    };
    if meta.file_type().is_symlink() {
        return;
    }
    if meta.is_dir() {
        let Ok(rd) = fs::read_dir(path) else {
            return;
        };
        let mut children: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        children.sort();
        for child in children {
            collect_one(&child, out, seen);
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
    let key = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if seen.insert(key.clone()) {
        out.push(key);
    }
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
    fn saved_percent_matches_the_mockup_sign() {
        assert_eq!(format_saved_percent(1000, 355), "-64.5%");
        assert_eq!(format_saved_percent(1000, 1000), "0%");
        assert_eq!(format_saved_percent(100, 110), "+10.0%");
        assert_eq!(format_bytes(1024 * 1024 * 5), "5.00 MB");
    }
}
