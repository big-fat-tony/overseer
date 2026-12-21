//! In-process decoding of a recording for the live overlay: Windows Media Foundation's source
//! reader (no ffmpeg process, no extra DLLs: the `windows` crate is already linked) gives NV12
//! frames; this module picks one frame per analysed tick (ffmpeg's `fps` filter), scales them to
//! the analysis size (swscale-style bicubic, BT.709 limited range like the recordings) and cuts
//! the HUD and minimap crops from the full-resolution picture, as live.py's ffmpeg graph did.
//!
//! The recorder (libobs) only encodes; it has no decoder to reuse, and OBS's FFmpeg DLLs ship
//! without headers or import libraries. Media Foundation is part of Windows and its decoder
//! threads are capped at two (CODECAPI_AVDecNumWorkerThreads).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, Receiver};
use std::sync::Arc;
use std::thread::JoinHandle;

use anyhow::{anyhow, Context, Result};

use super::image::Image;

/// A source-pixel rectangle cut from the full frame and scaled to `out` (w, h).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Crop {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
    pub out: (usize, usize),
    /// cut only this many times a second (0: every analysed frame); other frames get an empty image
    pub per_s: u32,
}

/// One analysed frame.
pub struct Frame {
    /// recording second
    pub t: f64,
    /// the frame scaled to the analysis size, BGR
    pub img: Image,
    /// the crops, in the order asked for, BGR (empty when a crop's `per_s` skips this frame)
    pub crops: Vec<Image>,
}

/// An NV12 picture (full resolution), planes tightly packed.
#[derive(Clone)]
pub struct Nv12 {
    pub w: usize,
    pub h: usize,
    pub y: Vec<u8>,
    /// interleaved U V at half resolution
    pub uv: Vec<u8>,
}

/// What to decode.
#[derive(Clone, Debug)]
pub struct Request {
    pub path: String,
    pub start: f64,
    pub fps: f64,
    pub w: usize,
    pub h: usize,
    pub crops: Vec<Crop>,
    /// worker threads for the decoder and the scaling
    pub threads: usize,
}

/// Frames decoded on their own thread, a few ready ahead (live.py's Decoder).
pub struct Decoder {
    rx: Receiver<Result<Frame>>,
    alive: Arc<AtomicBool>,
    th: Option<JoinHandle<()>>,
}

/// A decoding loop: frames go to the callback until it returns false or `alive` clears.
type DecodeFn = fn(&Request, &AtomicBool, &mut dyn FnMut(Frame) -> bool) -> Result<()>;

impl Decoder {
    pub fn open(req: Request) -> Decoder {
        #[cfg(test)]
        if std::env::var_os("OVERSEER_TEST_FFMPEG_DECODE").is_some() {
            return Self::spawn(req, ffmpeg_ref::run);
        }
        Self::spawn(req, run)
    }

    fn spawn(req: Request, run: DecodeFn) -> Decoder {
        let (tx, rx) = sync_channel(6);
        let alive = Arc::new(AtomicBool::new(true));
        let a = alive.clone();
        let th = std::thread::Builder::new()
            .name("live-decode".into())
            .spawn(move || {
                let r = run(&req, &a, &mut |f| tx.send(Ok(f)).is_ok());
                if let Err(e) = r {
                    let _ = tx.send(Err(e));
                }
            })
            .expect("decode thread");
        Decoder {
            rx,
            alive,
            th: Some(th),
        }
    }

    /// The next frame; None at the end of the video.
    pub fn get(&self) -> Option<Result<Frame>> {
        self.rx.recv().ok()
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::SeqCst);
        // unblock a full channel
        while self.rx.try_recv().is_ok() {}
        if let Some(th) = self.th.take() {
            while !th.is_finished() {
                while self.rx.try_recv().is_ok() {}
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            let _ = th.join();
        }
    }
}

/// The video's size (w, h).
#[cfg(windows)]
pub fn probe(path: &str) -> Result<(usize, usize)> {
    let r = mf::Reader::open(path, 1)?;
    Ok(r.size())
}

/// The video's size (w, h) (ffprobe; builds without Media Foundation).
#[cfg(not(windows))]
pub fn probe(path: &str) -> Result<(usize, usize)> {
    ffpipe::probe(path)
}

/// Decodes `req` with ffmpeg (builds without Media Foundation, e.g. scoring on the Mac).
#[cfg(not(windows))]
pub fn run(req: &Request, alive: &AtomicBool, out: &mut dyn FnMut(Frame) -> bool) -> Result<()> {
    ffpipe::run(req, alive, out)
}

/// Decodes `req` and hands each analysed frame to `out` until it returns false or the video ends.
#[cfg(windows)]
pub fn run(req: &Request, alive: &AtomicBool, out: &mut dyn FnMut(Frame) -> bool) -> Result<()> {
    let mut reader = mf::Reader::open(&req.path, req.threads)?;
    reader.seek(req.start)?;
    let mut pick = Picker::new(req.start, req.fps);
    while alive.load(Ordering::SeqCst) {
        let Some((ts, pic)) = reader.next()? else {
            if let Some((t, p)) = pick.finish() {
                let _ = out(convert(req, t, &p));
            }
            return Ok(());
        };
        for (t, p) in pick.feed(ts, pic) {
            if !alive.load(Ordering::SeqCst) || !out(convert(req, t, &p)) {
                return Ok(());
            }
        }
    }
    Ok(())
}

