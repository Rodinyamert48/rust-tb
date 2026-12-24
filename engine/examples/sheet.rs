//! Tum sahneleri/temalari tek PPM'de gosterir: cargo run --release --example sheet > s.ppm
use rusttb_engine::{config::SCENES, presets::PRESETS, *};
use std::io::Write;

fn main() {
    let (w, h, gap) = (1400usize, 48usize, 6usize);
    let mut audio = [0f32; fx::BANDS];
    for (i, a) in audio.iter_mut().enumerate() {
        *a = (0.9 - i as f32 / 60.0) * (0.55 + 0.45 * (i as f32 * 1.3).sin());
    }
    let mut cfgs: Vec<Config> = SCENES
        .iter()
        .map(|s| {
            let mut c = Config::default();
            c.set(Key::Scene, s.0);
            c
        })
        .collect();
    cfgs.extend(PRESETS.iter().map(|p| p.config()));
    let mut img = vec![[60u8, 90, 120]; w * (h + gap) * cfgs.len()];
    let mut r = Renderer::default();
    let mut px = vec![0u32; w * h];
    for (n, c) in cfgs.iter().enumerate() {
        let inp = |t| Input { t, dpi: 1.0, audio: &audio, mouse: Some((300.0, 20.0, 1.0)), frame: None };
        let t0 = std::time::Instant::now();
        for k in 0..60 {
            r.render(&mut px, w, h, c, &inp(5.0 + k as f32 / 30.0));
        }
        eprintln!("{:>2} sahne {:>2}: {:.3} ms/kare", n, c.get(Key::Scene), t0.elapsed().as_secs_f32() / 60.0 * 1000.0);
        for y in 0..h {
            for x in 0..w {
                let p = px[y * w + x];
                let chk = if (x / 12 + y / 12) % 2 == 0 { 70 } else { 110 };
                let ia = 255 - (p >> 24);
                let f = |s: u32| (((p >> s) & 255) + chk * ia / 255).min(255) as u8;
                img[(n * (h + gap) + y) * w + x] = [f(16), f(8), f(0)];
            }
        }
    }
    let mut o = std::io::stdout().lock();
    write!(o, "P6 {} {} 255\n", w, (h + gap) * cfgs.len()).unwrap();
    o.write_all(img.as_flattened()).unwrap();
}
