//! Renders text (via Windows GDI with full Turkish UTF-8 support) and image overlays (decoded
//! ONCE per file path via FFmpeg PAM RGBA, then resized in memory in pure Rust). Opacity is
//! applied at blend/draw time with zero re-decoding, zero GDI work, and zero texture re-uploads.
use super::*;
use std::{
    collections::HashMap,
    os::windows::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
    ptr,
};
use windows_sys::Win32::{
    Foundation::RECT,
    Graphics::Gdi::*,
    UI::Controls::Dialogs::*,
};

/// A rasterized overlay at full opacity (`1.0`), ready for both GPU preview (`rgba`) and
/// real-time NV12 compositing (`y, u, v, a`). Opacity is applied live without rebuilding.
pub struct Layer {
    pub w: usize,
    pub h: usize,
    pub rgba: Arc<Vec<u8>>,
    y: Vec<u8>,
    u: Vec<u8>,
    v: Vec<u8>,
    a: Vec<u8>,
}

impl Layer {
    pub fn from_rgba(w: usize, h: usize, rgba: Vec<u8>) -> Option<Self> {
        if w == 0 || h == 0 || rgba.len() != w * h * 4 {
            return None;
        }
        let n = w * h;
        let (mut y, mut u, mut v, mut a) = (
            Vec::with_capacity(n),
            Vec::with_capacity(n),
            Vec::with_capacity(n),
            Vec::with_capacity(n),
        );
        for px in rgba.chunks_exact(4) {
            let (r, g, b, alpha) = (px[0] as i32, px[1] as i32, px[2] as i32, px[3]);
            y.push((((66 * r + 129 * g + 25 * b + 128) >> 8) + 16).clamp(16, 235) as u8);
            u.push((((-38 * r - 74 * g + 112 * b + 128) >> 8) + 128).clamp(16, 240) as u8);
            v.push((((112 * r - 94 * g - 18 * b + 128) >> 8) + 128).clamp(16, 240) as u8);
            a.push(alpha);
        }
        Some(Self {
            w,
            h,
            rgba: Arc::new(rgba),
            y,
            u,
            v,
            a,
        })
    }

    /// Alpha-blends this layer onto a 1280x720 NV12 buffer at its normalized place with live
    /// opacity (`0.0..=1.0`) and mirroring. Zero allocations and zero re-decoding.
    pub fn blend_nv12(&self, dst: &mut [u8], at: &studio::Place) {
        assert_eq!(dst.len(), SIZE);
        let (norm_x, norm_y) = (at.x, at.y);
        let op = (at.opacity.clamp(0., 1.) * 255.).round() as u32;
        if op == 0 {
            return;
        }
        let ox = ((W.saturating_sub(self.w)) as f32 * norm_x.clamp(0., 1.)).round() as usize;
        let oy = ((H.saturating_sub(self.h)) as f32 * norm_y.clamp(0., 1.)).round() as usize;
        let bw = self.w.min(W.saturating_sub(ox));
        let bh = self.h.min(H.saturating_sub(oy));
        if bw == 0 || bh == 0 {
            return;
        }
        let (dst_y, dst_uv) = dst.split_at_mut(W * H);
        // Mirroring only changes which source pixel is read.
        let col = |x: usize| if at.flip_x { self.w - 1 - x } else { x };
        let row = |y: usize| if at.flip_y { self.h - 1 - y } else { y };

        // Luma (Y) plane
        for dy in 0..bh {
            let s_row = row(dy) * self.w;
            let d_row = (oy + dy) * W + ox;
            for dx in 0..bw {
                let si = s_row + col(dx);
                let base_a = self.a[si] as u32;
                if base_a == 0 {
                    continue;
                }
                let a = if op == 255 {
                    base_a
                } else {
                    (base_a * op + 127) / 255
                };
                if a == 0 {
                    continue;
                }
                if a == 255 {
                    dst_y[d_row + dx] = self.y[si];
                } else {
                    let cur = dst_y[d_row + dx] as u32;
                    dst_y[d_row + dx] =
                        ((cur * (255 - a) + self.y[si] as u32 * a + 127) / 255) as u8;
                }
            }
        }

        // Chroma (UV) plane (2x2 subsampled, interleaved U, V)
        let y0 = oy & !1;
        let x0 = ox & !1;
        let y1 = (oy + bh).min(H);
        let x1 = (ox + bw).min(W);
        let mut py = y0;
        while py < y1 {
            let sy = py.saturating_sub(oy).min(bh - 1);
            let uv_row = (py / 2) * W;
            let mut px = x0;
            while px < x1 {
                let sx = px.saturating_sub(ox).min(bw - 1);
                let si = row(sy) * self.w + col(sx);
                let base_a = self.a[si] as u32;
                if base_a > 0 {
                    let a = if op == 255 {
                        base_a
                    } else {
                        (base_a * op + 127) / 255
                    };
                    if a > 0 {
                        let di = uv_row + px;
                        if a == 255 {
                            dst_uv[di] = self.u[si];
                            dst_uv[di + 1] = self.v[si];
                        } else {
                            let inv = 255 - a;
                            dst_uv[di] =
                                ((dst_uv[di] as u32 * inv + self.u[si] as u32 * a + 127) / 255)
                                    as u8;
                            dst_uv[di + 1] =
                                ((dst_uv[di + 1] as u32 * inv + self.v[si] as u32 * a + 127)
                                    / 255) as u8;
                        }
                    }
                }
                px += 2;
            }
            py += 2;
        }
    }
}

