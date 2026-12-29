use super::*;
const PREVIOUS: &str = "# Tasker: previous ";
pub(super) fn change(path: &Path, action: Action) -> io::Result<()> {
    if path.is_symlink() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    if action == Action::Disable && !path.try_exists()? {
        return profile::write(path, MASK);
    }
    let data = fs::read_to_string(path)?;
    match action {
        Action::Restore if data == MASK => fs::remove_file(path),
        Action::Restore if data.contains(MARK) => {
            profile::write(path, &data.replacen(MARK, "", 1).replacen(PREVIOUS, "", 1))
        }
        Action::Disable if !data.contains(MARK) => profile::write(path, &disable(&data)?),
        _ => Err(io::ErrorKind::InvalidInput.into()),
    }
}
fn disable(data: &str) -> io::Result<String> {
    let mut entry = false;
    let mut out = String::new();
    for line in data.split_inclusive('\n') {
        if line.trim() == "[Desktop Entry]" && line.ends_with('\n') {
            out.push_str(line);
            out.push_str(MARK);
            entry = true;
            continue;
        }
        if line.trim().starts_with('[') {
            entry = false
        }
        if entry
            && line
                .split_once('=')
                .is_some_and(|(key, _)| key.trim() == "Hidden")
        {
            out.push_str(PREVIOUS);
        }
        out.push_str(line);
    }
    if !out.contains(MARK) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(out)
}
#[test]
fn disable_then_restore() {
    let dir = env::temp_dir().join(format!("tasker-test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("test.desktop");
    change(&path, Action::Disable).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), MASK);
    change(&path, Action::Restore).unwrap();
    assert!(!path.exists());
    let original = "# test\n[Desktop Entry]\nName=Demo\nHidden=false\nExec=demo\n[Desktop Action A]\nHidden=false\n";
    fs::write(&path, original).unwrap();
    change(&path, Action::Disable).unwrap();
    let disabled = fs::read_to_string(&path).unwrap();
    assert_eq!(field(&disabled, "Hidden"), Some("true"));
    assert_eq!(
        disabled
            .lines()
            .filter(|l| l.starts_with("Hidden="))
            .count(),
        2
    );
    change(&path, Action::Restore).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    fs::remove_file(path).unwrap();
    fs::remove_dir(dir).unwrap();
}
