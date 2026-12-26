use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, Debug)]
#[serde(default)]
pub struct Look {
    pub mirror: bool,
    pub invert: bool,
    pub light: i16,
    pub contrast: i16,
    pub saturation: i16,
    pub warmth: i16,
}
impl Look {
    pub fn map(self, p: Point) -> Point {
        (
            if self.mirror { 1. - p.0 } else { p.0 },
            if self.invert { 1. - p.1 } else { p.1 },
        )
    }
    pub fn process(self, src: &video::Pic) -> video::Pic {
        if self == Self::default() {
            return src.clone();
        }
        let w = src.w;
        let mut v = (*src.data).clone();
        let (y, uv) = v.split_at_mut(w * src.h);
        if self.light != 0 || self.contrast != 0 {
            let table: [u8; 256] = std::array::from_fn(|i| {
                (((i as i32 - 126) * (100 + self.contrast as i32) / 100) + 126 + self.light as i32)
                    .clamp(16, 235) as u8
            });
            for p in y.iter_mut() {
                *p = table[*p as usize];
            }
        }
        if self.saturation != 0 || self.warmth != 0 {
            let lut = |sign: i32| -> [u8; 256] {
                std::array::from_fn(|i| {
                    (((i as i32 - 128) * (100 + self.saturation as i32) / 100)
                        + 128
                        + sign * self.warmth as i32)
                        .clamp(16, 240) as u8
                })
            };
            let (u, v) = (lut(-1), lut(1));
            for pair in uv.chunks_exact_mut(2) {
                pair[0] = u[pair[0] as usize];
                pair[1] = v[pair[1] as usize];
            }
        }
        if self.invert {
            for plane in [&mut *y, &mut *uv] {
                let (a, b) = plane.split_at_mut(plane.len() / 2);
                for (l, r) in a.chunks_exact_mut(w).zip(b.rchunks_exact_mut(w)) {
                    l.swap_with_slice(r);
                }
            }
        }
        if self.mirror {
            for row in y.chunks_exact_mut(w) {
                row.reverse();
            }
            for row in uv.chunks_exact_mut(w) {
                let (l, r) = row.split_at_mut(w / 2);
                for (a, b) in l.chunks_exact_mut(2).zip(r.rchunks_exact_mut(2)) {
                    a.swap_with_slice(b);
                }
            }
        }
        video::Pic::new(w, src.h, v)
    }
}
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Shot {
    pub zoom: f32,
    pub center: Point,
    pub speed: f32,
    pub look: Look,
}
#[derive(Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Slot {
    pub name: String,
    pub shot: Option<Shot>,
}
impl Slot {
    pub fn label(&self, i: usize) -> String {
        match self.name.trim() {
            "" => format!("Plan {}", i + 1),
            t => t.to_owned(),
        }
    }
}
/// A saved camera angle.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Spot {
    pub name: String,
    pub at: Point,
}
/// A number for one overlay that no other overlay has until the app ends.
fn fresh_id() -> u32 {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}
/// What every overlay has, whether it is a text or an image.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Place {
    /// Not saved. Positions in the list change when an overlay is removed, this does not.
    #[serde(skip)]
    pub id: u32,
    pub on: bool,
    pub x: f32,
    pub y: f32,
    pub opacity: f32,
    /// Left and right swapped.
    pub flip_x: bool,
    /// Top and bottom swapped.
    pub flip_y: bool,
}
impl Default for Place {
    fn default() -> Self {
        Self {
            id: fresh_id(),
            on: false,
            x: 0.5,
            y: 0.5,
            opacity: 1.,
            flip_x: false,
            flip_y: false,
        }
    }
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextOverlay {
    #[serde(flatten)]
    pub at: Place,
    pub text: String,
    pub size: u32,
    pub color: [u8; 3],
    pub bg: bool,
}
impl Default for TextOverlay {
    fn default() -> Self {
        Self {
            at: Place {
                x: 0.04,
                y: 0.94,
                ..Default::default()
            },
            text: String::new(),
            size: 36,
            color: [255, 255, 255],
            bg: true,
        }
    }
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ImageOverlay {
    #[serde(flatten)]
    pub at: Place,
    pub path: String,
    pub scale: f32,
}
impl Default for ImageOverlay {
    fn default() -> Self {
        Self {
            at: Place {
                x: 0.96,
                y: 0.05,
                ..Default::default()
            },
            path: String::new(),
            scale: 0.2,
        }
    }
}
/// Images are drawn first and texts over them. Later ones cover earlier ones.
#[derive(Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(from = "OverlayFile")]
pub struct Overlay {
    pub texts: Vec<TextOverlay>,
    pub images: Vec<ImageOverlay>,
}
/// Version 1.0.0 saved a single `text` and a single `image`.
#[derive(Deserialize, Default)]
#[serde(default)]
struct OverlayFile {
    texts: Vec<TextOverlay>,
    images: Vec<ImageOverlay>,
    text: Option<TextOverlay>,
    image: Option<ImageOverlay>,
}
impl From<OverlayFile> for Overlay {
    fn from(f: OverlayFile) -> Self {
        let text = f.text.filter(|t| !t.text.trim().is_empty());
        let image = f.image.filter(|i| !i.path.trim().is_empty());
        Self {
            texts: text.into_iter().chain(f.texts).collect(),
            images: image.into_iter().chain(f.images).collect(),
        }
    }
}
impl Overlay {
    pub fn place(&self, id: u32) -> Option<&Place> {
        let mut all = self.images.iter().map(|i| &i.at).chain(self.texts.iter().map(|t| &t.at));
        all.find(|p| p.id == id)
    }
    pub fn place_mut(&mut self, id: u32) -> Option<&mut Place> {
        let images = self.images.iter_mut().map(|i| &mut i.at);
        images.chain(self.texts.iter_mut().map(|t| &mut t.at)).find(|p| p.id == id)
    }
    /// The width share of an image, or the letter height of a text.
    pub fn size(&self, id: u32) -> Option<f32> {
        let image = self.images.iter().find(|i| i.at.id == id).map(|i| i.scale);
        image.or_else(|| Some(self.texts.iter().find(|t| t.at.id == id)?.size as f32))
    }
    /// Sets the size within its limits and returns what it has become.
    pub fn resize(&mut self, id: u32, size: f32) -> Option<f32> {
        if let Some(i) = self.images.iter_mut().find(|i| i.at.id == id) {
            i.scale = size.clamp(0.06, 0.85);
            return Some(i.scale);
        }
        let t = self.texts.iter_mut().find(|t| t.at.id == id)?;
        t.size = size.round().clamp(16., 96.) as u32;
        Some(t.size as f32)
    }
    /// Adds an empty text a little above the previous one.
    pub fn add_text(&mut self) -> u32 {
        let mut t = TextOverlay::default();
        t.at.on = true;
        t.at.y -= 0.14 * (self.texts.len() % 6) as f32;
        self.texts.push(t);
        self.texts.last().unwrap().at.id
    }
    /// Adds an image a little below the previous one.
    pub fn add_image(&mut self, path: String) -> u32 {
        let mut i = ImageOverlay {
            path,
            ..Default::default()
        };
        i.at.on = true;
        i.at.y += 0.24 * (self.images.len() % 4) as f32;
        self.images.push(i);
        self.images.last().unwrap().at.id
    }
    pub fn remove(&mut self, id: u32) {
        self.texts.retain(|t| t.at.id != id);
        self.images.retain(|i| i.at.id != id);
    }
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    pub slots: [Slot; 6],
    pub look: Look,
    pub cut: bool,
    pub grid: bool,
    pub cross: bool,
    pub safe: bool,
    pub wheel: bool,
    pub interval: u64,
    pub step: u64,
    pub threshold: f32,
    pub cadence: u64,
    pub delay: u64,
    pub flip_x: bool,
    pub flip_y: bool,
    pub spots: Vec<Spot>,
    /// The spot where the camera waits, and after how many idle seconds it goes there.
    pub home: Option<usize>,
    /// The spot to which the camera turns after connecting.
    pub start: Option<usize>,
    pub idle: u64,
    pub home_exit: bool,
    /// Switch the camera on and turn to the start position when connecting.
    pub open: bool,
    /// Turn to the waiting position and switch the camera off before the connection ends.
    pub shut: bool,
    pub fast: bool,
    /// The date and time that the camera writes into the picture.
    pub clock: bool,
    /// The mark of the maker in the corner.
    pub logo: bool,
    /// Preview display scale relative to available studio width/height (0.35..=1.0).
    pub preview_scale: f32,
    /// On-camera text and image overlays (shown in preview, virtual cam, photo, recording).
    pub overlay: Overlay,
}
impl Default for Library {
    fn default() -> Self {
        Self {
            slots: Default::default(),
            look: Look::default(),
            cut: false,
            grid: false,
            cross: false,
            safe: false,
            wheel: true,
            interval: 10,
            step: 140,
            threshold: 0.075,
            cadence: 85,
            delay: 0,
            flip_x: false,
            flip_y: false,
            spots: Vec::new(),
            home: None,
            start: None,
            idle: 0,
            home_exit: false,
            open: true,
            shut: true,
            fast: false,
            clock: false,
            logo: false,
            preview_scale: 1.,
            overlay: Overlay::default(),
        }
    }
}
#[derive(Default)]
pub struct Desk {
    pub display_center: Point,
    pub lib: Library,
    pub active: Option<usize>,
    pub tour: Option<Instant>,
    pub ease: bool,
    pub snap: bool,
    pub undo: Option<Shot>,
    pub privacy: bool,
    pub frozen: Option<video::Pic>,
    pub photo: Option<Instant>,
    pub record: bool,
    pub started: Option<Instant>,
    pub finalizing: bool,
    pub toast: Option<(Instant, String)>,
    pub goto: Option<String>,
    pub refresh: bool,
    pub positions: Vec<(String, String)>,
    pub position_msg: String,
    pub stop: bool,
    pub preview_off: bool,
    pub output: Option<Arc<Vec<u8>>>,
    /// A camera angle to turn to, and a name under which the current one is saved.
    pub go: Option<Point>,
    pub add: Option<String>,
    /// The last time somebody used the camera.
    pub used: Option<Instant>,
    /// True until the motor thread has ended.
    pub motor_live: bool,
    /// True until the picture threads have ended.
    pub video_live: bool,
    pub cam: tapo::Cam,
    /// What happens right now while the camera is being switched off in order.
    pub leaving: Option<String>,
    /// The connection and the app end after that.
    pub ending: bool,
    /// The camera has reached the waiting position, or cannot.
    pub settled: bool,
    /// The camera could not be switched off.
    pub failed: bool,
    /// Rasterized text and image overlays shared between preview and NV12 output.
    pub stamps: stamp::Stamps,
}
impl State {
    pub fn notify(&mut self, t: impl Into<String>) {
        self.desk.toast = Some((Instant::now(), t.into()));
    }
    pub fn manual(&mut self) {
        self.desk.used = Some(Instant::now());
        self.desk.active = None;
        self.desk.tour = None;
        self.desk.ease = false;
        self.desk.snap = false;
    }
    /// True while the motor follows a person by angle.
    pub fn following(&self) -> bool {
        self.precise
            && self.mode != 0
            && self.motor
            && !self.lost
            && !self.desk.privacy
            && self.desk.frozen.is_none()
    }
    /// True while the motor follows in fixed steps because the camera angle is unknown.
    pub fn stepped(&self) -> bool {
        self.mode != 0 && self.motor && !self.precise
    }
    pub fn home(&self) -> Option<Point> {
        let l = &self.desk.lib;
        Some(l.spots.get(l.home?)?.at)
    }
    pub fn start(&self) -> Option<Point> {
        let l = &self.desk.lib;
        Some(l.spots.get(l.start.filter(|_| l.open)?)?.at)
    }
    /// The waiting position and the idle seconds before the camera goes there by itself.
    pub fn rest(&self) -> Option<(Point, f32)> {
        let idle = self.desk.lib.idle;
        self.home().filter(|_| idle > 0).map(|p| (p, idle.max(15) as f32))
    }
    pub fn visit(&mut self, at: Point) {
        self.manual();
        self.stop_follow();
        self.desk.go = Some(at);
    }
    pub fn go_home(&mut self) {
        match self.home() {
            Some(at) => self.visit(at),
            None => self.notify("Önce bir bekleme konumu seç"),
        }
    }
    pub fn stop_follow(&mut self) {
        self.mode = 0;
        self.sight = None;
        self.target = None;
        self.command = None;
        self.desk.goto = None;
    }
    pub fn shot(&self) -> Shot {
        Shot {
            zoom: self.zoom,
            center: video::bounds(
                if self.mode == 0 {
                    self.pan
                } else {
                    self.center
                },
                self.zoom,
            ),
            speed: self.speed,
            look: self.desk.lib.look,
        }
    }
    pub fn save_slot(&mut self, i: usize) {
        let shot = self.shot();
        let slot = &mut self.desk.lib.slots[i];
        slot.shot = Some(shot);
        if slot.name.trim().is_empty() {
            slot.name = format!("Plan {}", i + 1);
        }
        self.desk.active = Some(i);
        self.notify("Preset kaydedildi");
    }
    fn apply_shot(&mut self, shot: Shot) {
        self.stop_follow();
        self.zoom = shot.zoom.clamp(1., 10.);
        self.speed = shot.speed.clamp(0.25, 3.);
        self.pan = video::bounds(shot.center, self.zoom);
        self.desk.lib.look = shot.look;
        self.desk.snap = self.desk.lib.cut;
        self.desk.ease = !self.desk.lib.cut;
    }
    pub fn recall(&mut self, i: usize) {
        if let Some(shot) = self.desk.lib.slots[i].shot {
            self.desk.undo = Some(self.shot());
            self.apply_shot(shot);
            self.desk.active = Some(i);
            if self.desk.tour.is_some() {
                self.desk.tour = Some(Instant::now());
            }
        } else {
            self.notify("Önce bir kadraj kaydet");
        }
    }
    pub fn undo_shot(&mut self) {
        if let Some(old) = self.desk.undo.take() {
            self.manual();
            self.desk.undo = Some(self.shot());
            self.apply_shot(old);
        }
    }
    pub fn next_shot(&mut self) {
        let start = self.desk.active.unwrap_or(5);
        for j in 1..=6 {
            let i = (start + j) % 6;
            if self.desk.lib.slots[i].shot.is_some() {
                self.recall(i);
                return;
            }
        }
        self.notify("Kayıtlı preset yok");
    }
    pub fn privacy(&mut self) {
        self.desk.privacy = !self.desk.privacy;
        self.desk.frozen = None;
        self.desk.photo = None;
        self.stop_follow();
        self.manual();
        self.desk.stop = true;
    }
    pub fn freeze(&mut self) {
        if self.desk.privacy {
            return;
        }
        if self.desk.frozen.is_some() {
            self.desk.frozen = None;
        } else {
            self.desk.frozen = self.raw.clone();
            self.pan = self.center;
            self.stop_follow();
            self.manual();
        }
    }
    pub fn capture(&mut self) {
        if self.desk.privacy {
            return;
        }
        self.desk.photo = if self.desk.photo.is_some() {
            None
        } else {
            Some(Instant::now() + ms(self.desk.lib.delay.min(10) * 1000))
        };
    }
    pub fn toggle_record(&mut self) {
        if !self.desk.finalizing && (self.desk.record || !self.desk.privacy) {
            self.desk.record = !self.desk.record;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restore() {
        let mut s = State::default();
        s.zoom = 3.;
        s.pan = (0.25, 0.6);
        s.speed = 2.;
        s.desk.lib.look.light = 20;
        s.save_slot(5);
        s.zoom = 1.;
        s.speed = 1.;
        s.desk.lib.look.light = 0;
        s.recall(5);
        assert_eq!(s.speed, 2.);
        assert_eq!(s.pan, (0.25, 0.6));
        assert_eq!(s.desk.lib.look.light, 20);
        s.undo_shot();
        assert_eq!(s.zoom, 1.);
        s.save_slot(2);
        assert_eq!(s.desk.active, Some(2));
        s.next_shot();
        assert_eq!(s.desk.active, Some(5));
        s.next_shot();
        assert_eq!(s.desk.active, Some(2));
    }
    #[test]
    fn overlays_from_the_first_version() {
        let old = br#"{"overlay":{"text":{"on":true,"text":"Merhaba","x":0.1,"y":0.2,"size":40,
            "color":[1,2,3],"bg":false,"opacity":0.5},"image":{"on":false,"path":"C:\\a.png",
            "x":0.3,"y":0.4,"scale":0.25,"opacity":0.75}}}"#;
        let mut lib: Library = serde_json::from_slice(old).unwrap();
        let ov = &mut lib.overlay;
        assert_eq!((ov.texts.len(), ov.images.len()), (1, 1));
        let (t, i) = (&ov.texts[0], &ov.images[0]);
        assert_eq!((t.text.as_str(), t.size, t.color, t.bg), ("Merhaba", 40, [1, 2, 3], false));
        assert_eq!((t.at.on, t.at.x, t.at.y, t.at.opacity), (true, 0.1, 0.2, 0.5));
        assert_eq!((i.path.as_str(), i.scale), ("C:\\a.png", 0.25));
        assert_eq!((i.at.on, i.at.x, i.at.y, i.at.opacity), (false, 0.3, 0.4, 0.75));
        assert!(!t.at.flip_x && !t.at.flip_y && t.at.id != i.at.id);