/// Decoded source image cached in memory so resizing and opacity changes never respawn FFmpeg.
struct RawImage {
    w: usize,
    h: usize,
    rgba: Vec<u8>,
}

impl RawImage {
    /// Decodes any FFmpeg-supported image once into RGBA capped within 1280x720.
    fn decode(path: &str) -> Option<Self> {
        let path = path.trim();
        if path.is_empty() || !Path::new(path).is_file() {
            return None;
        }
        let local = asset("ffmpeg.exe");
        let mut cmd = Command::new(if local.is_file() {
            local
        } else {
            "ffmpeg.exe".into()
        });
        let out = cmd
            .creation_flags(0x08000000)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .args(["-nostdin", "-v", "error", "-i"])
            .arg(path)
            .args([
                "-frames:v",
                "1",
                "-vf",
                "scale='min(1280,iw)':'min(720,ih)':force_original_aspect_ratio=decrease",
                "-vcodec",
                "pam",
                "-pix_fmt",
                "rgba",
                "-f",
                "image2pipe",
                "pipe:1",
            ])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let (w, h, rgba) = parse_pam_rgba(&out.stdout)?;
        Some(Self { w, h, rgba })
    }

    /// Fast pure-Rust bilinear resize to fit `scale` (fraction of 1280px output width).
    fn resize(&self, scale: f32) -> Option<Layer> {
        let s = scale.clamp(0.06, 0.85);
        let max_w = (W as f32 * s).round().max(32.) as usize;
        let max_h = (H as f32 * (s * 1.4).min(0.95)).round().clamp(32., H as f32) as usize;
        let k = (max_w as f32 / self.w as f32).min(max_h as f32 / self.h as f32);
        let dw = ((self.w as f32 * k).round() as usize).clamp(16, W);
        let dh = ((self.h as f32 * k).round() as usize).clamp(16, H);
        if dw == self.w && dh == self.h {
            return Layer::from_rgba(dw, dh, self.rgba.clone());
        }
        let mut out = vec![0u8; dw * dh * 4];
        let (sw, sh) = (self.w, self.h);
        let rx = (sw as f32 - 1.).max(0.) / (dw as f32 - 1.).max(1.);
        let ry = (sh as f32 - 1.).max(0.) / (dh as f32 - 1.).max(1.);
        // Precompute horizontal sample coordinates & weights
        let xs: Vec<(usize, usize, u32)> = (0..dw)
            .map(|x| {
                let fx = x as f32 * rx;
                let x0 = (fx as usize).min(sw - 1);
                let x1 = (x0 + 1).min(sw - 1);
                (x0 * 4, x1 * 4, ((fx - x0 as f32) * 256.).round() as u32)
            })
            .collect();
        for y in 0..dh {
            let fy = y as f32 * ry;
            let y0 = (fy as usize).min(sh - 1);
            let y1 = (y0 + 1).min(sh - 1);
            let wy = ((fy - y0 as f32) * 256.).round() as u32;
            let wy0 = 256 - wy;
            let r0 = &self.rgba[y0 * sw * 4..(y0 + 1) * sw * 4];
            let r1 = &self.rgba[y1 * sw * 4..(y1 + 1) * sw * 4];
            let dst = &mut out[y * dw * 4..(y + 1) * dw * 4];
            for (x, &(x0, x1, wx)) in xs.iter().enumerate() {
                let wx0 = 256 - wx;
                let di = x * 4;
                for c in 0..4 {
                    let top = r0[x0 + c] as u32 * wx0 + r0[x1 + c] as u32 * wx;
                    let bot = r1[x0 + c] as u32 * wx0 + r1[x1 + c] as u32 * wx;
                    dst[di + c] = ((top * wy0 + bot * wy + 32768) >> 16) as u8;
                }
            }
        }
        Layer::from_rgba(dw, dh, out)
    }
}

