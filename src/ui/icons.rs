use super::canvas::{Canvas, Color, Rect, mix, rect};
use tiny_skia::PathBuilder;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Mark,
    Search,
    Tasks,
    Activity,
    Network,
    Pause,
    Play,
    Down,
    Left,
    Right,
    Details,
    Tree,
    Grid,
    List,
    Map,
    Minimize,
    Maximize,
    Restore,
    Close,
    Check,
    Sun,
    Moon,
    Copy,
    More,
    User,
    Users,
    Filter,
    Columns,
    Cpu,
    Memory,
    Disk,
    Gpu,
    Power,
    Computer,
    Terminal,
    Globe,
    Folder,
    Window,
    Code,
    Gear,
    Music,
    Refresh,
    Info,
    Stop,
    Target,
    ArrowUp,
    ArrowDown,
    Keyboard,
    Link,
}

impl Canvas<'_> {
    pub(super) fn vector_icon(&mut self, icon: Icon, r: Rect, c: Color) {
        use Icon::*;
        let k = r.w.min(r.h) as f32 / 24.;
        if k <= 0. {
            return;
        }
        let x = r.cx() as f32 - 12. * k;
        let y = r.mid() as f32 - 12. * k;
        let mut b = PathBuilder::new();
        macro_rules! path { ($( $a:literal,$v:literal );+ $(;)?) => {{
            let mut first=true;
            $(if first {b.move_to(x+k*$a as f32,y+k*$v as f32);} else {b.line_to(x+k*$a as f32,y+k*$v as f32);} first=false;)+
            let _=first;
        }}}
        let mut ring = |xx: f32, yy: f32, rr: f32| {
            if let Some(p) = PathBuilder::from_circle(x + xx * k, y + yy * k, rr * k) {
                self.stroke(&p, c, (1.8 * k).max(1.));
            }
        };
        match icon {
            Mark => {
                self.round(r, r.w / 4, 0x307bec);
                let mut p = PathBuilder::new();
                p.move_to(x + 4. * k, y + 12.5 * k);
                for (a, v) in [(7.5, 12.5), (10., 6.), (14., 18.), (16.5, 11.), (20., 11.)] {
                    p.line_to(x + a * k, y + v * k);
                }
                self.stroke(&p.finish().unwrap(), 0xffffff, 2.1 * k);
                return;
            }
            Search => {
                ring(10.3, 10.3, 6.8);
                path!(15,15;21,21);
            }
            Activity => path!(2,12;7,12;10,4;14,20;17,12;22,12),
            Tasks => {
                path!(3,3;21,3;21,21;3,21;3,3);
                path!(8,16;8,12);
                path!(12,16;12,8);
                path!(16,16;16,10);
            }
            Network => {
                ring(5., 12., 2.8);
                ring(18., 5., 2.8);
                ring(18., 19., 2.8);
                path!(8,11;15,6);
                path!(8,13;15,18);
            }
            Pause => {
                path!(8,5;8,19);
                path!(16,5;16,19);
            }
            Play => path!(6,4;19,12;6,20;6,4),
            Down => path!(6,9;12,15;18,9),
            Right => path!(9,6;15,12;9,18),
            Left => path!(15,6;9,12;15,18),
            ArrowUp => {
                path!(5,11;12,4;19,11);
                path!(12,5;12,20);
            }
            ArrowDown => {
                path!(5,13;12,20;19,13);
                path!(12,19;12,4);
            }
            Details | Window => {
                path!(3,4;21,4;21,20;3,20;3,4);
                if icon == Details {
                    path!(15,4;15,20);
                } else {
                    path!(3,9;21,9);
                }
            }
            Columns => {
                path!(3,4;21,4;21,20;3,20;3,4);
                path!(9,4;9,20);
                path!(15,4;15,20);
            }
            Tree => {
                path!(5,3;5,18;11,18);
                path!(5,8;11,8);
                path!(13,5;20,5;20,11;13,11;13,5);
                path!(13,15;20,15;20,21;13,21;13,15);
            }
            Grid => {
                path!(3,3;10,3;10,10;3,10;3,3);
                path!(14,3;21,3;21,10;14,10;14,3);
                path!(3,14;10,14;10,21;3,21;3,14);
                path!(14,14;21,14;21,21;14,21;14,14);
            }
            List => {
                path!(8,5;21,5);
                path!(8,12;21,12);
                path!(8,19;21,19);
                path!(3,5;4,5);
                path!(3,12;4,12);
                path!(3,19;4,19);
            }
            Map => {
                path!(3,4;21,4;21,20;3,20;3,4);
                path!(12,4;12,20);
                path!(12,12;21,12);
            }
            Minimize => path!(5,12;19,12),
            Maximize => path!(5,5;19,5;19,19;5,19;5,5),
            Restore => {
                path!(4,9;15,9;15,20;4,20;4,9);
                path!(9,9;9,4;20,4;20,15;15,15);
            }
            Close => {
                path!(5,5;19,19);
                path!(5,19;19,5);
            }
            Check => path!(4,12;10,18;20,6),
            Sun | Gear => {
                ring(12., 12., if icon == Sun { 4.5 } else { 6.5 });
                if icon == Gear {
                    ring(12., 12., 2.);
                }
                for i in 0..8 {
                    let (sn, cs) = (std::f32::consts::FRAC_PI_4 * i as f32).sin_cos();
                    b.move_to(x + (12. + sn * 7.) * k, y + (12. + cs * 7.) * k);
                    b.line_to(x + (12. + sn * 10.) * k, y + (12. + cs * 10.) * k);
                }
            }
            Moon => {
                b.move_to(x + k * 20., y + k * 14.);
                b.cubic_to(
                    x + k * 17.,
                    y + k * 24.,
                    x - k * 2.,
                    y + k * 20.,
                    x + k * 5.,
                    y + k * 7.,
                );
                b.line_to(x + k * 10., y + k * 3.);
                b.cubic_to(
                    x + k * 8.,
                    y + k * 11.,
                    x + k * 13.,
                    y + k * 16.,
                    x + k * 20.,
                    y + k * 14.,
                );
            }
            Copy => {
                path!(8,8;21,8;21,21;8,21;8,8);
                path!(4,15;3,15;3,3;15,3;15,4);
            }
            More => {
                for v in [5, 12, 19] {
                    self.dot((x + k * v as f32).round() as i32, r.mid(), 1.7 * k, c);
                }
                return;
            }
            User | Users => {
                ring(10., 7.5, 3.8);
                b.move_to(x + 3. * k, y + 20. * k);
                b.cubic_to(
                    x + 3. * k,
                    y + 12. * k,
                    x + 17. * k,
                    y + 12. * k,
                    x + 17. * k,
                    y + 20. * k,
                );
                if icon == Users {
                    path!(17,4;20,7;17,11);
                    path!(19,15;21,18;21,20);
                }
            }
            Filter => {
                path!(3,6;21,6);
                path!(6,12;18,12);
                path!(9,18;15,18);
            }
            Cpu => {
                path!(5,5;19,5;19,19;5,19;5,5);
                path!(9,9;15,9;15,15;9,15;9,9);
                for a in [8., 12., 16.] {
                    for (p, q) in [(2., 5.), (19., 22.)] {
                        b.move_to(x + a * k, y + p * k);
                        b.line_to(x + a * k, y + q * k);
                        b.move_to(x + p * k, y + a * k);
                        b.line_to(x + q * k, y + a * k);
                    }
                }
            }
            Memory => {
                path!(2,6;22,6;22,16;2,16;2,6);
                path!(6,10;6,12);
                path!(10,10;10,12);
                path!(14,10;14,12);
                path!(18,10;18,12);
                path!(5,19;10,19);
                path!(14,19;19,19);
            }
            Disk => {
                path!(2,14;6,5;18,5;22,14;22,19;2,19;2,14;22,14);
                path!(6,16;7,16);
            }
            Gpu => {
                path!(2,5;22,5;22,17;2,17;2,5);
                ring(8., 11., 3.);
                ring(16., 11., 3.);
                path!(6,20;17,20);
            }
            Power => {
                path!(2,7;19,7;19,17;2,17;2,7);
                path!(22,10;22,14);
                path!(6,10;6,14);
                path!(10,10;10,14);
            }
            Computer => {
                path!(2,4;22,4;22,17;2,17;2,4);
                path!(12,17;12,21);
                path!(8,21;16,21);
            }
            Terminal => {
                path!(3,4;21,4;21,20;3,20;3,4);
                path!(7,9;10,12;7,15);
                path!(13,15;17,15);
            }
            Globe => {
                ring(12., 12., 9.5);
                path!(3,12;21,12);
                b.move_to(x + 12. * k, y + 2.5 * k);
                b.cubic_to(
                    x + 5.5 * k,
                    y + 6. * k,
                    x + 5.5 * k,
                    y + 18. * k,
                    x + 12. * k,
                    y + 21.5 * k,
                );
                b.cubic_to(
                    x + 18.5 * k,
                    y + 18. * k,
                    x + 18.5 * k,
                    y + 6. * k,
                    x + 12. * k,
                    y + 2.5 * k,
                );
            }
            Folder => path!(2,5;10,5;12,8;22,8;22,19;2,19;2,5),
            Code => {
                path!(7,7;2,12;7,17);
                path!(17,7;22,12;17,17);
                path!(14,4;10,20);
            }
            Music => {
                ring(6., 17., 3.);
                ring(17., 15., 3.);
                path!(9,17;9,6;20,4;20,15);
            }
            Refresh => {
                path!(20,4;20,10;14,10);
                path!(4,20;4,14;10,14);
                path!(20,10;17,5;12,4;7,5;4,9);
                path!(4,14;7,19;12,20;17,19;20,15);
            }
            Info => {
                ring(12., 12., 9.);
                path!(12,11;12,17);
                path!(12,7;12,7.2);
            }
            Target => {
                ring(12., 12., 8.);
                ring(12., 12., 3.);
                path!(12,2;12,6);
                path!(12,18;12,22);
                path!(2,12;6,12);
                path!(18,12;22,12);
            }
            Stop => {
                ring(12., 12., 9.);
                path!(9,9;15,9;15,15;9,15;9,9);
            }
            Keyboard => {
                path!(2,6;22,6;22,19;2,19;2,6);
                path!(7,15;17,15);
                path!(6,10;7,10);
                path!(11,10;12,10);
                path!(16,10;17,10);
            }
            Link => {
                path!(10,7;14,3;19,3;21,5;21,10;17,14);
                path!(14,17;10,21;5,21;3,19;3,14;7,10);
                path!(8,16;16,8);
            }
        }
        if let Some(path) = b.finish() {
            if icon == Play {
                self.fill_path(&path, c, 255);
            } else {
                let weight = if icon == Pause { 3. } else { 1.8 };
                self.stroke(&path, c, (k * weight).max(1.2));
            }
        }
    }

    pub fn app_icon(&mut self, name: &str, kernel: bool, r: Rect, bg: Color) {
        let t = self.t;
        if name == "tasker" {
            self.icon(Icon::Mark, r, 0);
            return;
        }
        let lower = name.to_ascii_lowercase();
        let has = |s: &[&str]| s.iter().any(|key| lower.contains(key));
        let (icon, c) = if kernel {
            (Icon::Cpu, t.muted)
        } else if has(&["firefox", "floorp", "brave", "zen-bin"]) {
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
        };
        self.round(r, 5, mix(bg, c, 0.15));
        let size = r.h * 3 / 4;
        self.icon(
            icon,
            rect(r.cx() - size / 2, r.mid() - size / 2, size, size),
            c,
        );
    }
}
