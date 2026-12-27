use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, UdpSocket};
use tasker::linux::{Page, ProcessKey, Protocol, SamplePlan, Sampler, Snapshot, SocketState};
use tasker::view::{SocketColumn, SocketTable, socket_cell};

#[test]
fn listener_owners_follow_inheritance_and_close() {
    use std::os::fd::OwnedFd;
    use std::process::{Command, Stdio};

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let mut sampler = Sampler::default();
    let mut owners = || {
        let frame = sampler.sample(Page::Connections, false).unwrap();
        assert!(frame.warning.is_none());
        frame
            .connections
            .iter()
            .find(|c| c.id.local == addr && c.state == SocketState::LISTEN)
            .map(|c| c.owners.iter().map(|key| key.pid).collect::<Vec<_>>())
    };
    let pid = std::process::id();
    assert_eq!(owners(), Some(vec![pid]));
    let child = super::TestChild(
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "manage_only_the_fixture_process"])
            .env("TASKER_TEST_CHILD", "1")
            .stdin(Stdio::from(OwnedFd::from(listener.try_clone().unwrap())))
            .spawn()
            .unwrap(),
    );
    let mut both = vec![pid, child.0.id()];
    both.sort_unstable();
    assert_eq!(owners(), Some(both));
    drop(listener);
    assert_eq!(owners(), Some(vec![child.0.id()]));
    drop(child);
    assert_eq!(owners(), None);
}

#[test]
fn own_live_tcp_and_udp() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let mut client = TcpStream::connect(addr).unwrap();
    let (mut server, peer) = listener.accept().unwrap();
    let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
    let udp6 = UdpSocket::bind("[::1]:0").ok();
    let mut sampler = Sampler::default();
    let a = sampler.sample(Page::Connections, true).unwrap();
    let me = a.by_pid(std::process::id()).unwrap();

    assert_listeners(&a, addr, [Some(udp), udp6], me.key);
    client.write_all(&[1; 2048]).unwrap();
    server.read_exact(&mut [0; 2048]).unwrap();
    let b = sampler.sample(Page::Connections, true).unwrap();
    let conn = b
        .connections
        .iter()
        .find(|c| c.id.local == addr && c.id.remote == peer)
        .unwrap();
    assert_eq!(conn.state, SocketState::ESTABLISHED);
    assert!(conn.owners.contains(&me.key));

    assert_filters(&b, me.key, addr);
    if let Some(bytes) = conn.bytes {
        assert!(bytes[0] >= 2048);
        assert!(conn.rates.unwrap().input > 0.);
        assert!(b.process(me.key).unwrap().usage.tcp.unwrap().input > 0.);
        let c = sampler
            .sample_with_gpu(Page::Processes, true, true)
            .unwrap();
        assert!(
            c.connections
                .iter()
                .any(|c| c.id.local == addr && c.owners.contains(&me.key))
        );
        assert!(c.connections.iter().all(|c| c.id.protocol == Protocol::Tcp));
    }
}

fn assert_listeners(
    a: &Snapshot,
    addr: SocketAddr,
    sockets: [Option<UdpSocket>; 2],
    key: ProcessKey,
) {
    assert!(a.system.memory.used() > 0);
    assert!(!a.system.cores.is_empty());
    assert!(
        a.connections.iter().any(|c| c.id.local == addr
            && c.state == SocketState::LISTEN
            && c.owners.contains(&key))
    );
    for socket in sockets.into_iter().flatten() {
        let local = socket.local_addr().unwrap();
        assert!(a.connections.iter().any(|c| c.id.local == local
            && c.id.protocol == Protocol::Udp
            && c.owners.contains(&key)));
    }
}

fn assert_filters(b: &Snapshot, key: ProcessKey, addr: SocketAddr) {
    let mut table = SocketTable {
        query: format!("pid:{}", key.pid),
        ..Default::default()
    };
    table.rebuild(b);
    assert!(table.rows.len() >= 3);
    assert!(
        table
            .rows
            .iter()
            .all(|r| b.connections[r.index].owners.contains(&key))
    );
    table.query = format!("port:{}", addr.port());
    table.rebuild(b);
    assert!(table.rows.len() >= 3);
    assert!(table.rows.iter().all(|r| {
        let id = b.connections[r.index].id;
        id.local.port() == addr.port() || id.remote.port() == addr.port()
    }));
}
#[test]
fn targeted_tcp_and_socket_path_follow_the_local_owner() {
    let mut sampler = Sampler::default();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let mut client = TcpStream::connect(addr).unwrap();
    let (mut server, peer) = listener.accept().unwrap();
    let start = sampler.sample(Page::Processes, false).unwrap();
    let me = start.by_pid(std::process::id()).unwrap();
    let plan = monitor(me.key);
    let first = sampler.sample_plan(plan).unwrap();
    if first.warning.is_some() {
        // The procfs fallback does not expose per-socket TCP_INFO.
        return;
    }
    assert!(
        first
            .connections
            .iter()
            .any(|c| c.id.local == addr && c.id.remote == peer)
    );

    for _ in 0..3 {
        client.write_all(&[0x55; 4096]).unwrap();
        server.read_exact(&mut [0; 4096]).unwrap();
        let s = sampler.sample_plan(plan).unwrap();

        assert_traffic(&s, me.key, addr, peer);
    }
    let table = SocketTable::default();
    assert!(!table.columns().contains(&SocketColumn::Path));
    drop(client);
    drop(server);

    assert_closed(&sampler.sample_plan(plan).unwrap(), addr, peer);
    assert_replacement(&mut sampler, listener, me.key);
}

fn assert_traffic(s: &Snapshot, key: ProcessKey, addr: SocketAddr, peer: SocketAddr) {
    let p = s.process(key).unwrap();
    let traffic = p.usage.tcp.expect("per-PID TCP measurements");
    assert!(traffic.input > 0. && traffic.output > 0.);
    let conn = s
        .connections
        .iter()
        .find(|c| c.id.local == addr && c.id.remote == peer)
        .unwrap();
    assert_eq!(
        socket_cell(conn, SocketColumn::Path, s),
        std::env::current_exe().unwrap().to_string_lossy()
    );
    assert_eq!(conn.owners, vec![key]);
}

fn assert_closed(s: &Snapshot, addr: SocketAddr, peer: SocketAddr) {
    assert!(
        !s.connections
            .iter()
            .any(|c| c.id.local == addr && c.id.remote == peer)
    );
}

fn assert_replacement(sampler: &mut Sampler, listener: TcpListener, key: ProcessKey) {
    let addr = listener.local_addr().unwrap();
    let s = sampler.sample(Page::Connections, false).unwrap();
    assert!(
        s.connections
            .iter()
            .any(|c| c.id.local == addr && c.state == SocketState::LISTEN)
    );
    drop(listener);
    let other = TcpListener::bind("127.0.0.1:0").unwrap();
    let next = other.local_addr().unwrap();
    let s = sampler.sample(Page::Connections, false).unwrap();
    assert!(s.connections.iter().any(|c| c.id.local == next
        && c.state == SocketState::LISTEN
        && c.owners.contains(&key)
        && socket_cell(c, SocketColumn::Path, &s)
            == std::env::current_exe().unwrap().to_string_lossy()));
    if next != addr {
        assert!(
            !s.connections
                .iter()
                .any(|c| c.id.local == addr && c.state == SocketState::LISTEN)
        );
    }
}

fn monitor(key: ProcessKey) -> SamplePlan {
    SamplePlan {
        page: Page::Processes,
        tcp: false,
        gpu: false,
        drm: false,
        clients: false,
        selected: Some(key),
        history_only: false,
    }
}
