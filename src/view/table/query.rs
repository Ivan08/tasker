use super::Process;

pub(super) fn matches(task: &Process, query: &str) -> bool {
    if query.split_whitespace().any(|q| {
        matches!(
            q.split_once(':'),
            Some(("cpu" | "ram" | "user" | "state" | "pid", _))
        )
    }) {
        return query.split_whitespace().all(|q| condition(task, q));
    }
    plain(task, query)
}

fn condition(task: &Process, q: &str) -> bool {
    let Some((key, value)) = q.split_once(':') else {
        return plain(task, q);
    };
    match key {
        "pid" => value.parse() == Ok(task.key.pid),
        "user" => !value.is_empty() && task.identity.user.to_lowercase() == value,
        "state" => state(task, value),
        "cpu" => compare(task.usage.cpu, value, false),
        "ram" => compare(task.usage.rss as f64, value, true),
        _ => plain(task, q),
    }
}
fn plain(task: &Process, q: &str) -> bool {
    if let Ok(pid) = q.parse::<u32>() {
        return task.key.pid == pid;
    }
    task.identity.name.to_lowercase().contains(q)
        || task.identity.path.to_lowercase().contains(q)
        || task.identity.user.to_lowercase().contains(q)
        || task.state.label().to_lowercase().contains(q)
}
fn state(task: &Process, q: &str) -> bool {
    let code = task.state.0.to_ascii_lowercase();
    let name = state_name(code);
    q == name || q.as_bytes() == [code] || q == task.state.label().to_lowercase()
}
fn state_name(code: u8) -> &'static str {
    match code {
        b'z' => "zombie",
        b'r' => "running",
        b's' => "sleeping",
        b'd' => "disk",
        b'i' => "idle",
        b't' => "stopped",
        b'x' => "dead",
        _ => "other",
    }
}
fn compare(actual: f64, value: &str, memory: bool) -> bool {
    let number = value.trim_start_matches(['<', '>', '=']);
    let op = &value[..value.len() - number.len()];
    let (n, factor) = if memory {
        size(number)
    } else {
        (number.strip_suffix('%').unwrap_or(number), 1.)
    };
    let Ok(n) = n.parse::<f64>() else {
        return false;
    };
    let limit = n * factor;
    if !limit.is_finite() || limit < 0. {
        return false;
    }
    match op {
        ">" => actual > limit,
        "<" => actual < limit,
        ">=" => actual >= limit,
        "<=" => actual <= limit,
        "" | "=" => actual == limit,
        _ => false,
    }
}
fn size(number: &str) -> (&str, f64) {
    for (power, unit) in ["k", "m", "g", "t"].iter().enumerate() {
        if let Some(n) = number
            .strip_suffix("ib")
            .or_else(|| number.strip_suffix('b'))
            .unwrap_or(number)
            .strip_suffix(unit)
        {
            return (n, 1024_f64.powi(power as i32 + 1));
        }
    }
    (number.strip_suffix('b').unwrap_or(number), 1.)
}