fn convert(req: &Request, t: f64, p: &Nv12) -> Frame {
    let img = scale_to_bgr(p, req.w, req.h, req.threads);
    let crops = req
        .crops
        .iter()
        .map(|c| {
            if !crop_due(req, c, t) {
                return Image::new(0, 0, 3);
            }
            let full = crop_to_bgr(p, c.x, c.y, c.w, c.h);
            if (full.w, full.h) == c.out {
                full
            } else {
                full.resize_area(c.out.0, c.out.1)
            }
        })
        .collect();
    Frame { t, img, crops }
}

/// Whether a crop is cut at tick time t: every analysed frame, or the ticks `per_s` times a second.
fn crop_due(req: &Request, c: &Crop, t: f64) -> bool {
    if c.per_s == 0 || req.fps <= 0.0 {
        return true;
    }
    let n = ((t - req.start) * req.fps).round() as i64;
    let m = ((req.fps / c.per_s as f64).round() as i64).max(1);
    n.rem_euclid(m) == 0
}

/// ffmpeg's `fps` filter after an accurate `-ss` seek: output tick n is at `start + n / fps`;
/// each source frame (from the first at or after `start`, its time rebased to 0) goes to tick
/// round(rel * fps) (halves away from zero); a tick takes the last frame that rounds to it, and a
/// tick no frame rounds to repeats the previous frame.
pub struct Picker {
    start: f64,
    fps: f64,
    next: i64,
    origin: Option<f64>,
    held: Option<(i64, Nv12)>,
}

impl Picker {
    pub fn new(start: f64, fps: f64) -> Self {
        Self {
            start,
            fps,
            next: 0,
            origin: None,
            held: None,
        }
    }

    /// A decoded frame at `ts` seconds; returns the ticks that are now final.
    pub fn feed(&mut self, ts: f64, pic: Nv12) -> Vec<(f64, Nv12)> {
        // frames before the seek point are decoded (from the key frame) and dropped
        if ts < self.start - 1e-3 {
            return Vec::new();
        }
        let origin = *self.origin.get_or_insert(self.start);
        // ffmpeg works in exact rationals: a half is a half, not 0.49999 (MF times are rounded to 100 ns)
        let tick = ((ts - origin) * self.fps + 0.5 + 1e-3).floor() as i64;
        let mut out = Vec::new();
        if let Some((held_tick, held)) = self.held.take() {
            if tick > held_tick {
                // the held frame fills every tick up to this one
                while self.next < tick {
                    out.push((self.time(self.next), held.clone()));
                    self.next += 1;
                }
            }
        }
        self.held = Some((tick, pic));
        out
    }

    /// The end of the video: the last held frame takes its tick.
    pub fn finish(&mut self) -> Option<(f64, Nv12)> {
        let (tick, pic) = self.held.take()?;
        (self.next <= tick).then(|| (self.time(tick), pic))
    }

    fn time(&self, n: i64) -> f64 {
        self.start + n as f64 / self.fps
    }
}

// --- colour and scaling --------------------------------------------------------------------------

/// BT.709 limited range to BGR, fixed point. The offsets (-0.55, -1.0, -0.4 before flooring) are
/// fitted to what ffmpeg's yuv420p -> bgr24 conversion gives on the recordings (live.py's input):
/// 76 % of values exact, the rest mostly within 1.
#[inline]
fn yuv_to_bgr(y: i32, u: i32, v: i32) -> [u8; 3] {
    yuv_to_bgr_off(y, u, v, [-36045, -65536, -26214])
}

/// The same with per-channel offsets (B, G, R) in 1/65536 before flooring.
#[inline]
fn yuv_to_bgr_off(y: i32, u: i32, v: i32, off: [i32; 3]) -> [u8; 3] {
    let c = (y - 16) * 76309; // 1.164383 * 65536
    let d = u - 128;
    let e = v - 128;
    let r = (c + 117489 * e + off[2]) >> 16; // 1.792741
    let g = (c - 13975 * d - 34925 * e + off[1]) >> 16; // 0.213249, 0.532909
    let b = (c + 138438 * d + off[0]) >> 16; // 2.112402
    [
        b.clamp(0, 255) as u8,
        g.clamp(0, 255) as u8,
        r.clamp(0, 255) as u8,
    ]
}

/// Unscaled crops (HUD, minimap): the fitted offsets beat plain flooring there too (0.31 vs 0.40 mean abs).
/// Scaled main frame: ffmpeg's scaled path sits about 0.7 (B) and 0.5 (R) higher than its unscaled one.
const SCALED_OFF: [i32; 3] = [11141, -65536, 4588];

const CROP_OFF: [i32; 3] = [-36045, -65536, -26214];

/// A rectangle of the picture at full resolution (chroma repeated over its 2 x 2 pixels).
pub fn crop_to_bgr(p: &Nv12, x0: usize, y0: usize, w: usize, h: usize) -> Image {
    let x1 = (x0 + w).min(p.w);
    let y1 = (y0 + h).min(p.h);
    let (w, h) = (x1.saturating_sub(x0), y1.saturating_sub(y0));
    let mut data = Vec::with_capacity(w * h * 3);
    for y in y0..y1 {
        let yr = &p.y[y * p.w..];
        let cr = &p.uv[(y / 2) * p.w..];
        for x in x0..x1 {
            let ci = (x / 2) * 2;
            data.extend_from_slice(&yuv_to_bgr_off(
                yr[x] as i32,
                cr[ci] as i32,
                cr[ci + 1] as i32,
                CROP_OFF,
            ));
        }
    }
    Image::from_vec(w, h, 3, data)
}

