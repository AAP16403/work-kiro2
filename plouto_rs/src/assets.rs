use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static ASSET_ROOT: OnceLock<PathBuf> = OnceLock::new();

/// Installs the extracted asset root used by the Android package.
/// Desktop builds continue to locate assets from the working directory and executable.
pub fn set_asset_root(root: PathBuf) {
    let _ = ASSET_ROOT.set(root);
}

/// Locate an asset file or directory (such as `assets/audio`, `assets/fonts/Orbitron-Bold.ttf`,
/// or `assets/laser-gun_38685.ico`) across CWD, workspace root, or executable ancestor directories.
pub fn resolve_asset(rel: &str) -> Option<PathBuf> {
    if let Some(root) = ASSET_ROOT.get() {
        let candidate = root.join(rel);
        if candidate.exists() {
            return Some(candidate);
        }
    }
    let mut bases: Vec<PathBuf> = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        for anc in cwd.ancestors().take(4) {
            bases.push(anc.to_path_buf());
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for anc in dir.ancestors().take(5) {
                bases.push(anc.to_path_buf());
            }
        }
    }
    for base in bases {
        let candidate = base.join(rel);
        if candidate.exists() {
            return Some(candidate);
        }
    }
    None
}

/// Unpacks the indexed assets (artwork, fonts, and audio) staged into the Android APK.
/// The Android app uses filesystem-based loaders, so these files are copied to
/// app-private storage once and refreshed whenever the asset index changes.
#[cfg(target_os = "android")]
pub fn extract_android_assets(
    manager: &ndk::asset::AssetManager,
    app_root: &Path,
) -> Result<(), String> {
    use std::ffi::CString;
    use std::io::{Read, Write};

    let index_key = CString::new("plouto/index.txt").map_err(|e| e.to_string())?;
    let mut index_asset = manager
        .open(&index_key)
        .ok_or_else(|| "Android package is missing plouto/index.txt".to_string())?;
    let mut index = String::new();
    index_asset
        .read_to_string(&mut index)
        .map_err(|e| format!("read Android asset index: {e}"))?;
    let index_path = app_root.join(".asset-index");
    let entries = index
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'));
    let already_extracted = std::fs::read_to_string(&index_path).ok().as_deref()
        == Some(index.as_str())
        && entries.clone().all(|line| app_root.join(line).is_file());
    if already_extracted {
        return Ok(());
    }

    std::fs::create_dir_all(app_root)
        .map_err(|e| format!("create Android app data directory: {e}"))?;
    for entry in entries {
        let rel = Path::new(entry);
        if rel.is_absolute()
            || rel
                .components()
                .any(|part| !matches!(part, std::path::Component::Normal(_)))
        {
            return Err(format!("invalid path in Android asset index: {entry}"));
        }
        let apk_path = CString::new(format!("plouto/{entry}")).map_err(|e| e.to_string())?;
        let mut asset = manager
            .open(&apk_path)
            .ok_or_else(|| format!("Android package is missing asset {entry}"))?;
        let destination = app_root.join(rel);
        let parent = destination.parent().ok_or_else(|| {
            format!(
                "invalid Android asset destination: {}",
                destination.display()
            )
        })?;
        std::fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
        let mut bytes = Vec::new();
        asset
            .read_to_end(&mut bytes)
            .map_err(|e| format!("read Android asset {entry}: {e}"))?;
        let mut output = std::fs::File::create(&destination)
            .map_err(|e| format!("write {}: {e}", destination.display()))?;
        output
            .write_all(&bytes)
            .map_err(|e| format!("write {}: {e}", destination.display()))?;
    }
    std::fs::write(index_path, index).map_err(|e| format!("save Android asset index: {e}"))?;
    Ok(())
}

fn repository_root_from(start: &Path) -> Option<PathBuf> {
    start.ancestors().take(6).find_map(|ancestor| {
        (ancestor.join("Cargo.toml").is_file()
            && ancestor.join("plouto_rs").is_dir()
            && ancestor.join("assets").is_dir())
        .then(|| ancestor.to_path_buf())
    })
}

