//! Kucuk GIF cozucu. Kareleri sirayla cozer; bellekte yalnizca dosya ve
//! tek bir tuval durur (tum kareleri onbellege almak yuzlerce MB tutabilir).

pub struct Gif {
    data: Vec<u8>,
    pub w: usize,
    pub h: usize,
    /// On carpimli BGRA tuval.
    pub canvas: Vec<u32>,
    saved: Vec<u32>,
    global: Vec<u32>,
    start: usize,
    pos: usize,
    /// Onceki karenin silinme bicimi ve dikdortgeni.
    dispose: (u8, [usize; 4]),
    drew: bool,
}

const MAX_PIXELS: usize = 3840 * 2160;

impl Gif {
    pub fn new(data: Vec<u8>) -> Option<Gif> {
        if data.len() < 13 || !data.starts_with(b"GIF8") {
            return None;
        }
        let u16at = |i: usize| data[i] as usize | (data[i + 1] as usize) << 8;
        let (w, h) = (u16at(6), u16at(8));
        if w == 0 || h == 0 || w * h > MAX_PIXELS {
            return None;
        }
        let mut pos = 13;
        let mut global = Vec::new();
        if data[10] & 0x80 != 0 {
            global = palette(&data, &mut pos, data[10])?;
        }
        let mut g = Gif {
            data,
            w,
            h,
            canvas: vec![0; w * h],
            saved: Vec::new(),
            global,
            start: pos,
            pos,
            dispose: (0, [0; 4]),
            drew: false,
        };
        g.next_frame().map(|_| {
            g.rewind();
            g
        })
    }

    fn rewind(&mut self) {
        self.pos = self.start;
        self.canvas.fill(0);
        self.dispose = (0, [0; 4]);
        self.drew = false;
    }

    /// Siradaki kareyi tuvale cizer, gosterim suresini (sn) dondurur.
    /// Son kareden sonra basa sarar.
    pub fn next_frame(&mut self) -> Option<f32> {
        match self.step() {
            Some(d) => Some(d),
            None if self.drew => {
                self.rewind();
                self.step()
            }
            None => None,
        }
    }

    fn step(&mut self) -> Option<f32> {
        let (mut delay, mut trans, mut disp) = (0.1, None, 0u8);
        loop {
            let b = *self.data.get(self.pos)?;
            self.pos += 1;
            match b {
                0x21 => {
                    let label = *self.data.get(self.pos)?;
                    self.pos += 1;
                    if label == 0xF9 {
                        let e = self.data.get(self.pos + 1..self.pos + 5)?;
                        let cs = e[1] as u32 | (e[2] as u32) << 8;
                        // Tarayicilar gibi: 0-1 gecikme 100 ms sayilir.
                        delay = if cs < 2 { 0.1 } else { cs as f32 / 100.0 };
                        trans = (e[0] & 1 != 0).then_some(e[3]);
                        disp = (e[0] >> 2) & 7;
                    }
                    self.skip_blocks()?;
                }
                0x2C => {
                    self.image(trans, disp)?;
                    self.drew = true;
                    return Some(delay);
                }
                0x3B => return None,
                _ => {}
            }
        }
    }

    fn skip_blocks(&mut self) -> Option<()> {
        loop {
            let n = *self.data.get(self.pos)? as usize;
            self.pos += 1 + n;
            if n == 0 {
                return Some(());
            }
        }
    }