/// swscale's default bicubic (B = 0, C = 0.6), widened when shrinking: for each output index the
/// first source index and its 14-bit weights.
fn bicubic_taps(src: usize, dst: usize) -> (usize, Vec<(usize, Vec<i32>)>) {
    let scale = src as f64 / dst as f64;
    let support = 2.0 * scale.max(1.0);
    let n = (2.0 * support).ceil() as usize + 1;
    let a = -0.6;
    let k = |x: f64| {
        let x = x.abs();
        if x < 1.0 {
            (a + 2.0) * x * x * x - (a + 3.0) * x * x + 1.0
        } else if x < 2.0 {
            a * x * x * x - 5.0 * a * x * x + 8.0 * a * x - 4.0 * a
        } else {
            0.0
        }
    };
    let taps = (0..dst)
        .map(|d| {
            let c = (d as f64 + 0.5) * scale - 0.5;
            let first = (c - support).ceil() as i64;
            let mut ws: Vec<f64> = (0..n)
                .map(|i| k(((first + i as i64) as f64 - c) / scale.max(1.0)))
                .collect();
            let sum: f64 = ws.iter().sum();
            ws.iter_mut().for_each(|w| *w /= sum);
            // fold taps outside the picture onto its edge
            let mut wi = vec![0i32; n];
            let lo = first.clamp(0, src as i64 - 1) as usize;
            let mut folded = vec![0f64; n];
            for (i, w) in ws.iter().enumerate() {
                let s = (first + i as i64).clamp(0, src as i64 - 1) as usize;
                folded[(s - lo).min(n - 1)] += w;
            }
            let mut total = 0;
            for (i, w) in folded.iter().enumerate() {
                wi[i] = (w * 16384.0).round() as i32;
                total += wi[i];
            }
            // weights sum to exactly 1.0 in 14 bits: the rounding error goes on the biggest tap
            let big = (0..n).max_by_key(|&i| wi[i]).unwrap_or(0);
            wi[big] += 16384 - total;
            (lo, wi)
        })
        .collect();
    (n, taps)
}

/// Flat tap tables: for output i, source indices `idx[i*n..]` and 14-bit weights `w[i*n..]`.
struct Taps {
    n: usize,
    idx: Vec<usize>,
    w: Vec<i32>,
}

fn flat_taps(src: usize, dst: usize) -> Taps {
    let (n, taps) = bicubic_taps(src, dst);
    let mut idx = Vec::with_capacity(n * dst);
    let mut w = Vec::with_capacity(n * dst);
    for (lo, ws) in taps {
        for (i, wi) in ws.into_iter().enumerate() {
            idx.push((lo + i).min(src - 1));
            w.push(wi);
        }
    }
    Taps { n, idx, w }
}

/// Scales one 8-bit plane (`stride` bytes between pixels of a row: 1 for Y, 2 for interleaved UV).
#[allow(clippy::too_many_arguments)]
fn scale_plane(
    src: &[u8],
    sw: usize,
    sh: usize,
    stride: usize,
    off: usize,
    dw: usize,
    dh: usize,
    threads: usize,
) -> Vec<u8> {
    let xt = flat_taps(sw, dw);
    let yt = flat_taps(sh, dh);
    // which source rows the output needs at all
    let mut tmp = vec![0i32; sh * dw];
    let horiz = |rows: &mut [i32], y0: usize| {
        let n = xt.n;
        for (r, row) in rows.chunks_mut(dw).enumerate() {
            let line = &src[(y0 + r) * sw * stride..(y0 + r + 1) * sw * stride];
            for (x, o) in row.iter_mut().enumerate() {
                let (ix, wx) = (&xt.idx[x * n..x * n + n], &xt.w[x * n..x * n + n]);
                let mut s = 0i32;
                for k in 0..n {
                    s += line[ix[k] * stride + off] as i32 * wx[k];
                }
                // keep 8 fractional bits (as swscale's 15-bit intermediates)
                *o = (s + 32) >> 6;
            }
        }
    };
    let mut out = vec![0u8; dw * dh];
    let vert = |rows: &mut [u8], y0: usize, tmp: &[i32]| {
        let n = yt.n;
        let mut acc = vec![0i32; dw];
        for (r, row) in rows.chunks_mut(dw).enumerate() {
            let y = y0 + r;
            acc.iter_mut().for_each(|a| *a = 1 << 21);
            for k in 0..n {
                let wy = yt.w[y * n + k];
                if wy == 0 {
                    continue;
                }
                let line = &tmp[yt.idx[y * n + k] * dw..][..dw];
                for (a, v) in acc.iter_mut().zip(line) {
                    *a += v * wy;
                }
            }
            for (o, a) in row.iter_mut().zip(&acc) {
                *o = (a >> 22).clamp(0, 255) as u8;
            }
        }
    };
    let t = threads.max(1);
    std::thread::scope(|sc| {
        let per = sh.div_ceil(t);
        for (i, part) in tmp.chunks_mut(per * dw).enumerate() {
            let horiz = &horiz;
            sc.spawn(move || horiz(part, i * per));
        }
    });
    std::thread::scope(|sc| {
        let per = dh.div_ceil(t);
        let tmp = &tmp;
        for (i, part) in out.chunks_mut(per * dw).enumerate() {
            let vert = &vert;
            sc.spawn(move || vert(part, i * per, tmp));
        }
    });
    out
}

