use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command};
use std::time::{Duration, Instant};
use tasker::linux::{
    Page, Sampler,
    actions::{Action, affinity},
};

mod network;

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

    wait_for_stop(&mut sampler, key);
    Action::Resume.apply(key).unwrap();
    Action::Terminate.apply(key).unwrap();
    let status = child.0.wait().unwrap();
    assert_eq!(
        std::os::unix::process::ExitStatusExt::signal(&status),
        Some(libc::SIGTERM)
    );
    assert!(Action::Kill.apply(key).is_err());
}

fn wait_for_stop(sampler: &mut Sampler, key: tasker::linux::ProcessKey) {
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