    fn image(&mut self, trans: Option<u8>, disp: u8) -> Option<()> {
        let d = self.data.get(self.pos..self.pos + 9)?;
        let v = |i: usize| d[i] as usize | (d[i + 1] as usize) << 8;
        let (x, y, w, h, flags) = (v(0), v(2), v(4), v(6), d[8]);
        self.pos += 9;
        let local = if flags & 0x80 != 0 { Some(palette(&self.data, &mut self.pos, flags)?) } else { None };

        let (od, [ox, oy, ow, oh]) = self.dispose;
        if od == 2 {
            for r in oy..(oy + oh).min(self.h) {
                let e = (ox + ow).min(self.w);
                if ox < e {
                    self.canvas[r * self.w + ox..r * self.w + e].fill(0);
                }
            }
        } else if od == 3 && self.saved.len() == self.canvas.len() {
            self.canvas.copy_from_slice(&self.saved);
        }
        if disp == 3 {
            self.saved.clone_from(&self.canvas);
        }
        self.dispose = (disp, [x, y, w, h]);

        let min = *self.data.get(self.pos)? as u32;
        self.pos += 1;
        if !(1..=11).contains(&min) {
            return None;
        }
        let pal = local.as_ref().unwrap_or(&self.global);
        let (cw, ch, interlaced) = (self.w, self.h, flags & 0x40 != 0);
        let canvas = &mut self.canvas;
        let (mut px, mut n) = (0usize, 0usize);
        let mut row = 0usize;
        let mut put = |i: u8| {
            if n >= h {
                return;
            }
            if x + px < cw && y + row < ch && Some(i) != trans {
                if let Some(c) = pal.get(i as usize) {
                    canvas[(y + row) * cw + x + px] = *c;
                }
            }
            px += 1;
            if px >= w {
                px = 0;
                n += 1;
                row = if interlaced { deinterlace(n, h) } else { n };
            }
        };

        // LZW
        let (clear, end) = (1u32 << min, (1u32 << min) + 1);
        let mut prefix = [0u16; 4096];
        let mut suffix = [0u8; 4096];
        let mut stack = [0u8; 4097];
        let (mut size, mut next, mut prev) = (min + 1, clear + 2, None::<u32>);
        let mut first = 0u8;
        let (mut acc, mut bits) = (0u32, 0u32);
        let mut done = w == 0;
        loop {
            let len = *self.data.get(self.pos)? as usize;
            self.pos += 1;
            if len == 0 {
                return Some(());
            }
            let block = self.data.get(self.pos..self.pos + len)?;
            self.pos += len;
            for &b in block {
                if done {
                    break;
                }
                acc |= (b as u32) << bits;
                bits += 8;
                while bits >= size {
                    let code = acc & ((1 << size) - 1);
                    acc >>= size;
                    bits -= size;
                    if code == clear {
                        size = min + 1;
                        next = clear + 2;
                        prev = None;
                        continue;
                    }
                    if code == end || (code > next) || (prev.is_none() && code >= clear) {
                        done = true;
                        break;
                    }
                    let mut sp = 0;
                    let mut c = code;
                    if code == next {
                        stack[sp] = first;
                        sp += 1;
                        c = prev.unwrap_or(0);
                    }
                    while c >= clear {
                        stack[sp] = suffix[c as usize];
                        sp += 1;
                        c = prefix[c as usize] as u32;
                    }
                    first = c as u8;
                    put(first);
                    while sp > 0 {
                        sp -= 1;
                        put(stack[sp]);
                    }
                    if let Some(p) = prev {
                        if next < 4096 {
                            prefix[next as usize] = p as u16;
                            suffix[next as usize] = first;
                            next += 1;
                            if next == 1 << size && size < 12 {
                                size += 1;
                            }
                        }
                    }
                    prev = Some(code);
                }
            }
        }
    }
}

fn deinterlace(n: usize, h: usize) -> usize {
    let mut n = n;
    for (s, st) in [(0, 8), (4, 8), (2, 4), (1, 2)] {
        let c = (h + st - 1).saturating_sub(s) / st;
        if n < c {
            return s + n * st;
        }
        n -= c;
    }
    h
}

fn palette(d: &[u8], pos: &mut usize, flags: u8) -> Option<Vec<u32>> {
    let n = 3 * (2usize << (flags & 7));
    let p = d.get(*pos..*pos + n)?;
    *pos += n;
    Some(p.chunks_exact(3).map(|c| 0xFF00_0000 | (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32).collect())
}