/// Renders UTF-8 text into a crisp anti-aliased full-opacity RGBA layer using Windows GDI (`Segoe UI`).
pub fn render_text(cfg: &studio::TextOverlay) -> Option<Layer> {
    let content = cfg.text.trim();
    if !cfg.at.on || content.is_empty() {
        return None;
    }
    let font_px = cfg.size.clamp(16, 96) as i32;
    let pad_x = if cfg.bg { (font_px / 2).max(14) } else { 8 };
    let pad_y = if cfg.bg { (font_px / 3).max(8) } else { 6 };
    let max_text_w = (W as i32 - pad_x * 2 - 24).max(200);
    let wide: Vec<u16> = content.encode_utf16().collect();
    let face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();

    unsafe {
        let dc = CreateCompatibleDC(ptr::null_mut());
        if dc.is_null() {
            return None;
        }
        let font = CreateFontW(
            -font_px,
            0,
            0,
            0,
            FW_SEMIBOLD as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            ANTIALIASED_QUALITY as u32,
            (DEFAULT_PITCH | FF_DONTCARE) as u32,
            face.as_ptr(),
        );
        let old_font = SelectObject(dc, font);

        let mut rc = RECT {
            left: 0,
            top: 0,
            right: max_text_w,
            bottom: H as i32,
        };
        let flags = DT_WORDBREAK | DT_NOPREFIX | DT_LEFT;
        DrawTextW(dc, wide.as_ptr(), wide.len() as i32, &mut rc, flags | DT_CALCRECT);

        let tw = (rc.right - rc.left).clamp(1, max_text_w);
        let th = (rc.bottom - rc.top).clamp(1, H as i32 - pad_y * 2);
        let w = (tw + pad_x * 2).min(W as i32) as usize;
        let h = (th + pad_y * 2).min(H as i32) as usize;

        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = w as i32;
        bmi.bmiHeader.biHeight = -(h as i32); // top-down
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;

        let mut bits: *mut core::ffi::c_void = ptr::null_mut();
        let dib = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
        if dib.is_null() || bits.is_null() {
            SelectObject(dc, old_font);
            DeleteObject(font);
            DeleteDC(dc);
            return None;
        }
        let old_bmp = SelectObject(dc, dib);
        ptr::write_bytes(bits.cast::<u8>(), 0, w * h * 4);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, 0x00FF_FFFF);

        let mut draw_rc = RECT {
            left: pad_x,
            top: pad_y,
            right: pad_x + tw,
            bottom: pad_y + th,
        };
        DrawTextW(dc, wide.as_ptr(), wide.len() as i32, &mut draw_rc, flags);
        GdiFlush();

        let mask = std::slice::from_raw_parts(bits.cast::<u8>(), w * h * 4).to_vec();
        SelectObject(dc, old_bmp);
        SelectObject(dc, old_font);
        DeleteObject(dib);
        DeleteObject(font);
        DeleteDC(dc);

        let mut rgba = vec![0u8; w * h * 4];

        if cfg.bg {
            let rad = (h as f32 * 0.24).clamp(8., 16.);
            let (fw, fh) = (w as f32, h as f32);
            for y in 0..h {
                for x in 0..w {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let dx = (rad - px).max(px - (fw - rad)).max(0.);
                    let dy = (rad - py).max(py - (fh - rad)).max(0.);
                    let dist = dx.hypot(dy) - rad;
                    let cov = (0.5 - dist).clamp(0., 1.);
                    if cov <= 0. {
                        continue;
                    }
                    let border = dist > -1.3 && dist < 0.2;
                    let i = (y * w + x) * 4;
                    if border {
                        rgba[i] = 95;
                        rgba[i + 1] = 110;
                        rgba[i + 2] = 98;
                        rgba[i + 3] = (cov * 150.) as u8;
                    } else {
                        rgba[i] = 10;
                        rgba[i + 1] = 14;
                        rgba[i + 2] = 11;
                        rgba[i + 3] = (cov * 196.) as u8;
                    }
                }
            }
        }

        let [tr, tg, tb] = cfg.color;
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) * 4;
                let cov = mask[i + 1];
                let sh = if x >= 2 && y >= 2 {
                    let si = ((y - 2) * w + (x - 2)) * 4;
                    (mask[si + 1] as u32 * 150 / 255) as u8
                } else {
                    0
                };
                if sh > 0 {
                    over_pixel(&mut rgba[i..i + 4], [0, 0, 0, sh]);
                }
                if cov > 0 {
                    over_pixel(&mut rgba[i..i + 4], [tr, tg, tb, cov]);
                }
            }
        }

        Layer::from_rgba(w, h, rgba)
    }
}

