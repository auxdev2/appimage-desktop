//! appimage-desktop: add any AppImage to your application menu.
//!
//! An AppImage is a single executable file, so nothing registers it with the
//! desktop and it only ever starts from a file manager. This tool takes the
//! icon and the name the AppImage already carries, and writes the three pieces
//! a freedesktop desktop needs: the icon, a wrapper script and a `.desktop`
//! entry. No installation, no root, no extra runtime dependencies.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const VERSION: &str = env!("CARGO_PKG_VERSION");

const USAGE: &str = "\
appimage-desktop - add any AppImage to your application menu

USAGE:
    appimage-desktop [OPTIONS] <FILE.AppImage>...

ARGS:
    <FILE.AppImage>...    One or more AppImages (or a folder to scan)

OPTIONS:
    -n, --dry-run    Show what would be created without writing anything
    -l, --list       Only list the AppImages found
    -m, --move       Move the AppImage into ~/Applications first
    -h, --help       Print this help
    -V, --version    Print the version
";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

#[derive(Default)]
struct Options {
    targets: Vec<PathBuf>,
    dry_run: bool,
    list_only: bool,
    move_first: bool,
    help: bool,
    version: bool,
}

fn run() -> Result<(), String> {
    let options = parse_args(env::args().skip(1).collect())?;

    if options.help {
        print!("{USAGE}");
        return Ok(());
    }
    if options.version {
        println!("appimage-desktop {VERSION}");
        return Ok(());
    }
    if options.targets.is_empty() {
        return Err(format!("give me at least one AppImage\n\n{USAGE}"));
    }

    let mut images: Vec<PathBuf> = Vec::new();
    for target in &options.targets {
        if target.is_dir() {
            images.extend(scan_folder(target, 0));
        } else if target.is_file() {
            images.push(target.clone());
        } else {
            eprintln!("skip {}: not found", target.display());
        }
    }

    if images.is_empty() {
        println!("No AppImage found.");
        return Ok(());
    }

    println!("Found {} AppImage(s):\n", images.len());
    for image in &images {
        println!("  {}", image.display());
    }
    if options.list_only {
        return Ok(());
    }

    println!();
    let mut failures = 0;
    for image in &images {
        match install(image, &options) {
            Ok(entry) => {
                let verb = if options.dry_run { "would write" } else { "created" };
                println!("  {verb} {}", entry.display());
            }
            Err(message) => {
                failures += 1;
                println!("  skipped {}: {message}", image.display());
            }
        }
    }

    if failures > 0 {
        return Err(format!("{failures} AppImage(s) could not be added"));
    }
    Ok(())
}

fn parse_args(args: Vec<String>) -> Result<Options, String> {
    let mut options = Options::default();
    for arg in args {
        match arg.as_str() {
            "-n" | "--dry-run" => options.dry_run = true,
            "-l" | "--list" => options.list_only = true,
            "-m" | "--move" => options.move_first = true,
            "-h" | "--help" => options.help = true,
            "-V" | "--version" => options.version = true,
            other if other.starts_with('-') => {
                return Err(format!("unknown option: {other}\n\n{USAGE}"));
            }
            other => options.targets.push(expand_home(other)),
        }
    }
    Ok(options)
}

