use rusttb_engine::{config::SCENES, fx::BANDS, presets::PRESETS, render, spectrum::Spectrum, style, *};

fn draw(c: &Config, w: usize, h: usize, t: f32, dpi: f32) -> Vec<u32> {
    let audio = [0.6; BANDS];
    let mut px = vec![0xDEAD_BEEF; w * h];
    Renderer::default().render(&mut px, w, h, c, &Input { t, dpi, audio: &audio, mouse: None, frame: None });
    px
}

fn with(kv: &[(Key, i32)]) -> Config {
    let mut c = Config::default();
    kv.iter().for_each(|(k, v)| c.set(*k, *v));
    c
}

/// On carpimli bicimde hicbir kanal alfayi asamaz; asarsa DWM parlak lekeler cizer.
fn assert_premul(px: &[u32], what: &str) {
    for p in px {
        let a = p >> 24;
        for s in [16, 8, 0] {
            assert!((p >> s) & 255 <= a + 1, "{what}: {p:08x}");
        }
    }
}

#[test]
fn every_scene_valid_at_extremes() {
    for (id, name, _) in SCENES {
        for (w, h, dpi) in [(1024, 48, 1.0), (640, 72, 1.5), (3, 3, 1.0), (90, 2, 1.0), (300, 96, 2.0)] {
            for ext in [0, 50, 100] {
                for t in [0.0, 3.3, 7199.0] {
                    let c = with(&[
                        (Key::Scene, *id), (Key::Size, ext), (Key::Density, ext), (Key::Radius, ext / 4),
                        (Key::Border, ext / 20), (Key::MarginX, ext * 4), (Key::MarginTop, ext / 5),
                        (Key::MarginBottom, ext / 5), (Key::HueCycle, ext), (Key::Bright, 200), (Key::Reverse, ext / 100),
                    ]);
                    assert_premul(&draw(&c, w, h, t, dpi), name);
                }
            }
        }
    }
}

#[test]
fn scenes_draw_and_move() {
    for (id, name, _) in SCENES.iter().filter(|s| s.0 != 0 && s.0 != 99) {
        let c = with(&[(Key::Scene, *id)]);
        let (a, b) = (draw(&c, 1200, 48, 4.0, 1.0), draw(&c, 1200, 48, 4.4, 1.0));
        assert!(a.iter().any(|p| p & 0xFFFFFF != a[0] & 0xFFFFFF) || *id == 11, "{name} bos");
        if render::animated(&c) && !(30..=31).contains(id) {
            assert_ne!(a, b, "{name} hareketsiz");
        }
    }
}

#[test]
fn scene_zero_is_fully_transparent() {
    assert!(draw(&with(&[(Key::Scene, 0)]), 200, 48, 1.0, 1.0).iter().all(|p| *p == 0));
}

#[test]
fn shape_cuts_corners_and_margins() {
    let c = with(&[(Key::Scene, 11), (Key::Radius, 16), (Key::MarginX, 50), (Key::MarginTop, 4), (Key::MarginBottom, 4)]);
    let px = draw(&c, 400, 48, 0.0, 1.0);
    let at = |x: usize, y: usize| px[y * 400 + x] >> 24;
    assert_eq!((at(10, 24), at(200, 1), at(200, 46), at(50, 4)), (0, 0, 0, 0));
    assert_eq!((at(200, 24), at(52, 24)), (255, 255));
}

#[test]
fn opacity_scales_alpha() {
    let px = draw(&with(&[(Key::Scene, 11), (Key::Opacity, 50)]), 100, 48, 0.0, 1.0);
    assert!((126..=129).contains(&(px[2000] >> 24)));
}

#[test]
fn image_fit_modes() {
    // Sol yarisi kirmizi, sag yarisi mavi 4x2 resim.
    let img: Vec<u32> = (0..8).map(|i| if i % 4 < 2 { 0xFFFF_0000 } else { 0xFF00_00FF }).collect();
    let audio = [0.0; BANDS];
    let go = |fit, scroll, t| {
        let c = with(&[(Key::Scene, 99), (Key::Fit, fit), (Key::Scroll, scroll)]);
        let mut px = vec![0; 400 * 48];
        let frame = Some(Frame { px: &img, w: 4, h: 2 });
        Renderer::default().render(&mut px, 400, 48, &c, &Input { t, dpi: 1.0, audio: &audio, mouse: None, frame });
        px
    };
    for fit in [0, 2] {
        let p = go(fit, 0, 0.0);
        let near = |a: u32, b: u32| [24, 16, 8, 0].iter().all(|s| ((a >> s) & 255).abs_diff((b >> s) & 255) < 5);
        assert!(near(p[24 * 400 + 5], 0xFFFF_0000) && near(p[24 * 400 + 395], 0xFF00_00FF), "fit {fit}");
    }
    let p = go(1, 0, 0.0); // sigdir: 96 px genis, ortada
    assert!(p[24 * 400 + 5] == 0 && (p[24 * 400 + 160] >> 16) & 255 > 250);
    assert!(go(3, 0, 0.0).iter().all(|x| x >> 24 >= 250));
    assert_ne!(go(3, 40, 0.0), go(3, 40, 0.3));
}