fn over_pixel(dst: &mut [u8], src: [u8; 4]) {
    let sa = src[3] as f32 / 255.;
    if sa <= 0. {
        return;
    }
    let da = dst[3] as f32 / 255.;
    let out_a = sa + da * (1. - sa);
    if out_a <= 0. {
        return;
    }
    for c in 0..3 {
        let sc = src[c] as f32;
        let dc = dst[c] as f32;
        dst[c] = ((sc * sa + dc * da * (1. - sa)) / out_a)
            .round()
            .clamp(0., 255.) as u8;
    }
    dst[3] = (out_a * 255.).round().clamp(0., 255.) as u8;
}

fn parse_pam_rgba(bytes: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    let marker = b"ENDHDR\n";
    let end = bytes.windows(marker.len()).position(|w| w == marker)?;
    let head = std::str::from_utf8(&bytes[..end]).ok()?;
    let (mut w, mut h, mut depth) = (0usize, 0usize, 0usize);
    for line in head.lines() {
        let mut parts = line.split_whitespace();
        match (parts.next(), parts.next()) {
            (Some("WIDTH"), Some(v)) => w = v.parse().ok()?,
            (Some("HEIGHT"), Some(v)) => h = v.parse().ok()?,
            (Some("DEPTH"), Some(v)) => depth = v.parse().ok()?,
            _ => {}
        }
    }
    if w == 0 || h == 0 || depth != 4 {
        return None;
    }
    let data = &bytes[end + marker.len()..];
    if data.len() < w * h * 4 {
        return None;
    }
    Some((w, h, data[..w * h * 4].to_vec()))
}

