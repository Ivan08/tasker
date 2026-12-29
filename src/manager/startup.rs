use super::*;
use crate::profile;
use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
};
use tasker::lang::tr;

mod override_file;
use override_file::change;
const MARK: &str = "# Tasker: disabled\nHidden=true\n";
const MASK: &str = "[Desktop Entry]\n# Tasker: disabled\nHidden=true\n";

fn home() -> io::Result<PathBuf> {
    profile::home()
        .map(|p| p.join("autostart"))
        .ok_or_else(|| io::Error::other("XDG_CONFIG_HOME / HOME"))
}
pub(super) fn list() -> io::Result<Vec<Entry>> {
    let base = home()?;
    let dirs = env::var_os("XDG_CONFIG_DIRS")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "/etc/xdg".into());
    let mut paths = BTreeMap::new();
    for dir in env::split_paths(&dirs)
        .filter(|p| p.is_absolute())
        .map(|p| p.join("autostart"))
        .chain([base.clone()])
    {
        let Ok(items) = fs::read_dir(dir) else {
            continue;
        };
        for item in items.flatten() {
            if let Ok(id) = item.file_name().into_string()
                && id.ends_with(".desktop")
            {
                paths.entry(id).or_insert_with(Vec::new).push(item.path());
            }
        }
    }
    Ok(paths
        .into_iter()
        .filter_map(|(id, files)| entry(id, &files, &base))
        .collect())
}
fn field<'a>(data: &'a str, key: &str) -> Option<&'a str> {
    data.lines()
        .skip_while(|s| s.trim() != "[Desktop Entry]")
        .skip(1)
        .take_while(|s| !s.trim().starts_with('['))
        .filter_map(|s| s.split_once('='))
        .find_map(|(k, v)| (k.trim() == key).then_some(v.trim()))
}
fn entry(id: String, files: &[PathBuf], base: &Path) -> Option<Entry> {
    let local = base.join(&id);
    let path = if files.contains(&local) {
        &local
    } else {
        files.first()?
    };
    if !path.is_file() {
        return None;
    }
    let data = fs::read_to_string(path).ok()?;
    let original = (data == MASK)
        .then(|| fs::read_to_string(files.first()?).ok())
        .flatten();
    let info = original.as_deref().unwrap_or(&data);
    let name = field(info, "Name").unwrap_or(&id).to_string();
    let disabled = field(&data, "Hidden") == Some("true")
        || field(&data, "X-GNOME-Autostart-enabled") == Some("false");
    let actions: &[Action] = if path == &local && data.contains(MARK) {
        &[Action::Restore]
    } else if disabled || path == &local && path.is_symlink() {
        &[]
    } else {
        &[Action::Disable]
    };
    let status = if disabled {
        tr("Отключено")
    } else {
        tr("Разрешено")
    };
    let detail = format!("{} · {}", path.display(), field(info, "Exec").unwrap_or(""));
    Some(Entry {
        id,
        name,
        status: status.into(),
        detail,
        actions,
    })
}
pub(super) fn apply(id: &str, action: Action) -> io::Result<()> {
    if Path::new(id).file_name() != Some(id.as_ref()) || !id.ends_with(".desktop") {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    change(&home()?.join(id), action)
}
