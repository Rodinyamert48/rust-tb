//! Ayar tablosu. Her ayar tek satirdir: ad, varsayilan, en az, en cok.
//! Arayuz, dosya bicimi ve hazir temalar bu tabloyu kullanir.

macro_rules! keys {
    ($($k:ident $id:literal $d:literal $min:literal $max:literal;)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
        #[repr(usize)]
        pub enum Key { $($k),* }
        impl Key {
            pub const ALL: &'static [Key] = &[$(Key::$k),*];
            const META: &'static [(&'static str, i32, i32, i32)] = &[$(($id, $d, $min, $max)),*];
        }
    };
}

keys! {
    Enabled "enabled" 1 0 1;
    // Sahne
    Scene "scene" 2 0 99;
    C1 "color1" 0x0B1026 0 0xFFFFFF;
    C2 "color2" 0x22E6A8 0 0xFFFFFF;
    C3 "color3" 0x7B5CFF 0 0xFFFFFF;
    BgAlpha "bg_alpha" 60 0 100;
    Opacity "opacity" 100 0 100;
    Bright "brightness" 100 20 200;
    Speed "speed" 50 0 200;
    Size "size" 50 0 100;
    Density "density" 50 0 100;
    HueCycle "hue_cycle" 0 0 100;
    Reverse "reverse" 0 0 1;
    AudioReact "audio_react" 0 0 100;
    AudioGain "audio_gain" 100 20 400;
    MouseGlow "mouse_glow" 0 0 100;
    MouseColor "mouse_color" 0xFFFFFF 0 0xFFFFFF;
    MouseSize "mouse_size" 50 10 100;
    // Resim / GIF / video
    Fit "fit" 0 0 3;
    PosY "pos_y" 50 0 100;
    Scroll "scroll" 0 -100 100;
    // Cam (gorev cubugunun kendi malzemesi)
    Glass "glass" 1 0 4;
    GlassColor "glass_color" 0x000000 0 0xFFFFFF;
    GlassAlpha "glass_alpha" 0 0 100;
    // Sekil
    MarginX "margin_x" 0 0 400;
    MarginTop "margin_top" 0 0 20;
    MarginBottom "margin_bottom" 0 0 20;
    Radius "radius" 0 0 30;
    Border "border" 0 0 6;
    BorderColor "border_color" 0xFFFFFF 0 0xFFFFFF;
    BorderAlpha "border_alpha" 40 0 100;
    BorderFlow "border_flow" 0 0 1;
    HideLine "hide_line" 1 0 1;
    // Simgeler
    IconSize "icon_size" 24 16 36;
    IconGap "icon_gap" 0 0 24;
    IconOpacity "icon_opacity" 100 10 100;
    BtnRadius "button_radius" 4 0 22;
    BtnFill "button_fill" 0 0 1;
    BtnColor "button_color" 0xFFFFFF 0 0xFFFFFF;
    BtnAlpha "button_alpha" 12 0 100;
    IndOn "indicator" 0 0 1;
    IndColor "indicator_color" 0x00C8FF 0 0xFFFFFF;
    IndWidth "indicator_width" 6 2 36;
    IndHeight "indicator_height" 3 1 8;
    SearchClear "search_clear" 0 0 1;
    // Saat ve sistem alani
    TextOn "text" 0 0 1;
    TextColor "text_color" 0xFFFFFF 0 0xFFFFFF;
    ClockSize "clock_size" 12 9 22;
    ClockFont "clock_font" 0 0 5;
    ClockBold "clock_bold" 0 0 1;
    HideDate "hide_date" 0 0 1;
    HideChevron "hide_chevron" 0 0 1;
    HideTray "hide_tray" 0 0 1;
    HideQuick "hide_quick" 0 0 1;
    HideClock "hide_clock" 0 0 1;
    // Davranis (0 ayni, 1 duraklat, 2 gizle, 3 Windows gorunumu)
    OnMax "on_maximized" 0 0 3;
    OnBattery "on_battery" 1 0 3;
    Fps "fps" 30 5 60;
}

impl Key {
    pub fn id(self) -> &'static str {
        Self::META[self as usize].0
    }
    pub fn default(self) -> i32 {
        Self::META[self as usize].1
    }
    pub fn range(self) -> (i32, i32) {
        (Self::META[self as usize].2, Self::META[self as usize].3)
    }
    pub fn is_color(self) -> bool {
        self.range().1 == 0xFF_FFFF
    }
    /// Tema degistirirken korunan (gorunumle ilgisiz) ayarlar.
    pub fn is_general(self) -> bool {
        matches!(self, Key::Enabled | Key::OnMax | Key::OnBattery | Key::Fps | Key::AudioGain)
    }
}