fn install(image: &Path, options: &Options) -> Result<PathBuf, String> {
    let home = home_dir().ok_or("HOME is not set")?;
    let bin_dir = home.join(".local/bin");
    let apps_dir = home.join(".local/share/applications");
    let icon_dir = home.join(".local/share/icons/hicolor/256x256/apps");

    let mut image_path = image.to_path_buf();
    if options.move_first && !options.dry_run {
        let applications = home.join("Applications");
        fs::create_dir_all(&applications).map_err(|e| format!("cannot create {}: {e}", applications.display()))?;
        let target = applications.join(
            image
                .file_name()
                .ok_or("the file has no name")?,
        );
        if image_path != target {
            fs::rename(&image_path, &target).map_err(|e| format!("cannot move the AppImage: {e}"))?;
            image_path = target;
        }
    }

    let stem = image_path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("app")
        .to_string();

    let extracted = extract_icon(&image_path)?;
    let name = extracted
        .as_ref()
        .and_then(|bundle| bundle.name.clone())
        .unwrap_or_else(|| pretty_name(&stem));
    let slug = slugify(&name);
    if slug.is_empty() {
        return Err("could not derive a name".to_string());
    }

    let wrapper = bin_dir.join(&slug);
    let desktop = apps_dir.join(format!("{slug}.desktop"));

    if options.dry_run {
        return Ok(desktop);
    }

    fs::create_dir_all(&bin_dir).map_err(|e| format!("cannot create {}: {e}", bin_dir.display()))?;
    fs::create_dir_all(&apps_dir).map_err(|e| format!("cannot create {}: {e}", apps_dir.display()))?;

    let icon_name = match extracted.as_ref().and_then(|bundle| bundle.icon.clone()) {
        Some(icon) => {
            fs::create_dir_all(&icon_dir)
                .map_err(|e| format!("cannot create {}: {e}", icon_dir.display()))?;
            let extension = icon
                .extension()
                .and_then(|ext| ext.to_str())
                .unwrap_or("png");
            let target = icon_dir.join(format!("{slug}.{extension}"));
            fs::copy(&icon, &target).map_err(|e| format!("cannot copy the icon: {e}"))?;
            slug.clone()
        }
        None => "application-x-executable".to_string(),
    };

    let wrapper_body = format!(
        "#!/bin/sh\nexec \"{}\" \"$@\"\n",
        image_path.display()
    );
    fs::write(&wrapper, wrapper_body).map_err(|e| format!("cannot write the wrapper: {e}"))?;
    make_executable(&wrapper)?;

    let desktop_body = format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name={name}\n\
         Comment=AppImage\n\
         Exec={exec}\n\
         Icon={icon}\n\
         Terminal=false\n\
         Categories=Utility;\n\
         StartupNotify=true\n",
        name = name,
        exec = wrapper.display(),
        icon = icon_name
    );
    fs::write(&desktop, desktop_body).map_err(|e| format!("cannot write the entry: {e}"))?;

    Ok(desktop)
}

struct Bundle {
    name: Option<String>,
    icon: Option<PathBuf>,
    /// The temporary folder the AppImage was unpacked into, cleaned up on drop.
    workdir: Option<PathBuf>,
}

impl Drop for Bundle {
    fn drop(&mut self) {
        if let Some(dir) = &self.workdir {
            let _ = fs::remove_dir_all(dir);
        }
    }
}

/// Unpack the AppImage just far enough to read its own name and icon.
fn extract_icon(image: &Path) -> Result<Option<Bundle>, String> {
    let workdir = env::temp_dir().join(format!("appimage-desktop-{}", std::process::id()));
    let _ = fs::remove_dir_all(&workdir);
    fs::create_dir_all(&workdir).map_err(|e| format!("cannot create a work folder: {e}"))?;

    let status = Command::new(image)
        .arg("--appimage-extract")
        .current_dir(&workdir)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();

    let root = workdir.join("squashfs-root");
    let result = match status {
        Ok(status) if status.success() && root.is_dir() => read_bundle(&root).map(|bundle| {
            bundle.map(|mut bundle| {
                bundle.workdir = Some(workdir.clone());
                bundle
            })
        }),
        _ => Ok(None),
    };

    if !matches!(result, Ok(Some(_))) {
        let _ = fs::remove_dir_all(&workdir);
    }
    result
}

fn read_bundle(root: &Path) -> Result<Option<Bundle>, String> {
    let mut name = None;
    if let Ok(entries) = fs::read_dir(root) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) == Some("desktop") {
                if let Ok(text) = fs::read_to_string(&path) {
                    name = desktop_name(&text);
                    if name.is_some() {
                        break;
                    }
                }
            }
        }
    }

    let mut icon = None;
    let dir_icon = root.join(".DirIcon");
    if dir_icon.is_file() {
        icon = Some(dir_icon);
    }
    if icon.is_none() {
        icon = find_icon(&root.join("usr/share/icons"), 0);
    }
    if icon.is_none() {
        icon = find_icon(&root, 0);
    }

    Ok(Some(Bundle { name, icon, workdir: None }))
}

