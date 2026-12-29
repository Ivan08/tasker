use std::{env, fs, os::unix::fs::PermissionsExt, path::Path};

// Read the program token without shell expansion or executing any part of Exec.
pub(super) fn program(exec: &str) -> String {
    let mut input = exec.trim();
    let Some(first) = word(&mut input) else {
        return String::new();
    };
    if Path::new(&first).file_name().is_some_and(|s| s == "env")
        && let Some(target) = env_target(input)
    {
        return resolve(target);
    }
    resolve(first)
}
fn env_target(mut input: &str) -> Option<String> {
    while let Some(token) = word(&mut input) {
        match token.as_str() {
            "-i" | "--ignore-environment" => continue,
            "-u" | "--unset" => {
                word(&mut input)?;
            }
            "--" => return word(&mut input),
            _ if token.starts_with('-') => return None,
            _ if token.contains('=') => continue,
            _ => return Some(token),
        }
    }
    None
}
fn word(input: &mut &str) -> Option<String> {
    let mut quoted = false;
    let mut token = String::new();
    let mut chars = input.trim_start().chars();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => quoted = !quoted,
            '\\' => token.push(match chars.next()? {
                's' => ' ',
                other => other,
            }),
            _ if !quoted && ch.is_whitespace() => break,
            _ => token.push(ch),
        }
    }
    *input = chars.as_str();
    (!quoted && !token.is_empty()).then_some(token)
}
fn resolve(name: String) -> String {
    if name.contains('/') {
        return name;
    }
    if let Some(paths) = env::var_os("PATH") {
        for dir in env::split_paths(&paths).filter(|p| p.is_absolute()) {
            let candidate = dir.join(&name);
            if fs::metadata(&candidate)
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            {
                return candidate.display().to_string();
            }
        }
    }
    name
}

#[test]
fn desktop_programs() {
    assert_eq!(
        program(r#""/opt/Example App/app" --token=secret %U"#),
        "/opt/Example App/app"
    );
    assert_eq!(
        program(r#"env -u HOME KEY="secret value" /bin/echo %f"#),
        "/bin/echo"
    );
    assert_eq!(
        program("tasker-missing-example --debug"),
        "tasker-missing-example"
    );
    assert_eq!(program(""), "");
    assert_eq!(program(r#""unclosed --arg"#), "");
}
