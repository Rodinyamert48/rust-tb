//! Bir kareyi olusturan birlestirici: efekt -> renk ayari -> sekil maskesi.

use crate::canvas::*;
use crate::config::{Config, Key, Kind};
use crate::fx::{Fx, BANDS};

/// Hazir (cozulmus) resim karesi; on carpimli BGRA.
pub struct Frame<'a> {
    pub px: &'a [u32],
    pub w: usize,
    pub h: usize,
}

pub struct Input<'a> {
    /// Hizla carpilmis sahne zamani (saniye).
    pub t: f32,
    /// Ekran olcegi (1.0 = %100).
    pub dpi: f32,
    pub audio: &'a [f32; BANDS],
    /// Fare konumu (piksel) ve isigin gucu 0..1.
    pub mouse: Option<(f32, f32, f32)>,
    pub frame: Option<Frame<'a>>,
}

#[derive(Default)]
pub struct Renderer {
    low: Vec<u32>,
}

/// Dok'un dis dikdortgeni: x, y, genislik, yukseklik.
pub fn inner(c: &Config, w: usize, h: usize, dpi: f32) -> (usize, usize, usize, usize) {
    let s = |k: Key| (c.get(k) as f32 * dpi).round() as usize;
    let mx = s(Key::MarginX).min(w.saturating_sub(64) / 2);
    let (mt, mb) = (s(Key::MarginTop), s(Key::MarginBottom));
    let (mt, mb) = if mt + mb + 8 > h { (0, 0) } else { (mt, mb) };
    (mx, mt, w - 2 * mx, h - mt - mb)
}

/// Sahne zamanla degisiyor mu? (degilse yeniden cizmeye gerek yok)
pub fn animated(c: &Config) -> bool {
    let k = c.kind();
    if k == Kind::Audio || (c.get(Key::AudioReact) > 0 && k != Kind::None) {
        return true;
    }
    c.get(Key::Speed) > 0
        && (matches!(k, Kind::Field | Kind::Sprite)
            || (k == Kind::Media && c.get(Key::Scroll) != 0)
            || (c.get(Key::HueCycle) > 0 && (k == Kind::Solid || c.get(Key::Border) > 0))
            || (c.on(Key::BorderFlow) && c.get(Key::Border) > 0))
}

/// Ses yakalamaya ihtiyac var mi?
pub fn needs_audio(c: &Config) -> bool {
    c.kind() == Kind::Audio || (c.get(Key::AudioReact) > 0 && c.kind() != Kind::None)
}

/// Arka katmana ihtiyac var mi?
pub fn visible(c: &Config) -> bool {
    c.kind() != Kind::None || c.get(Key::Border) > 0 || c.get(Key::MouseGlow) > 0
}