/// The picture scaled to w x h as BGR: luma and chroma planes scaled on their own (bicubic), then
/// converted with each chroma sample over its 2 x 2 output pixels, as swscale does by default.
pub fn scale_to_bgr(p: &Nv12, w: usize, h: usize, threads: usize) -> Image {
    if w == p.w && h == p.h {
        return crop_to_bgr(p, 0, 0, w, h);
    }
    let (cw, ch) = (p.w / 2, p.h / 2);
    let (dcw, dch) = (w.div_ceil(2), h.div_ceil(2));
    let y = scale_plane(&p.y, p.w, p.h, 1, 0, w, h, threads);
    let u = scale_plane(&p.uv, cw, ch, 2, 0, dcw, dch, threads);
    let v = scale_plane(&p.uv, cw, ch, 2, 1, dcw, dch, threads);
    let mut data = vec![0u8; w * h * 3];
    for yy in 0..h {
        let row = &mut data[yy * w * 3..(yy + 1) * w * 3];
        let ci = (yy / 2) * dcw;
        for xx in 0..w {
            let px = yuv_to_bgr_off(
                y[yy * w + xx] as i32,
                u[ci + xx / 2] as i32,
                v[ci + xx / 2] as i32,
                SCALED_OFF,
            );
            row[xx * 3..xx * 3 + 3].copy_from_slice(&px);
        }
    }
    Image::from_vec(w, h, 3, data)
}

// --- Media Foundation ----------------------------------------------------------------------------

#[cfg(windows)]
mod mf {
    use super::*;
    use windows::core::{Interface, GUID, HSTRING};
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
    use windows::Win32::System::Variant::{VARIANT, VT_I8, VT_UI4};

    pub struct Reader {
        /// released in Drop before Media Foundation is shut down (a reader released after
        /// MFShutdown leaks its decoder and buffers)
        r: std::mem::ManuallyDrop<IMFSourceReader>,
        w: usize,
        h: usize,
        /// Media Foundation's time of the first frame, which ffmpeg calls 0 (MF doesn't apply the
        /// MP4's composition offset: the B-frame delay, 2 frames in OBS's recordings)
        offset: f64,
        /// this thread's COM init to undo
        com: bool,
    }

    const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

    impl Reader {
        pub fn open(path: &str, threads: usize) -> Result<Reader> {
            unsafe {
                // this thread is the decoder's own; MTA, and MF started (both reference counted)
                let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
                MFStartup(MF_VERSION, MFSTARTUP_FULL).context("Media Foundation")?;
                let r = MFCreateSourceReaderFromURL(&HSTRING::from(path), None)
                    .with_context(|| format!("opening {path}"))?;
                r.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
                r.SetStreamSelection(VIDEO, true)?;
                let t = MFCreateMediaType()?;
                t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
                r.SetCurrentMediaType(VIDEO, None, &t)
                    .context("no NV12 decoder for this video")?;
                let cur = r.GetCurrentMediaType(VIDEO)?;
                let size = cur.GetUINT64(&MF_MT_FRAME_SIZE)?;
                let (w, h) = ((size >> 32) as usize, (size & 0xffff_ffff) as usize);
                // keep the decoder to a couple of threads
                if let Ok(ex) = r.cast::<IMFSourceReaderEx>() {
                    let mut tr: Option<IMFTransform> = None;
                    if ex.GetTransformForStream(VIDEO, 0, None, &mut tr).is_ok() {
                        if let Some(api) = tr.and_then(|t| t.cast::<ICodecAPI>().ok()) {
                            let mut v = VARIANT::default();
                            let inner = &mut *v.Anonymous.Anonymous;
                            inner.vt = VT_UI4;
                            inner.Anonymous.ulVal = threads.max(1) as u32;
                            let _ = api.SetValue(&CODECAPI_AVDecNumWorkerThreads, &v);
                        }
                    }
                }
                let mut rd = Reader {
                    r: std::mem::ManuallyDrop::new(r),
                    w,
                    h,
                    offset: 0.0,
                    com,
                };
                if let Some((t0, _)) = rd.next()? {
                    rd.offset = t0;
                }
                rd.seek_raw(0.0)?;
                Ok(rd)
            }
        }

        pub fn size(&self) -> (usize, usize) {
            (self.w, self.h)
        }

        /// Seeks to recording second `s` (ffmpeg's clock).
        pub fn seek(&mut self, s: f64) -> Result<()> {
            self.seek_raw(s.max(0.0) + self.offset)
        }

        fn seek_raw(&mut self, s: f64) -> Result<()> {
            unsafe {
                let mut pv = PROPVARIANT::default();
                let inner = &mut *pv.Anonymous.Anonymous;
                inner.vt = VT_I8;
                inner.Anonymous.hVal = (s * 1e7).round() as i64;
                self.r.SetCurrentPosition(&GUID::zeroed(), &pv)?;
            }
            Ok(())
        }