        // Several overlays and their mirroring survive a restart.
        ov.add_text();
        let id = ov.add_image("b.png".into());
        ov.place_mut(id).unwrap().flip_y = true;
        ov.texts[0].at.flip_x = true;
        let new: Library = serde_json::from_slice(&serde_json::to_vec(&lib).unwrap()).unwrap();
        let ov = new.overlay;
        assert_eq!((ov.texts.len(), ov.images.len()), (2, 2));
        assert!(ov.texts[0].at.flip_x && !ov.texts[0].at.flip_y);
        assert!(!ov.images[1].at.flip_x && ov.images[1].at.flip_y);
        assert_eq!(ov.images[1].path, "b.png");

        // The empty overlays that the first version always saved are not taken over.
        let old = br#"{"overlay":{"text":{"on":false,"text":""},"image":{"on":false,"path":""}}}"#;
        let lib: Library = serde_json::from_slice(old).unwrap();
        assert!(lib.overlay == Overlay::default());
    }
    #[test]
    fn removing_an_overlay_keeps_the_others() {
        let mut ov = Overlay::default();
        let ids = [ov.add_text(), ov.add_text(), ov.add_image("a".into()), ov.add_image("b".into())];
        ov.remove(ids[0]);
        ov.remove(ids[2]);
        assert!(ov.place(ids[0]).is_none() && ov.place(ids[2]).is_none());
        assert_eq!(ov.texts[0].at.id, ids[1]);
        assert_eq!(ov.images[0].path, "b");
        assert_eq!(ov.resize(ids[1], 500.), Some(96.));
        assert_eq!(ov.resize(ids[3], 0.), Some(0.06));
        assert_eq!((ov.size(ids[1]), ov.size(ids[3])), (Some(96.), Some(0.06)));
    }
    #[test]
    fn flip_twice() {
        let a = Look {
            mirror: true,
            invert: true,
            ..Default::default()
        };
        for (w, h) in [(W, H), (2304, 1296)] {
            let src = video::Pic::new(w, h, (0..w * h * 3 / 2).map(|i| (i % 249) as u8).collect());
            assert_eq!(a.process(&a.process(&src)).data, src.data);
        }
    }
    #[test]
    fn privacy_clears_pending_actions() {
        let mut s = State {
            mode: 2,
            command: Some((0., 1.)),
            ..Default::default()
        };
        s.capture();
        s.privacy();
        assert!(s.desk.privacy && s.desk.photo.is_none() && s.command.is_none() && s.mode == 0);
    }
}
