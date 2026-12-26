use super::*;
use anyhow::Result;
use futures::StreamExt;
use retina::{
    client::{Credentials, PlayOptions, Session, SessionOptions, SetupOptions},
    codec::{CodecItem, FrameFormat, ParametersRef},
};
use std::{
    io::{Read, Write},
    os::windows::process::CommandExt,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::SyncSender,
    },
};

/// A tightly packed NV12 picture. Sources keep their native size so zoom can use every pixel.
#[derive(Clone)]
pub struct Pic {
    pub w: usize,
    pub h: usize,
    pub data: Arc<Vec<u8>>,
}
impl Pic {
    pub fn new(w: usize, h: usize, data: Vec<u8>) -> Self {
        assert_eq!(data.len(), w * h * 3 / 2);
        Self {
            w,
            h,
            data: Arc::new(data),
        }
    }
    pub fn blank() -> Self {
        let mut v = vec![16; SIZE];
        v[W * H..].fill(128);
        Self::new(W, H, v)
    }
    pub fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.data, &other.data)
    }
    // BT.601 limited-range NV12. The detector samples only its own input pixels.
    pub fn pixel(&self, x: usize, y: usize) -> [u8; 3] {
        let (w, d) = (self.w, &self.data);
        let i = w * self.h + (y / 2) * w + (x & !1);
        let l = (d[y * w + x] as i32 - 16) * 298 + 128;
        let u = d[i] as i32 - 128;
        let v = d[i + 1] as i32 - 128;
        [l + 409 * v, l - 100 * u - 208 * v, l + 516 * u].map(|c| (c >> 8).clamp(0, 255) as u8)
    }
}
/// `stop` marks faults that another attempt cannot fix.
#[derive(Debug)]
pub struct Fault {
    pub stop: bool,
    pub text: String,
}
impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}
impl std::error::Error for Fault {}
fn fault(stop: bool, text: impl Into<String>) -> anyhow::Error {
    Fault {
        stop,
        text: text.into(),
    }
    .into()
}
fn judge(e: anyhow::Error) -> Fault {
    let code = e
        .downcast_ref::<retina::Error>()
        .and_then(|e| e.status_code());
    match e.downcast::<Fault>() {
        Ok(f) => f,
        // Repeating a rejected password can lock the camera account.
        Err(_) if code == Some(401) => Fault {
            stop: true,
            text: "Kamera hesabı reddedildi.".into(),
        },
        Err(_) => Fault {
            stop: false,
            text: "RTSP bağlantısı kesildi. IP, hesap ve 554 portunu kontrol et.".into(),
        },
    }
}
/// Native 16:9 sizes pass through. Everything else is scaled to the output size.
pub fn source_size(dims: Option<(u32, u32)>) -> (usize, usize) {
    match dims {
        Some((w, h))
            if w > W as u32 && w <= 2560 && w * 9 == h * 16 && w % 4 == 0 && h % 4 == 0 =>
        {
            (w as usize, h as usize)
        }
        _ => (W, H),
    }
}
#[derive(Default)]
struct Flags {
    seen: AtomicBool,
    dead: AtomicBool,
}
struct Decoder {
    child: Child,
    reader: Option<thread::JoinHandle<()>>,
}
impl Drop for Decoder {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(r) = self.reader.take() {
            let _ = r.join();
        }
    }
}
struct Feed<'a> {
    shared: &'a Shared,
    signal: &'a SyncSender<()>,
    flags: &'a Arc<Flags>,
}
impl Feed<'_> {
    fn decoder(&self, demo: bool, (w, h): (usize, usize)) -> Result<(Decoder, ChildStdin)> {
        let local = asset("ffmpeg.exe");
        let mut cmd = Command::new(if local.exists() {
            local
        } else {
            "ffmpeg.exe".into()
        });
        cmd.creation_flags(0x08000000).args([
            "-nostdin",
            "-loglevel",
            "error",
            "-filter_threads",
            "1",
        ]);
        if demo {
            cmd.args(["-re", "-f", "lavfi", "-i", "testsrc2=size=1280x720:rate=20"]);
        } else {
            cmd.args([
                "-threads",
                "1",
                "-flags",
                "low_delay",
                "-probesize",
                "32",
                "-analyzeduration",
                "1",
                "-f",
                "h264",
                "-i",
                "pipe:0",
            ]);
        }
        let mut child = cmd
            .args(["-an", "-vf"])
            .arg(format!(
                "scale={w}:{h}:flags=fast_bilinear:out_color_matrix=bt601:out_range=tv"
            ))
            .args([
                "-fps_mode",
                "passthrough",
                "-pix_fmt",
                "nv12",
                "-f",
                "rawvideo",
                "-threads",
                "1",
                "pipe:1",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| {
                fault(
                    true,
                    "FFmpeg bulunamadı. ffmpeg.exe dosyasını uygulamanın yanına koy.",
                )
            })?;
        let input = child.stdin.take().unwrap();
        let mut output = child.stdout.take().unwrap();
        let (sh, signal, flags) = (self.shared.clone(), self.signal.clone(), self.flags.clone());
        let reader = thread::spawn(move || {
            let mut time = Instant::now();
            let mut count = 0;
            let logo = (!demo).then(|| logo::Logo::new(w, h));
            loop {
                let mut data = vec![0; w * h * 3 / 2];
                if output.read_exact(&mut data).is_err() {
                    break;
                }
                if let Some(l) = &logo {
                    if !sh.lock().unwrap().desk.lib.logo {
                        l.clean(&mut data);
                    }
                }
                let mut s = sh.lock().unwrap();
                if !s.run {
                    break;
                }
                count += 1;
                if time.elapsed().as_secs_f32() >= 1. {
                    s.fps = (count as f32 / time.elapsed().as_secs_f32()).round() as u32;
                    count = 0;
                    time = Instant::now();
                }
                s.last = Instant::now();
                s.message.clear();
                s.lost = false;
                s.raw = Some(Pic::new(w, h, data));
                flags.seen.store(true, Relaxed);
                let _ = signal.try_send(());
            }
            flags.dead.store(true, Relaxed);
        });
        Ok((
            Decoder {
                child,
                reader: Some(reader),
            },
            input,
        ))
    }
    async fn play(&self, c: &Camera) -> Result<()> {
        if c.demo {
            let _running = self.decoder(true, (W, H))?;
            return std::future::pending().await;
        }
        let auth = Credentials {
            username: c.user.clone(),
            password: c.pass.clone(),
        };
        let url = url::Url::parse(&format!("rtsp://{}:554/stream{}", c.ip, c.stream))?;
        let mut s = Session::describe(url, SessionOptions::default().creds(Some(auth))).await?;
        let Some(i) = s
            .streams()
            .iter()
            .position(|s| s.encoding_name().eq_ignore_ascii_case("h264"))
        else {
            let found = s
                .streams()
                .iter()
                .filter(|s| s.media() == "video")
                .map(|s| s.encoding_name().to_uppercase())
                .collect::<Vec<_>>()
                .join(", ");
            return Err(fault(
                true,
                if found.is_empty() {
                    "Kamera bu akışta görüntü yayınlamıyor. Diğer akışı dene.".into()
                } else {
                    format!(
                        "Kamera {found} yayınlıyor, Kadraj yalnızca H.264 açar. Diğer akışı dene."
                    )
                },
            ));
        };
        s.setup(i, SetupOptions::default().frame_format(FrameFormat::SIMPLE))
            .await?;
        let dims = match s.streams()[i].parameters() {
            Some(ParametersRef::Video(v)) => Some(v.pixel_dimensions()),
            _ => None,
        };
        let frames = s.play(PlayOptions::default()).await?.demuxed()?;
        tokio::pin!(frames);
        let (_running, mut input) = self.decoder(false, source_size(dims))?;
        while let Some(v) = frames.next().await {
            if let CodecItem::VideoFrame(f) = v? {
                input.write_all(f.data())?;
            }
        }
        Err(fault(false, "Kamera akışı sonlandırdı."))
    }
    async fn watch(&self) -> Result<()> {
        let begin = Instant::now();
        loop {
            tokio::time::sleep(ms(70)).await;
            let s = self.shared.lock().unwrap();
            if !s.run {
                return Ok(());
            }
            if self.flags.dead.load(Relaxed) {
                return Err(fault(
                    false,
                    "Görüntü çözülemedi. FFmpeg ve H.264 akışını kontrol et.",
                ));
            }
            let late = if self.flags.seen.load(Relaxed) {
                s.last.elapsed() > ms(3500)
            } else {
                begin.elapsed() > ms(12000)
            };
            if late {
                return Err(fault(
                    false,
                    "Görüntü zaman aşımı. IP ve Wi-Fi bağlantısını kontrol et.",
                ));
            }
        }
    }
}
/// Runs one connection. Returns whether it produced a picture and why it ended.
fn session(c: &Camera, shared: &Shared, signal: &SyncSender<()>) -> (bool, Option<Fault>) {
    let flags = Arc::new(Flags::default());
    let feed = Feed {
        shared,
        signal,
        flags: &flags,
    };
    let res = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(anyhow::Error::from)
        .and_then(|rt| {
            rt.block_on(async {
                tokio::select! {r=feed.watch()=>r,r=feed.play(c)=>r}
            })
        });
    (flags.seen.load(Relaxed), res.err().map(judge))
}
/// True if there is no picture because the camera is switched off.
fn closed(sh: &Shared) -> bool {
    let begin = Instant::now();
    loop {
        let s = sh.lock().unwrap();
        let cam = &s.desk.cam;
        if cam.known || !cam.alive || !s.run || begin.elapsed() > ms(4000) {
            return cam.known && cam.off;
        }
        drop(s);
        thread::sleep(ms(50));
    }
}
pub fn start(c: Camera, shared: Shared, ctx: egui::Context) {
    shared.lock().unwrap().desk.video_live = true;
    thread::spawn(move || {
        // The renderer outlives single connections, so the virtual camera and a
        // recording hold the last picture while the network recovers.
        let (signal, frames) = std::sync::mpsc::sync_channel(1);
        let renderer = {
            let (sh, ctx) = (shared.clone(), ctx.clone());
            thread::spawn(move || render(sh, ctx, frames))
        };
        // A camera that is switched off sends no picture, so it is switched on first.
        let begin = Instant::now();
        loop {
            let mut s = shared.lock().unwrap();
            let cam = &s.desk.cam;
            if !s.run || !(cam.busy || cam.want_off.is_some()) || begin.elapsed() > ms(15_000) {
                break;
            }
            s.message = "Kamera açılıyor…".into();
            drop(s);
            thread::sleep(ms(50));
        }
        let mut had = false;
        let mut wait = 1;
        let message = 'link: loop {
            let (seen, end) = session(&c, &shared, &signal);
            had |= seen;
            let Some(end) = end else { break None };
            // A first attempt that never showed a picture is most likely a wrong setting.
            let woke = shared.lock().unwrap().desk.cam.woke;
            let warming = !had && woke.is_some_and(|t| t.elapsed() < ms(40_000));
            let off = !had && !c.demo && closed(&shared);
            if end.stop || c.demo || !(had || warming || off) {
                break Some(end.text);
            }
            if off {
                // Stay connected, so the camera can be switched on from here.
                tray::redraw(&ctx);
                loop {
                    thread::sleep(ms(100));
                    let s = shared.lock().unwrap();
                    if !s.run {
                        break 'link None;
                    }
                    if !s.desk.cam.off {
                        break;
                    }
                }
                wait = 1;
                continue;
            }
            if seen {
                wait = 1;
            }
            {
                let mut s = shared.lock().unwrap();
                s.lost = had;
                s.fps = 0;
            }
            tray::redraw(&ctx);
            let until = Instant::now() + Duration::from_secs(wait);
            while Instant::now() < until {
                thread::sleep(ms(50));
                if !shared.lock().unwrap().run {
                    break 'link None;
                }
            }
            wait = (wait * 2).min(5);
        };
        {
            let mut s = shared.lock().unwrap();
            if let (true, Some(m)) = (s.run, message) {
                s.message = m;
            }
            s.run = false;
        }
        drop(signal);
        let _ = renderer.join();
        let mut s = shared.lock().unwrap();
        s.frame = None;
        s.cast = false;
        s.lost = false;
        s.desk.video_live = false;
        drop(s);
        tray::redraw(&ctx);
    });
}