impl Renderer {
    /// `out` w*h piksel olmali.
    pub fn render(&mut self, out: &mut [u32], w: usize, h: usize, c: &Config, i: &Input) {
        assert!(out.len() >= w * h);
        out.fill(0);
        if w < 4 || h < 4 {
            return;
        }
        let (x0, y0, iw, ih) = inner(c, w, h, i.dpi);
        let hue = c.pct(Key::HueCycle) * i.t * 0.2;
        let bass = i.audio[..8].iter().sum::<f32>() / 8.0;
        let react = 1.0 + c.pct(Key::AudioReact) * (bass * 2.2 - 0.6);
        let bright = (c.pct(Key::Bright) * react).max(0.0);
        let pal = |k: Key| {
            let v = hue_shift(rgb(c.color(k)), hue);
            [v[0] * bright, v[1] * bright, v[2] * bright].map(|x| x.min(1.0))
        };
        let t = if c.on(Key::Reverse) { 10_000.0 - i.t } else { i.t };
        let fx = Fx {
            kind: c.get(Key::Scene),
            bg: pal(Key::C1),
            bg_a: c.pct(Key::BgAlpha),
            c2: pal(Key::C2),
            c3: pal(Key::C3),
            t,
            size: 4f32.powf(c.pct(Key::Size) * 2.0 - 1.0),
            density: c.pct(Key::Density),
            audio: i.audio,
        };
        let mut cv = Canvas { buf: out, stride: w, x0, y0, w: iw, h: ih };
        match c.kind() {
            Kind::None => {}
            Kind::Solid => cv.fill(premul(fx.c2, 1.0)),
            Kind::Media => match &i.frame {
                Some(f) if f.w > 0 && f.h > 0 => draw_image(&mut cv, f, c, i.t, bright),
                _ => cv.fill(premul(fx.bg, fx.bg_a)),
            },
            _ => match fx.cell() {
                Some(cell) => self.field(&mut cv, &fx, cell),
                None => {
                    cv.fill(premul(fx.bg, fx.bg_a));
                    fx.sprites(&mut cv);
                }
            },
        }
        let op = c.get(Key::Opacity);
        if op < 100 && c.kind() != Kind::None {
            let k = (op * 256 / 100) as u32;
            for y in 0..ih {
                cv.row(y).iter_mut().for_each(|p| *p = scale(*p, k));
            }
        }
        if let Some((mx, my, p)) = i.mouse {
            let g = c.pct(Key::MouseGlow) * p;
            if g > 0.0 {
                let r = c.pct(Key::MouseSize) * 220.0 * i.dpi;
                cv.dot(mx - x0 as f32, my - y0 as f32, 0.0, r, rgb(c.color(Key::MouseColor)), g * 0.8);
            }
        }
        shape(&mut cv, c, i, hue);
    }

    fn field(&mut self, cv: &mut Canvas, fx: &Fx, cell: f32) {
        // Hucre boyutu dpi ile olceklenir; is yuku cozunurlukten bagimsizlasir.
        let px = (cell * cv.h as f32 / 48.0).max(2.0);
        let lh = ((cv.h as f32 / px) as usize + 1).max(4);
        let lw = ((cv.w as f32 / px) as usize + 1).max(4);
        self.low.resize(lw * lh, 0);
        let aspect = cv.w as f32 / cv.h as f32;
        for y in 0..lh {
            let fy = y as f32 / (lh - 1) as f32;
            for x in 0..lw {
                let fxx = x as f32 / (lw - 1) as f32 * aspect;
                let (a, col) = fx.field(fxx, fy, aspect);
                let a = a.clamp(0.0, 1.0);
                self.low[y * lw + x] = over(premul(fx.bg, fx.bg_a), premul(col, a));
            }
        }
        cv.upscale(&self.low, lw, lh);
    }
}

fn draw_image(cv: &mut Canvas, f: &Frame, c: &Config, t: f32, bright: f32) {
    let (w, h, fw, fh) = (cv.w as f32, cv.h as f32, f.w as f32, f.h as f32);
    // Fit: 0 kapla, 1 sigdir, 2 uzat, 3 dose
    let fit = c.get(Key::Fit);
    let (sx, sy) = match fit {
        0 => {
            let s = (w / fw).max(h / fh);
            (s, s)
        }
        1 | 3 => (h / fh, h / fh),
        _ => (w / fw, h / fh),
    };
    let (dw, dh) = (fw * sx, fh * sy);
    let oy = (h - dh) * c.pct(Key::PosY);
    let scroll = c.get(Key::Scroll) as f32 * t * 2.0 * h / 48.0;
    let ox = if fit == 3 { 0.0 } else { (w - dw) * 0.5 } + scroll;
    let wrap = fit == 3 || c.get(Key::Scroll) != 0;
    let k = (bright * 256.0) as u32;
    let step = (65536.0 / sx) as i64;
    let total = (f.w as i64) << 16;
    if sx > 1.05 || sy > 1.05 {
        return enlarge(cv, f, (sx, sy), (ox, oy), wrap, k);
    }
    for y in 0..cv.h {
        let v = (y as f32 + 0.5 - oy) / sy;
        if v < 0.0 || v >= fh {
            continue;
        }
        let src = &f.px[v as usize * f.w..(v as usize + 1) * f.w];
        let mut u = ((0.5 - ox) / sx * 65536.0) as i64;
        if wrap {
            u = u.rem_euclid(total);
        }
        for p in cv.row(y) {
            if u >= 0 && u < total {
                let s = src[(u >> 16) as usize];
                *p = if k == 256 { s } else { gain(s, k) };
            }
            u += step;
            if wrap && u >= total {
                u %= total;
            }
        }
    }
}

