//! Tek tikla hazir temalar.

use crate::config::{Config, Key, Key::*};

pub struct Preset {
    pub name: &'static str,
    pub set: &'static [(Key, i32)],
}

pub const PRESETS: &[Preset] = &[
    Preset { name: "Kutup Gecesi", set: &[(Scene, 2), (TextOn, 1), (SearchClear, 1)] },
    Preset {
        name: "Saf Cam",
        set: &[(Scene, 0), (Glass, 1)],
    },
    Preset {
        name: "Buzlu Akrilik",
        set: &[(Scene, 0), (Glass, 3), (GlassColor, 0x101418), (GlassAlpha, 35)],
    },
    Preset {
        name: "Neon Şehir",
        set: &[
            (Scene, 3), (C1, 0x12002B), (C2, 0xFF2BD6), (C3, 0x00E5FF), (BgAlpha, 85), (Speed, 60),
            (Border, 2), (BorderFlow, 1), (BorderAlpha, 90), (IndOn, 1), (IndColor, 0xFF2BD6), (IndWidth, 18),
            (TextOn, 1), (TextColor, 0xE8F7FF), (SearchClear, 1),
        ],
    },
    Preset {
        name: "Matrix",
        set: &[
            (Scene, 20), (C1, 0x000A02), (C2, 0x00B341), (C3, 0xCCFFD8), (BgAlpha, 92), (Speed, 60), (Density, 80),
            (IndOn, 1), (IndColor, 0x00FF66), (TextOn, 1), (TextColor, 0x66FF99), (ClockFont, 2), (SearchClear, 1),
        ],
    },
    Preset {
        name: "Yüzen Dok",
        set: &[
            (Scene, 1), (C1, 0x1B1F3B), (C2, 0x5B4BDB), (C3, 0xB84BDB), (BgAlpha, 100), (Opacity, 82), (MarginX, 120),
            (MarginTop, 2), (MarginBottom, 4), (Radius, 20), (Border, 1), (BorderAlpha, 35), (TextOn, 1),
            (TextColor, 0xFFFFFF), (BtnRadius, 12), (SearchClear, 1),
        ],
    },
    Preset {
        name: "Kor Ateş",
        set: &[
            (Scene, 6), (C1, 0x140300), (C2, 0xFF3D00), (C3, 0xFFD54A), (BgAlpha, 88), (Speed, 60), (IndOn, 1),
            (IndColor, 0xFFB300), (TextOn, 1), (TextColor, 0xFFF1D6), (SearchClear, 1),
        ],
    },
    Preset {
        name: "Uzay",
        set: &[
            (Scene, 21), (C1, 0x05060F), (C2, 0xFFFFFF), (C3, 0x8FB8FF), (BgAlpha, 90), (Density, 70), (TextOn, 1),
            (TextColor, 0xFFFFFF), (SearchClear, 1), (MouseGlow, 40), (MouseColor, 0x8FB8FF),
        ],
    },
    Preset {
        name: "Kış",
        set: &[
            (Scene, 22), (C1, 0x16324F), (C2, 0xFFFFFF), (C3, 0xBFE3FF), (BgAlpha, 70), (TextOn, 1),
            (TextColor, 0xFFFFFF), (SearchClear, 1),
        ],
    },
    Preset {
        name: "Müzik Çalar",
        set: &[
            (Scene, 31), (C1, 0x0A0A12), (C2, 0x00FFC6), (C3, 0x7A5CFF), (BgAlpha, 75), (Density, 60), (TextOn, 1),
            (TextColor, 0xFFFFFF), (SearchClear, 1), (IndOn, 1), (IndColor, 0x00FFC6),
        ],
    },
    Preset {
        name: "Lav Lambası",
        set: &[
            (Scene, 5), (C1, 0x2A0A3A), (C2, 0xFF5E3A), (C3, 0xFFC145), (BgAlpha, 90), (Density, 70), (TextOn, 1),
            (TextColor, 0xFFFFFF), (SearchClear, 1),
        ],
    },
    Preset {
        name: "RGB Oyuncu",
        set: &[
            (Scene, 9), (Opacity, 85), (Bright, 80), (Density, 90), (Speed, 80), (IndOn, 1), (IndColor, 0xFFFFFF),
            (IndWidth, 16), (TextOn, 1), (TextColor, 0xFFFFFF), (SearchClear, 1),
        ],
    },
];

impl Preset {
    pub fn config(&self) -> Config {
        let mut c = Config::default();
        for (k, v) in self.set {
            c.set(*k, *v);
        }
        c
    }
}
