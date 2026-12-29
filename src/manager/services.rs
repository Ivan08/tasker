use super::*;
use std::process::Command;
use tasker::lang::tr;

fn run(scope: Scope, program: &str, args: &[&str]) -> io::Result<String> {
    let out = Command::new(program)
        .env("LC_ALL", "C.UTF-8")
        .env("SYSTEMD_COLORS", "0")
        .arg(if scope == Scope::User {
            "--user"
        } else {
            "--system"
        })
        .arg("--no-pager")
        .args(args)
        .output()
        .map_err(|e| io::Error::new(e.kind(), format!("{program} · {e}")))?;
    if !out.status.success() {
        return Err(io::Error::other(format!(
            "{program} · {}\n{}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}
const CTL: &str = "/usr/bin/systemctl";
pub(super) fn list(scope: Scope) -> io::Result<Vec<Entry>> {
    let data = run(
        scope,
        CTL,
        &[
            "list-units",
            "--all",
            "--type=service",
            "--plain",
            "--full",
            "--no-legend",
        ],
    )?;
    Ok(data.lines().filter_map(parse).collect())
}
fn parse(line: &str) -> Option<Entry> {
    let mut parts = line.split_whitespace();
    let unit = parts.next()?;
    if !unit.ends_with(".service") {
        return None;
    }
    let load = parts.next()?;
    let state = parts.next()?;
    let sub = parts.next()?;
    let description = parts.collect::<Vec<_>>().join(" ");
    Some(Entry {
        id: unit.into(),
        name: unit.into(),
        status: format!("{state} · {sub}"),
        detail: format!("{unit} · {load} · {description}"),
        actions: &[Action::Start, Action::Stop, Action::Restart, Action::Log],
    })
}
pub(super) fn apply(scope: Scope, id: &str, action: Action) -> io::Result<()> {
    let verb = match action {
        Action::Start => "start",
        Action::Stop => "stop",
        Action::Restart => "restart",
        _ => return Err(io::ErrorKind::InvalidInput.into()),
    };
    run(
        scope,
        CTL,
        &["--no-ask-password", "--no-block", verb, "--", id],
    )?;
    Ok(())
}
pub(super) fn journal(scope: Scope, id: &str) -> io::Result<Outcome> {
    let flag = if scope == Scope::User {
        "--user-unit"
    } else {
        "--unit"
    };
    let log = run(
        scope,
        "/usr/bin/journalctl",
        &[
            "--quiet",
            "-p",
            "err",
            "-n",
            "60",
            "-o",
            "short-iso",
            flag,
            id,
        ],
    )?;
    let mut lines: Vec<_> = log.lines().map(String::from).collect();
    if lines.is_empty() {
        lines.push(tr("Нет доступных записей об ошибках").into());
    }
    Ok(Outcome::Report(
        format!("{} · {id}", Action::Log.label()),
        lines,
    ))
}
#[test]
fn parses_service_state() {
    let entry = parse("  web.service  loaded failed failed  Web server").unwrap();
    assert_eq!(entry.status, "failed · failed");
    assert!(entry.detail.contains("Web server"));
    assert!(parse("foo.socket loaded active listening").is_none());
}
