use super::Gpu;
use crate::linux::{number, read_trim};
use std::path::Path;

fn temperature(millidegrees: Option<u64>) -> Option<f64> {
    millidegrees
        .map(|v| v as f64 / 1000.)
        .filter(|v| *v > 0. && *v < 200.)
}

pub(super) fn read(g: &mut Gpu, hw: &Path) {
    let get = |key: &str| number(hw.join(key));
    g.temp = temperature(get("temp1_input"));
    g.watts = get("power1_average")
        .or_else(|| get("power1_input"))
        .map(|p| p as f64 / 1e6);
    g.power_cap = get("power1_cap").map(|v| v as f64 / 1e6);
    g.fan_rpm = get("fan1_input");
    if g.mhz.is_none() {
        g.mhz = get("freq1_input").map(|v| v / 1_000_000);
    }
    g.memory_mhz = get("freq2_input").map(|v| v / 1_000_000);
    if read_trim(hw.join("temp2_label")).eq_ignore_ascii_case("junction") {
        g.hotspot = temperature(get("temp2_input"));
    }
    if read_trim(hw.join("in0_label")).eq_ignore_ascii_case("vddgfx") {
        g.voltage = get("in0_input")
            .map(|n| n as f64 / 1000.)
            .filter(|n| *n > 0. && *n < 5.);
    }
    if read_trim(hw.join("temp3_label")).eq_ignore_ascii_case("mem") {
        g.memory_temp = temperature(get("temp3_input"));
    }
}
