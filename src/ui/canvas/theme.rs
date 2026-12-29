pub type Color = u32;
pub fn mix(a: Color, b: Color, amount: f32) -> Color {
    let n = (amount.clamp(0., 1.) * 256.) as u32;
    let channel = |mask| ((a & mask) * (256 - n) + (b & mask) * n) >> 8 & mask;
    channel(0xff00ff) | channel(0x00ff00)
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub light: bool,
    pub bg: Color,
    pub surface: Color,
    pub raised: Color,
    pub hover: Color,
    pub border: Color,
    pub rule: Color,
    pub text: Color,
    pub label: Color,
    pub muted: Color,
    pub subtle: Color,
    pub accent: Color,
    pub active: Color,
    pub blue: Color,
    pub violet: Color,
    pub orange: Color,
    pub green: Color,
    pub pink: Color,
    pub red: Color,
}
impl Theme {
    pub fn new(light: bool) -> Self {
        if light { Self::LIGHT } else { Self::DARK }
    }
    pub fn palette(mut self, index: usize) -> Self {
        let (dark, light) = match index {
            1 => (0x55dfbf, 0x007363),
            2 => (0xce9bff, 0x7842bf),
            3 => (0xffb763, 0xa44b06),
            _ => return self,
        };
        self.accent = if self.light { light } else { dark };
        self.blue = self.accent;
        self.active = mix(self.surface, self.accent, 0.2);
        self.bg = mix(self.bg, self.accent, 0.06);
        self.hover = mix(self.surface, self.accent, 0.11);
        self
    }
    const LIGHT: Self = Self {
        light: true,
        bg: 0xf0f3f8,
        surface: 0xffffff,
        raised: 0xf6f8fc,
        hover: 0xebf0f7,
        border: 0xd9e0eb,
        rule: 0xe9edf4,
        text: 0x182338,
        label: 0x40516a,
        muted: 0x596c86,
        subtle: 0x8292a8,
        accent: 0x126ad9,
        active: 0xe2efff,
        blue: 0x007ed6,
        violet: 0x7d52d2,
        orange: 0xc07908,
        green: 0x008661,
        pink: 0xce437c,
        red: 0xca354a,
    };
    const DARK: Self = Self {
        light: false,
        bg: 0x11151d,
        surface: 0x191e28,
        raised: 0x202633,
        hover: 0x252e3d,
        border: 0x303947,
        rule: 0x252d39,
        text: 0xe8edf6,
        label: 0xbac6d8,
        muted: 0x94a4bc,
        subtle: 0x71819b,
        accent: 0x70afff,
        active: 0x233d60,
        blue: 0x55bbff,
        violet: 0xb199ff,
        orange: 0xffbb60,
        green: 0x51d5a5,
        pink: 0xf788b4,
        red: 0xff8288,
    };
}