        /// The next decoded picture and its time (seconds), or None at the end.
        pub fn next(&mut self) -> Result<Option<(f64, Nv12)>> {
            loop {
                let mut flags = 0u32;
                let mut ts = 0i64;
                let mut sample: Option<IMFSample> = None;
                unsafe {
                    self.r.ReadSample(
                        VIDEO,
                        0,
                        None,
                        Some(&mut flags),
                        Some(&mut ts),
                        Some(&mut sample),
                    )?;
                }
                if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                    return Ok(None);
                }
                if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                    unsafe {
                        let cur = self.r.GetCurrentMediaType(VIDEO)?;
                        let size = cur.GetUINT64(&MF_MT_FRAME_SIZE)?;
                        self.w = (size >> 32) as usize;
                        self.h = (size & 0xffff_ffff) as usize;
                    }
                }
                let Some(sample) = sample else { continue };
                return Ok(Some((ts as f64 / 1e7 - self.offset, self.copy(&sample)?)));
            }
        }

        fn copy(&self, sample: &IMFSample) -> Result<Nv12> {
            let (w, h) = (self.w, self.h);
            unsafe {
                let buf = sample.GetBufferByIndex(0)?;
                let mut y = vec![0u8; w * h];
                let mut uv = vec![0u8; w * h / 2];
                if let Ok(b2) = buf.cast::<IMF2DBuffer>() {
                    let mut p: *mut u8 = std::ptr::null_mut();
                    let mut pitch = 0i32;
                    b2.Lock2D(&mut p, &mut pitch)?;
                    let pitch = pitch as usize;
                    // the chroma plane starts after the (possibly padded) luma rows
                    let mut len = 0u32;
                    let _ = buf.GetCurrentLength().map(|l| len = l);
                    let rows = if len as usize >= pitch * h * 3 / 2 && pitch > 0 {
                        (len as usize * 2 / 3) / pitch
                    } else {
                        h
                    };
                    let rows = rows.max(h);
                    for r in 0..h {
                        let s = std::slice::from_raw_parts(p.add(r * pitch), w);
                        y[r * w..(r + 1) * w].copy_from_slice(s);
                    }
                    let base = p.add(rows * pitch);
                    for r in 0..h / 2 {
                        let s = std::slice::from_raw_parts(base.add(r * pitch), w);
                        uv[r * w..(r + 1) * w].copy_from_slice(s);
                    }
                    b2.Unlock2D()?;
                } else {
                    let mut p: *mut u8 = std::ptr::null_mut();
                    let mut len = 0u32;
                    buf.Lock(&mut p, None, Some(&mut len))?;
                    let need = w * h * 3 / 2;
                    if (len as usize) < need {
                        buf.Unlock()?;
                        return Err(anyhow!("short frame buffer"));
                    }
                    let all = std::slice::from_raw_parts(p, need);
                    y.copy_from_slice(&all[..w * h]);
                    uv.copy_from_slice(&all[w * h..need]);
                    buf.Unlock()?;
                }
                Ok(Nv12 { w, h, y, uv })
            }
        }
    }

    impl Drop for Reader {
        fn drop(&mut self) {
            unsafe {
                std::mem::ManuallyDrop::drop(&mut self.r);
                let _ = MFShutdown();
                if self.com {
                    CoUninitialize();
                }
            }
        }
    }
}

/// The decoder for builds without Media Foundation: an ffmpeg process gives the full-resolution
/// NV12 picture of each analysed tick (its `fps` filter after an accurate `-ss` seek, which is
/// what [`Picker`] does for Media Foundation's frames), and the same [`convert`] scales and crops
/// it. `ffmpeg` and `ffprobe` come from PATH. Built on Windows for tests only (it is compared
/// against Media Foundation there).
#[cfg(any(not(windows), test))]
pub mod ffpipe {
    use super::*;
    use std::io::Read;
    use std::process::{Command, Stdio};

    pub fn probe(path: &str) -> Result<(usize, usize)> {
        let o = Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-select_streams",
                "v:0",
                "-show_entries",
                "stream=width,height",
                "-of",
                "csv=p=0",
                path,
            ])
            .output()
            .context("running ffprobe")?;
        let s = String::from_utf8_lossy(&o.stdout);
        let mut it = s.trim().split(',').map(|v| v.trim().parse::<usize>());
        match (it.next(), it.next()) {
            (Some(Ok(w)), Some(Ok(h))) => Ok((w, h)),
            _ => Err(anyhow!("ffprobe gave no size for {path}: {s:?}")),
        }
    }

    pub fn run(
        req: &Request,
        alive: &AtomicBool,
        out: &mut dyn FnMut(Frame) -> bool,
    ) -> Result<()> {
        let (w, h) = probe(&req.path)?;
        let mut child = Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-nostdin",
                "-threads",
                &req.threads.to_string(),
                "-ss",
                &format!("{:.6}", req.start),
                "-i",
                &req.path,
                "-an",
                "-vf",
                &format!("fps={}", req.fps),
                "-pix_fmt",
                "nv12",
                "-f",
                "rawvideo",
                "pipe:1",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("running ffmpeg")?;
        let mut so = child.stdout.take().ok_or_else(|| anyhow!("no stdout"))?;
        let (ny, nuv) = (w * h, w * h / 2);
        let mut n = 0u64;
        while alive.load(Ordering::SeqCst) {
            let mut y = vec![0u8; ny];
            let mut uv = vec![0u8; nuv];
            if so.read_exact(&mut y).is_err() || so.read_exact(&mut uv).is_err() {
                break;
            }
            let t = req.start + n as f64 / req.fps;
            n += 1;
            if !out(convert(req, t, &Nv12 { w, h, y, uv })) {
                break;
            }
        }
        let _ = child.kill();
        let _ = child.wait();
        Ok(())
    }
}