/// Opens a native Windows file picker for overlay images. `many` allows more than one file.
pub fn pick_images(many: bool) -> Vec<String> {
    let filter: Vec<u16> = "Resim Dosyaları (*.png;*.jpg;*.jpeg;*.webp;*.bmp;*.gif)\0*.png;*.jpg;*.jpeg;*.webp;*.bmp;*.gif\0Tüm Dosyalar (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title: Vec<u16> = "Kamera üstü fotoğraf seç\0".encode_utf16().collect();
    let mut buf = vec![0u16; 32768];
    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.lpstrFile = buf.as_mut_ptr();
    ofn.nMaxFile = buf.len() as u32;
    ofn.lpstrTitle = title.as_ptr();
    ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER;
    if many {
        ofn.Flags |= OFN_ALLOWMULTISELECT;
    }
    if unsafe { GetOpenFileNameW(&mut ofn) } == 0 {
        return Vec::new();
    }
    picked_paths(&buf)
}
/// One file arrives as its full path. Several arrive as the folder followed by the names.
fn picked_paths(buf: &[u16]) -> Vec<String> {
    let mut parts = buf
        .split(|&c| c == 0)
        .take_while(|p| !p.is_empty())
        .map(String::from_utf16_lossy);
    let Some(first) = parts.next() else {
        return Vec::new();
    };
    let names: Vec<String> = parts
        .map(|n| Path::new(&first).join(n).to_string_lossy().into_owned())
        .collect();
    if names.is_empty() {
        vec![first]
    } else {
        names
    }
}

#[derive(PartialEq)]
struct TextKey {
    on: bool,
    text: String,
    size: u32,
    color: [u8; 3],
    bg: bool,
}

#[derive(PartialEq)]
struct ImageResizeKey {
    on: bool,
    scale_q: u16,
}

/// The visible layers by overlay id, from the lowest to the topmost.
pub type Stamps = Vec<(u32, Arc<Layer>)>;

#[derive(Default)]
struct TextSlot {
    key: Option<TextKey>,
    layer: Option<Arc<Layer>>,
}

impl TextSlot {
    fn sync(&mut self, text: &studio::TextOverlay) -> bool {
        let key = TextKey {
            on: text.at.on,
            text: text.text.clone(),
            size: text.size,
            color: text.color,
            bg: text.bg,
        };
        if self.key.as_ref() == Some(&key) {
            return false;
        }
        self.layer = render_text(text).map(Arc::new);
        self.key = Some(key);
        true
    }
}

#[derive(Default)]
struct ImageSlot {
    path: String,
    raw: Option<RawImage>,
    key: Option<ImageResizeKey>,
    layer: Option<Arc<Layer>>,
}

impl ImageSlot {
    fn sync(&mut self, image: &studio::ImageOverlay) -> bool {
        // Decode source file with FFmpeg ONLY when `path` actually changes (and image is enabled).
        let path = image.path.trim();
        if path.is_empty() {
            if !self.path.is_empty() {
                *self = Self::default();
            }
        } else if image.at.on && self.path != path {
            self.raw = RawImage::decode(path);
            self.path = path.to_owned();
            self.key = None; // force resize from newly decoded source
        }

        let key = ImageResizeKey {
            on: image.at.on,
            scale_q: (image.scale.clamp(0.06, 0.85) * 200.).round() as u16,
        };
        if self.key.as_ref() == Some(&key) {
            return false;
        }
        let raw = self.raw.as_ref().filter(|_| image.at.on);
        self.layer = raw.and_then(|r| r.resize(image.scale)).map(Arc::new);
        self.key = Some(key);
        true
    }
}

/// Caches rasterized layers and decoded source images so moving, mirroring or changing opacity
/// does ZERO re-decoding and ZERO GDI work, and resizing an image does pure-Rust in-memory
/// scaling without ever respawning FFmpeg. Changing one overlay leaves the others untouched.
#[derive(Default)]
pub struct Cache {
    texts: HashMap<u32, TextSlot>,
    images: HashMap<u32, ImageSlot>,
}

