//! Some shells resolve the icon solely by the desktop file matching app_id.
//! Keep the icon embedded. No system directories, helper commands or install step.
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::{env, fs};

pub const ID: &str = "org.tasker.Tasker";
const SVG: &str = include_str!("../../assets/org.tasker.Tasker.svg");
const PREFIX: &str = "[Desktop Entry]\nX-Tasker-Generated=true\nType=Application\nName=Tasker\nNoDisplay=true\nTerminal=false\nStartupWMClass=Tasker\n";

fn data_home() -> Option<PathBuf> {
    env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .map(|p| p.join(".local/share"))
        })
}

fn field(path: &Path, exec: bool) -> io::Result<String> {
    let path = path
        .to_str()
        .filter(|s| !s.chars().any(char::is_control))
        .ok_or_else(|| io::Error::other("Некорректный путь для ярлыка"))?;
    let mut value = String::new();
    for ch in path.chars() {
        // Desktop Entry string escaping is applied before Exec quoting.
        if exec {
            match ch {
                '"' | '$' | '\\' | '\u{60}' => value.push_str("\\\\"),
                '%' => value.push('%'),
                _ => {}
            }
        }
        if ch == '\\' {
            value.push('\\')
        }
        value.push(ch)
    }
    Ok(value)
}

fn place(path: &Path, value: &str, generated: Option<&str>) -> io::Result<()> {
    let replace = match fs::symlink_metadata(path) {
        Ok(info) => {
            if !info.is_file() || info.len() > 32768 {
                return Err(io::Error::other("Путь значка уже используется"));
            }
            let old = fs::read_to_string(path)?;
            if old == value {
                return Ok(());
            }
            if !generated.is_some_and(|key| old.starts_with(key)) {
                return Err(io::Error::other(
                    "Пользовательский файл сохранён без изменений",
                ));
            }
            true
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => false,
        Err(e) => return Err(e),
    };
    fs::create_dir_all(path.parent().unwrap())?;
    let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)?;
    let result = file.write_all(value.as_bytes()).and_then(|_| {
        if replace {
            fs::rename(&tmp, path)
        } else {
            fs::hard_link(&tmp, path)
        }
    });
    if !replace || result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

fn register_at(root: &Path, exe: &Path) -> io::Result<()> {
    let icon = root.join(format!("icons/hicolor/scalable/apps/{ID}.svg"));
    let entry = root.join(format!("applications/{ID}.desktop"));
    let value = format!(
        "{PREFIX}Icon={}\nExec=\"{}\"\n",
        field(&icon, false)?,
        field(exe, true)?
    );
    place(&icon, SVG, None)?;
    place(&entry, &value, Some(PREFIX))
}

pub fn register(portable: bool, native: bool) {
    if portable || tasker::linux::current_uid() == 0 {
        return;
    }
    let gnome = env::var("XDG_CURRENT_DESKTOP")
        .is_ok_and(|s| s.split(':').any(|v| v.eq_ignore_ascii_case("GNOME")));
    if native && !gnome {
        return;
    }
    if let Some(root) = data_home()
        && let Ok(exe) = env::current_exe()
    {
        // Missing or read-only home directories must never prevent startup.
        let _ = register_at(&root, &exe);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn registration_escapes_paths_and_preserves_user_files() {
        let root = env::temp_dir().join(format!(
            "tasker-icon-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        let entry = root.join(format!("applications/{ID}.desktop"));
        let exe = Path::new("/a b/100%/$app");
        register_at(&root, exe).unwrap();
        register_at(&root, exe).unwrap();
        let content = fs::read_to_string(&entry).unwrap();
        assert!(content.contains("Exec=\"/a b/100%%/\\\\$app\""));
        register_at(&root, Path::new("/new path")).unwrap();
        assert!(fs::read_to_string(&entry).unwrap().contains("/new path"));
        fs::write(&entry, "mine").unwrap();
        assert!(register_at(&root, exe).is_err());
        assert_eq!(fs::read_to_string(&entry).unwrap(), "mine");
        assert!(field(Path::new("/bad\nExec=oops"), true).is_err());
        fs::remove_dir_all(&root).unwrap();
    }
}
