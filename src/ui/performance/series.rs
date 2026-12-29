use super::*;
use tasker::lang::tr;

impl App {
    pub(super) fn chart_series(&self, key: &Device) -> (LineRef<'_>, LineRef<'_>) {
        let s = &self.snap.system;
        match key {
            Device::Cpu => (
                self.history.line(Series::Cpu),
                if self.views.kernel {
                    self.history.line(Series::Kernel)
                } else {
                    None
                },
            ),
            Device::Memory => (
                self.history.line(Series::Memory),
                if s.memory.swap > 0 {
                    self.history.line(Series::Swap)
                } else {
                    None
                },
            ),
            Device::Gpu(id) => {
                let vram = s
                    .gpus
                    .iter()
                    .find(|g| g.name == *id)
                    .is_some_and(|g| g.vram.is_some());
                (
                    self.history.devices.get(key),
                    self.history.tracks.get(key).map(|p| &p[usize::from(vram)]),
                )
            }
            Device::Disk(_) | Device::Network(_) => self
                .history
                .tracks
                .get(key)
                .map_or((None, None), |pair| (Some(&pair[0]), Some(&pair[1]))),
            _ => (self.history.devices.get(key), None),
        }
    }

    pub(super) fn waiting_for_device(&self, key: &Device) -> &'static str {
        let s = &self.snap.system;
        match key {
            Device::Gpu(id) if s.gpus.iter().any(|g| g.name == *id && g.sleeping) => {
                tr("Видеокарта в режиме сна")
            }
            Device::Gpu(_) => tr("Показания загрузки пока недоступны"),
            _ => tr("Собираем первые показания…"),
        }
    }
}