#[derive(Default)]
struct Lens {
    log: f32,
    velocity: f32,
}
impl Lens {
    // Critical damping in log space keeps the perceived rate similar at all magnifications.
    fn step(&mut self, goal: f32, dt: f32) -> f32 {
        let g = goal.clamp(1., 10.).ln();
        let d = self.log - g;
        let rate = 8.5;
        let q = self.velocity + rate * d;
        let decay = (-rate * dt).exp();
        self.log = g + (d + q * dt) * decay;
        self.velocity = (self.velocity - rate * q * dt) * decay;
        if (self.log - g).abs() < 0.001 && self.velocity.abs() < 0.012 {
            self.log = g;
            self.velocity = 0.;
            return goal;
        }
        self.log.exp().clamp(1., 10.)
    }
}
pub fn bounds(p: Point, z: f32) -> Point {
    let h = 0.5 / z.clamp(1., 10.);
    (p.0.clamp(h, 1. - h), p.1.clamp(h, 1. - h))
}
pub fn drag(s: &mut State, delta: Point) {
    let z = s.current_zoom;
    if z <= 1. {
        return;
    }
    if s.desk.privacy {
        return;
    }
    if s.mode != 0 || s.desk.ease {
        s.pan = s.center;
    }
    s.manual();
    let delta = (
        if s.desk.lib.look.mirror {
            -delta.0
        } else {
            delta.0
        },
        if s.desk.lib.look.invert {
            -delta.1
        } else {
            delta.1
        },
    );
    if s.mode != 0 {
        s.pan = s.center;
        s.mode = 0;
        s.target = None;
        s.command = None;
    }
    s.pan = bounds((s.pan.0 - delta.0 / z, s.pan.1 - delta.1 / z), z);
}
fn render(shared: Shared, ctx: egui::Context, frames: std::sync::mpsc::Receiver<()>) {
    use std::sync::mpsc::RecvTimeoutError::*;
    let mut camera = None;
    let mut lens = Lens::default();
    let mut center = (0.5f32, 0.5f32);
    let mut lock = follow::Crop::default();
    let mut tick = Instant::now();
    let mut previous: Option<Pic> = None;
    let mut cropped = vec![0; SIZE];
    let blank = Pic::blank();
    let mut prev_look = studio::Look::default();
    let mut processed: Option<Pic> = None;
    let mut prev_record = false;
    let mut prev_preview = false;
    let mut sent = Instant::now();
    let mut stamps = stamp::Cache::default();
    let mut prev_overlay = studio::Overlay::default();
    loop {
        if matches!(frames.recv_timeout(ms(16)), Err(Disconnected)) {
            break;
        }
        let (
            data,
            goal,
            speed,
            target,
            cast,
            old_zoom,
            tracking,
            look,
            snap,
            photo,
            record,
            hide,
            private,
            quick,
            lock_on,
            came,
            overlay_cfg,
        ) = {
            let mut s = shared.lock().unwrap();
            if !s.run {
                break;
            }
            let Some(data) = s.raw.clone() else { continue };
            if s.desk
                .tour
                .is_some_and(|t| t.elapsed() >= ms(s.desk.lib.interval.clamp(3, 120) * 1000))
            {
                s.next_shot();
            }
            let private = s.desk.privacy;
            let data = if private {
                blank.clone()
            } else {
                s.desk.frozen.clone().unwrap_or(data)
            };
            let photo = !private && s.desk.photo.is_some_and(|t| t <= Instant::now());
            if photo {
                s.desk.photo = None;
            }
            let snap = std::mem::take(&mut s.desk.snap);
            (
                data,
                s.zoom,
                s.speed,
                if s.mode != 0 {
                    s.target.unwrap_or((0.5, 0.5))
                } else {
                    s.pan
                },
                s.cast,
                s.current_zoom,
                s.mode != 0 || s.desk.ease,
                if private {
                    studio::Look::default()
                } else {
                    s.desk.lib.look
                },
                snap,
                photo,
                s.desk.record,
                s.desk.preview_off,
                private,
                (s.mode != 0).then_some(if s.desk.lib.fast { 12. } else { 10. }),
                (s.mode != 0 && s.motor && (s.current_zoom > 1.01 || s.zoom > 1.01)).then(|| {
                    let flip = (s.desk.lib.flip_x, s.desk.lib.flip_y);
                    let range = if s.precise {
                        follow::drift(&s.pose, s.last - follow::VIDEO_LAG, flip)
                    } else {
                        None
                    };
                    let walk = s.aim.filter(|a| !a.search).map_or(0., |a| a.speed.0);
                    (s.sight, range, follow::across(walk, flip))
                }),
                s.last,
                s.desk.lib.overlay.clone(),
            )
        };
        let (stamps_changed, layers) = stamps.sync(&overlay_cfg);
        let overlay_changed = stamps_changed || overlay_cfg != prev_overlay;
        let dt = tick.elapsed().as_secs_f32().min(0.08);
        tick = Instant::now();
        let zoom = if snap {
            lens.log = goal.ln();
            lens.velocity = 0.;
            goal
        } else {
            lens.step(goal, dt * speed)
        };
        let old = center;
        let pace = quick.unwrap_or(6. * speed);
        let glide = |x: f32, d: f32| {
            if snap || !tracking || lock_on.is_some() || (x - d).abs() < 0.0001 {
                d
            } else {
                // Tracking has its own pace. A slow zoom must not make it late.
                x + (d - x) * (1. - (-pace * dt).exp())
            }
        };
        let target = if let Some((sight, range, walk)) = lock_on {
            if previous.as_ref().is_none_or(|p| !p.same(&data)) {
                lock.frame(motion::Small::new(&data), came, range);
            }
            lock.step(center, sight, walk, zoom, dt, quick.unwrap_or(10.))
        } else {
            lock.reset();
            target
        };
        let dest = bounds(target, zoom);
        center = bounds((glide(center.0, dest.0), glide(center.1, dest.1)), zoom);
        let changed = previous.as_ref().is_none_or(|p| !p.same(&data)) || look != prev_look;
        if !changed
            && !overlay_changed
            && zoom == old_zoom
            && center == old
            && cast == camera.is_some()
            && !photo
            && prev_record == record
            && prev_preview == hide
            && (!cast || sent.elapsed() < ms(48))
        {
            continue;
        }
        if changed {
            processed = Some(look.process(&data));
            previous = Some(data);
            prev_look = look;
        }
        prev_overlay = overlay_cfg.clone();
        let frame = processed.as_ref().unwrap().clone();
        let view = look.map(center);
        let mut output = None;
        if !cast {
            camera = None;
        }
        let has_stamp = !private && !layers.is_empty();
        if cast || photo || record {
            // Sources above the output size are reduced here, after the crop.
            let direct = zoom <= 1. && frame.w == W && !has_stamp;
            if !direct {
                if zoom <= 1. && frame.w == W {
                    cropped.copy_from_slice(frame.data.as_ref());
                } else {
                    crop(&frame, &mut cropped, zoom, view);
                }
                if !private {
                    for (id, layer) in &layers {
                        if let Some(at) = overlay_cfg.place(*id) {
                            layer.blend_nv12(&mut cropped, at);
                        }
                    }
                }
            }
            let bytes = if direct {
                frame.data.as_ref()
            } else {
                &cropped
            };
            if cast {
                if camera.is_none() {
                    camera = obs::CameraOut::open();
                }
                if let Some(out) = camera.as_mut() {
                    out.write(bytes);
                    sent = Instant::now();
                } else {
                    let mut s = shared.lock().unwrap();
                    s.cast = false;
                    s.obs_error = true;
                }
            }
            if photo || record {
                output = Some(if direct {
                    frame.data.clone()
                } else {
                    Arc::new(cropped.clone())
                });
            }
        }
        let mut s = shared.lock().unwrap();
        if !s.run {
            break;
        }
        if private != s.desk.privacy {
            continue;
        }
        if photo && !s.desk.privacy {
            media::photo(shared.clone(), output.clone().unwrap());
        }
        let launch = record && s.desk.record && s.desk.started.is_none() && !s.desk.finalizing;
        if record {
            s.desk.output = output;
        }
        if launch {
            s.desk.started = Some(Instant::now());
        }
        s.current_zoom = zoom;
        s.center = center;
        s.frame = Some(frame);
        s.desk.display_center = view;
        s.desk.stamps = layers;
        if center == dest && zoom == goal {
            s.desk.ease = false;
        }
        if zoom == 1. && s.zoom == 1. {
            s.pan = (0.5, 0.5);
        }
        drop(s);
        if launch {
            media::record(shared.clone());
        }
        if !hide || hide != prev_preview || prev_record != record || photo {
            tray::redraw(&ctx);
        }
        prev_record = record;
        prev_preview = hide;
    }
}
pub fn crop(input: &Pic, out: &mut [u8], zoom: f32, center: Point) {
    let (src_y, src_uv) = input.data.split_at(input.w * input.h);
    let (dst_y, dst_uv) = out.split_at_mut(W * H);
    let size = (input.w, input.h);
    if input.w as f32 > W as f32 * zoom {
        shrink::<1>(src_y, size, dst_y, zoom, center);
        shrink::<2>(src_uv, size, dst_uv, zoom, center);
    } else {
        scale::<1>(src_y, size, dst_y, zoom, center);
        scale::<2>(src_uv, size, dst_uv, zoom, center);
    }
}
fn origin(n: usize, zoom: f32, c: f32) -> f32 {
    let span = n as f32 / zoom;
    (c * n as f32 - span * 0.5).clamp(0., n as f32 - span)
}
// Area average for 1 to 2 source samples per output pixel. At a ratio of one it equals
// the bilinear path, so the switch is not visible during a zoom.
fn shrink<const C: usize>(
    src: &[u8],
    (sw, sh): (usize, usize),
    dst: &mut [u8],
    zoom: f32,
    center: Point,
) {
    let taps = |n: usize, m: usize, c: f32| -> Vec<(usize, [u32; 3])> {
        let start = origin(n, zoom, c);
        let r = n as f32 / zoom / m as f32;
        (0..m)
            .map(|i| {
                let p = start + i as f32 * r;
                let k = (p as usize).min(n - 3);
                let part = |j: usize| {
                    let a = p.max((k + j) as f32);
                    let b = (p + r).min((k + j + 1) as f32);
                    ((b - a).max(0.) / r * 256.).round() as u32
                };
                let (a, b) = (part(0).min(256), part(2));
                let b = b.min(256 - a);
                (k, [a, 256 - a - b, b])
            })
            .collect()
    };
    let xs = taps(sw / C, W / C, center.0);
    let ys = taps(sh / C, H / C, center.1);
    let mut cache = [[0u8; W]; 3];
    let mut ids = [usize::MAX; 3];
    for (row, &(sy, wy)) in dst.chunks_exact_mut(W).zip(&ys) {
        for j in sy..sy + 3 {
            if ids[j % 3] == j {
                continue;
            }
            ids[j % 3] = j;
            let source = &src[j * sw..(j + 1) * sw];
            for (out, &(k, wx)) in cache[j % 3].chunks_exact_mut(C).zip(&xs) {
                let s = &source[k * C..(k + 3) * C];
                for ch in 0..C {
                    out[ch] = ((s[ch] as u32 * wx[0]
                        + s[ch + C] as u32 * wx[1]
                        + s[ch + 2 * C] as u32 * wx[2]
                        + 128)
                        >> 8) as u8;
                }
            }
        }
        let [a, b, c] = [0, 1, 2].map(|j| &cache[(sy + j) % 3]);
        for i in 0..W {
            row[i] = ((a[i] as u32 * wy[0] + b[i] as u32 * wy[1] + c[i] as u32 * wy[2] + 128) >> 8)
                as u8;
        }
    }
}
// Cache the horizontally interpolated scanlines so high zoom reuses most work.
// Each UV pair is one sample; mixing adjacent U and V would corrupt colors.
fn scale<const C: usize>(
    src: &[u8],
    (sw, sh): (usize, usize),
    dst: &mut [u8],
    zoom: f32,
    center: Point,
) {
    let axis = |i: usize, n: usize, m: usize, c: f32| {
        let step = n as f32 / zoom / m as f32;
        let p = (origin(n, zoom, c) + i as f32 * step).min((n - 1) as f32);
        let k = (p as usize).min(n - 2);
        (k, ((p - k as f32) * 256.) as u16)
    };
    let mut xs = [(0usize, 0u16); W];
    for (x, slot) in xs[..W / C].iter_mut().enumerate() {
        *slot = axis(x, sw / C, W / C, center.0);
    }
    let mut cache = [[0u8; W]; 2];
    let mut ids = [usize::MAX; 2];
    for (y, row) in dst.chunks_exact_mut(W).enumerate() {
        let (sy, b) = axis(y, sh / C, H / C, center.1);
        for j in [sy, sy + 1] {
            if ids[j % 2] == j {
                continue;
            }
            ids[j % 2] = j;
            let source = &src[j * sw..(j + 1) * sw];
            let line = &mut cache[j % 2];
            for (x, &(k, a)) in xs[..W / C].iter().enumerate() {
                for ch in 0..C {
                    let i = k * C + ch;
                    line[x * C + ch] =
                        ((source[i] as u16 * (256 - a) + source[i + C] as u16 * a + 128) >> 8)
                            as u8;
                }
            }
        }
        let top = &cache[sy % 2];
        let bottom = &cache[1 - sy % 2];
        for i in 0..W {
            row[i] = ((top[i] as u16 * (256 - b) + bottom[i] as u16 * b + 128) >> 8) as u8;
        }
    }
}
#[cfg(test)]
mod lens_test {
    use super::*;
    #[test]
    fn presets_are_smooth() {
        let mut lens = Lens::default();
        let mut z = 1f32;
        for goal in [10., 1., 2., 5., 10., 2., 1.] {
            let up = goal > z;
            for _ in 0..90 {
                let next = lens.step(goal, 1. / 60.);
                assert!((next / z).ln().abs() < 0.13);
                assert!(if up {
                    next >= z - 0.0001 && next <= goal + 0.0001
                } else {
                    next <= z + 0.0001 && next >= goal - 0.0001
                });
                z = next;
            }
            assert_eq!(z, goal);
        }
    }
    #[test]
    fn frame_independent() {
        let mut l = Lens::default();
        let mut r = Lens::default();
        for _ in 0..30 {
            l.step(10., 1. / 60.);
        }
        for _ in 0..10 {
            r.step(10., 1. / 20.);
        }
        assert!((l.log - r.log).abs() < 0.0001);
    }
    #[test]

