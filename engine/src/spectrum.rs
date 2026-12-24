//! Ses ornekleri -> 48 logaritmik bant (FFT, yumusatma).

use crate::fx::BANDS;
use std::f32::consts::PI;

const N: usize = 1024;

pub struct Spectrum {
    ring: [f32; N],
    pos: usize,
    pub bands: [f32; BANDS],
}

impl Default for Spectrum {
    fn default() -> Self {
        Spectrum { ring: [0.0; N], pos: 0, bands: [0.0; BANDS] }
    }
}

impl Spectrum {
    pub fn push(&mut self, s: f32) {
        self.ring[self.pos] = s;
        self.pos = (self.pos + 1) % N;
    }

    /// Bantlari gunceller; `dt` saniye, `gain` 1.0 = normal.
    pub fn update(&mut self, rate: f32, dt: f32, gain: f32) {
        let mut re = [0f32; N];
        let mut im = [0f32; N];
        for i in 0..N {
            let w = 0.5 - 0.5 * (2.0 * PI * i as f32 / N as f32).cos();
            re[i] = self.ring[(self.pos + i) % N] * w;
        }
        fft(&mut re, &mut im);
        let hz = rate / N as f32;
        for b in 0..BANDS {
            let f = |b: usize| 45.0 * (14_000f32 / 45.0).powf(b as f32 / BANDS as f32);
            let lo = (f(b) / hz) as usize;
            let hi = ((f(b + 1) / hz) as usize).max(lo + 1).min(N / 2);
            let m = (lo.max(1)..hi.max(lo.max(1) + 1)).map(|k| (re[k] * re[k] + im[k] * im[k]).sqrt()).fold(0.0, f32::max) / (N as f32 * 0.25);
            // Yuksek frekanslar dogal olarak zayiftir; hafifce guclendir.
            let db = 20.0 * (m * gain * (1.0 + b as f32 * 0.06) + 1e-6).log10();
            let v = ((db + 58.0) / 55.0).clamp(0.0, 1.0);
            let c = &mut self.bands[b];
            let k = if v > *c { 1.0 - (-dt * 38.0).exp() } else { 1.0 - (-dt * 7.0).exp() };
            *c += (v - *c) * k;
        }
    }
}

fn fft(re: &mut [f32; N], im: &mut [f32; N]) {
    let mut j = 0;
    for i in 1..N {
        let mut bit = N >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= N {
        let (ws, wc) = (-2.0 * PI / len as f32).sin_cos();
        for s in (0..N).step_by(len) {
            let (mut cr, mut ci) = (1.0f32, 0.0f32);
            for k in 0..len / 2 {
                let (a, b) = (s + k, s + k + len / 2);
                let (tr, ti) = (re[b] * cr - im[b] * ci, re[b] * ci + im[b] * cr);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
                (cr, ci) = (cr * wc - ci * ws, cr * ws + ci * wc);
            }
        }
        len <<= 1;
    }
}
