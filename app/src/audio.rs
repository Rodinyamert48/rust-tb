//! Hoparlorden cikan sesi (WASAPI loopback) dinler. Ses kaydedilmez;
//! yalnizca o anki spektrum hesaplanir.

use rusttb_engine::spectrum::Spectrum;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL};

struct Stream {
    client: IAudioClient,
    cap: IAudioCaptureClient,
    channels: usize,
    rate: f32,
    id: String,
}

#[derive(Default)]
pub struct Audio {
    stream: Option<Stream>,
    pub spec: Spectrum,
    next_check: f64,
    last: f64,
}

unsafe fn default_device() -> windows::core::Result<(IMMDevice, String)> {
    let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let d = e.GetDefaultAudioEndpoint(eRender, eConsole)?;
    let id = d.GetId()?;
    let s = id.to_string().unwrap_or_default();
    CoTaskMemFree(Some(id.0 as *const _));
    Ok((d, s))
}

unsafe fn open(d: &IMMDevice, id: String) -> windows::core::Result<Stream> {
    let client: IAudioClient = d.Activate(CLSCTX_ALL, None)?;
    // Bicimi 32 bit ondalikli iste; Windows gerekirse donusturur.
    let mix = client.GetMixFormat()?;
    let (ch, rate) = ((*mix).nChannels, (*mix).nSamplesPerSec);
    CoTaskMemFree(Some(mix as *const _));
    let f = WAVEFORMATEX {
        wFormatTag: 3, // WAVE_FORMAT_IEEE_FLOAT
        nChannels: ch.min(2),
        nSamplesPerSec: rate,
        nAvgBytesPerSec: rate * ch.min(2) as u32 * 4,
        nBlockAlign: ch.min(2) * 4,
        wBitsPerSample: 32,
        cbSize: 0,
    };
    let flags = AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
    client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 2_000_000, 0, &f, None)?;
    let cap: IAudioCaptureClient = client.GetService()?;
    client.Start()?;
    Ok(Stream { client, cap, channels: ch.min(2) as usize, rate: rate as f32, id })
}

impl Audio {
    pub fn active(&self) -> bool {
        self.stream.is_some()
    }

    pub fn update(&mut self, now: f64, gain: f32) {
        // Aygit degisimi / sonradan takilan kulaklik.
        if now >= self.next_check {
            self.next_check = now + 3.0;
            unsafe {
                match default_device() {
                    Ok((d, id)) if self.stream.as_ref().is_none_or(|s| s.id != id) => {
                        self.stop();
                        self.stream = open(&d, id).ok();
                    }
                    Ok(_) => {}
                    Err(_) => self.stop(),
                }
            }
        }
        let dt = (now - self.last).clamp(0.001, 0.2) as f32;
        self.last = now;
        let rate = self.stream.as_ref().map_or(48_000.0, |s| s.rate);
        let ok = self.stream.as_ref().is_none_or(|s| unsafe { drain(s, &mut self.spec, dt) }.is_ok());
        if !ok || self.stream.is_none() {
            self.stop();
            (0..512).for_each(|_| self.spec.push(0.0));
        }
        self.spec.update(rate, dt, gain);
    }

    fn stop(&mut self) {
        if let Some(s) = self.stream.take() {
            let _ = unsafe { s.client.Stop() };
        }
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        self.stop();
    }
}

unsafe fn drain(s: &Stream, spec: &mut Spectrum, dt: f32) -> windows::core::Result<()> {
    let mut got = 0;
    while s.cap.GetNextPacketSize()? > 0 {
        let (mut p, mut n, mut flags) = (core::ptr::null_mut(), 0u32, 0u32);
        s.cap.GetBuffer(&mut p, &mut n, &mut flags, None, None)?;
        let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
        let data = core::slice::from_raw_parts(p as *const f32, if silent { 0 } else { n as usize * s.channels });
        if silent {
            (0..n.min(1024)).for_each(|_| spec.push(0.0));
        }
        for f in data.chunks_exact(s.channels) {
            spec.push(f.iter().sum::<f32>() / s.channels as f32);
        }
        got += n;
        s.cap.ReleaseBuffer(n)?;
    }
    if got == 0 {
        // Hicbir sey calmiyorken loopback hic paket gondermez.
        (0..(s.rate * dt) as usize).for_each(|_| spec.push(0.0));
    }
    Ok(())
}
