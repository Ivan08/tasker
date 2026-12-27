use super::*;
use std::fs;
struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fixture() -> Temp {
    // A private miniature sysfs with no dependency on the host's hardware.
    let base = std::env::temp_dir().join(format!(
        "tasker-gpu-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&base).unwrap();
    fs::create_dir(base.join("power")).unwrap();
    fs::create_dir(base.join("hwmon")).unwrap();

    Temp(base)
}

fn amdgpu(base: &std::path::Path) -> Card {
    let write = |name: &str, value: &str| fs::write(base.join(name), value).unwrap();
    for (name, value) in [
        ("gpu_busy_percent", "84\n"),
        ("mem_busy_percent", "51"),
        ("mem_info_vram_total", "8589934592"),
        ("mem_info_vram_used", "2147483648"),
        ("current_link_width", "8"),
        ("current_link_speed", "16.0 GT/s PCIe\n"),
        ("hwmon/temp1_input", "68250"),
        ("hwmon/temp2_label", "junction"),
        ("hwmon/temp2_input", "82300"),
        ("hwmon/temp3_label", "mem"),
        ("hwmon/temp3_input", "70000"),
        ("hwmon/power1_average", "121000000"),
        ("hwmon/power1_cap", "250000000"),
        ("hwmon/freq1_input", "2100000000"),
        ("hwmon/fan1_input", "1870"),
        ("hwmon/in0_label", "vddgfx"),
        ("hwmon/in0_input", "930"),
    ] {
        write(name, value);
    }
    Card {
        info: Gpu {
            name: "card0".into(),
            driver: "amdgpu".into(),
            ..Default::default()
        },
        hwmon: Some(base.join("hwmon")),
        base: base.to_owned(),
        minor: None,
        nv: None,
        retry: None,
        last_link: None,
        rc6: None,
    }
}
#[test]
fn amdgpu_sysfs_and_suspension() {
    let dir = fixture();
    let mut card = amdgpu(&dir.0);
    let write = |name: &str, value: &str| fs::write(dir.0.join(name), value).unwrap();
    let g = card.read(Instant::now(), true);
    assert_eq!(g.vendor(), "AMD");
    assert_eq!(
        (g.busy, g.mem_busy, g.memory_percent()),
        (Some(84.), Some(51.), Some(25.))
    );
    assert_eq!((g.watts, g.power_cap), (Some(121.), Some(250.)));
    assert_eq!(
        (g.temp, g.hotspot, g.memory_temp),
        (Some(68.25), Some(82.3), Some(70.))
    );
    assert_eq!(g.voltage, Some(0.93));
    assert_eq!(g.fan_rpm, Some(1870));
    assert_eq!(g.mhz, Some(2100));
    assert_eq!(g.pcie.as_deref(), Some("16 GT/s ×8"));
    write("gpu_busy_percent", "101");
    write("hwmon/temp1_input", "-1");
    write("hwmon/temp2_label", "external");
    let g = card.read(Instant::now(), false);
    assert!(g.busy.is_none() && g.temp.is_none() && g.hotspot.is_none());
    write("power/runtime_status", "suspended");
    let g = card.read(Instant::now(), true);
    assert!(g.sleeping && g.pcie.is_none() && g.mem_busy.is_none() && g.watts.is_none());
}

#[test]
fn clients_keep_busiest_engine_and_sum_memory_across_devices() {
    let mut tasks = [Process::default(), Process::default()];
    tasks[0].key.pid = 12;
    tasks[1].key.pid = 20;
    let card = |busy, memory| Gpu {
        clients: [(
            20,
            GpuUsage {
                busy: Some(busy),
                memory: Some(memory),
            },
        )]
        .into(),
        ..Default::default()
    };
    assign(&[card(60., 100), card(34., 150)], &mut tasks);
    assert_eq!(tasks[1].usage.gpu, Some(60.));
    assert_eq!(tasks[1].usage.gpu_memory, Some(250));
    assert_eq!(tasks[0].usage.gpu, None);
}