fn desktop_name(text: &str) -> Option<String> {
    for line in text.lines() {
        if let Some(value) = line.strip_prefix("Name=") {
            let value = value.trim();
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

fn find_icon(root: &Path, depth: usize) -> Option<PathBuf> {
    if depth > 5 || !root.is_dir() {
        return None;
    }
    let mut best: Option<(u64, PathBuf)> = None;
    let entries = fs::read_dir(root).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = find_icon(&path, depth + 1) {
                let size = fs::metadata(&found).map(|m| m.len()).unwrap_or(0);
                if best.as_ref().map(|(current, _)| size > *current).unwrap_or(true) {
                    best = Some((size, found));
                }
            }
        } else {
            let is_image = matches!(
                path.extension().and_then(|ext| ext.to_str()),
                Some("png") | Some("svg")
            );
            if is_image {
                let size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                if best.as_ref().map(|(current, _)| size > *current).unwrap_or(true) {
                    best = Some((size, path));
                }
            }
        }
    }
    best.map(|(_, path)| path)
}

fn scan_folder(root: &Path, depth: usize) -> Vec<PathBuf> {
    let mut found = Vec::new();
    if depth > 3 {
        return found;
    }
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(_) => return found,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
            if name.starts_with('.') {
                continue;
            }
            found.extend(scan_folder(&path, depth + 1));
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("AppImage") {
            found.push(path);
        }
    }
    found
}

fn pretty_name(stem: &str) -> String {
    let trimmed = stem
        .trim_end_matches("-x86_64")
        .trim_end_matches("-amd64")
        .trim_end_matches("-aarch64")
        .trim_end_matches(".AppImage");
    let mut parts: Vec<String> = Vec::new();
    for chunk in trimmed.split(['-', '_', '.']) {
        if chunk.is_empty() || chunk.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let mut chars = chunk.chars();
        if let Some(first) = chars.next() {
            parts.push(format!("{}{}", first.to_uppercase(), chars.as_str()));
        }
    }
    if parts.is_empty() {
        trimmed.to_string()
    } else {
        parts.join(" ")
    }
}

fn slugify(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn make_executable(path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = fs::metadata(path)
            .map_err(|e| format!("cannot read permissions: {e}"))?
            .permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(path, permissions).map_err(|e| format!("cannot set permissions: {e}"))?;
    }
    Ok(())
}

fn home_dir() -> Option<PathBuf> {
    env::var_os("HOME").map(PathBuf::from)
}

fn expand_home(value: &str) -> PathBuf {
    match home_dir() {
        Some(home) => {
            if let Some(rest) = value.strip_prefix("~/") {
                home.join(rest)
            } else if value == "~" {
                home
            } else {
                PathBuf::from(value)
            }
        }
        None => PathBuf::from(value),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pretty_names_drop_architectures_and_numbers() {
        assert_eq!(pretty_name("appimagetool-x86_64"), "Appimagetool");
        assert_eq!(pretty_name("MyCool-App-1.2.3-x86_64"), "MyCool App");
        assert_eq!(pretty_name("vscode"), "Vscode");
    }

    #[test]
    fn slugs_are_lowercase_and_plain() {
        assert_eq!(slugify("My Cool App"), "mycoolapp");
        assert_eq!(slugify("Krita 5.2"), "krita52");
    }

    #[test]
    fn desktop_name_is_read_from_the_entry() {
        let text = "[Desktop Entry]\nType=Application\nName=Krita\nExec=krita\n";
        assert_eq!(desktop_name(text), Some("Krita".to_string()));
        assert_eq!(desktop_name("[Desktop Entry]\nType=Application\n"), None);
    }

    #[test]
    fn localized_names_are_not_mistaken_for_the_real_one() {
        let text = "[Desktop Entry]\nName[fr]=Krita\nName=Krita\n";
        assert_eq!(desktop_name(text), Some("Krita".to_string()));
    }
}