impl Cache {
    /// Updates cached layers if needed. Returns whether one was rebuilt, and the visible layers.
    pub fn sync(&mut self, ov: &studio::Overlay) -> (bool, Stamps) {
        self.texts.retain(|id, _| ov.texts.iter().any(|t| t.at.id == *id));
        self.images.retain(|id, _| ov.images.iter().any(|i| i.at.id == *id));
        let mut changed = false;
        let mut stamps = Stamps::new();
        for image in &ov.images {
            let slot = self.images.entry(image.at.id).or_default();
            changed |= slot.sync(image);
            stamps.extend(slot.layer.clone().map(|l| (image.at.id, l)));
        }
        for text in &ov.texts {
            let slot = self.texts.entry(text.at.id).or_default();
            changed |= slot.sync(text);
            stamps.extend(slot.layer.clone().map(|l| (text.at.id, l)));
        }
        (changed, stamps)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_turkish_text_and_blends_nv12() {
        let cfg = studio::TextOverlay {
            at: studio::Place {
                on: true,
                x: 0.05,
                y: 0.9,
                ..Default::default()
            },
            text: "Kadraj · Türkçe ŞĞÜİÖÇ".into(),
            size: 36,
            color: [145, 255, 65],
            bg: true,
        };
        let layer = render_text(&cfg).expect("GDI text render");
        assert!(layer.w > 100 && layer.h > 30);
        assert!(layer.rgba.chunks_exact(4).any(|p| p[3] > 200));

        let mut nv12_full = vec![16u8; SIZE];
        nv12_full[W * H..].fill(128);
        layer.blend_nv12(&mut nv12_full, &cfg.at);
        assert_eq!(nv12_full[0], 16);
        let peak_full = *nv12_full[W * (H - 120)..W * H].iter().max().unwrap();
        assert!(peak_full > 120);

        let mut nv12_half = vec![16u8; SIZE];
        nv12_half[W * H..].fill(128);
        let faint = studio::Place { opacity: 0.4, ..cfg.at };
        layer.blend_nv12(&mut nv12_half, &faint);
        let peak_half = *nv12_half[W * (H - 120)..W * H].iter().max().unwrap();
        assert!(peak_half > 40 && peak_half < peak_full, "{peak_half} vs {peak_full}");
    }

    #[test]
    fn opacity_and_resize_never_respawn_ffmpeg() {
        let tmp = std::env::temp_dir().join("kadraj-overlay-fast-test.png");
        let local = asset("ffmpeg.exe");
        let status = Command::new(if local.is_file() { local } else { "ffmpeg.exe".into() })
            .creation_flags(0x08000000)
            .args([
                "-y",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=c=0x91ff41:s=320x200:d=0.1",
                "-frames:v",
                "1",
            ])
            .arg(&tmp)
            .status()
            .unwrap();
        assert!(status.success());

        let mut cache = Cache::default();
        let mut ov = studio::Overlay::default();
        ov.add_image(tmp.to_string_lossy().into());
        ov.images[0].scale = 0.25;

        // First sync decodes once via FFmpeg.
        let (changed, stamps) = cache.sync(&ov);
        assert!(changed);
        let first_layer = stamps.first().expect("decoded image").1.clone();
        let _ = std::fs::remove_file(&tmp);

        // Even with the source file deleted from disk, changing opacity 50 times must be instant
        // and reuse the exact same Arc<Layer> (zero FFmpeg calls!).
        let t0 = Instant::now();
        for i in 1..=50 {
            ov.images[0].at.opacity = i as f32 / 50.;
            ov.images[0].at.flip_x = i % 2 == 0;
            let (changed, stamps) = cache.sync(&ov);
            assert!(!changed);
            assert!(Arc::ptr_eq(&stamps[0].1, &first_layer));
        }
        assert!(t0.elapsed() < ms(5), "opacity sync took {:?}", t0.elapsed());

        // Resizing 20 times in memory must ALSO succeed without the file on disk and stay fast!
        let t1 = Instant::now();
        let mut last_w = 0;
        for i in 0..20 {
            ov.images[0].scale = 0.10 + i as f32 * 0.03;
            let (changed, stamps) = cache.sync(&ov);
            assert!(changed);
            let l = &stamps.first().expect("in-memory resize").1;
            assert!(l.w >= last_w);
            last_w = l.w;
        }
        assert!(t1.elapsed() < ms(250), "20 in-memory resizes took {:?}", t1.elapsed());

        // Verify live NV12 blend respects opacity cleanly.
        let (_, stamps) = cache.sync(&ov);
        let mut nv12 = vec![16u8; SIZE];
        nv12[W * H..].fill(128);
        let at = studio::Place { x: 0.95, y: 0.05, opacity: 0.5, ..Default::default() };
        stamps[0].1.blend_nv12(&mut nv12, &at);
        assert_eq!(nv12[0], 16);
        assert!(nv12[..W * 250].iter().any(|&v| v > 80 && v < 180));
    }

    #[test]
    fn mirrors_what_is_blended() {
        // Four plain quarters: red, green / blue, white.
        let (w, h) = (80, 40);
        let quarter = [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255], [255u8; 4]];
        let rgba = (0..w * h).flat_map(|i| quarter[i % w * 2 / w + i / w * 2 / h * 2]).collect();
        let layer = Layer::from_rgba(w, h, rgba).unwrap();
        let look = |flip_x, flip_y| {
            let mut nv12 = vec![0u8; SIZE];
            let at = studio::Place { x: 0., y: 0., flip_x, flip_y, ..Default::default() };
            layer.blend_nv12(&mut nv12, &at);
            // The middle of each quarter as Y, U, V.
            [(20, 10), (60, 10), (20, 30), (60, 30)].map(|(x, y)| {
                let c = W * H + y / 2 * W + x;
                (nv12[y * W + x], nv12[c], nv12[c + 1])
            })
        };
        let [r, g, b, white] = look(false, false);
        assert!(r != g && g != b && b != white && r != b);
        assert_eq!(look(true, false), [g, r, white, b]);
        assert_eq!(look(false, true), [b, white, r, g]);
        assert_eq!(look(true, true), [white, b, g, r]);
    }

