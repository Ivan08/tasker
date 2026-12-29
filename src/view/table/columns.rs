#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum Column {
    Name,
    Pid,
    User,
    Cpu,
    Ram,
    Gpu,
    GpuMemory,
    Read,
    Write,
    Tcp,
    State,
    Threads,
    Parent,
    Nice,
    Virtual,
}

impl Column {
    pub const ALL: [Self; 15] = [
        Self::Name,
        Self::Pid,
        Self::User,
        Self::Cpu,
        Self::Ram,
        Self::Gpu,
        Self::GpuMemory,
        Self::Read,
        Self::Write,
        Self::Tcp,
        Self::State,
        Self::Threads,
        Self::Parent,
        Self::Nice,
        Self::Virtual,
    ];

    // Indexed by discriminant in the same order as ALL.
    const COLUMNS: [((&str, &str), i32); Self::ALL.len()] = [
        (("Процесс", "Process"), 177),             // Name
        (("PID", "PID"), 80),                      // Pid
        (("Владелец", "Owner"), 100),              // User
        (("CPU", "CPU"), 73),                      // Cpu
        (("Память", "Memory"), 95),                // Ram
        (("GPU", "GPU"), 73),                      // Gpu
        (("Память GPU", "GPU memory"), 107),       // GpuMemory
        (("Чтение", "Read"), 100),                 // Read
        (("Запись", "Write"), 100),                // Write
        (("Сеть TCP", "TCP network"), 100),        // Tcp
        (("Состояние", "State"), 106),             // State
        (("Потоки", "Threads"), 84),               // Threads
        (("PPID", "PPID"), 80),                    // Parent
        (("Nice", "Nice"), 60),                    // Nice
        (("Вирт. память", "Virtual memory"), 120), // Virtual
    ];
    pub fn label(self) -> &'static str {
        let (ru, en) = Self::COLUMNS[self as usize].0;
        crate::lang::select(ru, en)
    }
    pub fn width(self) -> i32 {
        Self::COLUMNS[self as usize].1
    }
    pub fn right(self) -> bool {
        !matches!(self, Self::Name | Self::User | Self::State)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SocketColumn {
    Process,
    Pid,
    Path,
    Protocol,
    Local,
    Port,
    Remote,
    PeerPort,
    State,
    Recv,
    Sent,
}

impl SocketColumn {
    pub const ALL: [Self; 11] = [
        Self::Process,
        Self::Pid,
        Self::Path,
        Self::Protocol,
        Self::Local,
        Self::Port,
        Self::Remote,
        Self::PeerPort,
        Self::State,
        Self::Recv,
        Self::Sent,
    ];

    // Indexed by discriminant in the same order as ALL.
    const COLUMNS: [((&str, &str), i32); Self::ALL.len()] = [
        (("Процесс", "Process"), 175),              // Process
        (("PID", "PID"), 83),                       // Pid
        (("Путь к процессу", "Process path"), 236), // Path
        (("Протокол", "Protocol"), 96),             // Protocol
        (("Локальный IP", "Local IP"), 144),        // Local
        (("Порт", "Port"), 69),                     // Port
        (("Удалённый IP", "Remote IP"), 144),       // Remote
        (("Порт", "Port"), 69),                     // PeerPort
        (("Состояние", "State"), 136),              // State
        (("Приём", "Receive"), 101),                // Recv
        (("Отдача", "Send"), 101),                  // Sent
    ];
    pub fn label(self) -> &'static str {
        let (ru, en) = Self::COLUMNS[self as usize].0;
        crate::lang::select(ru, en)
    }
    pub fn width(self) -> i32 {
        Self::COLUMNS[self as usize].1
    }
    pub fn right(self) -> bool {
        matches!(
            self,
            Self::Pid | Self::Port | Self::PeerPort | Self::Recv | Self::Sent
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn metadata_matches_column_order() {
        for (i, column) in Column::ALL.into_iter().enumerate() {
            assert_eq!(column as usize, i);
            assert!(column.width() > 0 && !column.label().is_empty());
        }
        for (i, column) in SocketColumn::ALL.into_iter().enumerate() {
            assert_eq!(column as usize, i);
            assert!(column.width() > 0 && !column.label().is_empty());
        }
        assert_eq!(Column::Read.label(), "Чтение");
        assert_eq!(SocketColumn::Path.label(), "Путь к процессу");
        assert_eq!(Column::GpuMemory.width(), 107);
    }
}
