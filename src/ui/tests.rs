//! Exercise the real framebuffer renderer without depending on a display server.
use super::*;
use kbvm::syms as k;
use linux::{Gpu, GpuUsage, Identity, Process, Resources};
use std::sync::Arc;

mod animation;
mod controls;
mod devices;
mod focus;
mod inspector;
mod management;
mod selection;
mod snapshots;

fn test_gpu() -> Gpu {
    Gpu {
        name: "card1".into(),
        model: "Ускоритель".into(),
        driver: "amdgpu".into(),
        busy: Some(31.5),
        mem_busy: Some(12.),
        watts: Some(33.),
        mhz: Some(900),
        vram: Some(8 << 30),
        vram_used: Some(234 << 20),
        temp: Some(55.),
        engines: vec![("gfx".into(), 29.)],
        clients: [(
            4,
            GpuUsage {
                busy: Some(29.),
                memory: Some(32 << 20),
            },
        )]
        .into(),
        ..Default::default()
    }
}

fn frame(page: Page) -> Snapshot {
    let processes: Vec<Process> = (1..=5)
        .map(|pid| Process {
            key: ProcessKey { pid, start: 10 },
            identity: Arc::new(Identity {
                name: format!("Тестовый процесс {pid}"),
                user: "test".into(),
                kernel: pid == 1,
                ..Default::default()
            }),
            usage: Resources {
                rss: u64::from(pid) * (1 << 20),
                ..Default::default()
            },
            ..Default::default()
        })
        .collect();
    let mut system = System {
        processes: processes.len(),
        gpus: vec![test_gpu()],
        ..Default::default()
    };
    system.memory.total = 32 << 30;
    system.memory.available = 28 << 30;
    Snapshot {
        page,
        at: Instant::now(),
        processes,
        connections: vec![],
        system,
        warning: None,
    }
}

fn paint(app: &mut App, w: u32, h: u32, scale: f32) {
    let mut pixels = vec![0; (w * h * 4) as usize];
    app.paint(&mut pixels, w, h, scale);
    assert!(
        pixels
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[..] != pixels[0..4])
    );
    assert!(
        app.hits
            .iter()
            .any(|h| h.cmd == Cmd::Window(WindowOp::Page(Page::Performance)))
    );
}

fn hit_rect(app: &App, cmd: Cmd) -> Rect {
    app.hits
        .iter()
        .find(|h| h.cmd == cmd)
        .unwrap_or_else(|| panic!("missing {cmd:?}"))
        .rect
}
fn click(app: &mut App, cmd: Cmd) {
    let hit = hit_rect(app, cmd);
    app.motion(hit.cx(), hit.mid());
    app.press(1, Mods::default());
    app.release();
}

fn press_key(app: &mut App, sym: kbvm::Keysym) {
    app.key(Key {
        sym,
        ch: None,
        code: 0,
        mods: Mods::default(),
    });
}

fn inspect_frame(at: Instant, n: u64) -> Snapshot {
    let mut snap = frame(Page::Processes);
    snap.at = at;
    snap.processes[4].usage = Resources {
        cpu: n as f64,
        rss: (20 + n) << 20,
        io: Some(linux::Rates {
            input: n as f64 * 1024.,
            output: 100.,
        }),
        tcp: Some(linux::Rates {
            input: 30.,
            output: n as f64 * 2048.,
        }),
        gpu: Some(n as f64 * 2.),
        gpu_memory: Some((100 + n) << 20),
    };
    snap
}