/// Kucuk resmi/GIF'i cift dogrusal ornekleyerek buyutur.
fn enlarge(cv: &mut Canvas, f: &Frame, (sx, sy): (f32, f32), (ox, oy): (f32, f32), wrap: bool, k: u32) {
    let (fw, fh) = (f.w as f32, f.h as f32);
    for y in 0..cv.h {
        let v = (y as f32 + 0.5 - oy) / sy;
        if v < 0.0 || v >= fh {
            continue;
        }
        let v = (v - 0.5).max(0.0);
        let (y0, ty) = (v as usize, (v.fract() * 256.0) as u32);
        let y1 = (y0 + 1).min(f.h - 1);
        for (x, p) in cv.row(y).iter_mut().enumerate() {
            let mut u = (x as f32 + 0.5 - ox) / sx;
            if wrap {
                u = u.rem_euclid(fw);
            }
            if u < 0.0 || u >= fw {
                continue;
            }
            let u = if wrap { (u - 0.5).rem_euclid(fw) } else { (u - 0.5).max(0.0) };
            let (x0, tx) = ((u as usize).min(f.w - 1), (u.fract() * 256.0) as u32);
            let x1 = if x0 + 1 < f.w { x0 + 1 } else if wrap { 0 } else { x0 };
            let at = |x: usize, y: usize| f.px[y * f.w + x];
            let s = lerp_px(lerp_px(at(x0, y0), at(x1, y0), tx), lerp_px(at(x0, y1), at(x1, y1), tx), ty);
            *p = if k == 256 { s } else { gain(s, k) };
        }
    }
}

/// Alfa sabit, renk `k`/256 ile carpilir (alfayi asmaz).
#[inline]
fn gain(p: u32, k: u32) -> u32 {
    let a = p >> 24;
    let f = |s: u32| ((((p >> s) & 255) * k) >> 8).min(a) << s;
    (a << 24) | f(16) | f(8) | f(0)
}

fn shape(cv: &mut Canvas, c: &Config, i: &Input, hue: f32) {
    let r = c.get(Key::Radius) as f32 * i.dpi;
    let bw = c.get(Key::Border) as f32 * i.dpi;
    if r <= 0.0 && bw <= 0.0 {
        return;
    }
    let (w, h) = (cv.w as f32, cv.h as f32);
    let edge = (r.max(bw) + 1.0).ceil() as usize;
    let band = (bw + 1.0).ceil() as usize;
    let ba = c.pct(Key::BorderAlpha);
    let base = hue_shift(rgb(c.color(Key::BorderColor)), hue);
    let (c2, c3) = (rgb(c.color(Key::C2)), rgb(c.color(Key::C3)));
    let flow = c.on(Key::BorderFlow);
    for y in 0..cv.h {
        let full = bw > 0.0 && (y < band || y + band >= cv.h);
        let mut x = 0;
        while x < cv.w {
            if !full && x == edge && cv.w > 2 * edge {
                x = cv.w - edge;
            }
            let d = sd_round(x as f32 + 0.5, y as f32 + 0.5, w, h, r);
            let cover = (0.5 - d).clamp(0.0, 1.0);
            let mut p = cv.row(y)[x];
            if bw > 0.0 {
                let k = (d + bw + 0.5).clamp(0.0, 1.0);
                if k > 0.0 {
                    let col = if flow {
                        let m = 0.5 + 0.5 * (x as f32 / h * 0.35 - i.t * 1.6 + if y as f32 > h * 0.5 { 3.1 } else { 0.0 }).sin();
                        mix(c2, c3, m)
                    } else {
                        base
                    };
                    p = over(p, premul(col, k * ba));
                }
            }
            if cover < 1.0 {
                p = scale(p, (cover * 256.0) as u32);
            }
            cv.row(y)[x] = p;
            x += 1;
        }
    }
}