#[test]
fn config_roundtrip_and_garbage() {
    let mut c = Config::default();
    for (i, k) in Key::ALL.iter().enumerate() {
        let (a, b) = k.range();
        c.set(*k, a + (i as i32 * 7919) % (b - a + 1).max(1));
    }
    c.file = r"C:\Resimler\çiçek = güneş.gif".into();
    assert_eq!(Config::parse(&c.to_text()), c);
    let g = Config::parse("\u{feff}fps=9999\nspeed=abc\nyok=1\n===\nradius=-5\ncolor1=#ZZ\nscene = 6 \n");
    assert_eq!((g.get(Key::Fps), g.get(Key::Speed), g.get(Key::Radius), g.get(Key::Scene)), (60, 50, 0, 6));
}

#[test]
fn defaults_and_presets_in_range() {
    for k in Key::ALL {
        let (a, b) = k.range();
        assert!((a..=b).contains(&k.default()), "{k:?}");
        assert_eq!(Key::ALL.iter().filter(|x| x.id() == k.id()).count(), 1);
    }
    for p in PRESETS {
        for (k, v) in p.set {
            let (a, b) = k.range();
            assert!((a..=b).contains(v), "{} {k:?}", p.name);
        }
    }
}

#[test]
fn preset_keeps_general_settings() {
    let mut c = with(&[(Key::Fps, 60), (Key::OnMax, 2)]);
    c.file = "a.gif".into();
    c.apply_look(&PRESETS[3].config());
    assert_eq!((c.get(Key::Fps), c.get(Key::OnMax), c.get(Key::Scene), c.file.as_str()), (60, 2, 3, "a.gif"));
}

#[test]
fn style_rules_are_wellformed_and_minimal() {
    let r = style::rules(&with(&[(Key::Glass, 0)]));
    assert_eq!(r, "", "Windows gorunumunde kural olmamali");
    for p in PRESETS {
        for l in style::rules(&p.config()).lines() {
            assert_eq!(l.split('\t').count(), 3, "{l}");
        }
    }
    let r = style::rules(&with(&[(Key::HideClock, 1), (Key::IconSize, 32), (Key::ClockFont, 2)]));
    assert!(r.contains("NotificationCenterButton\tVisibility\tCollapsed") && r.contains("\tWidth\t32") && r.contains("Consolas"));
}

#[test]
fn spectrum_finds_tone_and_decays() {
    let mut s = Spectrum::default();
    let peak = |s: &Spectrum| (0..BANDS).max_by(|a, b| s.bands[*a].total_cmp(&s.bands[*b])).unwrap();
    let mut run = |f: f32, amp: f32| {
        for i in 0..48_000 {
            s.push(amp * (i as f32 * f / 48_000.0 * std::f32::consts::TAU).sin());
            if i % 1600 == 0 {
                s.update(48_000.0, 1.0 / 30.0, 1.0);
            }
        }
        (peak(&s), s.bands.iter().cloned().fold(0.0, f32::max))
    };
    let (lo, a) = run(120.0, 0.5);
    let (hi, _) = run(6000.0, 0.5);
    let (_, quiet) = run(1000.0, 0.0);
    assert!(lo < 15 && hi > 35 && a > 0.6 && quiet < 0.05, "{lo} {hi} {a} {quiet}");
}

/// Beklenen kare ozetleri Chromium'un ImageDecoder'indan alindi.
#[test]
fn gif_matches_reference_decoder() {
    let fnv = |px: &[u32]| px.iter().fold(0xcbf29ce484222325u64, |h, p| (h ^ *p as u64).wrapping_mul(0x100000001b3));
    for (gif, hash, delays) in [
        (&include_bytes!("data/a.gif")[..], &include_bytes!("data/a.hash")[..], &[5, 6, 7, 8, 9, 10][..]),
        (&include_bytes!("data/i.gif")[..], &include_bytes!("data/i.hash")[..], &[10][..]),
    ] {
        let mut g = gif::Gif::new(gif.to_vec()).unwrap();
        for _tur in 0..2 {
            for (i, d) in delays.iter().enumerate() {
                let t = g.next_frame().unwrap();
                assert_eq!((t * 100.0).round() as i32, *d);
                assert_eq!(fnv(&g.canvas).to_le_bytes(), hash[i * 8..i * 8 + 8], "kare {i}");
            }
        }
    }
}

#[test]
fn broken_gifs_do_not_panic() {
    let src = include_bytes!("data/a.gif");
    let mut seed = 1u32;
    for n in 0..3000 {
        let mut d = src.to_vec();
        for _ in 0..4 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let i = 13 + seed as usize % (d.len() - 13);
            d[i] = (seed >> 24) as u8;
        }
        d.truncate(d.len() - n % 500);
        if let Some(mut g) = gif::Gif::new(d) {
            for _ in 0..8 {
                g.next_frame();
            }
        }
    }
}