    #[test]
    fn keeps_several_layers_apart() {
        let mut ov = studio::Overlay::default();
        let ids: Vec<u32> = (0..3).map(|_| ov.add_text()).collect();
        for (i, t) in ov.texts.iter_mut().enumerate() {
            t.text = "Yazı ".repeat(i + 1);
        }
        let mut cache = Cache::default();
        let (changed, first) = cache.sync(&ov);
        assert!(changed);
        assert_eq!(first.iter().map(|s| s.0).collect::<Vec<_>>(), ids);
        assert!(first[0].1.w < first[1].1.w && first[1].1.w < first[2].1.w);

        // Removing one neither rebuilds nor swaps the others.
        ov.remove(ids[0]);
        let (changed, rest) = cache.sync(&ov);
        assert!(!changed && rest.len() == 2);
        assert!(rest.iter().zip(&first[1..]).all(|(a, b)| a.0 == b.0 && Arc::ptr_eq(&a.1, &b.1)));

        // Editing one leaves the other as it is, and a hidden one disappears.
        ov.texts[0].text = "Başka".into();
        ov.texts[1].at.on = false;
        let (changed, last) = cache.sync(&ov);
        assert!(changed && last.len() == 1 && last[0].0 == ids[1]);
    }

    #[test]
    fn reads_the_answer_of_the_file_picker() {
        let wide = |t: &str| t.encode_utf16().collect::<Vec<u16>>();
        assert!(picked_paths(&wide("\0\0")).is_empty());
        assert_eq!(picked_paths(&wide("C:\\Resim\\ş.png\0\0\0")), ["C:\\Resim\\ş.png"]);
        let many = picked_paths(&wide("C:\\Resim\0a.png\0b.jpg\0\0"));
        assert_eq!(many, ["C:\\Resim\\a.png", "C:\\Resim\\b.jpg"]);
        assert_eq!(picked_paths(&wide("C:\\\0a.png\0b.jpg\0\0")), ["C:\\a.png", "C:\\b.jpg"]);
    }
}