/// Sahne turu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    None,
    Field,
    Sprite,
    Audio,
    Media,
    Solid,
}

/// Sahne numarasi, ad, tur. Numaralar dosyada saklanir; degistirmeyin.
pub const SCENES: &[(i32, &str, Kind)] = &[
    (0, "Yok", Kind::None),
    (99, "Resim / GIF / Video", Kind::Media),
    (2, "Kutup ışığı", Kind::Field),
    (1, "Akan gradyan", Kind::Field),
    (3, "Dalgalar", Kind::Field),
    (4, "Plazma", Kind::Field),
    (5, "Lav lambası", Kind::Field),
    (6, "Ateş", Kind::Field),
    (7, "Duman", Kind::Field),
    (8, "Halkalar", Kind::Field),
    (9, "Gökkuşağı", Kind::Field),
    (10, "Nefes", Kind::Field),
    (27, "Tarayıcı ışık", Kind::Sprite),
    (20, "Matrix", Kind::Sprite),
    (21, "Yıldızlar", Kind::Sprite),
    (26, "Kuyruklu yıldız", Kind::Sprite),
    (22, "Kar", Kind::Sprite),
    (23, "Yağmur", Kind::Sprite),
    (24, "Ateşböcekleri", Kind::Sprite),
    (25, "Baloncuklar", Kind::Sprite),
    (30, "Ses: çubuklar", Kind::Audio),
    (31, "Ses: aynalı", Kind::Audio),
    (32, "Ses: dalga", Kind::Audio),
    (11, "Düz renk", Kind::Solid),
];

#[derive(Clone, PartialEq, Debug)]
pub struct Config {
    v: Vec<i32>,
    /// Resim / GIF / video yolu.
    pub file: String,
}

impl Default for Config {
    fn default() -> Self {
        Config { v: Key::ALL.iter().map(|k| k.default()).collect(), file: String::new() }
    }
}

impl Config {
    pub fn get(&self, k: Key) -> i32 {
        self.v[k as usize]
    }
    pub fn on(&self, k: Key) -> bool {
        self.get(k) != 0
    }
    pub fn color(&self, k: Key) -> u32 {
        self.get(k) as u32
    }
    /// Yuzde degerini 0..1'e cevirir.
    pub fn pct(&self, k: Key) -> f32 {
        self.get(k) as f32 / 100.0
    }
    pub fn set(&mut self, k: Key, v: i32) {
        let (a, b) = k.range();
        self.v[k as usize] = v.clamp(a, b);
    }
    pub fn kind(&self) -> Kind {
        let s = self.get(Key::Scene);
        SCENES.iter().find(|x| x.0 == s).map_or(Kind::None, |x| x.2)
    }

    /// Bilinmeyen satirlar yok sayilir, sinir disi degerler kirpilir.
    pub fn parse(text: &str) -> Config {
        let mut c = Config::default();
        for line in text.trim_start_matches('\u{feff}').lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            if k == "file" {
                c.file = v.to_string();
            } else if let Some(key) = Key::ALL.iter().find(|x| x.id() == k) {
                let n = match v.strip_prefix('#') {
                    Some(h) => i32::from_str_radix(h, 16).ok(),
                    None => v.parse().ok(),
                };
                if let Some(n) = n {
                    c.set(*key, n);
                }
            }
        }
        c
    }

    pub fn to_text(&self) -> String {
        let mut s = String::from("; RustTB 2\n");
        for k in Key::ALL {
            let v = self.get(*k);
            if k.is_color() {
                s += &format!("{}=#{:06X}\n", k.id(), v);
            } else {
                s += &format!("{}={}\n", k.id(), v);
            }
        }
        s + "file=" + &self.file.replace(['\r', '\n'], "") + "\n"
    }

    /// Yalnizca gorunumu `o`dan alir; genel ayarlari korur.
    pub fn apply_look(&mut self, o: &Config) {
        for k in Key::ALL {
            if !k.is_general() {
                self.v[*k as usize] = o.get(*k);
            }
        }
        if !o.file.is_empty() || o.get(Key::Scene) != 99 {
            self.file = if o.file.is_empty() { core::mem::take(&mut self.file) } else { o.file.clone() };
        }
    }
}
