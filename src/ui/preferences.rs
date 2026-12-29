use super::*;
use crate::profile;
use std::path::PathBuf;

pub(super) struct Preferences {
    path: Option<PathBuf>,
    pub size: (i32, i32),
    pub mini: bool,
    pub saved_columns: bool,
    pub palette: usize,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            path: None,
            size: (START_WIDTH, START_HEIGHT),
            mini: false,
            saved_columns: false,
            palette: 0,
        }
    }
}
impl App {
    pub fn configured(portable: bool) -> Self {
        let mut app = Self::new(Page::Processes, 1000, false, 1.);
        if !portable && let Some(path) = profile::home().map(|p| p.join("tasker/settings")) {
            if let Ok(data) = std::fs::read_to_string(&path) {
                app.restore(&data);
            }
            app.views.prefs.path = Some(path);
        }
        app
    }
    fn restore(&mut self, data: &str) {
        for (k, v) in data.lines().filter_map(|s| s.split_once('=')) {
            match k {
                "light" => self.light = v == "true",
                "english" => tasker::lang::set(v == "true"),
                "palette" => {
                    self.views.prefs.palette = v
                        .parse()
                        .ok()
                        .filter(|n: &usize| *n < 4)
                        .unwrap_or_default()
                }
                "width" => self.views.prefs.size.0 = dimension(v, MIN_WIDTH, START_WIDTH),
                "height" => self.views.prefs.size.1 = dimension(v, MIN_HEIGHT, START_HEIGHT),
                "interval" => {
                    self.interval = crate::parse_interval(Some(v.into())).unwrap_or(self.interval);
                }
                "zoom" => {
                    self.zoom = crate::parse_scale(Some(v.into())).unwrap_or(self.zoom);
                }
                _ => self.restore_tables(k, v),
            }
        }
    }
    fn restore_tables(&mut self, k: &str, v: &str) {
        match k {
            "sort" => self.tasks.by = choice(v, &Column::ALL, self.tasks.by),
            "descending" => self.tasks.descending = v == "true",
            "net_sort" => self.net.by = choice(v, &SocketColumn::ALL, self.net.by),
            "net_descending" => self.net.descending = v == "true",
            "path" => self.net.show_path = v == "true",
            "columns" => {
                self.restore_columns(v);
            }
            _ => {}
        }
    }
    fn settings(&self) -> String {
        let t = &self.tasks;
        let n = &self.net;
        let columns = t
            .columns
            .iter()
            .map(|c| format!("{c:?}"))
            .collect::<Vec<_>>()
            .join(",");
        let (w, h) = self.views.prefs.size;
        format!(
            "width={w}\nheight={h}\nlight={}\nenglish={}\npalette={}\nzoom={}\ninterval={}\ncolumns={columns}\nsort={:?}\ndescending={}\nnet_sort={:?}\nnet_descending={}\npath={}\n",
            self.light,
            tasker::lang::english(),
            self.views.prefs.palette,
            self.zoom,
            self.interval,
            t.by,
            t.descending,
            n.by,
            n.descending,
            n.show_path
        )
    }
    pub fn save(&self) {
        if !self.views.prefs.mini
            && let Some(path) = &self.views.prefs.path
            && let Err(e) = profile::write(path, &self.settings())
        {
            eprintln!("Tasker · {} · {e}", path.display());
        }
    }
    pub fn initial_size(&self) -> (i32, i32) {
        self.views.prefs.size
    }
    pub fn minimum(&self) -> (i32, i32) {
        if self.views.prefs.mini {
            (410, 68)
        } else {
            (MIN_WIDTH, MIN_HEIGHT)
        }
    }
    pub fn is_mini(&self) -> bool {
        self.views.prefs.mini
    }
}
fn dimension(v: &str, min: i32, default: i32) -> i32 {
    v.parse()
        .ok()
        .filter(|x| (min..=8192).contains(x))
        .unwrap_or(default)
}
fn choice<T: Copy + std::fmt::Debug>(v: &str, options: &[T], default: T) -> T {
    options
        .iter()
        .copied()
        .find(|c| format!("{c:?}") == v)
        .unwrap_or(default)
}

impl App {
    fn restore_columns(&mut self, v: &str) {
        let mut columns = vec![Column::Name];
        for name in v.split(',') {
            let col = choice(name, &Column::ALL, Column::Name);
            if !columns.contains(&col) {
                columns.push(col)
            }
        }
        if v.split(',').any(|s| s == "Name") || columns.len() > 1 {
            self.views.prefs.saved_columns = true;
            self.tasks.columns = columns
        }
    }
}

#[cfg(test)]
mod tests;
