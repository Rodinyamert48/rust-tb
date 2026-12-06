//! Ayarlar: %APPDATA%\RustTB\config.ini (basit anahtar=deger bicimi).

use std::fmt::Write as _;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// Windows'un kendi gorunumu (dokunma).
    Normal = 0,
    /// Duz renk.
    Opaque = 1,
    /// Seffaf (renk + saydamlik).
    Clear = 2,
    /// Bulanik arka plan.
    Blur = 3,
    /// Akrilik (bulanik + gren).
    Acrylic = 4,
}

impl Mode {
    pub const ALL: [Mode; 5] = [Mode::Normal, Mode::Opaque, Mode::Clear, Mode::Blur, Mode::Acrylic];

    pub fn from_index(i: u32) -> Mode {
        *Self::ALL.get(i as usize).unwrap_or(&Mode::Normal)
    }

    pub fn label(self) -> &'static str {
        match self {
            Mode::Normal => "Normal (Windows)",
            Mode::Opaque => "Opak",
            Mode::Clear => "Şeffaf",
            Mode::Blur => "Bulanık",
            Mode::Acrylic => "Akrilik",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Appearance {
    pub mode: Mode,
    /// 0xRRGGBB
    pub color: u32,
    /// 0 = tamamen seffaf, 255 = tamamen opak
    pub alpha: u8,
}

impl Appearance {
    /// SetWindowCompositionAttribute icin 0xAABBGGRR.
    pub fn abgr(&self) -> u32 {
        let r = (self.color >> 16) & 0xFF;
        let g = (self.color >> 8) & 0xFF;
        let b = self.color & 0xFF;
        let a = match self.mode {
            Mode::Opaque => 0xFF,
            // Akrilikte alfa 0 bazi surumlerde takilmaya yol aciyor.
            Mode::Acrylic => self.alpha.max(1) as u32,
            _ => self.alpha as u32,
        };
        (a << 24) | (b << 16) | (g << 8) | r
    }
}

/// Gorev cubugu durumlari (oncelik sirasi: Start > Maximized > Visible > Desktop).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TbState {
    Desktop = 0,
    Visible = 1,
    Maximized = 2,
    Start = 3,
}

impl TbState {
    pub const ALL: [TbState; 4] = [TbState::Desktop, TbState::Visible, TbState::Maximized, TbState::Start];

    pub fn key(self) -> &'static str {
        match self {
            TbState::Desktop => "desktop",
            TbState::Visible => "visible",
            TbState::Maximized => "maximized",
            TbState::Start => "start",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            TbState::Desktop => "Masaüstü",
            TbState::Visible => "Pencere açık",
            TbState::Maximized => "Tam ekran pencere",
            TbState::Start => "Başlat / Arama",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StateCfg {
    pub enabled: bool,
    pub ap: Appearance,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Config {
    pub enabled: bool,
    pub states: [StateCfg; 4],
    /// Windows 11: XAML arka planini seffaf yap (explorer'a kopru yukler).
    pub xaml: bool,
    /// Windows 11: ust kenar cizgisini gizle.
    pub hide_stroke: bool,
    /// Efektin yeniden uygulanma araligi (ms).
    pub refresh_ms: u32,
}

impl Default for Config {
    fn default() -> Self {
        let s = |enabled, mode, color, alpha| StateCfg { enabled, ap: Appearance { mode, color, alpha } };
        Config {
            enabled: true,
            states: [
                s(true, Mode::Clear, 0x000000, 0),
                s(false, Mode::Acrylic, 0x202020, 96),
                s(true, Mode::Acrylic, 0x1c1c1c, 200),
                s(false, Mode::Normal, 0x000000, 0),
            ],
            xaml: true,
            hide_stroke: true,
            refresh_ms: 50,
        }
    }
}

impl Config {
    pub fn state(&self, s: TbState) -> &StateCfg {
        &self.states[s as usize]
    }

    pub fn state_mut(&mut self, s: TbState) -> &mut StateCfg {
        &mut self.states[s as usize]
    }

    pub fn dir() -> Option<PathBuf> {
        std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("RustTB"))
    }

    pub fn path() -> Option<PathBuf> {
        Self::dir().map(|d| d.join("config.ini"))
    }

    pub fn exists() -> bool {
        Self::path().map(|p| p.is_file()).unwrap_or(false)
    }

    pub fn load() -> Config {
        let mut cfg = Config::default();
        let Some(text) = Self::path().and_then(|p| std::fs::read_to_string(p).ok()) else {
            return cfg;
        };
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            match k {
                "enabled" => cfg.enabled = v == "1",
                "xaml" => cfg.xaml = v == "1",
                "hide_stroke" => cfg.hide_stroke = v == "1",
                "refresh_ms" => cfg.refresh_ms = v.parse::<u32>().unwrap_or(50).clamp(10, 1000),
                _ => {
                    if let Some(st) = TbState::ALL.iter().find(|s| s.key() == k) {
                        if let Some(sc) = parse_state(v) {
                            let mut sc = sc;
                            if *st == TbState::Desktop {
                                sc.enabled = true;
                            }
                            cfg.states[*st as usize] = sc;
                        }
                    }
                }
            }
        }
        cfg
    }

    pub fn save(&self) {
        let Some(dir) = Self::dir() else { return };
        let _ = std::fs::create_dir_all(&dir);
        let mut s = String::new();
        s.push_str("; RustTB ayarlari\n");
        s.push_str("; durum = etkin,mod(0=Normal 1=Opak 2=Seffaf 3=Bulanik 4=Akrilik),RRGGBB,alfa(0-255)\n");
        let _ = writeln!(s, "enabled={}", self.enabled as u8);
        for st in TbState::ALL {
            let c = self.state(st);
            let _ = writeln!(
                s,
                "{}={},{},{:06X},{}",
                st.key(),
                c.enabled as u8,
                c.ap.mode as u8,
                c.ap.color & 0xFFFFFF,
                c.ap.alpha
            );
        }
        let _ = writeln!(s, "xaml={}", self.xaml as u8);
        let _ = writeln!(s, "hide_stroke={}", self.hide_stroke as u8);
        let _ = writeln!(s, "refresh_ms={}", self.refresh_ms);
        let _ = std::fs::write(dir.join("config.ini"), s);
    }
}

fn parse_state(v: &str) -> Option<StateCfg> {
    let mut it = v.split(',').map(str::trim);
    let enabled = it.next()? == "1";
    let mode = Mode::from_index(it.next()?.parse().ok()?);
    let color = u32::from_str_radix(it.next()?.trim_start_matches('#'), 16).ok()? & 0xFFFFFF;
    let alpha = it.next()?.parse::<u32>().ok()?.min(255) as u8;
    Some(StateCfg { enabled, ap: Appearance { mode, color, alpha } })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_state() {
        let s = parse_state("1,4,1C1C1C,200").unwrap();
        assert!(s.enabled);
        assert_eq!(s.ap.mode, Mode::Acrylic);
        assert_eq!(s.ap.color, 0x1c1c1c);
        assert_eq!(s.ap.alpha, 200);
    }

    #[test]
    fn abgr_order() {
        let ap = Appearance { mode: Mode::Clear, color: 0x112233, alpha: 0x80 };
        assert_eq!(ap.abgr(), 0x80332211);
        let op = Appearance { mode: Mode::Opaque, color: 0x112233, alpha: 0 };
        assert_eq!(op.abgr() >> 24, 0xFF);
    }
}