    fn fractional_samples() {
        let mut data = vec![0; SIZE];
        let mut out = vec![0; SIZE];
        data[H / 4 * W + W / 4 + 1] = 200;
        crop(&Pic::new(W, H, data.clone()), &mut out, 2., (0.5, 0.5));
        assert_eq!(out[1], 100);
        data[W * H..]
            .chunks_exact_mut(2)
            .for_each(|p| p.copy_from_slice(&[23, 174]));
        crop(&Pic::new(W, H, data), &mut out, 10., (1., 1.));
        assert!(out[W * H..].chunks_exact(2).all(|p| p == [23, 174]));
    }
    #[test]
    fn pan_edges() {
        let mut s = State {
            current_zoom: 2.,
            ..Default::default()
        };
        drag(&mut s, (0.25, -0.25));
        assert_eq!(s.pan, (0.375, 0.625));
        drag(&mut s, (1., -1.));
        assert_eq!(s.pan, (0.25, 0.75));
        assert_eq!(bounds(s.pan, 1.), (0.5, 0.5));
        s.mode = 2;
        s.center = (0.6, 0.6);
        drag(&mut s, (0., 0.));
        assert_eq!(s.pan, s.center);
        assert_eq!(s.mode, 0);
    }
    #[test]
    fn speed_scaling() {
        let mut slow = Lens::default();
        let mut fast = Lens::default();
        for _ in 0..10 {
            slow.step(5., 0.016 * 0.25);
            fast.step(5., 0.016 * 3.);
        }
        assert!(fast.log > slow.log);
        for _ in 0..420 {
            slow.step(5., 0.016 * 0.25);
            fast.step(5., 0.016 * 3.);
        }
        assert_eq!(slow.log, fast.log);
    }
    #[test]
    fn native_detail_survives_zoom() {
        // One-pixel columns are lost by an early downscale but must stay at 1.8x here.
        let (w, h) = (2304, 1296);
        let mut data = vec![128; w * h * 3 / 2];
        for (i, p) in data[..w * h].iter_mut().enumerate() {
            *p = if i % w % 2 == 0 { 40 } else { 200 };
        }
        let pic = Pic::new(w, h, data);
        let mut out = vec![0; SIZE];
        let swing = |v: &[u8]| {
            let row = &v[W * 300 + 100..W * 300 + 1100];
            row.windows(2)
                .map(|p| (p[0] as i32 - p[1] as i32).abs())
                .sum::<i32>()
                / 999
        };
        crop(&pic, &mut out, 1.8, (0.5, 0.5));
        assert!(swing(&out) > 150, "{}", swing(&out));
        assert!(out[W * H..].iter().all(|&v| v == 128));
        // The full view averages the same columns instead of aliasing them.
        crop(&pic, &mut out, 1., (0.5, 0.5));
        let mean = out[..W * H].iter().map(|&v| v as u64).sum::<u64>() / (W * H) as u64;
        assert!((118..=122).contains(&mean), "{mean}");
        assert!(swing(&out) < 60, "{}", swing(&out));
    }
    #[test]
    fn shrink_keeps_flat_color_and_edges() {
        for (w, h) in [(1920, 1080), (2304, 1296), (2560, 1440)] {
            let mut data = vec![90; w * h * 3 / 2];
            data[w * h..]
                .chunks_exact_mut(2)
                .for_each(|p| p.copy_from_slice(&[23, 174]));
            let pic = Pic::new(w, h, data);
            let mut out = vec![0; SIZE];
            for zoom in [1., 1.01, 1.3, 1.49, 1.51, 1.79, 1.81, 2., 10.] {
                for center in [(0., 0.), (0.5, 0.5), (1., 1.), (0.37, 0.81)] {
                    crop(&pic, &mut out, zoom, center);
                    assert!(out[..W * H].iter().all(|&v| v == 90), "{w} {zoom}");
                    assert!(out[W * H..].chunks_exact(2).all(|p| p == [23, 174]));
                }
            }
        }
    }
    #[test]
    fn source_sizes() {
        assert_eq!(source_size(Some((2304, 1296))), (2304, 1296));
        assert_eq!(source_size(Some((1920, 1080))), (1920, 1080));
        for d in [
            None,
            Some((640, 360)),
            Some((2560, 1920)),
            Some((3840, 2160)),
        ] {
            assert_eq!(source_size(d), (W, H));
        }
    }
}
