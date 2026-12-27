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
    const COLUMNS: [(&str, i32); Self::ALL.len()] = [
        ("Процесс", 177),      // Name
        ("PID", 80),           // Pid
        ("Владелец", 100),     // User
        ("CPU", 73),           // Cpu
        ("Память", 95),        // Ram
        ("GPU", 73),           // Gpu
        ("Память GPU", 107),   // GpuMemory
        ("Чтение", 100),       // Read
        ("Запись", 100),       // Write
        ("Сеть TCP", 100),     // Tcp
        ("Состояние", 106),    // State
        ("Потоки", 84),        // Threads
        ("PPID", 80),          // Parent
        ("Nice", 60),          // Nice
        ("Вирт. память", 120), // Virtual
    ];
    pub fn label(self) -> &'static str {
        Self::COLUMNS[self as usize].0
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
    const COLUMNS: [(&str, i32); Self::ALL.len()] = [
        ("Процесс", 175),         // Process
        ("PID", 83),              // Pid
        ("Путь к процессу", 236), // Path
        ("Протокол", 96),         // Protocol
        ("Локальный IP", 144),    // Local
        ("Порт", 69),             // Port
        ("Удалённый IP", 144),    // Remote
        ("Порт", 69),             // PeerPort
        ("Состояние", 136),       // State
        ("Приём", 101),           // Recv
        ("Отдача", 101),          // Sent
    ];
    pub fn label(self) -> &'static str {
        Self::COLUMNS[self as usize].0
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
