use super::*;
use crate::lang::tr;

pub fn owner<'a>(c: &Connection, s: &'a Snapshot) -> Option<&'a Process> {
    c.owners.first().and_then(|k| s.process(*k))
}

pub fn socket_cell(c: &Connection, col: SocketColumn, s: &Snapshot) -> String {
    use SocketColumn::*;
    match col {
        Process => name(c, s),
        Path => paths(c, s),
        Pid => c
            .owners
            .first()
            .map_or_else(|| NA.into(), |p| p.pid.to_string()),
        State => c.state.label().into(),
        Recv => rate_cell(c.rates.map(|r| r.input)),
        Sent => rate_cell(c.rates.map(|r| r.output)),
        _ => address(c.id, col),
    }
}

fn address(id: crate::linux::SocketId, col: SocketColumn) -> String {
    use SocketColumn::*;
    match col {
        Protocol => id.protocol_name().into(),
        Local => id.local.ip().to_string(),
        Port => id.local.port().to_string(),
        Remote | PeerPort if id.remote.port() == 0 && id.remote.ip().is_unspecified() => NA.into(),
        Remote => id.remote.ip().to_string(),
        PeerPort => id.remote.port().to_string(),
        _ => NA.into(),
    }
}

fn name(c: &Connection, s: &Snapshot) -> String {
    owner(c, s).map_or_else(
        || {
            if c.state == SocketState(6) {
                tr("Ядро").into()
            } else {
                format!("UID {}", c.uid)
            }
        },
        |p| p.identity.name.clone(),
    )
}

fn paths(c: &Connection, s: &Snapshot) -> String {
    let paths: Vec<_> = c
        .owners
        .iter()
        .filter_map(|&k| s.process(k))
        .map(|p| p.identity.path.as_str())
        .filter(|p| !p.is_empty())
        .collect();
    if paths.is_empty() {
        NA.to_owned()
    } else {
        paths.join(" · ")
    }
}