/// Tests only: live.py's own ffmpeg graph (the Python pipeline's exact input), to tell decoder
/// differences from logic differences. Never used by the app.
#[cfg(test)]
pub mod ffmpeg_ref {
    use super::*;
    use std::io::Read;

    /// live.py's band_filter for a source 1440 high with the HUD (992 x 144) and minimap (560 x 560).
    pub fn run(
        req: &Request,
        alive: &AtomicBool,
        out: &mut dyn FnMut(Frame) -> bool,
    ) -> Result<()> {
        let (w, h) = (req.w, req.h);
        let (hc, mc) = (req.crops[0], req.crops[1]);
        let band_h = hc.out.1.max(mc.out.1);
        let vf = format!(
            "fps={fps},split=3[a][b][c];[a]scale={w}:{h}[m];[b]crop={}:{}:{}:{},scale={}:{},pad={}:{band_h}[hud];\
             [c]crop={}:{}:{}:{},scale={}:{},pad={}:{band_h}[mm];[hud][mm]hstack=inputs=2,pad={w}:{band_h}[band];[m][band]vstack",
            hc.w, hc.h, hc.x, hc.y, hc.out.0, hc.out.1, hc.out.0, mc.w, mc.h, mc.x, mc.y, mc.out.0, mc.out.1, mc.out.0,
            fps = req.fps
        );
        let mut child = std::process::Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-nostdin",
                "-threads",
                &req.threads.to_string(),
                "-ss",
                &format!("{:.3}", req.start),
                "-i",
                &req.path,
                "-an",
                "-filter_complex",
                &vf,
                "-pix_fmt",
                "bgr24",
                "-f",
                "rawvideo",
                "pipe:1",
            ])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()?;
        let mut so = child.stdout.take().ok_or_else(|| anyhow!("no stdout"))?;
        let rows = h + band_h;
        let mut buf = vec![0u8; w * rows * 3];
        let mut n = 0u64;
        while alive.load(Ordering::SeqCst) && so.read_exact(&mut buf).is_ok() {
            let full = Image::from_vec(w, rows, 3, buf.clone());
            let img = full.crop(0, 0, w as i64, h as i64);
            let hud = full.crop(0, h as i64, hc.out.0 as i64, (h + hc.out.1) as i64);
            let mm = full.crop(
                hc.out.0 as i64,
                h as i64,
                (hc.out.0 + mc.out.0) as i64,
                (h + mc.out.1) as i64,
            );
            let t = req.start + n as f64 / req.fps;
            n += 1;
            if !out(Frame {
                t,
                img,
                crops: vec![hud, mm],
            }) {
                break;
            }
        }
        let _ = child.kill();
        let _ = child.wait();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pic(v: u8) -> Nv12 {
        Nv12 {
            w: 4,
            h: 2,
            y: vec![v; 8],
            uv: vec![128; 4],
        }
    }

    #[test]
    fn sixty_fps_becomes_thirty_by_ffmpegs_rounding() {
        let mut p = Picker::new(10.0, 30.0);
        let mut got = Vec::new();
        for i in 0..8 {
            for (t, f) in p.feed(10.0 + i as f64 / 60.0, pic(i as u8)) {
                got.push((t, f.y[0]));
            }
        }
        // ticks 0,1,2,3 take frames 0, 2, 4, 6 (frame 1 at 0.5 rounds up to tick 1, frame 2 replaces it)
        let ticks: Vec<u8> = got.iter().map(|g| g.1).collect();
        assert_eq!(ticks, vec![0, 2, 4, 6]);
        assert!((got[1].0 - (10.0 + 1.0 / 30.0)).abs() < 1e-9);
    }

    #[test]
    fn a_crop_asked_twice_a_second_is_cut_on_every_fifth_tick_at_ten_fps() {
        let req = Request {
            path: String::new(),
            start: 100.0,
            fps: 10.0,
            w: 4,
            h: 2,
            crops: vec![],
            threads: 1,
        };
        let c = Crop {
            x: 0,
            y: 0,
            w: 2,
            h: 2,
            out: (2, 2),
            per_s: 2,
        };
        let due: Vec<bool> = (0..11)
            .map(|n| crop_due(&req, &c, 100.0 + n as f64 / 10.0))
            .collect();
        assert_eq!(due.iter().filter(|d| **d).count(), 3);
        assert!(due[0] && due[5] && due[10]);
        let every = Crop { per_s: 0, ..c };
        assert!((0..7).all(|n| crop_due(&req, &every, 100.0 + n as f64 / 10.0)));
        // the frame still comes, with an empty image in that crop's place
        let f = convert(
            &Request {
                crops: vec![c, every],
                ..req
            },
            100.1,
            &pic(126),
        );
        assert!(f.crops[0].is_empty() && !f.crops[1].is_empty());
    }

    #[test]
    fn grey_stays_grey_and_white_is_white() {
        assert_eq!(yuv_to_bgr(16, 128, 128), [0, 0, 0]);
        assert_eq!(yuv_to_bgr(236, 128, 128), [255, 255, 255]);
        let p = pic(126);
        let img = scale_to_bgr(&p, 2, 1, 2);
        assert!(
            img.data.iter().all(|&v| (v as i32 - 128).abs() <= 2),
            "{:?}",
            img.data
        );
    }
}

// Media Foundation against ffmpeg: Windows only
#[cfg(all(test, windows))]
mod video_tests {
    use super::*;