fn user_data_directory() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("PLOUTO_DATA_DIR").filter(|value| !value.is_empty()) {
        return Some(PathBuf::from(path));
    }

    #[cfg(target_os = "windows")]
    {
        if let Some(base) = std::env::var_os("LOCALAPPDATA").filter(|value| !value.is_empty()) {
            return Some(PathBuf::from(base).join("Plouto"));
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME").filter(|value| !value.is_empty()) {
            return Some(PathBuf::from(home).join("Library/Application Support/Plouto"));
        }
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        if let Some(base) = std::env::var_os("XDG_DATA_HOME").filter(|value| !value.is_empty()) {
            return Some(PathBuf::from(base).join("plouto"));
        }
        if let Some(home) = std::env::var_os("HOME").filter(|value| !value.is_empty()) {
            return Some(PathBuf::from(home).join(".local/share/plouto"));
        }
    }

    None
}

fn legacy_data_directories() -> Vec<PathBuf> {
    let mut bases = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        bases.extend(
            cwd.ancestors()
                .take(4)
                .filter(|path| path.join("assets").is_dir())
                .map(Path::to_path_buf),
        );
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            bases.extend(
                dir.ancestors()
                    .take(6)
                    .filter(|path| path.join("assets").is_dir())
                    .map(Path::to_path_buf),
            );
        }
    }
    let mut unique = Vec::with_capacity(bases.len());
    for base in bases {
        if !unique.contains(&base) {
            unique.push(base);
        }
    }
    unique
}

fn migrate_legacy_data_file(destination: &Path, filename: &str) {
    if destination.exists() {
        return;
    }
    let Some(parent) = destination.parent() else {
        return;
    };
    if std::fs::create_dir_all(parent).is_err() {
        return;
    }
    for legacy_dir in legacy_data_directories() {
        let legacy = legacy_dir.join(filename);
        if legacy == destination || !legacy.is_file() {
            continue;
        }
        let Ok(temp) = tempfile::Builder::new()
            .prefix(".plouto-migrate-")
            .tempfile_in(parent)
        else {
            return;
        };
        if std::fs::copy(&legacy, temp.path()).is_ok() && temp.persist(destination).is_ok() {
            break;
        }
    }
}

/// Resolve writable profile files. Development checkouts stay beside their Rust workspace;
/// installed builds use the operating system's user-data folder and copy legacy portable
/// profiles forward once. Set `PLOUTO_PORTABLE=1` to keep the profile beside the executable,
/// or `PLOUTO_DATA_DIR` to select an explicit writable location.
pub fn resolve_data_file(filename: &str) -> PathBuf {
    if let Some(data_dir) = std::env::var_os("PLOUTO_DATA_DIR").filter(|value| !value.is_empty()) {
        let destination = PathBuf::from(data_dir).join(filename);
        migrate_legacy_data_file(&destination, filename);
        return destination;
    }

    if std::env::var_os("PLOUTO_PORTABLE").is_some_and(|value| value == "1") {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let destination = dir.join(filename);
                migrate_legacy_data_file(&destination, filename);
                return destination;
            }
        }
    }

    if cfg!(debug_assertions) {
        let development_root = std::env::current_dir()
            .ok()
            .and_then(|cwd| repository_root_from(&cwd))
            .or_else(|| {
                std::env::current_exe()
                    .ok()
                    .and_then(|exe| exe.parent().and_then(repository_root_from))
            });
        if let Some(root) = development_root {
            return root.join(filename);
        }
    }

    if let Some(data_dir) = user_data_directory() {
        let destination = data_dir.join(filename);
        migrate_legacy_data_file(&destination, filename);
        return destination;
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            return dir.join(filename);
        }
    }
    Path::new(filename).to_path_buf()
}
