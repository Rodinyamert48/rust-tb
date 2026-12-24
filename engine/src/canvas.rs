//! Piksel yardimcilari: renk, karistirma, yumusak kenarli sekiller.

pub type Rgb = [f32; 3];

pub fn rgb(c: u32) -> Rgb {
    [((c >> 16) & 255) as f32 / 255.0, ((c >> 8) & 255) as f32 / 255.0, (c & 255) as f32 / 255.0]
}

pub fn to_u32(c: Rgb) -> u32 {
    let f = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    (f(c[0]) << 16) | (f(c[1]) << 8) | f(c[2])
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)]
}

pub fn hsv(h: f32, s: f32, v: f32) -> Rgb {
    let f = |n: f32| {
        let k = (n + h.rem_euclid(1.0) * 6.0) % 6.0;
        v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)
    };
    [f(5.0), f(3.0), f(1.0)]
}

/// Rengin tonunu kaydirir (`d` = tur, 0..1).
pub fn hue_shift(c: Rgb, d: f32) -> Rgb {
    let (mx, mn) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
    let e = mx - mn;
    if e < 1e-4 {
        return c;
    }
    let h = if mx == c[0] {
        (c[1] - c[2]) / e
    } else if mx == c[1] {
        2.0 + (c[2] - c[0]) / e
    } else {
        4.0 + (c[0] - c[1]) / e
    };
    hsv(h / 6.0 + d, e / mx, mx)
}

/// Renk + alfa -> on carpimli piksel.
#[inline]
pub fn premul(c: Rgb, a: f32) -> u32 {
    let a = a.clamp(0.0, 1.0);
    let k = a * 255.0;
    let f = |v: f32| (v.clamp(0.0, 1.0) * k + 0.5) as u32;
    (((k + 0.5) as u32) << 24) | (f(c[0]) << 16) | (f(c[1]) << 8) | f(c[2])
}

/// Pikselin tum kanallarini `k`/256 ile carpar.
#[inline]
pub fn scale(p: u32, k: u32) -> u32 {
    let rb = (((p & 0x00FF_00FF) * k) >> 8) & 0x00FF_00FF;
    let ag = (((p >> 8) & 0x00FF_00FF) * k) & 0xFF00_FF00;
    rb | ag
}

/// `src` (on carpimli) `dst` uzerine.
#[inline]
pub fn over(dst: u32, src: u32) -> u32 {
    let ia = 256 - ((src >> 24) + (src >> 31));
    src.wrapping_add(scale(dst, ia))
}

#[inline]
pub fn lerp_px(a: u32, b: u32, t: u32) -> u32 {
    scale(a, 256 - t).wrapping_add(scale(b, t))
}

/// Yuvarlatilmis dikdortgene isaretli uzaklik (icerisi negatif).
#[inline]
pub fn sd_round(px: f32, py: f32, w: f32, h: f32, r: f32) -> f32 {
    let r = r.min(w * 0.5).min(h * 0.5);
    let qx = (px - w * 0.5).abs() - w * 0.5 + r;
    let qy = (py - h * 0.5).abs() - h * 0.5 + r;
    let o = (qx.max(0.0) * qx.max(0.0) + qy.max(0.0) * qy.max(0.0)).sqrt();
    o + qx.max(qy).min(0.0) - r
}

/// Buyuk bir tamponun dikdortgen parcasi.
pub struct Canvas<'a> {
    pub buf: &'a mut [u32],
    pub stride: usize,
    pub x0: usize,
    pub y0: usize,
    pub w: usize,
    pub h: usize,
}

impl Canvas<'_> {
    pub fn row(&mut self, y: usize) -> &mut [u32] {
        let s = (self.y0 + y) * self.stride + self.x0;
        &mut self.buf[s..s + self.w]
    }

    pub fn fill(&mut self, p: u32) {
        for y in 0..self.h {
            self.row(y).fill(p);
        }
    }

    pub fn blend(&mut self, x: i32, y: i32, c: Rgb, a: f32) {
        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h && a > 0.002 {
            let p = &mut self.row(y as usize)[x as usize];
            *p = over(*p, premul(c, a));
        }
    }

    /// Kenari `soft` piksel yumusayan daire.
    pub fn dot(&mut self, cx: f32, cy: f32, r: f32, soft: f32, c: Rgb, a: f32) {
        let e = r + soft;
        for y in (cy - e).floor() as i32..=(cy + e).ceil() as i32 {
            if y < 0 || y >= self.h as i32 {
                continue;
            }
            for x in (cx - e).floor() as i32..=(cx + e).ceil() as i32 {
                let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                let k = ((e - d) / soft.max(0.01)).clamp(0.0, 1.0);
                self.blend(x, y, c, a * k * k);
            }
        }
    }

    /// Kenarlari alt-piksel yumusatilmis dikdortgen; `f(y)` satir rengi.
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, a: f32, f: impl Fn(f32) -> Rgb) {
        for py in y.floor().max(0.0) as i32..(y + h).ceil().min(self.h as f32) as i32 {
            let cy = ((py as f32 + 1.0).min(y + h) - (py as f32).max(y)).clamp(0.0, 1.0);
            let c = f(py as f32);
            for px in x.floor().max(0.0) as i32..(x + w).ceil().min(self.w as f32) as i32 {
                let cx = ((px as f32 + 1.0).min(x + w) - (px as f32).max(x)).clamp(0.0, 1.0);
                self.blend(px, py, c, a * cx * cy);
            }
        }
    }

    /// Yuvarlatilmis dikdortgen; `border` > 0 ise yalnizca kenarlik cizilir.
    #[allow(clippy::too_many_arguments)]
    pub fn round_rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, border: f32, c: Rgb, a: f32) {
        for py in (y.floor().max(0.0) as i32)..((y + h).ceil().min(self.h as f32) as i32) {
            for px in (x.floor().max(0.0) as i32)..((x + w).ceil().min(self.w as f32) as i32) {
                let d = sd_round(px as f32 + 0.5 - x, py as f32 + 0.5 - y, w, h, r);
                let mut k = (0.5 - d).clamp(0.0, 1.0);
                if border > 0.0 {
                    k *= (d + border + 0.5).clamp(0.0, 1.0);
                }
                self.blend(px, py, c, a * k);
            }
        }
    }

    /// Kucuk goruntuyu cift dogrusal olcekleyerek tuvali doldurur.
    pub fn upscale(&mut self, src: &[u32], sw: usize, sh: usize) {
        let (w, h) = (self.w, self.h);
        let step_x = ((sw - 1).max(1) << 16) / w.max(2);
        for y in 0..h {
            let fy = y * ((sh - 1) << 8) / (h - 1).max(1);
            let (y0, ty) = (fy >> 8, (fy & 255) as u32);
            let y1 = (y0 + 1).min(sh - 1);
            let (a, b) = (&src[y0 * sw..(y0 + 1) * sw], &src[y1 * sw..(y1 + 1) * sw]);
            let row = self.row(y);
            let (mut fx, mut cell) = (0usize, usize::MAX);
            let (mut l, mut r) = (0u32, 0u32);
            for p in row {
                let i = fx >> 16;
                if i != cell {
                    cell = i;
                    let j = (i + 1).min(sw - 1);
                    l = lerp_px(a[i], b[i], ty);
                    r = lerp_px(a[j], b[j], ty);
                }
                *p = lerp_px(l, r, ((fx >> 8) & 255) as u32);
                fx += step_x;
            }
        }
    }
}
