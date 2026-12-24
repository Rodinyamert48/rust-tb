//! Prosedurel efektler. Hepsi zamanin saf fonksiyonudur (durum tutmaz),
//! bu yuzden bellek kullanimi sifira yakindir.
//!
//! * Alan efektleri dusuk cozunurlukte hesaplanip buyutulur.
//! * Parcacik efektleri tam cozunurlukte, yalnizca dokunulan pikselleri cizer.

use crate::canvas::*;

pub const BANDS: usize = 48;

pub struct Fx<'a> {
    pub kind: i32,
    pub bg: Rgb,
    pub bg_a: f32,
    pub c2: Rgb,
    pub c3: Rgb,
    pub t: f32,
    /// 0.25 .. 4
    pub size: f32,
    /// 0 .. 1
    pub density: f32,
    pub audio: &'a [f32; BANDS],
}

fn hash(n: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9E37_79B1) ^ 0x5bd1_e995;
    x ^= x >> 15;
    x = x.wrapping_mul(0x85eb_ca77);
    x ^= x >> 13;
    x = x.wrapping_mul(0xc2b2_ae3d);
    x ^= x >> 16;
    (x >> 8) as f32 / 16_777_216.0
}

fn hash2(a: i32, b: i32) -> f32 {
    hash((a as u32).wrapping_mul(7919) ^ (b as u32).wrapping_mul(104_729))
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn noise(x: f32, y: f32) -> f32 {
    let (ix, iy) = (x.floor(), y.floor());
    let (fx, fy) = (smooth(x - ix), smooth(y - iy));
    let (i, j) = (ix as i32, iy as i32);
    lerp(
        lerp(hash2(i, j), hash2(i + 1, j), fx),
        lerp(hash2(i, j + 1), hash2(i + 1, j + 1), fx),
        fy,
    )
}

fn fbm(x: f32, y: f32) -> f32 {
    (noise(x, y) * 4.0 + noise(x * 2.1 + 5.0, y * 2.1) * 2.0 + noise(x * 4.3, y * 4.3 + 9.0)) / 7.0
}

impl Fx<'_> {
    /// Efekt dusuk cozunurluklu alan efekti mi? (hucre boyutu, piksel @48px)
    pub fn cell(&self) -> Option<f32> {
        match self.kind {
            1 => Some(8.0),
            2 | 4 | 7 | 9 | 10 => Some(4.0),
            3 | 5 | 6 | 8 => Some(3.0),
            _ => None,
        }
    }

    /// Alan efekti: x,y yukseklik biriminde. (yogunluk 0..1, renk)
    pub fn field(&self, x: f32, y: f32, aspect: f32) -> (f32, Rgb) {
        let t = self.t;
        let s = self.size;
        let d = self.density;
        let duo = |m: f32| mix(self.c2, self.c3, m.clamp(0.0, 1.0));
        match self.kind {
            // Akan gradyan
            1 => {
                let p = (x / (24.0 * s) + y * 0.02 - t * 0.06).rem_euclid(1.0) * 3.0;
                if p < 1.0 {
                    (smooth(p), self.c2)
                } else if p < 2.0 {
                    (1.0, duo(smooth(p - 1.0)))
                } else {
                    (1.0 - smooth(p - 2.0), self.c3)
                }
            }
            // Kutup isiklari
            2 => {
                let u = x / s;
                let w = (u * 0.55 + t * 0.35).sin() * 0.5 + (u * 0.23 - t * 0.21).sin() * 0.6 + (u * 1.3 + t * 0.5).sin() * 0.18;
                let base = 0.62 + w * 0.3;
                let ray = 0.65 + 0.35 * noise(u * 3.5 + w, t * 0.6);
                let k = if y > base { (-(y - base) * 7.0).exp() } else { (-(base - y) * 2.0).exp() };
                let glow = 0.55 + 0.45 * (u * 0.31 - t * 0.17).sin();
                (k * ray * glow * lerp(0.5, 1.25, d), duo(0.5 + 0.5 * (u * 0.2 + t * 0.13).sin() + (0.5 - y) * 0.5))
            }
            // Dalgalar
            3 => {
                let (mut a, mut c) = (0.0, self.c2);
                let n = 2 + (d * 3.0) as i32;
                for i in 0..n {
                    let f = i as f32;
                    let u = x / s * (0.9 - f * 0.11) + f * 2.1;
                    let lvl = 0.38 + f * 0.13 + 0.16 * (u + t * (0.8 + f * 0.25)).sin() + 0.06 * (u * 2.3 - t).sin();
                    let k = ((y - lvl) * 14.0).clamp(0.0, 1.0);
                    let col = duo(f / (n - 1) as f32);
                    let e = 0.5 * k;
                    c = if a + e > 0.0 { mix(c, col, e / (a + e - a * e).max(0.001)) } else { col };
                    a += e * (1.0 - a);
                }
                (a, c)
            }
            // Plazma
            4 => {
                let u = x / s;
                let v = (u * 1.1 + t).sin() + (u * 0.7 - y * 2.4 + t * 0.7).sin() + ((u * u * 0.02 + y * y * 5.0 + 1.0).sqrt() * 2.2 - t * 1.2).sin();
                (smooth(0.5 + v * lerp(0.12, 0.4, d)), duo(0.5 + 0.5 * (v * 1.7 + t * 0.3).sin()))
            }
            // Lav
            5 => {
                let u = x / (1.5 * s);
                let mut v = 0.0;
                for c in u.floor() as i32 - 1..=u.floor() as i32 + 1 {
                    for k in 0..2 {
                        let r = hash2(c, k);
                        if r > 0.35 + d * 0.65 {
                            continue;
                        }
                        let bx = c as f32 + 0.5 + 0.45 * (t * (0.3 + r * 0.5) + r * 40.0).sin();
                        let by = 0.5 + 0.55 * (t * (0.25 + 0.5 * hash2(k, c)) + r * 90.0).cos();
                        let (dx, dy) = ((u - bx) * 1.5 * s, (y - by) * 1.0);
                        v += (0.05 + 0.07 * r) * s.max(0.6) / (dx * dx + dy * dy + 0.02);
                    }
                }
                (smooth((v - 0.75) * 2.5), duo(smooth((v - 0.9) * 0.6)))
            }
            // Ates
            6 => {
                let u = x / s;
                let n = fbm(u * 2.2, y * 2.0 + t * 2.2);
                let heat = n * 1.5 - (1.0 - y) * lerp(1.25, 0.55, d);
                (smooth(heat * 2.6), mix(self.c2, self.c3, smooth((heat - 0.25) * 2.0)))
            }
            // Duman / bulut
            7 => {
                let u = x / (1.6 * s);
                let w = fbm(u * 0.8 - t * 0.15, y * 0.8 + t * 0.05);
                let n = fbm(u + w * 2.0 + t * 0.12, y * 1.2 + w);
                (smooth((n - lerp(0.5, 0.2, d)) * 2.4), duo(smooth(w * 1.6 - 0.3)))
            }
            // Kaleydoskop halkalar
            8 => {
                let c = 5.0 * s;
                let u = (x.rem_euclid(c) - c * 0.5).abs();
                let r = (u * u + (y - 0.5) * (y - 0.5)).sqrt();
                let v = (r * lerp(6.0, 16.0, d) / s - t * 3.0).sin();
                (smooth(v * 1.2 + 0.2) * (1.0 - r / c).max(0.1), duo(r / c * 1.8))
            }
            // Gokkusagi
            9 => (1.0, hsv(x / (30.0 * s) + y * 0.03 - t * 0.08, lerp(0.35, 1.0, d), 1.0)),
            // Nefes
            10 => {
                let k = 0.5 - 0.5 * (t * 1.4).cos();
                let e = (x / aspect - 0.5).abs() * 2.0;
                (k * (1.0 - e * e * (1.0 - d)), duo(0.5 + 0.5 * (t * 0.35).sin()))
            }
            _ => (0.0, self.c2),
        }
    }

    /// Parcacik efektleri (arka plan onceden doldurulmustur).
    pub fn sprites(&self, cv: &mut Canvas) {
        let (w, h) = (cv.w as f32, cv.h as f32);
        let u = h / 48.0; // dpi birimi
        let t = self.t;
        let s = self.size;
        let duo = |m: f32| mix(self.c2, self.c3, m.clamp(0.0, 1.0));
        let count = |per_1000: f32| (w / u / 1000.0 * per_1000 * lerp(0.15, 1.6, self.density)) as u32 + 1;
        match self.kind {
            // Matrix
            20 => {
                let cw = (7.0 * u * s).max(4.0);
                let px = cw / 5.0;
                let ch = px * 7.0;
                let rows = (h / ch).ceil() as i32;
                for c in 0..(w / cw) as i32 + 1 {
                    let r = hash2(c, 1);
                    if r > lerp(0.35, 1.0, self.density) {
                        continue;
                    }
                    let len = 4.0 + r * 8.0;
                    let cyc = rows as f32 + len + 4.0 * hash2(c, 5);
                    let head = (t * (3.0 + 6.0 * hash2(c, 2)) + hash2(c, 3) * 50.0) % cyc;
                    for y in 0..rows {
                        let k = head - y as f32;
                        if k < 0.0 || k > len {
                            continue;
                        }
                        let g = hash2(c * 131 + y, (t * 3.0 + r * 9.0) as i32);
                        let bits = (g * 32768.0) as u32;
                        let (col, a) = if k < 1.0 { (self.c3, 1.0) } else { (self.c2, 1.0 - k / len) };
                        for b in 0..15 {
                            if bits >> b & 1 == 1 {
                                cv.rect(c as f32 * cw + (b % 3) as f32 * px, y as f32 * ch + (b / 3) as f32 * px, px, px, a, |_| col);
                            }
                        }
                    }
                }
            }
            // Yildizlar
            21 => {
                for i in 0..count(160.0) {
                    let (a, b, z) = (hash(i * 3), hash(i * 3 + 1), hash(i * 3 + 2));
                    let x = (a * w - t * (4.0 + 26.0 * z * z) * u).rem_euclid(w);
                    let tw = 0.55 + 0.45 * (t * (1.0 + 3.0 * b) + a * 60.0).sin();
                    cv.dot(x, b * h, (0.35 + z * 0.9) * u * s, 0.9 * u, duo(a), tw * (0.35 + 0.65 * z));
                }
            }
            // Kar
            22 => {
                for i in 0..count(130.0) {
                    let (a, b, z) = (hash(i * 3), hash(i * 3 + 1), hash(i * 3 + 2));
                    let r = (0.7 + 1.7 * z) * u * s;
                    let y = (b * (h + 12.0 * u) + t * (7.0 + 16.0 * z) * u) % (h + 12.0 * u) - 6.0 * u;
                    let x = (a * w + (t * 0.7 + b * 30.0).sin() * 9.0 * u + t * 5.0 * u).rem_euclid(w);
                    cv.dot(x, y, r, 1.2 * u, duo(b), 0.45 + 0.55 * z);
                }
            }
            // Yagmur
            23 => {
                for i in 0..count(150.0) {
                    let (a, b, z) = (hash(i * 3), hash(i * 3 + 1), hash(i * 3 + 2));
                    let len = (8.0 + 14.0 * z) * u * s;
                    let per = h + len + 30.0 * u;
                    let y = (b * per + t * (90.0 + 130.0 * z) * u) % per - len;
                    let x = a * w;
                    cv.rect(x, y, (0.8 + 0.7 * z) * u, len, 0.25 + 0.55 * z, |_| duo(z));
                    // zemine carpma
                    if y + len > h {
                        cv.dot(x, h - 1.0, 1.2 * u, 2.5 * u, self.c3, 0.35 * z);
                    }
                }
            }
            // Atesbocekleri
            24 => {
                for i in 0..count(45.0) {
                    let (a, b) = (hash(i * 3), hash(i * 3 + 1));
                    let x = (a * w + (t * 0.31 + b * 50.0).sin() * 40.0 * u + (t * 0.13 + a * 9.0).cos() * 60.0 * u).rem_euclid(w);
                    let y = h * (0.5 + 0.42 * (t * (0.3 + 0.4 * b) + a * 80.0).sin());
                    let k = (0.5 + 0.5 * (t * (0.9 + b) + a * 20.0).sin()).powi(2);
                    let c = duo(b);
                    cv.dot(x, y, 0.0, 8.0 * u * s, c, 0.55 * k);
                    cv.dot(x, y, 0.8 * u * s, 0.9 * u, mix(c, [1.0; 3], 0.6), k);
                }
            }
            // Baloncuklar
            25 => {
                for i in 0..count(55.0) {
                    let (a, b, z) = (hash(i * 3), hash(i * 3 + 1), hash(i * 3 + 2));
                    let r = (2.0 + 6.0 * z) * u * s;
                    let per = h + 2.0 * r + 10.0 * u;
                    let y = h + r - (b * per + t * (6.0 + 12.0 * (1.0 - z)) * u) % per;
                    let x = (a * w + (t * 0.8 + b * 30.0).sin() * 5.0 * u).rem_euclid(w);
                    let c = duo(z);
                    cv.round_rect(x - r, y - r, 2.0 * r, 2.0 * r, r, 0.0, c, 0.18);
                    cv.round_rect(x - r, y - r, 2.0 * r, 2.0 * r, r, 1.1 * u, c, 0.75);
                    cv.dot(x - r * 0.35, y - r * 0.35, r * 0.12, u, [1.0; 3], 0.8);
                }
            }
            // Kuyruklu yildizlar
            26 => {
                for i in 0..count(7.0) {
                    let z = hash(i * 5 + 2);
                    let per = 1.6 + 2.5 * hash(i * 5);
                    let n = (t * 0.45 / per + hash(i * 5 + 1)).floor();
                    let p = (t * 0.45 / per + hash(i * 5 + 1)).fract();
                    let len = (60.0 + 120.0 * z) * u * s;
                    let y = h * (0.12 + 0.76 * hash2(i as i32, n as i32));
                    let hx = p * (w + 2.0 * len) - len;
                    let c = duo(z);
                    let (a, b) = ((hx - len).max(0.0) as i32, hx.min(w) as i32);
                    for x in a..b {
                        let k = 1.0 - (hx - x as f32) / len;
                        let th = (0.4 + 1.3 * k) * u;
                        for o in -(th.ceil() as i32)..=th.ceil() as i32 {
                            let e = (1.0 - (o as f32).abs() / (th + 0.5)).max(0.0);
                            cv.blend(x, y as i32 + o, c, k * k * e * 0.9);
                        }
                    }
                    cv.dot(hx, y, 1.4 * u, 4.0 * u, mix(c, [1.0; 3], 0.7), 1.0);
                }
            }
            // Tarayici isik
            27 => {
                let p = 0.5 - 0.5 * (t * 0.9).cos();
                let dir = (t * 0.9).sin();
                let cx = p * w;
                let len = 220.0 * u * s;
                for x in (cx - len).max(0.0) as i32..(cx + len).min(w) as i32 {
                    let d = (x as f32 - cx) / len;
                    let tail = if d * dir < 0.0 { 1.0 - d.abs() } else { 1.0 - (d.abs() * 5.0).min(1.0) };
                    let a = tail.max(0.0).powi(2);
                    for y in 0..h as i32 {
                        let v = 1.0 - ((y as f32 + 0.5) / h - 0.5).abs() * (1.6 - self.density);
                        cv.blend(x, y, mix(self.c2, self.c3, a), a * v.max(0.0));
                    }
                }
            }
            // Ses: cubuklar (30) / aynali (31) / dalga (32)
            30..=32 => {
                let bw = (lerp(22.0, 6.0, self.density) * u * s).max(2.0);
                let gap = if self.kind == 32 { 0.0 } else { (bw * 0.28).max(1.0) };
                let n = (w / bw) as i32;
                let level = |f: f32| {
                    let p = f.clamp(0.0, 1.0) * (BANDS - 1) as f32;
                    let i = p as usize;
                    lerp(self.audio[i], self.audio[(i + 1).min(BANDS - 1)], smooth(p.fract())).clamp(0.0, 1.0)
                };
                if self.kind == 32 {
                    for x in 0..w as i32 {
                        let f = (x as f32 / w * 2.0 - 1.0).abs();
                        let l = level(f);
                        let amp = h * 0.46 * l * (x as f32 / (11.0 * u * s) + t * 6.0).sin() + h * 0.03;
                        let (a, b) = (h * 0.5 - amp.abs(), h * 0.5 + amp.abs());
                        for y in a.max(0.0) as i32..=b.min(h - 1.0) as i32 {
                            cv.blend(x, y, duo((y as f32 / h - 0.5).abs() * 2.0), 0.35 + 0.65 * l);
                        }
                    }
                    return;
                }
                for i in 0..n {
                    let f = i as f32 / (n - 1).max(1) as f32;
                    let l = level(if self.kind == 31 { (f * 2.0 - 1.0).abs() } else { f });
                    let bh = (l * h * 0.94).max(1.5 * u);
                    let y = if self.kind == 31 { (h - bh) * 0.5 } else { h - bh };
                    cv.rect(i as f32 * bw + gap * 0.5, y, bw - gap, bh, 0.95, |py| duo(1.0 - py / h));
                }
            }
            _ => {}
        }
    }
}
