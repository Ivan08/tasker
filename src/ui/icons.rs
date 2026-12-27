use super::canvas::{Canvas, Color, Rect, mix, rect};
mod shapes;
mod vector;

pub use shapes::Icon;

impl Canvas<'_> {
    pub fn icon(&mut self, icon: Icon, r: Rect, color: Color) {
        let side = self.px(r.w.min(r.h));
        let x = self.px(r.cx()) - side / 2;
        let y = self.px(r.mid()) - side / 2;
        let stride = self.pix.width() as i32;
        if !(8..=64).contains(&side)
            || x < 0
            || y < 0
            || x + side > stride
            || y + side > self.pix.height() as i32
            || icon == Icon::Mark
        {
            self.vector_icon(icon, r, color);
            return;
        }

        self.blit_icon(icon, rect(x, y, side, side), color);
    }
    fn blit_icon(&mut self, icon: Icon, bounds: Rect, color: Color) {
        let (x, y, side) = (bounds.x, bounds.y, bounds.w);
        let stride = self.pix.width() as i32;
        let key = (icon, side, color);
        if !self.fonts.icons.contains_key(&key) {
            if self.fonts.icons.len() >= 160 {
                self.fonts.icons.clear()
            }
            let mut data = vec![0; (side * side * 4) as usize];
            let mut icon_layer =
                Canvas::new(&mut data, side as u32, side as u32, 1., self.fonts, self.t);
            icon_layer.vector_icon(icon, icon_layer.size, color);
            self.fonts.icons.insert(key, data);
        }
        let data = &self.fonts.icons[&key];
        let dest = self.pix.data_mut().as_chunks_mut::<4>().0;
        for (dy, src) in data
            .as_chunks::<4>()
            .0
            .chunks_exact(side as usize)
            .enumerate()
        {
            let start = ((y + dy as i32) * stride + x) as usize;
            for (p, s) in dest[start..start + side as usize].iter_mut().zip(src) {
                if s[3] == 0 {
                    continue;
                }
                let a = 255 - u32::from(s[3]);
                for i in 0..3 {
                    p[i] = (u32::from(s[i]) + (u32::from(p[i]) * a + 127) / 255) as u8;
                }
            }
        }
    }

    pub fn app_icon(&mut self, name: &str, kernel: bool, r: Rect, bg: Color) {
        let t = self.t;
        if name == "tasker" {
            self.icon(Icon::Mark, r, 0);
            return;
        }
        let (icon, c) = if kernel {
            (Icon::Cpu, t.muted)
        } else {
            self.process_icon(name)
        };
        self.round(r, 5, mix(bg, c, 0.15));
        let size = r.h * 3 / 4;
        self.icon(
            icon,
            rect(r.cx() - size / 2, r.mid() - size / 2, size, size),
            c,
        );
    }

    fn process_icon(&self, name: &str) -> (Icon, Color) {
        let t = self.t;
        let lower = name.to_ascii_lowercase();
        let has = |s: &[&str]| s.iter().any(|key| lower.contains(key));
        if has(&["firefox", "floorp", "brave", "zen-bin"]) {
            (Icon::Globe, t.orange)
        } else if has(&["chrome", "chromium", "browser", "webkit", "edge"]) {
            (Icon::Globe, t.blue)
        } else if has(&[
            "code", "python", "cargo", "rustc", "node", "java", "codex", "vim", "clang", "idea",
        ]) {
            (Icon::Code, t.violet)
        } else if has(&["bash", "shell", "term", "ssh", "zsh", "fish", "tmux"]) {
            (Icon::Terminal, t.green)
        } else if has(&[
            "systemd", "daemon", "dbus", "dconf", "portal", "worker", "service",
        ]) {
            (Icon::Gear, t.muted)
        } else if has(&["wire", "pulse", "audio", "spotify", "vlc", "music"]) {
            (Icon::Music, t.pink)
        } else if has(&["net", "vpn", "proxy", "dns", "wpa", "curl"]) {
            (Icon::Network, t.green)
        } else if has(&["nautilus", "dolphin", "thunar", "files"]) {
            (Icon::Folder, t.orange)
        } else {
            let hash = lower.bytes().fold(0usize, |sum, c| {
                sum.wrapping_mul(31).wrapping_add(c as usize)
            });
            let colors = [t.orange, t.blue, t.green, t.pink, t.accent, t.violet];
            (Icon::Window, colors[hash % colors.len()])
        }
    }
}
