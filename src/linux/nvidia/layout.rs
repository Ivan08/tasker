const POLL_CLOCK: u64 = 1;
const POLL_PERF: u64 = 2;
const POLL_POWER: u64 = 8;
const POLL_THERMAL: u64 = 16;
const POLL_FAN: u64 = 64;
const POLL_CLIENTS: u64 = 128;

// Member offsets in NV00DE_SHARED_DATA. The driver occasionally backports
// changes within a release series. Never interpret an unknown driver layout.
#[derive(Clone, Copy)]
pub(super) struct Layout {
    pub series: u32,
    pub len: usize,
    pub pma: usize,
    pub clock: usize,
    pub perf: usize,
    pub state: usize,
    pub power: usize,
    pub fan: Option<usize>,
    pub clients: Option<usize>,
}

impl Layout {
    pub fn new(version: &str) -> Option<Self> {
        let mut parts = version.split('.');
        let series = parts.next()?.parse::<u32>().ok()?;
        let minor = parts.next()?.parse::<u32>().ok()?;

        let (len, perf, state, power) = offsets(series, minor)?;
        Some(Self {
            series,
            len,
            perf,
            state,
            power,
            pma: match series {
                550 | 555 => 0,
                560 => 32,
                _ => 16,
            },
            clock: if series >= 560 { 72 } else { 32 },
            fan: (series >= 575).then_some(power + 112),
            clients: (series >= 590).then_some(power + 184),
        })
    }

    pub fn polls(self) -> u64 {
        let mut mask = POLL_CLOCK | POLL_PERF | POLL_POWER | POLL_THERMAL;
        if self.fan.is_some() {
            mask |= POLL_FAN;
        }
        if self.clients.is_some() {
            mask |= POLL_CLIENTS;
        }
        mask
    }
}

// Offsets checked against NVIDIA’s release tags. Refuse unknown versions.
fn offsets(series: u32, minor: u32) -> Option<(usize, usize, usize, usize)> {
    Some(match series {
        550 => (320, 72, 192, 280),
        555 => (368, 72, 224, 312),
        560 => (392, 112, 264, 352),
        565 => (448, 112, 264, 352),
        570 => (464, 112, 264, 368),
        575 => (2464, 1976, 2128, 2280),

        _ => recent_offsets(series, minor)?,
    })
}

fn recent_offsets(series: u32, minor: u32) -> Option<(usize, usize, usize, usize)> {
    Some(match series {
        580 if minor < 159 => (2600, 1976, 2264, 2416),
        580 => (2608, 1976, 2264, 2424),
        590 => (3144, 1992, 2280, 2432),
        595 if minor < 71 => (3144, 1992, 2280, 2432),
        595 | 610 => (3152, 1992, 2280, 2440),
        615 | 620 | 621 => (3184, 1992, 2280, 2472),
        _ => return None,
    })
}
