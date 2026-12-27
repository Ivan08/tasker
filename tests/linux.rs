use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::process::{Child, Command};
use std::time::{Duration, Instant};
use tasker::linux::{
    Page, Protocol, Sampler, SocketState,
    actions::{Action, affinity},
};
use tasker::view::SocketTable;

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
    assert!(a.system.memory.used() > 0);
    assert!(!a.system.cores.is_empty());
    assert!(a.connections.iter().any(|c| c.id.local == addr
        && c.state == SocketState::LISTEN
        && c.owners.contains(&me.key)));
    for socket in [Some(udp), udp6].into_iter().flatten() {
        let local = socket.local_addr().unwrap();
        assert!(a.connections.iter().any(|c| c.id.local == local
            && c.id.protocol == Protocol::Udp
            && c.owners.contains(&me.key)));
    }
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
    let mut table = SocketTable {
        query: format!("pid:{}", me.key.pid),
        ..Default::default()
    };
    table.rebuild(&b);
    assert!(table.rows.len() >= 3);
    assert!(
        table
            .rows
            .iter()
            .all(|r| b.connections[r.index].owners.contains(&me.key))
    );
    table.query = format!("port:{}", addr.port());
    table.rebuild(&b);
    assert!(table.rows.len() >= 3);
    assert!(table.rows.iter().all(|r| {
        let id = b.connections[r.index].id;
        id.local.port() == addr.port() || id.remote.port() == addr.port()
    }));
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

struct TestChild(Child);
impl Drop for TestChild {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn manage_only_the_fixture_process() {
    if std::env::var_os("TASKER_TEST_CHILD").is_some() {
        std::thread::sleep(Duration::from_secs(30));
        return;
    }
    let mut child = TestChild(
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "manage_only_the_fixture_process"])
            .env("TASKER_TEST_CHILD", "1")
            .spawn()
            .unwrap(),
    );
    let mut sampler = Sampler::default();
    let pid = child.0.id();
    let snap = sampler.sample(Page::Processes, false).unwrap();
    let key = snap.by_pid(pid).unwrap().key;
    let mut stale = key;
    stale.start += 1;
    assert!(Action::Terminate.apply(stale).is_err());
    let allowed = affinity(key).unwrap();
    Action::Affinity(vec![allowed[0]]).apply(key).unwrap();
    assert_eq!(affinity(key).unwrap(), vec![allowed[0]]);
    Action::Nice(16).apply(key).unwrap();
    Action::Suspend.apply(key).unwrap();
    let start = Instant::now();
    loop {
        let frame = sampler.sample(Page::Processes, false).unwrap();
        let p = frame.process(key).unwrap();
        assert_eq!(p.nice, 16);
        if p.state.stopped() {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(2));
    }
    Action::Resume.apply(key).unwrap();
    Action::Terminate.apply(key).unwrap();
    let status = child.0.wait().unwrap();
    assert_eq!(
        std::os::unix::process::ExitStatusExt::signal(&status),
        Some(libc::SIGTERM)
    );
    assert!(Action::Kill.apply(key).is_err());
}

#[test]
#[ignore = "requires an isolated network namespace with CAP_NET_ADMIN"]
fn disconnect_only_own_loopback_pair() {
    check_disconnect("127.0.0.1:0");
    check_disconnect("[::1]:0");
}