    /// Opening and dropping decoders (every seek and catch-up does) must not grow the process.
    #[test]
    #[ignore]
    fn reopening_does_not_leak() {
        let path = r"A:\Videos\league_recordings\2026-12-18_17-03 Ashe.mp4";
        for i in 0..40 {
            let dec = Decoder::open(Request {
                path: path.into(),
                start: 300.0 + i as f64,
                fps: 30.0,
                w: 1920,
                h: 1080,
                crops: vec![],
                threads: 2,
            });
            for _ in 0..5 {
                dec.get().unwrap().unwrap();
            }
            drop(dec);
            if i % 10 == 9 {
                let out = std::process::Command::new("powershell")
                    .args([
                        "-NoProfile",
                        "-Command",
                        &format!(
                            "(Get-Process -Id {}).WorkingSet64 / 1MB",
                            std::process::id()
                        ),
                    ])
                    .output()
                    .unwrap();
                println!(
                    "after {} opens: {} MB",
                    i + 1,
                    String::from_utf8_lossy(&out.stdout).trim()
                );
            }
        }
    }

    #[test]
    #[ignore]
    fn planes_against_ffmpeg() {
        let path = r"A:\Videos\league_recordings\2026-12-18_17-03 Ashe.mp4";
        let mut r = mf::Reader::open(path, 2).unwrap();
        r.seek(300.0).unwrap();
        let mut pick = Picker::new(300.0, 30.0);
        let p = loop {
            let (ts, p) = r.next().unwrap().unwrap();
            if let Some((_, p)) = pick.feed(ts, p).into_iter().next() {
                break p;
            }
        };
        let sc = std::process::Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-nostdin",
                "-threads",
                "2",
                "-ss",
                "300",
                "-i",
                path,
                "-an",
                "-frames:v",
                "1",
                "-vf",
                "fps=30,scale=1920:1080",
                "-pix_fmt",
                "yuv420p",
                "-f",
                "rawvideo",
                "pipe:1",
            ])
            .output()
            .unwrap()
            .stdout;
        let n = 1920 * 1080;
        let y = scale_plane(&p.y, p.w, p.h, 1, 0, 1920, 1080, 2);
        let u = scale_plane(&p.uv, p.w / 2, p.h / 2, 2, 0, 960, 540, 2);
        let v = scale_plane(&p.uv, p.w / 2, p.h / 2, 2, 1, 960, 540, 2);
        let d = |a: &[u8], b: &[u8]| {
            let abs = a
                .iter()
                .zip(b)
                .map(|(x, y)| (*x as i32 - *y as i32).abs() as f64)
                .sum::<f64>()
                / a.len() as f64;
            let ex = a.iter().zip(b).filter(|(x, y)| x == y).count() as f64 / a.len() as f64;
            (abs, ex)
        };
        println!(
            "scaled Y {:?} U {:?} V {:?}",
            d(&y, &sc[..n]),
            d(&u, &sc[n..n + n / 4]),
            d(&v, &sc[n + n / 4..])
        );
    }

    /// Which decoded frame ffmpeg's `-ss S -vf fps=30` gives at each tick (exact luma match).
    #[test]
    #[ignore]
    fn tick_mapping_against_ffmpeg() {
        let path = r"A:\Videos\league_recordings\2026-12-18_17-03 Ashe.mp4";
        let start = 300.0;
        let mut r = mf::Reader::open(path, 2).unwrap();
        r.seek(start - 0.3).unwrap();
        let mut ours = Vec::new();
        while ours.len() < 60 {
            let (ts, p) = r.next().unwrap().unwrap();
            if ts > start - 0.2 {
                ours.push((ts, p.y));
            }
        }
        let (w, h) = (2560usize, 1440usize);
        let ff = std::process::Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-nostdin",
                "-threads",
                "2",
                "-ss",
                "300",
                "-i",
                path,
                "-an",
                "-frames:v",
                "8",
                "-vf",
                "fps=30",
                "-pix_fmt",
                "yuv420p",
                "-f",
                "rawvideo",
                "pipe:1",
            ])
            .output()
            .unwrap()
            .stdout;
        for (k, fr) in ff.chunks_exact(w * h * 3 / 2).enumerate() {
            let hit = ours
                .iter()
                .find(|(_, y)| y[..] == fr[..w * h])
                .map(|(t, _)| *t);
            println!(
                "ffmpeg tick {k} (t {:.4}) = our frame at {hit:?}",
                start + k as f64 / 30.0
            );
        }
    }

    #[test]
    #[ignore]
    fn speed() {
        let path = r"A:\Videos\league_recordings\2026-12-18_17-03 Ashe.mp4";
        let mut r = mf::Reader::open(path, 2).unwrap();
        r.seek(300.0).unwrap();
        let t0 = std::time::Instant::now();
        let mut pics = Vec::new();
        for _ in 0..120 {
            pics.push(r.next().unwrap().unwrap().1);
        }
        let dec = t0.elapsed().as_secs_f64();
        println!(
            "decode: 120 source frames in {dec:.2} s ({:.0} fps)",
            120.0 / dec
        );
        let t1 = std::time::Instant::now();
        for p in pics.iter().step_by(2) {
            let _ = scale_to_bgr(p, 1920, 1080, 2);
        }
        let sc = t1.elapsed().as_secs_f64() / 60.0;
        println!("scale+convert: {:.1} ms per frame", sc * 1000.0);
    }

    /// Against live.py's ffmpeg graph (the Python pipeline's input), 2 s of the Ashe recording:
    /// `cargo test --release --lib live::decode::video_tests::matches -- --ignored --nocapture`
    /// The ffmpeg decoder (`ffpipe`, the builds without Media Foundation) gives the same bytes as
    /// Media Foundation: every analysed frame and crop over 2 s, from a seek and with 1 s crops.
    /// OVERSEER_TEST_RECORDING / OVERSEER_TEST_START pick another recording.
    #[test]
    #[ignore]
    fn ffpipe_matches_media_foundation() {
        let path = std::env::var("OVERSEER_TEST_RECORDING")
            .unwrap_or_else(|_| r"A:\Videos\league_recordings\2026-12-18_17-03 Ashe.mp4".into());
        let start: f64 = std::env::var("OVERSEER_TEST_START")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(300.0);
        let secs = 2.0;
        let crop = |x, y, w, h, per_s| Crop {
            x,
            y,
            w,
            h,
            out: (w, h),
            per_s,
        };
        let req = Request {
            path,
            start,
            fps: 30.0,
            w: 1920,
            h: 1080,
            crops: vec![crop(640, 1288, 992, 144, 0), crop(2000, 880, 560, 560, 1)],
            threads: 2,
        };
        let grab = |f: DecodeFn| {
            let mut v = Vec::new();
            f(&req, &AtomicBool::new(true), &mut |fr| {
                let keep = fr.t < start + secs - 1e-6;
                if keep {
                    v.push(fr);
                }
                keep
            })
            .unwrap();
            v
        };
        let mf = grab(run);
        let ff = grab(ffpipe::run);
        assert_eq!(mf.len(), ff.len());
        assert_eq!(mf.len(), 60);
        for (a, b) in mf.iter().zip(&ff) {
            assert!((a.t - b.t).abs() < 1e-9, "tick {} vs {}", a.t, b.t);
            assert!(a.img.data == b.img.data, "frame at {} differs", a.t);
            for (ca, cb) in a.crops.iter().zip(&b.crops) {
                assert!(ca.data == cb.data, "crop at {} differs", a.t);
            }
        }
    }

    #[test]
    #[ignore]
    fn matches_ffmpeg_on_the_ashe_recording() {
        let path = r"A:\Videos\league_recordings\2026-12-18_17-03 Ashe.mp4";
        let (start, secs) = (300.0, 2.0);
        let crop = |x, y, w, h| Crop {
            x,
            y,
            w,
            h,
            out: (w, h),
            per_s: 0,
        };
        let req = Request {
            path: path.into(),
            start,
            fps: 30.0,
            w: 1920,
            h: 1080,
            crops: vec![crop(640, 1288, 992, 144), crop(2000, 880, 560, 560)],
            threads: 2,
        };
        let grab = |f: DecodeFn| {
            let mut v = Vec::new();
            f(&req, &AtomicBool::new(true), &mut |fr| {
                let keep = fr.t < start + secs - 1e-6;
                if keep {
                    v.push(fr);
                }
                keep
            })
            .unwrap();
            v
        };
        let t0 = std::time::Instant::now();
        let ours = grab(run);
        let el = t0.elapsed().as_secs_f64();
        println!(
            "{} frames in {el:.2} s ({:.1} fps)",
            ours.len(),
            ours.len() as f64 / el
        );
        let theirs = grab(ffmpeg_ref::run);
        assert_eq!(ours.len(), theirs.len());
        let stats = |a: &Image, b: &Image| {
            let n = a.data.len() as f64;
            let abs = a
                .data
                .iter()
                .zip(&b.data)
                .map(|(x, y)| (*x as i32 - *y as i32).abs() as f64)
                .sum::<f64>()
                / n;
            let exact = a.data.iter().zip(&b.data).filter(|(x, y)| x == y).count() as f64 / n;
            (abs, exact)
        };
        let mut bias = [0f64; 3];
        for (a, b) in ours.iter().zip(&theirs) {
            for (k, (x, y)) in a.img.data.iter().zip(&b.img.data).enumerate() {
                bias[k % 3] += *x as f64 - *y as f64;
            }
        }
        let n = (ours.len() * ours[0].img.data.len() / 3) as f64;
        println!(
            "signed bias B {:.3} G {:.3} R {:.3}",
            bias[0] / n,
            bias[1] / n,
            bias[2] / n
        );
        let mut worst = [0f64; 3];
        for (i, (a, b)) in ours.iter().zip(&theirs).enumerate() {
            let parts = [
                stats(&a.img, &b.img),
                stats(&a.crops[0], &b.crops[0]),
                stats(&a.crops[1], &b.crops[1]),
            ];
            if i % 15 == 0 {
                println!("frame {i}: frame {:.3} abs ({:.0}% exact), HUD {:.3} ({:.0}%), minimap {:.3} ({:.0}%)",
                    parts[0].0, parts[0].1 * 100.0, parts[1].0, parts[1].1 * 100.0, parts[2].0, parts[2].1 * 100.0);
            }
            for k in 0..3 {
                worst[k] = worst[k].max(parts[k].0);
            }
        }
        println!(
            "worst mean abs diff: frame {:.3}, HUD {:.3}, minimap {:.3}",
            worst[0], worst[1], worst[2]
        );
        assert!(worst.iter().all(|&w| w < 1.0), "{worst:?}");
    }
}
