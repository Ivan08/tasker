use super::*;

use crate::linux::SocketId;

impl SocketTable {
    pub(super) fn order(
        &self,
        snap: &Snapshot,
        previous: Option<&Snapshot>,
        indices: &mut [usize],
    ) {
        let list = &snap.connections;
        let ranks = previous.map(|old| {
            self.rows
                .iter()
                .enumerate()
                .filter_map(|(i, row)| Some((old.connections.get(row.index)?.id, i)))
                .collect::<HashMap<_, _>>()
        });
        indices.sort_unstable_by(|&i, &j| {
            let (a, b) = (&list[i], &list[j]);
            let (x, y) = (a.id, b.id);
            let pin = self.pinned.contains(&y).cmp(&self.pinned.contains(&x));
            if !pin.is_eq() {
                return pin;
            }

            let cmp = rank(&ranks, &x, &y);
            if !cmp.is_eq() {
                return cmp;
            }
            let ord = compare(self.by, a, b, snap);
            direction(ord, self.descending).then(x.cmp(&y))
        });
    }
}

fn compare(col: SocketColumn, a: &Connection, b: &Connection, snap: &Snapshot) -> Ordering {
    let name = |c: &Connection| owner(c, snap).map_or("", |p| p.identity.name.as_str());

    match col {
        SocketColumn::Process => cmp_name(name(a), name(b)),
        SocketColumn::Path => {
            let path = |c: &Connection| owner(c, snap).map_or("", |p| p.identity.path.as_str());
            cmp_name(path(a), path(b))
        }
        SocketColumn::Pid => a.owners.first().cmp(&b.owners.first()),
        SocketColumn::State => a.state.cmp(&b.state),
        SocketColumn::Recv => a
            .rates
            .map_or(-1., |r| r.input)
            .total_cmp(&b.rates.map_or(-1., |r| r.input)),
        SocketColumn::Sent => a
            .rates
            .map_or(-1., |r| r.output)
            .total_cmp(&b.rates.map_or(-1., |r| r.output)),
        _ => endpoints(col, a.id, b.id),
    }
}
fn endpoints(col: SocketColumn, x: SocketId, y: SocketId) -> Ordering {
    match col {
        SocketColumn::Protocol => x.protocol_name().cmp(y.protocol_name()),
        SocketColumn::Local => x.local.ip().cmp(&y.local.ip()),
        SocketColumn::Port => x.local.port().cmp(&y.local.port()),
        SocketColumn::Remote => x.remote.ip().cmp(&y.remote.ip()),
        SocketColumn::PeerPort => x.remote.port().cmp(&y.remote.port()),
        _ => Ordering::Equal,
    }
}