fn check_disconnect(addr: &str) {
    // All endpoints belong to this test. Never test destruction on a port
    // observed on the host. The second connection and listener must survive.
    let listener = TcpListener::bind(addr).unwrap();
    let local = listener.local_addr().unwrap();
    let mut first = TcpStream::connect(local).unwrap();
    let (a, peer) = listener.accept().unwrap();
    let mut second = TcpStream::connect(local).unwrap();
    let (mut b, _) = listener.accept().unwrap();
    first
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    let s = Sampler::default().sample(Page::Connections, true).unwrap();
    let me = s.by_pid(std::process::id()).unwrap();
    let target = s
        .connections
        .iter()
        .find(|c| c.id.local == local && c.id.remote == peer && c.owners == [me.key])
        .unwrap();
    assert!(target.can_disconnect());
    target.disconnect().unwrap();
    assert!(target.disconnect().is_err());
    let mut byte = [0];
    let read = first.read(&mut byte);
    assert!(
        matches!(read, Ok(0))
            || read.is_err_and(|e| e.kind() == std::io::ErrorKind::ConnectionReset)
    );
    second.write_all(b"b").unwrap();
    b.read_exact(&mut byte).unwrap();
    assert_eq!(&byte, b"b");
    assert!(listener.local_addr().is_ok());
    drop(a);
}

#[test]
#[ignore = "only for the QEMU fixture with a disposable NVMe controller"]
fn read_emulated_nvme() {
    let serial = std::fs::read_to_string("/sys/class/nvme/nvme0/serial").unwrap();
    assert_eq!(serial.trim(), "TASKER-TEST-NVME");
    let health = tasker::linux::read_smart("nvme0n1").unwrap();
    assert_eq!(health.warnings, 0);
    assert!(health.spare <= 100);
    assert!(health.temperature.is_some());
}

#[test]
fn targeted_tcp_and_socket_path_follow_the_local_owner() {
    use tasker::linux::SamplePlan;
    use tasker::view::{SocketColumn, socket_cell};
    let mut sampler = Sampler::default();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let mut client = TcpStream::connect(addr).unwrap();
    let (mut server, peer) = listener.accept().unwrap();
    let start = sampler.sample(Page::Processes, false).unwrap();
    let me = start.by_pid(std::process::id()).unwrap();
    let plan = SamplePlan {
        page: Page::Processes,
        tcp: false,
        gpu: false,
        drm: false,
        clients: false,
        selected: Some(me.key),
        history_only: false,
    };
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
        let p = s.process(me.key).unwrap();
        let traffic = p.usage.tcp.expect("per-PID TCP measurements");
        assert!(traffic.input > 0. && traffic.output > 0.);
        let conn = s
            .connections
            .iter()
            .find(|c| c.id.local == addr && c.id.remote == peer)
            .unwrap();
        assert_eq!(
            socket_cell(conn, SocketColumn::Path, &s),
            std::env::current_exe().unwrap().to_string_lossy()
        );
        assert_eq!(conn.owners, vec![me.key]);
    }
    let table = SocketTable::default();
    assert!(!table.columns().contains(&SocketColumn::Path));
    drop(client);
    drop(server);
    let s = sampler.sample_plan(plan).unwrap();
    assert!(
        !s.connections
            .iter()
            .any(|c| c.id.local == addr && c.id.remote == peer)
    );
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
        && c.owners.contains(&me.key)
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

#[test]
fn minimized_card_reads_only_the_requested_task_and_checks_start_time() {
    use tasker::linux::SamplePlan;
    let mut sampler = Sampler::default();
    let start = sampler.sample(Page::Processes, false).unwrap();
    let key = start.by_pid(std::process::id()).unwrap().key;
    let plan = SamplePlan {
        page: Page::Processes,
        selected: Some(key),
        history_only: true,
        gpu: false,
        clients: false,
        tcp: false,
        drm: false,
    };
    let hidden = sampler.sample_plan(plan).unwrap();
    assert_eq!(hidden.processes.len(), 1);
    assert_eq!(hidden.processes[0].key, key);
    assert!(hidden.processes[0].usage.rss > 0);
    let expired = sampler
        .sample_plan(SamplePlan {
            selected: Some(tasker::linux::ProcessKey {
                start: key.start + 1,
                ..key
            }),
            ..plan
        })
        .unwrap();
    assert!(expired.processes.is_empty());
    let restored = sampler
        .sample_plan(SamplePlan {
            history_only: false,
            ..plan
        })
        .unwrap();
    assert!(restored.process(key).is_some());
}
