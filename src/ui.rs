use super::*;
use egui::*;
use keys::*;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::collections::HashMap;
pub(crate) const GREEN: Color32 = Color32::from_rgb(145, 255, 65);
pub(crate) const BLACK: Color32 = Color32::from_rgb(7, 9, 8);
pub(crate) const SURFACE: Color32 = Color32::from_rgb(17, 20, 18);
pub(crate) const CTRL: Color32 = Color32::from_rgb(32, 37, 33);
pub(crate) const LINE: Color32 = Color32::from_rgb(46, 53, 47);
pub(crate) const SUB: Color32 = Color32::from_rgb(166, 177, 168);
pub(crate) const TEXT: Color32 = Color32::from_rgb(241, 246, 242);
pub(crate) const ALERT: Color32 = Color32::from_rgb(255, 151, 114);
#[derive(serde::Serialize, serde::Deserialize, Clone)]
#[serde(default)]
struct Settings {
    ip: String,
    stream: u8,
    speed: f32,
    binds: [Bind; N],
    lib: studio::Library,
    /// The note about the icon next to the clock was shown.
    told: bool,
    /// The first-run setup wizard was completed or skipped.
    onboarded: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            ip: String::new(),
            stream: 1,
            speed: 1.,
            binds: defaults(),
            lib: Default::default(),
            told: false,
            onboarded: false,
        }
    }
}
fn parse_settings(bytes: &[u8]) -> Settings {
    let mut value = serde_json::from_slice::<serde_json::Value>(bytes).unwrap_or_default();
    if let Some(b) = value.get_mut("binds").and_then(|v| v.as_array_mut()) {
        b.resize(N, serde_json::json!({"key":0,"mods":0}));
    }
    let mut cfg: Settings = serde_json::from_value(value).unwrap_or_default();
    if let Ok(v) = serde_json::from_slice::<serde_json::Value>(bytes) {
        if v.get("binds").is_none() {
            if let Some(old) = v["keys"].as_array() {
                for (b, k) in cfg.binds.iter_mut().take(7).zip(old) {
                    if let Some(n) = k.as_u64().filter(|&n| n < 256) {
                        b.key = n as u8;
                    }
                }
            }
        }
    }
    cfg
}
pub(crate) fn text(t: &str, n: f32, c: Color32) -> RichText {
    RichText::new(t).size(n).color(c)
}
fn caption(ui: &mut Ui, t: &str) {
    ui.label(text(t, 12., SUB).monospace());
}
fn heading(ui: &mut Ui, t: &str) {
    ui.label(text(t, 18., TEXT).strong());
}
pub(crate) fn btn(ui: &mut Ui, t: &str, w: f32, h: f32, on: bool) -> Response {
    let color = if on { BLACK } else { TEXT };
    let fill = if on { GREEN } else { CTRL };
    let (r, res) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let hot = res.hovered() && ui.is_enabled();
    let p = ui.painter();
    p.rect_filled(
        r,
        8,
        if hot {
            if on {
                Color32::from_rgb(176, 255, 119)
            } else {
                Color32::from_rgb(51, 61, 51)
            }
        } else {
            fill
        },
    );
    if res.has_focus() {
        p.rect_stroke(r, 8, Stroke::new(1f32, GREEN), StrokeKind::Inside);
    }
    p.text(
        r.center(),
        Align2::CENTER_CENTER,
        t,
        FontId::proportional(if t.len() > 26 { 13. } else { 15. }),
        color,
    );
    if hot {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    res
}
pub(crate) fn fill(ui: &mut Ui, t: &str, on: bool) -> bool {
    btn(ui, t, ui.available_width(), 38., on).clicked()
}
pub(crate) fn card(ui: &mut Ui, margin: i8, f: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1f32, LINE))
        .corner_radius(16)
        .inner_margin(margin)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            f(ui);
        });
}
pub(crate) fn status(ui: &mut Ui, t: &str, active: bool) {
    ui.horizontal(|ui| {
        let color = if active { GREEN } else { SUB };
        let (r, _) = ui.allocate_exact_size(vec2(10., 12.), Sense::hover());
        ui.painter().circle_filled(r.center(), 3.5, color);
        ui.label(text(t, 13., color));
    });
}
pub(crate) fn field(ui: &mut Ui, label: &str, value: &mut String, hint: &str, password: bool) {
    ui.label(text(label, 14., SUB));
    ui.add(
        TextEdit::singleline(value)
            .password(password)
            .hint_text(text(hint, 15., Color32::from_gray(112)))
            .desired_width(f32::INFINITY)
            .margin(Margin::symmetric(12, 10)),
    );
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum OvHandle {
    Move,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}
struct OvDrag {
    id: u32,
    handle: OvHandle,
    start_mouse: Pos2,
    start_rect: Rect,
    anchor: Pos2,
    start_size: f32,
    start_pos: Point,
    start_flip: (bool, bool),
    /// The corner was pulled over the opposite side: horizontally, vertically.
    crossed: (bool, bool),
}
/// How far a corner must be pulled over the opposite side until the overlay is mirrored.
const CROSS: f32 = 6.;
fn stamp_rect(preview: Rect, lw: usize, lh: usize, nx: f32, ny: f32) -> Rect {
    let ow = preview.width() * (lw as f32 / W as f32);
    let oh = preview.height() * (lh as f32 / H as f32);
    let x = preview.left() + (preview.width() - ow) * nx.clamp(0., 1.);
    let y = preview.top() + (preview.height() - oh) * ny.clamp(0., 1.);
    Rect::from_min_size(pos2(x, y), vec2(ow, oh))
}
fn corner_pos(r: Rect, h: OvHandle) -> Pos2 {
    match h {
        OvHandle::TopLeft => r.left_top(),
        OvHandle::TopRight => r.right_top(),
        OvHandle::BottomLeft => r.left_bottom(),
        OvHandle::BottomRight => r.right_bottom(),
        OvHandle::Move => r.center(),
    }
}
fn corner_anchor(r: Rect, h: OvHandle) -> (Pos2, f32, f32) {
    match h {
        OvHandle::TopLeft => (r.right_bottom(), -1., -1.),
        OvHandle::TopRight => (r.left_bottom(), 1., -1.),
        OvHandle::BottomLeft => (r.right_top(), -1., 1.),
        OvHandle::BottomRight => (r.left_top(), 1., 1.),
        OvHandle::Move => (r.center(), 1., 1.),
    }
}
/// The corner at which a grabbed corner ends up after crossing the opposite side.
fn cross_corner(h: OvHandle, crossed: (bool, bool)) -> OvHandle {
    let (left, top) = match h {
        OvHandle::TopLeft => (true, true),
        OvHandle::TopRight => (false, true),
        OvHandle::BottomLeft => (true, false),
        OvHandle::BottomRight => (false, false),
        OvHandle::Move => return h,
    };
    match (left != crossed.0, top != crossed.1) {
        (true, true) => OvHandle::TopLeft,
        (false, true) => OvHandle::TopRight,
        (true, false) => OvHandle::BottomLeft,
        (false, false) => OvHandle::BottomRight,
    }
}
fn hit_corner(r: Rect, pos: Pos2) -> Option<OvHandle> {
    for h in [
        OvHandle::TopLeft,
        OvHandle::TopRight,
        OvHandle::BottomLeft,
        OvHandle::BottomRight,
    ] {
        let c = corner_pos(r, h);
        if Rect::from_center_size(c, Vec2::splat(16.)).contains(pos) {
            return Some(h);
        }
    }
    None
}
#[derive(Default)]
pub struct App {
    cfg: Settings,
    tab: usize,
    editing: bool,
    pinned: bool,
    large: bool,
    backup: Option<(usize, studio::Slot)>,
    dirty: Option<Instant>,
    keys: Arc<Mutex<Controls>>,
    user: String,
    pass: String,
    cloud: String,
    /// The text field that is still being typed.
    draft: String,
    reveal: bool,
    spot: String,
    /// The account in the encrypted file.
    saved: Option<account::Account>,
    shared: Shared,
    demo: bool,
    show_keys: bool,
    help: bool,
    gpu: Option<Arc<Mutex<preview::Preview>>>,
    texture: Option<TextureHandle>,
    previous: Option<video::Pic>,
    error: String,
    lens: Option<TextureHandle>,
    drag_pos: Option<Pos2>,
    arrow: Option<usize>,
    recording: Option<usize>,
    armed: bool,
    notice: String,
    release: bool,
    /// Start the settings connection after this frame, when the state is free again.
    enable: bool,
    /// End the connection in order after this frame.
    leave: bool,
    /// Switch the camera off after this frame.
    power: bool,
    /// Go back to the connection page after this frame.
    stop: bool,
    /// The list of positions is being edited.
    arrange: bool,
    /// First-run step-by-step setup wizard.
    wizard: onboard::Wizard,
    /// GPU textures cached for the on-camera overlays by overlay id.
    ov_tex: HashMap<u32, (Arc<Vec<u8>>, TextureHandle)>,
    /// Files selected in the background native file dialog, and the image that they replace.
    picked_images: Arc<Mutex<(Option<u32>, Vec<String>)>>,
    /// OBS-style interactive selection and drag/resize state for on-camera overlays.
    selected_ov: Option<u32>,
    ov_drag: Option<OvDrag>,
    /// The overlay whose settings are open in the list.
    open_ov: Option<u32>,
    /// Put the cursor into the text field of an overlay that was just added.
    focus_ov: bool,
}
impl App {
    pub fn with_gl(cc: &eframe::CreationContext<'_>) -> Self {
        let mut app = Self::new(&cc.egui_ctx);
        app.gpu = cc
            .gl
            .as_ref()
            .and_then(|gl| preview::Preview::new(gl).ok())
            .map(|p| Arc::new(Mutex::new(p)));
        tray::attach(app.shared.clone(), cc.egui_ctx.clone());
        if let Ok(RawWindowHandle::Win32(h)) = cc.window_handle().map(|h| h.as_raw()) {
            tray::start(h.hwnd.get());
        }
        // One attempt per start. Repeating a rejected password can lock the camera account.
        if let Some(a) = account::Account::load() {
            app.user = a.user.clone();
            app.pass = a.pass.clone();
            app.cloud = a.cloud.clone();
            app.saved = Some(a);
            app.cfg.onboarded = true;
            app.wizard.active = false;
            app.connect(&cc.egui_ctx, false);
        }
        app
    }
    pub fn new(ctx: &Context) -> Self {
        let mut style = Style::default();
        let mut v = Visuals::dark();
        v.panel_fill = BLACK;
        v.window_fill = SURFACE;
        v.extreme_bg_color = BLACK;
        v.window_stroke = Stroke::new(1f32, LINE);
        v.override_text_color = Some(TEXT);
        v.selection.bg_fill = Color32::from_rgb(48, 90, 30);
        v.selection.stroke = Stroke::new(1f32, GREEN);
        v.widgets.inactive.weak_bg_fill = CTRL;
        v.widgets.inactive.bg_fill = CTRL;
        v.widgets.inactive.bg_stroke = Stroke::new(1f32, LINE);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1f32, LINE);
        v.widgets.active.bg_stroke = Stroke::new(1f32, GREEN);
        v.widgets.hovered.bg_stroke = v.widgets.active.bg_stroke;
        v.widgets.active.fg_stroke.color = GREEN;
        v.widgets.hovered.fg_stroke.color = GREEN;
        v.widgets.inactive.fg_stroke.color = GREEN;
        v.widgets.inactive.corner_radius = 8.into();
        v.widgets.hovered.corner_radius = 8.into();
        v.widgets.active.corner_radius = 8.into();
        style.visuals = v;
        style.spacing.button_padding = vec2(10., 7.);
        style.spacing.item_spacing = vec2(8., 8.);
        style.spacing.interact_size.y = 25.;
        style.spacing.window_margin = 18.into();
        for t in [TextStyle::Body, TextStyle::Button] {
            style.text_styles.insert(t, FontId::proportional(15.));
        }
        style
            .text_styles
            .insert(TextStyle::Small, FontId::proportional(13.));
        // Without this, a light Windows theme replaces the custom colors.
        ctx.set_theme(Theme::Dark);
        ctx.set_style(style);
        let mut app = Self::default();
        app.cfg = parse_settings(&std::fs::read(file("ayarlar.json")).unwrap_or_default());
        app.wizard.active = !app.cfg.onboarded;
        app.keys.lock().unwrap().binds = app.cfg.binds;
        app.lens = Some(ctx.load_texture(
            "Lens",
            ColorImage::from_rgba_unmultiplied([256, 256], &icon().rgba),
            TextureOptions::LINEAR,
        ));
        app
    }
    /// Leaves only the icon next to the clock. The window does not work while it is hidden, so
    /// everything open is finished first.
    fn hide(&mut self) -> bool {
        if self.dirty.take().is_some() {
            self.save_cfg();
        }
        (self.show_keys, self.help, self.editing, self.release) = (false, false, false, false);
        (self.recording, self.arrow, self.drag_pos) = (None, None, None);
        self.keys.lock().unwrap().paused = false;
        tray::hide()
    }
    fn save_cfg(&self) {
        // A test can find the real settings in the project folder and must not replace them.
        if cfg!(test) {
            return;
        }
        let _ = std::fs::write(
            file("ayarlar.json"),
            serde_json::to_vec_pretty(&self.cfg).unwrap(),
        );
    }
    fn connect(&mut self, ctx: &Context, demo: bool) {
        let ip = if demo {
            Ipv4Addr::LOCALHOST
        } else {
            let Some(ip) = self
                .cfg
                .ip
                .trim()
                .parse::<Ipv4Addr>()
                .ok()
                .filter(Ipv4Addr::is_private)
            else {
                self.error = "Kameranın özel ağ IPv4 adresini gir.".into();
                return;
            };
            if self.user.trim().is_empty() || self.pass.is_empty() {
                self.error = "Kamera hesabını ve parolayı gir.".into();
                return;
            }
            self.save_cfg();
            ip
        };
        self.error.clear();
        self.editing = false;
        self.backup = None;
        self.tab = 0;
        self.demo = demo;
        self.drag_pos = None;
        self.shared = Arc::new(Mutex::new(State {
            run: true,
            desk: studio::Desk {
                lib: self.cfg.lib.clone(),
                used: Some(Instant::now()),
                ..Default::default()
            },
            message: "Görüntü bekleniyor…".into(),
            motor: !demo,
            speed: self.cfg.speed.clamp(0.25, 3.),
            ..Default::default()
        }));
        if !demo {
            tray::attach(self.shared.clone(), ctx.clone());
        }
        let c = Camera {
            ip,
            user: self.user.trim().into(),
            pass: self.pass.clone(),
            stream: self.cfg.stream.clamp(1, 2),
            demo,
        };
        if !demo {
            ptz::start(c.clone(), self.shared.clone());
            if !self.cloud.is_empty() {
                let open = self.cfg.lib.open;
                tapo::start(ip, self.cloud.clone(), open, self.shared.clone());
            }
            track::start(self.shared.clone());
        }
        // After the settings, because the picture waits until the camera is switched on.
        video::start(c, self.shared.clone(), ctx.clone());
        shortcuts(self.shared.clone(), self.keys.clone(), demo);
    }

    fn artwork(&self, ui: &mut Ui) {
        let w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(w, 485.), Sense::hover());
        let p = ui.painter();
        let c = rect.center() - vec2(0., 26.);
        let scale = (w / 450.).min(1.);
        let radius = 158. * scale;
        for i in (1..=42).rev() {
            let k = i as f32 / 42.;
            let q = (1. - k).powi(2);
            p.circle_filled(
                c,
                radius * (0.75 + k * 0.63),
                Color32::from_rgb(
                    7 + (q * 24.) as u8,
                    9 + (q * 66.) as u8,
                    8 + (q * 10.) as u8,
                ),
            );
        }
        for i in 0..120 {
            let d = Vec2::angled(std::f32::consts::TAU * i as f32 / 120.);
            let major = i % 10 == 0;
            let color = if i % 30 == 0 {
                GREEN
            } else if major {
                SUB
            } else {
                LINE
            };
            p.line_segment(
                [
                    c + d * (radius - if major { 13. } else { 6. }),
                    c + d * radius,
                ],
                Stroke::new(if major { 2f32 } else { 1f32 }, color),
            );
        }
        for x in [-1., 1.] {
            for y in [-1., 1.] {
                let a = c + vec2(x, y) * radius * 1.09;
                for dir in [vec2(-x, 0.), vec2(0., -y)] {
                    p.line_segment([a, a + dir * 19.], Stroke::new(2f32, GREEN));
                }
            }
        }
        p.image(
            self.lens.as_ref().unwrap().id(),
            Rect::from_center_size(c, Vec2::splat(radius * 1.64)),
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
        p.text(
            c + vec2(0., radius + 53.),
            Align2::CENTER_CENTER,
            "Tapo C211",
            FontId::proportional(24.),
            TEXT,
        );
        p.text(
            c + vec2(0., radius + 81.),
            Align2::CENTER_CENTER,
            "RTSP   /   ONVIF",
            FontId::monospace(13.),
            SUB,
        );
    }
    pub(crate) fn onboard(&mut self, ui: &mut Ui) {
        let err = if self.error.is_empty() {
            self.shared.lock().unwrap().message.clone()
        } else {
            self.error.clone()
        };
        let form = onboard::Form {
            ip: &mut self.cfg.ip,
            user: &mut self.user,
            pass: &mut self.pass,
            cloud: &mut self.cloud,
            stream: &mut self.cfg.stream,
            error: &err,
            lens: self.lens.as_ref().map(|t| t.id()),
        };
        match self.wizard.show(ui, form) {
            onboard::Outcome::None => {}
            onboard::Outcome::Skip => {
                self.cfg.onboarded = true;
                self.wizard.active = false;
                self.error.clear();
                self.save_cfg();
            }
            onboard::Outcome::Demo => {
                self.connect(ui.ctx(), true);
            }
            onboard::Outcome::Connect => {
                self.connect(ui.ctx(), false);
            }
        }
    }
    pub(crate) fn setup(&mut self, ui: &mut Ui) {
        let w = ui.available_width();
        let right = (w * 0.43).clamp(360., 445.);
        let mut go = None;
        let mut open_wizard = false;
        ui.add_space(((ui.available_height() - 540.) / 2.).clamp(8., 110.));
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                vec2(w - right - 24., 0.),
                Layout::top_down(Align::Min),
                |ui| self.artwork(ui),
            );
            ui.vertical(|ui| {
                ui.set_width(right);
                card(ui, 24, |ui| {
                    ui.label(text("Kameraya bağlan", 26., TEXT).strong());
                    ui.add_space(6.);
                    field(ui, "IP adresi", &mut self.cfg.ip, "192.168.1.120", false);
                    field(ui, "Kamera hesabı", &mut self.user, "Kullanıcı adı", false);
                    field(ui, "Parola", &mut self.pass, "", true);
                    ui.add_space(3.);
                    CollapsingHeader::new(text("TP-Link şifresi (isteğe bağlı)", 13., SUB))
                        .default_open(!self.cloud.is_empty())
                        .show(ui, |ui| {
                            ui.add(
                                TextEdit::singleline(&mut self.cloud)
                                    .password(!self.reveal)
                                    .hint_text(text("Gece modu ve aç/kapa için", 14., Color32::from_gray(112)))
                                    .desired_width(f32::INFINITY)
                                    .margin(Margin::symmetric(10, 8)),
                            );
                            ui.checkbox(&mut self.reveal, "Şifreyi göster");
                        });
                    ui.add_space(3.);
                    let half = (ui.available_width() - 8.) / 2.;
                    ui.label(text("Görüntü kalitesi", 14., SUB));
                    ui.horizontal(|ui| {
                        for (i, t) in [(1, "Yüksek"), (2, "Düşük")] {
                            if btn(ui, t, half, 34., self.cfg.stream == i)
                                .on_hover_text(["2304 × 1296", "Yavaş ağ veya bilgisayar için"][i as usize - 1])
                                .clicked()
                            {
                                self.cfg.stream = i;
                            }
                        }
                    });
                    ui.add_space(6.);
                    if fill(ui, "Bağlan", true) {
                        go = Some(false);
                    }
                    ui.horizontal_wrapped(|ui| {
                        if ui.link("Kamerasız dene").clicked() {
                            go = Some(true);
                        }
                        ui.label(text("·", 13., LINE));
                        if ui.link("Kurulum rehberi").clicked() {
                            open_wizard = true;
                        }
                        if self.saved.is_some() {
                            ui.label(text("·", 13., LINE));
                            if ui.link("Kayıtlı hesabı sil").clicked() {
                                account::Account::forget();
                                self.saved = None;
                                self.user.clear();
                                self.pass.clear();
                                self.cloud.clear();
                            }
                        }
                    });
                    let s = self.shared.lock().unwrap();
                    let msg = if self.error.is_empty() {
                        &s.message
                    } else {
                        &self.error
                    };
                    if !msg.is_empty() {
                        ui.colored_label(ALERT, msg);
                    }
                });
            });
        });
        if open_wizard {
            self.error.clear();
            self.wizard.open();
        }
        if let Some(d) = go {
            self.connect(ui.ctx(), d);
        }
    }

    fn presets(&mut self, ui: &mut Ui, s: &mut State) {
        ui.horizontal(|ui| {
            heading(ui, "Presetler");
            if s.desk.tour.is_some() {
                status(ui, "Tur açık", true);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if btn(ui, "Düzenle", 86., 28., self.editing).clicked() {
                    self.editing = !self.editing;
                }
            });
        });
        let w = (ui.available_width() - 40.) / 6.;
        ui.horizontal(|ui| {
            for i in 0..6 {
                let slot = &s.desk.lib.slots[i];
                let Some(shot) = slot.shot else { continue };
                let name = slot.label(i);
                let label: String = name.chars().take(((w - 14.) / 9.) as usize).collect();
                let b = btn(ui, &label, w, 36., s.desk.active == Some(i))
                    .on_hover_text(format!("{name}  ·  {:.2}×  ·  Sağ tıkla düzenle", shot.zoom));
                if b.clicked() {
                    s.recall(i);
                }
                if b.secondary_clicked() {
                    self.editing = true;
                }
            }
            if let Some(i) = (0..6).find(|&i| s.desk.lib.slots[i].shot.is_none()) {
                if btn(ui, "+ Kaydet", w, 36., false)
                    .on_hover_text("Şu anki zoom, kadraj ve renkleri kaydet")
                    .clicked()
                {
                    s.save_slot(i);
                }
            }
        });
    }

    fn manage(&mut self, ctx: &Context) {
        let mut open = self.editing;
        let sh = self.shared.clone();
        Window::new("Presetler")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                let mut s = sh.lock().unwrap();
                ui.set_width(490.);
                ui.label(text("Zoom, kadraj, geçiş hızı ve renkler", 14., SUB));
                for i in 0..6 {
                    ui.horizontal(|ui| {
                        caption(ui, &format!("{:02}", i + 1));
                        let slot = &mut s.desk.lib.slots[i];
                        let filled = slot.shot.is_some();
                        ui.add(
                            TextEdit::singleline(&mut slot.name)
                                .char_limit(22)
                                .desired_width(144.)
                                .hint_text("Preset adı"),
                        );
                        let desc = slot
                            .shot
                            .map_or("Boş".into(), |v| format!("{:.1}×", v.zoom));
                        ui.add_sized([50., 30.], Label::new(desc));
                        if btn(
                            ui,
                            if filled { "Güncelle" } else { "Kaydet" },
                            84.,
                            32.,
                            false,
                        )
                        .clicked()
                        {
                            self.backup = Some((i, s.desk.lib.slots[i].clone()));
                            s.save_slot(i);
                        }
                        ui.add_enabled_ui(filled, |ui| {
                            if btn(ui, "Uygula", 72., 32., false).clicked() {
                                s.recall(i);
                            }
                            if btn(ui, "Sil", 44., 32., false).clicked() {
                                self.backup = Some((i, std::mem::take(&mut s.desk.lib.slots[i])));
                                s.manual();
                            }
                        });
                    });
                }
                if let Some((i, ref slot)) = self.backup {
                    if ui
                        .button(format!("{} numaralı değişikliği geri al", i + 1))
                        .clicked()
                    {
                        s.desk.lib.slots[i] = slot.clone();
                        self.backup = None;
                        s.manual();
                    }
                }
                if s.desk.undo.is_some() && ui.button("Önceki kadraja dön").clicked() {
                    s.undo_shot();
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label("Geçiş");
                    if btn(ui, "Yumuşak", 106., 32., !s.desk.lib.cut).clicked() {
                        s.desk.lib.cut = false;
                    }
                    if btn(ui, "Anlık", 76., 32., s.desk.lib.cut).clicked() {
                        s.desk.lib.cut = true;
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Tur aralığı");
                    ui.add(Slider::new(&mut s.desk.lib.interval, 3..=120).suffix(" sn"));
                    let active = s.desk.tour.is_some();
                    let count = s.desk.lib.slots.iter().filter(|p| p.shot.is_some()).count();
                    ui.add_enabled_ui(count >= 2 && !s.desk.privacy, |ui| {
                        if btn(
                            ui,
                            if active {
                                "Turu durdur"
                            } else {
                                "Turu başlat"
                            },
                            136.,
                            34.,
                            active,
                        )
                        .clicked()
                        {
                            if active {
                                s.desk.tour = None;
                            } else {
                                s.desk.tour = Some(Instant::now());
                                s.next_shot();
                            }
                        }
                    });
                });
                ui.small("Tur için en az iki preset kaydet. Motor konumları ayrı yönetilir.");
            });
        self.editing = open;
    }

    fn viewer(&mut self, ui: &mut Ui, s: &mut State, frame: Option<video::Pic>, size: Vec2) {
        if s.desk.cam.off || frame.is_none() {
            self.drag_pos = None;
            return blank(ui, s, size);
        }
        if let Some(data) = frame {
            let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
            let z = s.current_zoom;
            let (x, y) = s.desk.display_center;
            if s.desk.privacy || s.desk.preview_off {
                ui.painter().rect_filled(rect, 10, Color32::BLACK);
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    if s.desk.privacy {
                        "Siyah ekran"
                    } else {
                        "Önizleme kapalı"
                    },
                    FontId::proportional(21.),
                    SUB,
                );
                self.drag_pos = None;
                return;
            }
            if response.hovered()
                && s.desk.lib.wheel
                && !self.editing
                && !self.help
                && !self.show_keys
            {
                let scroll = ui.input(|i| i.raw_scroll_delta.y);
                if scroll.abs() > 0.1 {
                    ui.input_mut(|i| i.smooth_scroll_delta.y = 0.);
                    act(s, if scroll > 0. { 4 } else { 5 });
                }
            }
            if ui.is_rect_visible(rect) {
                if let Some(gpu) = &self.gpu {
                    ui.painter()
                        .add(preview::Preview::draw(
                            gpu.clone(),
                            rect,
                            ui.clip_rect().intersect(ui.ctx().screen_rect()),
                            data,
                            (x, y),
                            z,
                        ));
                } else {
                    if self
                        .previous
                        .as_ref()
                        .is_none_or(|p| !p.same(&data))
                    {
                        let mut im = ColorImage::new([W, H], Color32::BLACK);
                        for (i, p) in im.pixels.iter_mut().enumerate() {
                            let [r, g, b] = data.pixel(i % W * data.w / W, i / W * data.h / H);
                            *p = Color32::from_rgb(r, g, b);
                        }
                        if let Some(tex) = &mut self.texture {
                            tex.set(im, TextureOptions::LINEAR);
                        } else {
                            self.texture =
                                Some(ui.ctx().load_texture("preview", im, TextureOptions::LINEAR));
                        }
                        self.previous = Some(data);
                    }
                    let uv = Rect::from_center_size(pos2(x, y), Vec2::splat(1. / z));
                    ui.painter().image(
                        self.texture.as_ref().unwrap().id(),
                        rect,
                        uv,
                        Color32::WHITE,
                    );
                }
            }
            let ov_busy = self.draw_and_edit_stamps(ui, rect, s);
            overlay(ui, rect, s);
            if z > 1. && !ov_busy {
                // A press, movement and release can arrive in a single paint cycle.
                if !self.help && !self.show_keys && !self.editing {
                    ui.input(|input| {
                        for ev in &input.events {
                            match *ev {
                                Event::PointerButton {
                                    pos,
                                    button: PointerButton::Primary,
                                    pressed: true,
                                    ..
                                } => self.drag_pos = rect.contains(pos).then_some(pos),
                                Event::PointerMoved(pos)
                                | Event::PointerButton {
                                    pos,
                                    button: PointerButton::Primary,
                                    pressed: false,
                                    ..
                                } => {
                                    if let Some(prev) = self.drag_pos {
                                        let d = pos - prev;
                                        if d != Vec2::ZERO {
                                            video::drag(s, (d.x / size.x, d.y / size.y));
                                        }
                                        self.drag_pos = Some(pos);
                                    }
                                    if matches!(ev, Event::PointerButton { .. }) {
                                        self.drag_pos = None;
                                    }
                                }
                                Event::PointerGone | Event::WindowFocused(false) => {
                                    self.drag_pos = None
                                }
                                _ => {}
                            }
                        }
                        if !input.pointer.primary_down() {
                            self.drag_pos = None;
                        }
                    });
                } else {
                    self.drag_pos = None;
                }
                if self.drag_pos.is_some() {
                    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                } else if response.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::Grab);
                }
                if response.double_clicked() {
                    s.manual();
                    s.pan = (0.5, 0.5);
                    s.mode = 0;
                    s.target = None;
                    s.command = None;
                }
            } else {
                self.drag_pos = None;
            }
        }
    }
    /// Draws the shared text and image overlays on the preview with live GPU opacity, and
    /// provides OBS-style click selection, drag-to-move (with center snap guides), and 4-corner
    /// aspect-preserving resize directly on the preview. A corner pulled over the opposite side
    /// mirrors the overlay.
    fn draw_and_edit_stamps(&mut self, ui: &Ui, rect: Rect, s: &mut State) -> bool {
        if s.desk.privacy || s.desk.preview_off {
            self.ov_drag = None;
            return false;
        }
        let ctx = ui.ctx();
        let can_edit = !self.help && !self.show_keys && !self.editing;
        let stamps = s.desk.stamps.clone();
        let ov = &mut s.desk.lib.overlay;
        // The layers come from the picture thread and can be one frame behind the list.
        let boxes = |ov: &studio::Overlay| -> Vec<(u32, Rect)> {
            stamps
                .iter()
                .filter_map(|(id, l)| {
                    let at = ov.place(*id).filter(|p| p.on)?;
                    Some((*id, stamp_rect(rect, l.w, l.h, at.x, at.y)))
                })
                .collect()
        };

        // 1. Compute hit-test screen rects, from the lowest to the topmost layer.
        let before = boxes(ov);
        if !before.iter().any(|b| Some(b.0) == self.selected_ov) {
            self.selected_ov = None;
        }
        let hit_test = |pos: Pos2, sel: Option<u32>| -> Option<(u32, OvHandle, Rect)> {
            let chosen = before.iter().find(|b| Some(b.0) == sel);
            if let Some((id, h, r)) = chosen.and_then(|&(id, r)| Some((id, hit_corner(r, pos)?, r))) {
                return Some((id, h, r));
            }
            before.iter().rev().find_map(|&(id, r)| {
                let h = hit_corner(r, pos).or(r.contains(pos).then_some(OvHandle::Move))?;
                Some((id, h, r))
            })
        };

        let mut snap_x = false;
        let mut snap_y = false;
        let mut captured = self.ov_drag.is_some();
        let mut live_override: Option<(u32, Rect)> = None;
        let mut hovered = None;

        // 2. Process pointer events FIRST so drawing on this exact frame has zero 1-frame lag.
        if can_edit {
            let (ev_list, primary_down, hover_pos) =
                ui.input(|i| (i.events.clone(), i.pointer.primary_down(), i.pointer.hover_pos()));

            for ev in &ev_list {
                match *ev {
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed: true,
                        ..
                    } => {
                        if let Some((id, handle, box_r)) = hit_test(pos, self.selected_ov) {
                            self.selected_ov = Some(id);
                            self.open_ov = Some(id);
                            if let (Some(at), Some(start_size)) = (ov.place(id), ov.size(id)) {
                                self.ov_drag = Some(OvDrag {
                                    id,
                                    handle,
                                    start_mouse: pos,
                                    start_rect: box_r,
                                    anchor: corner_anchor(box_r, handle).0,
                                    start_size,
                                    start_pos: (at.x, at.y),
                                    start_flip: (at.flip_x, at.flip_y),
                                    crossed: (false, false),
                                });
                            }
                            self.drag_pos = None;
                            captured = true;
                        } else if rect.contains(pos) {
                            self.selected_ov = None;
                            self.ov_drag = None;
                        }
                    }
                    Event::PointerMoved(pos) => {
                        let Some(d) = &mut self.ov_drag else { continue };
                        captured = true;
                        if d.handle == OvHandle::Move {
                            let delta = pos - d.start_mouse;
                            let span_x = (rect.width() - d.start_rect.width()).max(1.);
                            let span_y = (rect.height() - d.start_rect.height()).max(1.);
                            let mut nx = (d.start_pos.0 + delta.x / span_x).clamp(0., 1.);
                            let mut ny = (d.start_pos.1 + delta.y / span_y).clamp(0., 1.);
                            let cx = rect.left() + span_x * nx + d.start_rect.width() * 0.5;
                            let cy = rect.top() + span_y * ny + d.start_rect.height() * 0.5;
                            if (cx - rect.center().x).abs() < 6. {
                                nx = 0.5;
                                snap_x = true;
                            }
                            if (cy - rect.center().y).abs() < 6. {
                                ny = 0.5;
                                snap_y = true;
                            }
                            if let Some(at) = ov.place_mut(d.id) {
                                (at.x, at.y) = (nx, ny);
                            }
                            continue;
                        }
                        let (_, sx, sy) = corner_anchor(d.start_rect, d.handle);
                        // The way from the fixed corner. Negative means over the opposite side.
                        let (dx, dy) = ((pos.x - d.anchor.x) * sx, (pos.y - d.anchor.y) * sy);
                        // Close to the side nothing changes, so that it does not flicker.
                        if dx.abs() > CROSS {
                            d.crossed.0 = dx < 0.;
                        }
                        if dy.abs() > CROSS {
                            d.crossed.1 = dy < 0.;
                        }
                        let from = d.start_rect.size();
                        let k = (vec2(dx.abs(), dy.abs()).dot(from) / from.length_sq().max(1.)).max(0.15);
                        let Some(size) = ov.resize(d.id, d.start_size * k) else { continue };
                        let ratio = size / d.start_size.max(0.01);
                        let nw = (from.x * ratio).min(rect.width());
                        let nh = (from.y * ratio).min(rect.height());
                        let left = (if (sx > 0.) != d.crossed.0 { d.anchor.x } else { d.anchor.x - nw })
                            .clamp(rect.left(), (rect.right() - nw).max(rect.left()));
                        let top = (if (sy > 0.) != d.crossed.1 { d.anchor.y } else { d.anchor.y - nh })
                            .clamp(rect.top(), (rect.bottom() - nh).max(rect.top()));
                        if let Some(at) = ov.place_mut(d.id) {
                            at.x = ((left - rect.left()) / (rect.width() - nw).max(1.)).clamp(0., 1.);
                            at.y = ((top - rect.top()) / (rect.height() - nh).max(1.)).clamp(0., 1.);
                            at.flip_x = d.start_flip.0 != d.crossed.0;
                            at.flip_y = d.start_flip.1 != d.crossed.1;
                        }
                        live_override = Some((d.id, Rect::from_min_size(pos2(left, top), vec2(nw, nh))));
                    }
                    Event::PointerButton {
                        button: PointerButton::Primary,
                        pressed: false,
                        ..
                    }
                    | Event::PointerGone
                    | Event::WindowFocused(false) => {
                        self.ov_drag = None;
                    }
                    _ => {}
                }
            }
            if !primary_down {
                self.ov_drag = None;
            }
            hovered = hover_pos.and_then(|hp| hit_test(hp, self.selected_ov));
        } else {
            self.ov_drag = None;
        }

        // 3. Draw the layers at their exact up-to-date rects with live GPU opacity and mirroring.
        let mut after = boxes(ov);
        if let Some((id, live)) = live_override {
            after.iter_mut().filter(|b| b.0 == id).for_each(|b| b.1 = live);
        }
        self.ov_tex.retain(|id, _| stamps.iter().any(|(i, _)| i == id));
        for &(id, r) in &after {
            let Some((_, l)) = stamps.iter().find(|(i, _)| *i == id) else { continue };
            let Some(at) = ov.place(id) else { continue };
            if self.ov_tex.get(&id).is_none_or(|(b, _)| !Arc::ptr_eq(b, &l.rgba)) {
                let im = ColorImage::from_rgba_unmultiplied([l.w, l.h], &l.rgba);
                let tex = match self.ov_tex.remove(&id) {
                    Some((_, mut t)) => {
                        t.set(im, TextureOptions::LINEAR);
                        t
                    }
                    None => ctx.load_texture(format!("overlay{id}"), im, TextureOptions::LINEAR),
                };
                self.ov_tex.insert(id, (l.rgba.clone(), tex));
            }
            let alpha = (at.opacity.clamp(0., 1.) * 255.).round() as u8;
            let side = |flip: bool| if flip { (1., 0.) } else { (0., 1.) };
            let ((u0, u1), (v0, v1)) = (side(at.flip_x), side(at.flip_y));
            ui.painter().with_clip_rect(ui.clip_rect().intersect(rect)).image(
                self.ov_tex[&id].1.id(),
                r,
                Rect::from_min_max(pos2(u0, v0), pos2(u1, v1)),
                Color32::from_rgba_unmultiplied(255, 255, 255, alpha),
            );
        }

        // 4. Draw OBS-style snap guides, hover outline, and selection box with 4 corner handles.
        if can_edit {
            let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect.expand(8.)));
            if snap_x {
                p.line_segment(
                    [pos2(rect.center().x, rect.top()), pos2(rect.center().x, rect.bottom())],
                    Stroke::new(1f32, GREEN.linear_multiply(0.7)),
                );
            }
            if snap_y {
                p.line_segment(
                    [pos2(rect.left(), rect.center().y), pos2(rect.right(), rect.center().y)],
                    Stroke::new(1f32, GREEN.linear_multiply(0.7)),
                );
            }
            let held = self.ov_drag.as_ref().map(|d| cross_corner(d.handle, d.crossed));
            if let Some(h) = held {
                ctx.set_cursor_icon(match h {
                    OvHandle::Move => CursorIcon::Grabbing,
                    OvHandle::TopLeft | OvHandle::BottomRight => CursorIcon::ResizeNwSe,
                    OvHandle::TopRight | OvHandle::BottomLeft => CursorIcon::ResizeNeSw,
                });
            } else if let Some((hid, h, hr)) = hovered {
                captured = true;
                ctx.set_cursor_icon(match h {
                    OvHandle::Move => CursorIcon::Grab,
                    OvHandle::TopLeft | OvHandle::BottomRight => CursorIcon::ResizeNwSe,
                    OvHandle::TopRight | OvHandle::BottomLeft => CursorIcon::ResizeNeSw,
                });
                if self.selected_ov != Some(hid) {
                    p.rect_stroke(
                        hr,
                        2,
                        Stroke::new(1.2f32, GREEN.linear_multiply(0.6)),
                        StrokeKind::Outside,
                    );
                }
            }
            if let Some(&(sel, r)) = after.iter().find(|b| Some(b.0) == self.selected_ov) {
                p.rect_stroke(r, 2, Stroke::new(1.6f32, GREEN), StrokeKind::Outside);
                for h in [
                    OvHandle::TopLeft,
                    OvHandle::TopRight,
                    OvHandle::BottomLeft,
                    OvHandle::BottomRight,
                ] {
                    let c = corner_pos(r, h);
                    let hot = match held {
                        Some(at) => at == h,
                        None => hovered.is_some_and(|(id, hh, _)| id == sel && hh == h),
                    };
                    let box_h = Rect::from_center_size(c, Vec2::splat(if hot { 11. } else { 9. }));
                    p.rect(
                        box_h,
                        2,
                        if hot { GREEN } else { TEXT },
                        Stroke::new(1.5f32, if hot { BLACK } else { GREEN }),
                        StrokeKind::Inside,
                    );
                }
            }
        }

        captured
    }
    pub(crate) fn studio(&mut self, ui: &mut Ui) {
        let sh = self.shared.clone();
        let mut s = sh.lock().unwrap();
        let frame = s.frame.clone();
        let live = frame.is_some() && !s.desk.cam.off && s.desk.leaving.is_none();
        let avail_h = ui.available_height();
        let width = (ui.available_width() - 311.).max(360.);
        ui.add_space(2.);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(vec2(width, 0.), Layout::top_down(Align::Min), |ui| {
                ui.set_width(width);
                ui.horizontal(|ui| {
                    let t = tray::state(&s);
                    status(ui, if self.demo { "Deneme" } else { &t }, t == "Canlı");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let off = s.desk.preview_off;
                        if btn(
                            ui,
                            if off { "Önizlemeyi aç" } else { "Önizlemeyi kapat" },
                            132.,
                            26.,
                            off,
                        )
                        .on_hover_text("Sanal kamera ve kayıt açık kalır")
                        .clicked()
                        {
                            s.desk.preview_off = !off;
                        }
                        if !off {
                            let scale = &mut s.desk.lib.preview_scale;
                            *scale = scale.clamp(0.35, 1.);
                            if btn(ui, "+", 26., 26., false)
                                .on_hover_text("Önizlemeyi büyüt")
                                .clicked()
                            {
                                *scale = (*scale + 0.1).min(1.);
                            }
                            if btn(ui, &format!("%{:.0}", *scale * 100.), 50., 26., false)
                                .on_hover_text("Önizleme boyutu · Tam sığdırmak için tıkla")
                                .clicked()
                            {
                                *scale = 1.;
                            }
                            if btn(ui, "−", 26., 26., false)
                                .on_hover_text("Önizlemeyi küçült")
                                .clicked()
                            {
                                *scale = (*scale - 0.1).max(0.35);
                            }
                            if s.current_zoom > 1. && live && width > 680. {
                                ui.label(text("Sürükle · Çift tıkla ortala", 12., SUB));
                            }
                        }
                    });
                });
                if s.desk.preview_off {
                    self.drag_pos = None;
                    Frame::new()
                        .fill(SURFACE)
                        .stroke(Stroke::new(1f32, LINE))
                        .corner_radius(12)
                        .inner_margin(16)
                        .show(ui, |ui| {
                            ui.set_min_width(width - 34.);
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(text("Önizleme kapalı", 16., TEXT).strong());
                                    ui.label(text(
                                        "Sanal kamera, takip ve kayıt arka planda devam eder.",
                                        13.,
                                        SUB,
                                    ));
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if btn(ui, "Önizlemeyi aç", 136., 34., true).clicked() {
                                        s.desk.preview_off = false;
                                    }
                                });
                            });
                        });
                } else {
                    // Always keep action bar, zoom, and presets visible even when maximized.
                    let max_h = (avail_h - 226.).max(180.);
                    let max_w = width.min((max_h * 16. / 9.).floor());
                    let scale = s.desk.lib.preview_scale.clamp(0.35, 1.);
                    let pw = (max_w * scale).round().max(240.);
                    let ph = (pw * 9. / 16.).round();
                    let pad = ((width - pw) / 2.).max(0.);
                    ui.horizontal(|ui| {
                        if pad > 0. {
                            ui.add_space(pad);
                        }
                        self.viewer(ui, &mut s, frame, vec2(pw, ph));
                    });
                }
                ui.add_enabled_ui(live, |ui| action_bar(ui, &mut s));
                ui.add_space(4.);
                card(ui, 10, |ui| zoom(ui, &mut s));
                self.presets(ui, &mut s);
            });
            ui.add_space(2.);
            ui.vertical(|ui| {
                ui.set_width(286.);
                ui.horizontal(|ui| {
                    for (i, t) in ["Kamera", "Katman", "Ayarlar"].iter().enumerate() {
                        if btn(ui, t, 90., 34., self.tab == i).clicked() {
                            self.tab = i;
                        }
                    }
                });
                ScrollArea::vertical()
                    .id_salt("studio_sidebar")
                    .max_height((avail_h - 46.).max(200.))
                    .show(ui, |ui| {
                        ui.set_width(286.);
                        if self.tab == 2 {
                            card(ui, 14, |ui| self.settings(ui, &mut s));
                        } else if self.tab == 1 {
                            self.layers(ui, &mut s);
                        } else {
                            self.controls(ui, &mut s, live);
                        }
                        ui.add_enabled_ui(live || s.cast, |ui| {
                            let t = if s.cast { "Sanal kamerayı durdur" } else { "Sanal kamerayı başlat" };
                            if fill(ui, t, s.cast) {
                                if !s.cast && !driver::installed() {
                                    self.help = true;
                                } else {
                                    s.cast = !s.cast;
                                    s.obs_error = false;
                                }
                            }
                        });
                        if s.obs_error {
                            ui.colored_label(ALERT, "Sanal kamerayı başka bir program kullanıyor.");
                        }
                        if s.desk.cam.known {
                            self.switch(ui, &mut s);
                        }
                        if self.demo {
                            if fill(ui, "Denemeyi bitir", false) {
                                self.stop = true;
                            }
                        } else if fill(ui, "Bağlantıyı kes ve çık", false) {
                            self.leave = true;
                        }
                    });
            });
        });
    }
    /// Text and image overlays rendered onto preview, virtual camera, photo, and video recording.
    fn layers(&mut self, ui: &mut Ui, s: &mut State) {
        let ov = &mut s.desk.lib.overlay;
        let mut gone = None;
        card(ui, 12, |ui| {
            ui.horizontal(|ui| {
                heading(ui, "Yazılar");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if btn(ui, "+ Yazı ekle", 104., 28., false).clicked() {
                        self.open_ov = Some(ov.add_text());
                        self.focus_ov = true;
                    }
                });
            });
            if ov.texts.is_empty() {
                ui.small("Kamera üstüne istediğin kadar yazı ekleyebilirsin.");
            }
            for (i, t) in ov.texts.iter_mut().enumerate() {
                let line = t.text.split_whitespace().collect::<Vec<_>>().join(" ");
                let name = if line.is_empty() { format!("Yazı {}", i + 1) } else { line };
                if self.layer_row(ui, &name, &mut t.at) {
                    gone = Some(t.at.id);
                }
                if self.open_ov == Some(t.at.id) {
                    ui.push_id(t.at.id, |ui| self.text_settings(ui, t));
                    ui.separator();
                }
            }
        });

        card(ui, 12, |ui| {
            ui.horizontal(|ui| {
                heading(ui, "Fotoğraf / Logo");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if btn(ui, "+ Ekle", 74., 28., false).clicked() {
                        self.pick(ui.ctx(), None);
                    }
                });
            });
            if ov.images.is_empty() {
                ui.small("PNG, JPG veya WebP seç ya da pencereye sürükleyip bırak. Birden fazla dosya seçebilirsin.");
            }
            for img in &mut ov.images {
                let name = std::path::Path::new(&img.path)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| img.path.clone());
                if self.layer_row(ui, &name, &mut img.at) {
                    gone = Some(img.at.id);
                }
                if self.open_ov == Some(img.at.id) {
                    ui.push_id(img.at.id, |ui| {
                        ui.small(format!("Dosya: {name}"));
                        if fill(ui, "Fotoğrafı değiştir…", false) {
                            self.pick(ui.ctx(), Some(img.at.id));
                        }
                        ui.horizontal(|ui| {
                            ui.add_sized([68., 22.], Label::new("Boyut"));
                            ui.spacing_mut().slider_width = 126.;
                            ui.add(
                                Slider::new(&mut img.scale, 0.06..=0.85)
                                    .custom_formatter(|v, _| format!("%{:.0}", v * 100.)),
                            );
                        });
                        place_settings(ui, &mut img.at, ("Orta", 0.5, 0.5));
                    });
                    ui.separator();
                }
            }
        });
        ui.small("Önizleme üstünde yazıya veya fotoğrafa tıklayıp sürükleyerek taşıyabilir, köşelerinden tutup büyütebilirsin. Köşeyi karşı kenarın ötesine çekersen aynalanır.");
        if let Some(id) = gone {
            ov.remove(id);
        }
    }
    /// The name, the switch and the delete button of one overlay. A click on the name opens its
    /// settings and selects it on the preview. Returns whether it is to be removed.
    fn layer_row(&mut self, ui: &mut Ui, name: &str, at: &mut studio::Place) -> bool {
        let open = self.open_ov == Some(at.id);
        let mut gone = false;
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 66. - 44. - 16.).max(80.);
            let short = if name.chars().count() > 15 {
                name.chars().take(14).chain(['…']).collect()
            } else {
                name.to_owned()
            };
            if btn(ui, &short, w, 30., open).on_hover_text(name).clicked() {
                self.open_ov = (!open).then_some(at.id);
                self.selected_ov = self.open_ov;
            }
            if btn(ui, if at.on { "Açık" } else { "Kapalı" }, 66., 30., at.on).clicked() {
                at.on = !at.on;
            }
            gone = btn(ui, "Sil", 44., 30., false).clicked();
        });
        gone
    }
    fn text_settings(&mut self, ui: &mut Ui, t: &mut studio::TextOverlay) {
        let was_empty = t.text.trim().is_empty();
        let field = ui.add(
            TextEdit::multiline(&mut t.text)
                .desired_rows(2)
                .desired_width(f32::INFINITY)
                .hint_text(text("Kamera üstüne yazılacak metin", 13.5, Color32::from_gray(112))),
        );
        if std::mem::take(&mut self.focus_ov) {
            field.request_focus();
        }
        if was_empty && !t.text.trim().is_empty() {
            t.at.on = true;
        }
        ui.horizontal(|ui| {
            ui.add_sized([68., 22.], Label::new("Boyut"));
            ui.spacing_mut().slider_width = 126.;
            ui.add(Slider::new(&mut t.size, 16..=96).suffix(" px"));
        });
        place_settings(ui, &mut t.at, ("Alt Orta", 0.5, 0.94));
        ui.checkbox(&mut t.bg, "Arka plan kutusu");
        ui.horizontal(|ui| {
            ui.label(text("Renk", 13., SUB));
            for c in [
                [255u8, 255, 255],
                [145, 255, 65],
                [255, 224, 72],
                [255, 134, 96],
                [18, 22, 19],
            ] {
                let (r, res) = ui.allocate_exact_size(vec2(22., 22.), Sense::click());
                let col = Color32::from_rgb(c[0], c[1], c[2]);
                ui.painter().circle_filled(r.center(), 9., col);
                let stroke = if t.color == c {
                    Stroke::new(2f32, GREEN)
                } else {
                    Stroke::new(1f32, LINE)
                };
                ui.painter().circle_stroke(r.center(), 10., stroke);
                if res.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                if res.clicked() {
                    t.color = c;
                }
            }
        });
    }
    /// Asks for image files without blocking the window. One image replaces the given one.
    fn pick(&self, ctx: &Context, replace: Option<u32>) {
        let slot = self.picked_images.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let paths = stamp::pick_images(replace.is_none());
            if !paths.is_empty() {
                *slot.lock().unwrap() = (replace, paths);
                tray::redraw(&ctx);
            }
        });
    }
    /// Switches the camera itself on and off.
    fn switch(&mut self, ui: &mut Ui, s: &mut State) {
        let off = s.desk.cam.want_off.unwrap_or(s.desk.cam.off);
        ui.add_enabled_ui(s.desk.leaving.is_none(), |ui| {
            let t = match &s.desk.leaving {
                Some(t) => t,
                _ if off => "Kamerayı aç",
                _ => "Kamerayı kapat",
            };
            if fill(ui, t, off) {
                if off {
                    s.desk.cam.want_off = Some(false);
                } else {
                    self.power = true;
                }
            }
        });
    }
    /// What is needed every day.
    fn controls(&mut self, ui: &mut Ui, s: &mut State, live: bool) {
        let free = live && !self.demo && !s.desk.privacy && s.desk.frozen.is_none();
        card(ui, 12, |ui| {
            ui.add_enabled_ui(free, |ui| {
                for row in [[9, 2, 9], [0, 8, 1], [9, 3, 9]] {
                    ui.horizontal(|ui| {
                        ui.add_space(18.);
                        for i in row {
                            if i == 9 {
                                ui.allocate_space(vec2(70., 34.));
                            } else if i == 8 {
                                if btn(ui, "Dur", 70., 34., false).clicked() {
                                    s.desk.stop = true;
                                    s.manual();
                                    s.stop_follow();
                                    s.mode = 0;
                                    s.target = None;
                                    s.command = None;
                                    if s.desk.cam.want_track.or(s.desk.cam.track) == Some(true) {
                                        s.desk.cam.want_track = Some(false);
                                    }
                                }
                            } else {
                                let b = btn(ui, LABELS[i], 70., 34., false);
                                let known = self.arrow == Some(i);
                                // egui ends a click after 0.8 s, so a long
                                // press follows the mouse button itself.
                                let down = b.is_pointer_button_down_on()
                                    || known
                                        && ui.input(|i| i.pointer.primary_down());
                                if (down || b.clicked()) && !known {
                                    act(s, i);
                                }
                                if down {
                                    self.arrow = Some(i);
                                    s.hold = Some((ARROWS[i], Instant::now()));
                                    ui.ctx().request_repaint();
                                } else if known {
                                    self.arrow = None;
                                    s.hold = None;
                                }
                            }
                        }
                    });
                }
            });
            if !self.demo && s.ptz != "ONVIF hazır" {
                ui.small(&s.ptz);
            }
        });
        card(ui, 12, |ui| {
            heading(ui, "Takip");
            let cam_track = s.desk.cam.want_track.or(s.desk.cam.track) == Some(true);
            ui.add_enabled_ui(live && !self.demo, |ui| {
                ui.horizontal(|ui| {
                    for (i, t) in ["Kapalı", "Kişi", "Yüz"].iter().enumerate() {
                        let selected = if i == 0 {
                            s.mode == 0 && !cam_track
                        } else {
                            s.mode == i as u8
                        };
                        if btn(ui, t, 82., 34., selected).clicked() {
                            s.manual();
                            s.mode = i as u8;
                            s.pan = (0.5, 0.5);
                            s.desk.ease = true;
                            s.target = None;
                            s.command = None;
                            s.ai_error = false;
                            if cam_track {
                                s.desk.cam.want_track = Some(false);
                            }
                        }
                    }
                });
                if s.desk.cam.known && s.desk.cam.track.is_some() {
                    if btn(ui, "Kamera takibi (%0 CPU)", ui.available_width(), 34., cam_track)
                        .on_hover_text(
                            "Tapo C211'in kendi dahili takibini açar. Bilgisayar işlemcisini kullanmaz.",
                        )
                        .clicked()
                    {
                        let next = !cam_track;
                        s.desk.cam.want_track = Some(next);
                        if next {
                            s.stop_follow();
                            s.manual();
                        }
                    }
                }
            });
            if cam_track {
                status(ui, "Kamera dahili takibi açık (%0 CPU)", true);
            } else if s.stepped() && live {
                ui.small("Kamera açısı okunamıyor. Adımlı takip kullanılıyor, yeniden denenecek.");
            }
            if !cam_track {
                if s.ai_error {
                    ui.colored_label(ALERT, "Takip modeli açılamadı.");
                } else if s.mode != 0 {
                    if !s.motor && s.zoom == 1. {
                        ui.small("Motorla takip kapalı. Takip için yakınlaştır.");
                    } else {
                        let found = s.target.is_some();
                        status(ui, if found { "Hedef bulundu" } else { "Aranıyor" }, found);
                    }
                }
            }
            if !self.demo && !s.desk.cam.known && s.mode == 0 {
                ui.small("%0 CPU kamera takibi için altta TP-Link şifresini etkinleştir.");
            }
        });
        if !self.demo {
            card(ui, 12, |ui| {
                ui.horizontal(|ui| {
                    heading(ui, "Konumlar");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if btn(ui, if self.arrange { "Bitti" } else { "Düzenle" }, 80., 28., self.arrange).clicked() {
                            self.arrange = !self.arrange;
                        }
                    });
                });
                if self.arrange {
                    arrange(ui, s, &mut self.spot, free);
                } else {
                    spots(ui, s, free);
                }
            });
            let cam = &s.desk.cam;
            // Nothing to show if the camera has no night mode.
            if !cam.known || cam.night.is_some() || !cam.msg.is_empty() {
                card(ui, 12, |ui| self.camera(ui, s));
            }
        }
    }
    /// Settings inside the camera.
    fn camera(&mut self, ui: &mut Ui, s: &mut State) {
        let cam = &mut s.desk.cam;
        if cam.known {
            if let Some(now) = cam.want_night.or(cam.night) {
                heading(ui, "Gece modu");
                ui.horizontal(|ui| {
                    for (i, t) in ["Otomatik", "Açık", "Kapalı"].iter().enumerate() {
                        if btn(ui, t, 82., 32., now == i as u8).clicked() {
                            cam.want_night = Some(i as u8);
                        }
                    }
                });
            }
        } else if !cam.alive {
            ui.small("Gece modu ve kamerayı kapatma için Tapo uygulamasına girdiğin TP-Link hesabının şifresi gerekir. Şifre ağa gönderilmez, bu bilgisayarda şifreli saklanır.");
            ui.add(
                TextEdit::singleline(&mut self.draft)
                    .password(!self.reveal)
                    .hint_text(text("TP-Link şifresi", 15., Color32::from_gray(112)))
                    .desired_width(f32::INFINITY)
                    .margin(Margin::symmetric(12, 8)),
            );
            ui.checkbox(&mut self.reveal, "Şifreyi göster");
            if cam.rejected {
                ui.small("Bu, Kadraj'a girişteki kamera hesabı şifresi değil. Kamerayı Tapo uygulamasına ekleyen TP-Link hesabının şifresi gerekir. Google veya Apple ile giriyorsan önce Tapo'da şifre belirle.");
            }
            ui.add_enabled_ui(!self.draft.is_empty(), |ui| {
                if fill(ui, "Etkinleştir", false) {
                    self.cloud = std::mem::take(&mut self.draft);
                    self.enable = true;
                }
            });
        }
        if !s.desk.cam.msg.is_empty() {
            ui.small(&s.desk.cam.msg);
        }
    }
    fn bindings(&mut self, ctx: &Context) {
        let old = self.cfg.binds;
        let mut open = self.show_keys;
        Window::new("Kısayollar")
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(410.);
                ui.label(text("Atamak için tıkla. İptal için Esc.", 14., SUB));
                ScrollArea::vertical()
                    .max_height((ctx.screen_rect().height() - 255.).clamp(200., 490.))
                    .show(ui, |ui| {
                        for i in 0..N {
                            ui.horizontal(|ui| {
                                ui.add_sized([112., 31.], Label::new(LABELS[i]));
                                let active = self.recording == Some(i);
                                let label = if active {
                                    "Tuşa bas…".into()
                                } else {
                                    self.cfg.binds[i].label()
                                };
                                if btn(ui, &label, 215., 31., active).clicked() {
                                    self.recording = Some(i);
                                    self.armed = false;
                                    self.notice.clear();
                                }
                                if btn(ui, "×", 32., 31., false)
                                    .on_hover_text("Atamayı sil")
                                    .clicked()
                                {
                                    self.cfg.binds[i] = Bind::default();
                                    self.recording = None;
                                    self.notice.clear();
                                }
                            });
                        }
                    });
                if !self.notice.is_empty() {
                    ui.colored_label(ALERT, &self.notice);
                }
                if fill(ui, "Varsayılanlara dön", false) {
                    self.cfg.binds = defaults();
                    self.recording = None;
                    self.notice.clear();
                }
            });
        self.show_keys = open;
        if !open || ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.recording = None;
            self.notice.clear();
        }
        if let Some(i) = self.recording {
            ctx.request_repaint_after(ms(12));
            if ctx.input(|i| i.focused) {
                if let Some(b) = Bind::capture().or_else(|| Bind::event(ctx)) {
                    if self.armed {
                        self.armed = false;
                        if let Some(j) = (0..N).find(|&j| j != i && self.cfg.binds[j] == b) {
                            self.notice = format!("Bu tuş kullanımda  /  {}", LABELS[j]);
                        } else {
                            self.cfg.binds[i] = b;
                            self.recording = None;
                            self.notice.clear();
                        }
                    }
                } else {
                    self.armed = true;
                }
            }
        }
        if self.cfg.binds != old {
            self.keys.lock().unwrap().binds = self.cfg.binds;
            self.save_cfg();
        }
    }
}

/// Stands in for the picture while there is none.
fn blank(ui: &mut Ui, s: &mut State, size: Vec2) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, 10, SURFACE);
    let off = s.desk.cam.off && s.desk.cam.want_off.is_none() && !s.desk.cam.busy;
    let area = Rect::from_center_size(rect.center(), vec2(rect.width() * 0.8, 120.));
    // A child of its own, so the page goes on below the whole area.
    {
        let mut ui = ui.new_child(UiBuilder::new().max_rect(area));
        ui.vertical_centered(|ui| {
            if off {
                ui.label(text("Kamera kapalı", 24., TEXT).strong());
                ui.add_space(6.);
                if btn(ui, "Kamerayı aç", 160., 42., true).clicked() {
                    s.desk.cam.want_off = Some(false);
                }
            } else {
                ui.add(Spinner::new().size(30.).color(GREEN));
                ui.add_space(6.);
                let opening = s.desk.cam.off || s.desk.cam.woke.is_some();
                let t = if opening { "Kamera açılıyor…" } else { "Kameraya bağlanılıyor…" };
                ui.label(text(t, 17., SUB));
            }
        });
    }
}
fn zoom(ui: &mut Ui, s: &mut State) {
    let w = ui.available_width();
    let quick = w > 560.;
    ui.horizontal(|ui| {
        ui.label(text("Zoom", 16., TEXT).strong());
        let value = Label::new(text(&format!("{:.2}×", s.zoom), 16., GREEN).monospace());
        ui.add_sized([62., 30.], value);
        if btn(ui, "−", 36., 30., false).clicked() {
            act(s, 5);
        }
        ui.spacing_mut().slider_width = w - if quick { 436. } else { 220. };
        let slider = Slider::new(&mut s.zoom, 1.0..=10.0).step_by(0.05);
        if ui.add(slider.show_value(false).trailing_fill(true)).changed() {
            s.manual();
        }
        if btn(ui, "+", 36., 30., false).clicked() {
            act(s, 4);
        }
        for i in (6..10).filter(|_| quick) {
            if btn(ui, LABELS[i], 44., 30., s.zoom == PRESETS[i - 6]).clicked() {
                act(s, i);
            }
        }
    });
}
/// The saved camera angles as buttons.
fn spots(ui: &mut Ui, s: &mut State, free: bool) {
    let mut go = None;
    let w = (ui.available_width() - 8.) / 2.;
    let lib = &s.desk.lib;
    ui.add_enabled_ui(free, |ui| {
        for (row, pair) in lib.spots.chunks(2).enumerate() {
            ui.horizontal(|ui| {
                for (k, spot) in pair.iter().enumerate() {
                    let i = Some(row * 2 + k);
                    let mut tip = format!("{} konumuna dön", spot.name);
                    if lib.start == i {
                        tip += "  ·  Başlangıç";
                    }
                    if lib.home == i {
                        tip += "  ·  Bekleme";
                    }
                    let label: String = spot.name.chars().take(14).collect();
                    if btn(ui, &label, w, 34., false).on_hover_text(tip).clicked() {
                        go = Some(spot.at);
                    }
                }
            });
        }
    });
    if lib.spots.is_empty() {
        ui.small("Kamerayı çevir, Düzenle'ye bas ve bulunduğu yeri kaydet.");
    }
    if let Some(at) = go {
        s.visit(at);
    }
}
/// Names, roles and new positions.
fn arrange(ui: &mut Ui, s: &mut State, name: &mut String, free: bool) {
    let mut gone = None;
    let w = (ui.available_width() - 8.) / 2.;
    let lib = &mut s.desk.lib;
    for (i, spot) in lib.spots.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.add(
                TextEdit::singleline(&mut spot.name)
                    .char_limit(18)
                    .desired_width(w * 2. - 72.)
                    .margin(Margin::symmetric(8, 6)),
            );
            if btn(ui, "Sil", 48., 30., false).clicked() {
                gone = Some(i);
            }
        });
        ui.horizontal(|ui| {
            for (t, tip, mark) in [
                ("Başlangıç", "Açılışta kamera buraya döner", &mut lib.start),
                ("Bekleme", "Kamera kapanmadan önce buraya döner", &mut lib.home),
            ] {
                let on = *mark == Some(i);
                if btn(ui, t, w, 28., on).on_hover_text(tip).clicked() {
                    *mark = (!on).then_some(i);
                }
            }
        });
        ui.add_space(4.);
    }
    if let Some(i) = gone {
        lib.spots.remove(i);
        for mark in [&mut lib.home, &mut lib.start] {
            *mark = mark.filter(|&h| h != i).map(|h| h - (h > i) as usize);
        }
    }
    ui.label(text("Kameranın şu an baktığı yer", 14., SUB));
    ui.add_enabled_ui(free && s.precise, |ui| {
        ui.horizontal(|ui| {
            ui.add(
                TextEdit::singleline(name)
                    .char_limit(18)
                    .hint_text(text("Konum adı", 15., Color32::from_gray(112)))
                    .desired_width(w * 2. - 104.)
                    .margin(Margin::symmetric(8, 6)),
            );
            if btn(ui, "Kaydet", 80., 30., true).clicked() {
                s.desk.add = Some(std::mem::take(name));
            }
        });
    });
}
fn action_bar(ui: &mut Ui, s: &mut State) {
    let w = (ui.available_width() - 24.) / 4.;
    ui.horizontal(|ui| {
        if btn(
            ui,
            if s.desk.privacy {
                "Görüntüyü aç"
            } else {
                "Siyah ekran"
            },
            w,
            34.,
            s.desk.privacy,
        )
        .on_hover_text("Görüntüyü karartır. Kayıt sürer.")
        .clicked()
        {
            s.privacy();
        }
        if btn(
            ui,
            if s.desk.frozen.is_some() {
                "Devam"
            } else {
                "Dondur"
            },
            w,
            34.,
            s.desk.frozen.is_some(),
        )
        .clicked()
        {
            s.freeze();
        }
        let photo = s
            .desk
            .photo
            .map(|at| {
                format!(
                    "İptal  {} sn",
                    at.saturating_duration_since(Instant::now()).as_secs() + 1
                )
            })
            .unwrap_or_else(|| "Fotoğraf".to_owned());
        if btn(ui, &photo, w, 34., s.desk.photo.is_some())
            .on_hover_text("PNG olarak kaydet")
            .clicked()
        {
            s.capture();
        }
        let rec = if s.desk.finalizing {
            "Bitiriliyor".into()
        } else if s.desk.record {
            let t = s.desk.started.map_or(0, |t| t.elapsed().as_secs());
            format!("Durdur {:02}:{:02}", t / 60, t % 60)
        } else {
            "Video kaydı".into()
        };
        if btn(ui, &rec, w, 34., s.desk.record)
            .on_hover_text("Yerel MKV · ses yok")
            .clicked()
        {
            s.toggle_record();
        }
    });
}
fn overlay(ui: &Ui, r: Rect, s: &State) {
    let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(r));
    let c = r.center();
    let l = &s.desk.lib;
    if l.grid {
        for scale in [1. / 3., 2. / 3.] {
            let x = r.left() + scale * r.width();
            let y = r.top() + scale * r.height();
            let line = Stroke::new(1f32, Color32::from_white_alpha(145));
            p.line_segment([pos2(x, r.top()), pos2(x, r.bottom())], line);
            p.line_segment([pos2(r.left(), y), pos2(r.right(), y)], line);
        }
    }
    if l.safe {
        p.rect_stroke(
            Rect::from_center_size(c, r.size() * 0.9),
            0,
            Stroke::new(1f32, Color32::from_white_alpha(200)),
            StrokeKind::Inside,
        );
    }
    if l.cross {
        for v in [vec2(14., 0.), vec2(0., 14.)] {
            p.line_segment([c - v, c + v], Stroke::new(2f32, GREEN));
        }
    }
    if s.lost {
        let bar = Rect::from_center_size(
            r.center_top() + vec2(0., 27.),
            vec2((r.width() - 12.).min(400.), 34.),
        );
        p.rect_filled(bar, 8, BLACK);
        p.text(
            bar.center(),
            Align2::CENTER_CENTER,
            "Bağlantı koptu. Yeniden bağlanılıyor…",
            FontId::proportional(14.),
            ALERT,
        );
    }
    if s.desk.record {
        let at = r.left_top() + vec2(16., 16.);
        p.circle_filled(at, 6., Color32::LIGHT_RED);
    }
    if let Some(t) = s.desk.photo {
        let left = t.saturating_duration_since(Instant::now()).as_secs() + 1;
        p.circle_filled(c, 32., BLACK);
        p.text(
            c,
            Align2::CENTER_CENTER,
            left.to_string(),
            FontId::proportional(32.),
            GREEN,
        );
    }
    if let Some((_, msg)) = s
        .desk
        .toast
        .as_ref()
        .filter(|(t, _)| t.elapsed() < ms(3000))
    {
        let bar = Rect::from_center_size(
            r.center_bottom() - vec2(0., 25.),
            vec2((r.width() - 12.).min(420.), 34.),
        );
        p.rect_filled(bar, 8, BLACK);
        p.text(
            bar.center(),
            Align2::CENTER_CENTER,
            msg,
            FontId::proportional(14.),
            GREEN,
        );
    }
}
fn looks(ui: &mut Ui, s: &mut State) {
    let initial = s.desk.lib.look;
    let a = &mut s.desk.lib.look;
    heading(ui, "Görüntü");
    ui.horizontal(|ui| {
        ui.checkbox(&mut a.mirror, "Aynala");
        ui.checkbox(&mut a.invert, "Dikey çevir");
    });
    for (label, v, range) in [
        ("Parlaklık", &mut a.light, -80..=80),
        ("Kontrast", &mut a.contrast, -80..=100),
        ("Doygunluk", &mut a.saturation, -100..=100),
        ("Sıcaklık", &mut a.warmth, -40..=40),
    ] {
        ui.horizontal(|ui| {
            ui.add_sized([84., 24.], Label::new(label));
            ui.spacing_mut().slider_width = 108.;
            ui.add(Slider::new(v, range));
        });
    }
    ui.separator();
    for row in 0..2 {
        ui.horizontal(|ui| {
            for i in row * 2..row * 2 + 2 {
                let (label, l, c, sat, t) = [
                    ("Doğal", 0, 0, 0, 0),
                    ("Canlı", 4, 12, 25, 0),
                    ("Sıcak", 6, 4, 4, 10),
                    ("Siyah beyaz", 0, 10, -100, 0),
                ][i];
                if btn(
                    ui,
                    label,
                    120.,
                    32.,
                    (a.light, a.contrast, a.saturation, a.warmth) == (l, c, sat, t),
                )
                .clicked()
                {
                    a.light = l;
                    a.contrast = c;
                    a.saturation = sat;
                    a.warmth = t;
                }
            }
        });
    }
    if fill(ui, "Görüntüyü sıfırla", false) {
        *a = Default::default();
    }
    if *a != initial {
        s.manual();
    }
}
fn section(ui: &mut Ui, title: &str, open: bool, f: impl FnOnce(&mut Ui)) {
    CollapsingHeader::new(text(title, 16., TEXT).strong())
        .default_open(open)
        .show_unindented(ui, |ui| {
            f(ui);
            ui.add_space(6.);
        });
}
impl App {
    /// Everything that is set once and then left alone.
    fn settings(&mut self, ui: &mut Ui, s: &mut State) {
        let demo = self.demo;
        section(ui, "Açılış ve kapanış", true, |ui| {
            let known = s.desk.cam.known;
            let lib = &mut s.desk.lib;
            ui.checkbox(&mut lib.open, "Açılışta kamerayı aç ve dön")
                .on_hover_text("Bağlanınca kamera açılır ve başlangıç konumuna döner.");
            if lib.open && lib.start.is_none() {
                ui.small("Başlangıç konumu seçilmedi. Kamera > Konumlar > Düzenle.");
            }
            ui.checkbox(&mut lib.shut, "Çıkışta dön ve kamerayı kapat")
                .on_hover_text("Çıkarken kamera bekleme konumuna döner ve kapanır.");
            if lib.home.is_none() {
                ui.small("Bekleme konumu seçilmedi. Kamera > Konumlar > Düzenle.");
            } else {
                // Switching the camera off includes this turn.
                if !lib.shut {
                    ui.checkbox(&mut lib.home_exit, "Çıkışta bekleme konumuna dön");
                }
                ui.label(text("Kullanılmayınca bekleme konumuna dön", 14., SUB));
                ui.horizontal(|ui| {
                    for (v, t) in [(0, "Kapalı"), (60, "1 dk"), (300, "5 dk"), (900, "15 dk")] {
                        if btn(ui, t, 58., 28., lib.idle == v).clicked() {
                            lib.idle = v;
                            s.desk.used = Some(Instant::now());
                        }
                    }
                });
            }
            if !known && !demo {
                ui.small("Kamerayı açıp kapatmak için TP-Link şifresi gerekir. Kamera sekmesinin altında girebilirsin.");
            }
        });
        section(ui, "Takip", false, |ui| {
            ui.checkbox(&mut s.motor, "Motorla takip")
                .on_hover_text("Kapalıyken kamera dönmez, yalnızca yakınlaştırılmış görüntü kayar.");
            ui.checkbox(&mut s.desk.lib.fast, "Hızlı takip")
                .on_hover_text("Daha sık bakar ve daha erken döner. İşlemci yükü artar.");
        });
        section(ui, "Görüntü ve renk", false, |ui| {
            looks(ui, s);
            ui.checkbox(&mut s.desk.lib.clock, "Tarih ve saat yazısı");
            ui.checkbox(&mut s.desk.lib.logo, "Tapo yazısı");
        });
        section(ui, "Önizleme ve zoom", false, |ui| {
            let lib = &mut s.desk.lib;
            ui.horizontal(|ui| {
                ui.checkbox(&mut lib.grid, "Izgara");
                ui.checkbox(&mut lib.cross, "Merkez");
                ui.checkbox(&mut lib.safe, "Sınır");
            });
            ui.checkbox(&mut lib.wheel, "Tekerlekle zoom");
            ui.checkbox(&mut s.desk.preview_off, "Önizlemeyi kapat")
                .on_hover_text("Sanal kamera ve kayıt devam eder.");
            ui.label(text("Önizleme boyutu", 14., SUB));
            ui.spacing_mut().slider_width = 170.;
            ui.add(
                Slider::new(&mut lib.preview_scale, 0.35..=1.)
                    .step_by(0.05)
                    .custom_formatter(|v, _| format!("%{:.0}", v * 100.)),
            );
            ui.label(text("Zoom hızı", 14., SUB));
            ui.spacing_mut().slider_width = 170.;
            ui.add(Slider::new(&mut s.speed, 0.25..=3.).step_by(0.05).suffix("×"));
        });
        section(ui, "Fotoğraf ve video", false, |ui| {
            ui.label(text("Fotoğraf zamanlayıcı", 14., SUB));
            ui.horizontal(|ui| {
                for (n, t) in [(0, "Anlık"), (3, "3 sn"), (5, "5 sn"), (10, "10 sn")] {
                    if btn(ui, t, 58., 30., s.desk.lib.delay == n).clicked() {
                        s.desk.lib.delay = n;
                    }
                }
            });
            if fill(ui, "Medya klasörünü aç", false) {
                let path = media::folder();
                if std::fs::create_dir_all(&path).is_ok() {
                    let _ = std::process::Command::new("explorer.exe").arg(path).spawn();
                }
            }
        });
        section(ui, "Pencere ve kısayollar", false, |ui| {
            if ui.checkbox(&mut self.pinned, "Hep üstte tut").changed() {
                let level = if self.pinned { WindowLevel::AlwaysOnTop } else { WindowLevel::Normal };
                ui.ctx().send_viewport_cmd(ViewportCommand::WindowLevel(level));
            }
            if fill(ui, "Klavye kısayolları", false) {
                self.show_keys = true;
            }
        });
        section(ui, "Gelişmiş", false, |ui| advanced(ui, s, demo));
        if !demo {
            section(ui, "Hesap", false, |ui| {
                ui.label(text(&format!("Kamera adresi: {}", self.cfg.ip), 14., SUB));
                if fill(ui, "Hesabı veya adresi değiştir", false) {
                    self.stop = true;
                }
            });
        }
    }
}
/// Position, opacity and mirroring, which texts and images have in common.
fn place_settings(ui: &mut Ui, at: &mut studio::Place, middle: (&str, f32, f32)) {
    let rows = [
        vec![("Sol Üst", 0.03, 0.05), ("Sağ Üst", 0.97, 0.05), middle],
        vec![("Sol Alt", 0.03, 0.94), ("Sağ Alt", 0.97, 0.94)],
    ];
    for row in rows {
        ui.horizontal(|ui| {
            for (lbl, x, y) in row {
                if btn(ui, lbl, 80., 26., false).clicked() {
                    (at.x, at.y) = (x, y);
                }
            }
        });
    }
    for (lbl, v, min) in [("Saydam", &mut at.opacity, 0.1), ("Yatay", &mut at.x, 0.), ("Dikey", &mut at.y, 0.)] {
        ui.horizontal(|ui| {
            ui.add_sized([68., 22.], Label::new(lbl));
            ui.spacing_mut().slider_width = 126.;
            ui.add(Slider::new(v, min..=1.).custom_formatter(|v, _| format!("%{:.0}", v * 100.)));
        });
    }
    ui.horizontal(|ui| {
        ui.checkbox(&mut at.flip_x, "Yatay aynala").on_hover_text("Sağ ile sol yer değiştirir");
        ui.checkbox(&mut at.flip_y, "Dikey aynala").on_hover_text("Üst ile alt yer değiştirir");
    });
}
/// Rarely needed values for the motor and tracking.
fn advanced(ui: &mut Ui, s: &mut State, demo: bool) {
    let lib = &mut s.desk.lib;
    ui.label("Hareket süresi");
    ui.add(
        Slider::new(&mut lib.step, 60..=600)
            .step_by(10.)
            .suffix(" ms"),
    );
    ui.horizontal(|ui| {
        ui.checkbox(&mut lib.flip_x, "Ters X");
        ui.checkbox(&mut lib.flip_y, "Ters Y");
    });
    ui.label("Merkez toleransı");
    ui.add(
        Slider::new(&mut lib.threshold, 0.06..=0.35)
            .custom_formatter(|v, _| format!("%{:.0}", v * 100.)),
    );
    ui.label("Algılama aralığı");
    ui.add(Slider::new(&mut lib.cadence, 60..=500).suffix(" ms"))
        .on_hover_text("Daha uzun aralık CPU yükünü azaltır.");
    ui.collapsing("Kamera konumları", |ui| {
        if demo {
            ui.small("Gerçek kamera bağlantısı gerekir.");
            return;
        }
        if fill(ui, "ONVIF konumlarını getir", false) {
            s.desk.refresh = true;
            s.desk.position_msg = "Sorgulanıyor…".into();
        }
        if !s.desk.position_msg.is_empty() {
            ui.small(&s.desk.position_msg);
        }
        let mut dest = None;
        for (name, token) in &s.desk.positions {
            if ui.button(format!("Git  ·  {name}")).clicked() {
                dest = Some(token.clone());
            }
        }
        if dest.is_some() && !s.desk.privacy && s.desk.frozen.is_none() {
            s.stop_follow();
            s.manual();
            s.desk.goto = dest;
        }
    });
}

impl eframe::App for App {
    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        if let (Some(gl), Some(gpu)) = (gl, &self.gpu) {
            gpu.lock().unwrap().destroy(gl);
        }
    }
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        if !tray::hidden() {
            ctx.request_repaint_after(ms(350));
        }
        if std::mem::take(&mut self.stop) {
            let mut s = self.shared.lock().unwrap();
            s.run = false;
            s.cast = false;
            s.frame = None;
            s.message.clear();
        }
        let (run, leaving) = {
            let s = self.shared.lock().unwrap();
            (s.run, s.desk.leaving.clone().filter(|_| s.run && s.desk.ending))
        };
        if std::mem::take(&mut self.power) {
            leave::start(self.shared.clone(), ctx.clone(), false);
        }
        // The app goes on next to the clock. Only "Bağlantıyı kes ve çık" ends it.
        let close = ctx.input(|i| i.viewport().close_requested()) && run && !self.demo;
        if close {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        }
        if std::mem::take(&mut self.leave) {
            leave::start(self.shared.clone(), ctx.clone(), true);
            self.hide();
        } else if close {
            if !self.hide() {
                leave::start(self.shared.clone(), ctx.clone(), true);
            } else if !self.cfg.told {
                self.cfg.told = true;
                self.save_cfg();
                tray::tell("Kadraj burada açık kalır. Menü için simgeye sağ tıkla.");
            }
        }
        if !run || leaving.is_some() {
            self.editing = false;
            self.large = false;
            self.previous = None;
            self.texture = None;
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.large = false;
            self.editing = false;
            self.help = false;
        }
        if run {
            let (replace, mut paths) = std::mem::take(&mut *self.picked_images.lock().unwrap());
            if paths.is_empty() {
                paths = ctx.input(|i| {
                    let dropped = i.raw.dropped_files.iter().filter_map(|f| {
                        let p = f.path.as_ref()?;
                        let ext = p.extension()?.to_str()?.to_ascii_lowercase();
                        matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif")
                            .then(|| p.to_string_lossy().to_string())
                    });
                    dropped.collect()
                });
            }
            let mut s = self.shared.lock().unwrap();
            if !paths.is_empty() {
                let ov = &mut s.desk.lib.overlay;
                let old = ov.images.iter_mut().find(|i| Some(i.at.id) == replace);
                let note = if let Some(img) = old {
                    img.path = paths.swap_remove(0);
                    img.at.on = true;
                    "Fotoğraf değiştirildi".to_owned()
                } else {
                    let n = paths.len();
                    for path in paths {
                        self.open_ov = Some(ov.add_image(path));
                    }
                    if n > 1 {
                        format!("{n} fotoğraf eklendi")
                    } else {
                        "Fotoğraf katmanı eklendi".to_owned()
                    }
                };
                self.tab = 1;
                s.notify(note);
            }
            if s.desk.lib != self.cfg.lib || s.speed != self.cfg.speed {
                self.cfg.lib = s.desk.lib.clone();
                self.cfg.speed = s.speed;
                self.dirty = Some(Instant::now());
            }
            if s.desk.privacy || s.desk.preview_off {
                self.large = false;
            }
            // A picture or authenticated camera state proves the first-run setup succeeded.
            if !self.demo && (s.frame.is_some() || s.desk.cam.known) {
                self.wizard.active = false;
                if !self.cfg.onboarded {
                    self.cfg.onboarded = true;
                    self.dirty = Some(Instant::now());
                }
            }
            // A picture proves that the camera accepted the account.
            if !self.demo && s.frame.is_some() {
                // The TP-Link password is kept once the camera accepted it.
                let old = self.saved.as_ref().map(|a| a.cloud.clone());
                let a = account::Account {
                    user: self.user.trim().into(),
                    pass: self.pass.clone(),
                    cloud: if s.desk.cam.known {
                        self.cloud.clone()
                    } else if s.desk.cam.rejected {
                        String::new()
                    } else {
                        old.unwrap_or_default()
                    },
                };
                if self.saved.as_ref() != Some(&a) {
                    if !a.save() {
                        s.notify("Hesap kaydedilemedi");
                    }
                    self.saved = Some(a);
                }
            }
            if s.desk
                .toast
                .as_ref()
                .is_some_and(|(t, _)| t.elapsed() > ms(3000))
            {
                s.desk.toast = None;
            }
        }
        if std::mem::take(&mut self.enable) && run {
            if let Ok(ip) = self.cfg.ip.trim().parse() {
                tapo::start(ip, self.cloud.clone(), false, self.shared.clone());
            }
        }
        if self.dirty.is_some_and(|t| t.elapsed() > ms(380)) {
            self.save_cfg();
            self.dirty = None;
        }
        if tray::hidden() {
            return;
        }
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(BLACK)
                    .inner_margin(Margin::symmetric(26, 19)),
            )
            .show(ctx, |ui| {
                if self.large {
                    let sh = self.shared.clone();
                    let mut s = sh.lock().unwrap();
                    let frame = s.frame.clone();
                    ui.horizontal(|ui| {
                        if btn(ui, "Geri  ·  Esc", 108., 32., false).clicked() {
                            self.large = false;
                        }
                        if btn(ui, "Siyah ekran", 118., 32., false).clicked() {
                            s.privacy();
                        }
                        status(
                            ui,
                            if s.cast {
                                "Sanal kamera açık"
                            } else {
                                "Önizleme"
                            },
                            s.cast,
                        );
                        if s.desk.record {
                            ui.colored_label(ALERT, "Kayıt");
                        }
                    });
                    let w = ui.available_width().min(ui.available_height() * 16. / 9.);
                    ui.vertical_centered(|ui| {
                        self.viewer(ui, &mut s, frame, vec2(w, w * 9. / 16.))
                    });
                    return;
                }
                ui.horizontal(|ui| {
                    ui.add(Image::new((
                        self.lens.as_ref().unwrap().id(),
                        Vec2::splat(40.),
                    )));
                    ui.label(text("Kadraj", 24., TEXT).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if btn(ui, "Yardım", 86., 34., self.help).clicked() {
                            self.help = !self.help;
                        }
                        if run && leaving.is_none() && btn(ui, "Büyüt", 78., 34., false).clicked() {
                            self.large = true;
                            self.help = false;
                            self.show_keys = false;
                            self.editing = false;
                        }
                    });
                });
                ui.add_space(4.);
                ui.separator();
                if let Some(step) = &leaving {
                    ui.add_space((ui.available_height() / 3.).max(60.));
                    ui.vertical_centered(|ui| {
                        ui.add(Spinner::new().size(34.).color(GREEN));
                        ui.add_space(8.);
                        ui.label(text(step, 22., TEXT).strong());
                        ui.label(text("Bitince Kadraj kendiliğinden kapanır.", 14., SUB));
                        ui.add_space(8.);
                        if btn(ui, "Hemen kes", 130., 34., false)
                            .on_hover_text("Kamera açık kalabilir")
                            .clicked()
                        {
                            let mut s = self.shared.lock().unwrap();
                            s.run = false;
                            s.frame = None;
                            s.message.clear();
                        }
                    });
                } else if run {
                    self.studio(ui);
                } else if self.wizard.active {
                    self.onboard(ui);
                } else {
                    self.setup(ui);
                }
            });
        let mut open_wizard = false;
        Window::new("Yardım").open(&mut self.help).default_width(388.).collapsible(false).show(ctx,|ui|{
 heading(ui,"1   Yerel ağ");ui.label("C211’i Tapo ile 2,4 GHz Wi-Fi ağına ekle. Bilgisayarını aynı ağa bağla.");
 heading(ui,"2   Kamera hesabı");ui.label("Tapo > Kamera ayarları > Gelişmiş ayarlar > Kamera hesabı bölümünde kullanıcı ve parola oluştur. Me > Third-Party Services > Third-Party Compatibility ayarını aç.");
 heading(ui,"3   Sabit IP ve gizlilik");ui.label("Tapo > Cihaz Ayarları > Gelişmiş Ayarlar > Ağ Ayarları bölümünde Statik IP'yi aç, IP adresini not al ve sağ üstten Kaydet. Sadece yerel ağdan kullanmak istiyorsan modemde kameranın MAC adresinin yalnızca internet (WAN) erişimini engelle, LAN erişimini açık bırak.");
 heading(ui,"4   Bağlantı");ui.label("Sabit IP adresini ve kamera hesabını gir. Hesap ilk görüntüden sonra şifreli olarak kaydedilir ve sonraki açılışta kendiliğinden bağlanılır.");
 caption(ui,"RTSP 554   /   ONVIF 2020");ui.label("Modemde port yönlendirmesi açma.");
 heading(ui,"5   Sanal kamera");driver::guide(ui);
 if !run {
     ui.add_space(6.);
     ui.separator();
     if fill(ui, "Adım adım kurulum sihirbazını aç", false) {
         open_wizard = true;
     }
 }
 });
        if open_wizard {
            self.help = false;
            self.error.clear();
            self.wizard.open();
        }
        if self.editing {
            self.manage(ctx);
        }
        if self.show_keys {
            self.release = true;
            self.bindings(ctx);
        } else {
            self.recording = None;
            if self.release && Bind::capture().is_none() {
                self.release = false;
            }
        }
        let mut s = self.shared.lock().unwrap();
        let mut keys = self.keys.lock().unwrap();
        keys.paused = self.release || self.help || self.editing || ctx.wants_keyboard_input();
        if run && s.frame.is_some() && !keys.paused && ctx.input(|i| i.focused) {
            if let Some(b) = Bind::event(ctx) {
                if let Some(i) = keys.binds.iter().position(|v| *v == b) {
                    if (!self.demo || i >= 4)
                        && !keys
                            .recent
                            .is_some_and(|(j, t)| j == i && t.elapsed() < ms(65))
                    {
                        act(&mut s, i);
                        keys.recent = Some((i, Instant::now()));
                    }
                }
            }
        }
    }
}
impl Drop for App {
    fn drop(&mut self) {
        if self.dirty.is_some() {
            self.save_cfg();
        }
        {
            self.shared.lock().unwrap().run = false;
        }
        // FFmpeg may still have to start and finish the file.
        for i in 0..240 {
            let s = self.shared.lock().unwrap();
            // The motor gets a moment to turn to the waiting position.
            if s.desk.started.is_none() && (!s.desk.motor_live || i > 80) {
                break;
            }
            drop(s);
            thread::sleep(ms(25));
        }
    }
}
/// Runs one frame of the preview with the mouse pressed at the first point, moved over the
/// others and released, and returns what was drawn.
#[cfg(test)]
fn drag_on_preview(app: &mut App, ctx: &Context, s: &mut State, path: &[Pos2]) -> FullOutput {
    let preview = Rect::from_min_size(pos2(0., 0.), vec2(640., 360.));
    let press = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let mut events = vec![];
    if let (Some(first), Some(last)) = (path.first(), path.last()) {
        events.push(press(*first, true));
        events.extend(path[1..].iter().map(|p| Event::PointerMoved(*p)));
        events.push(press(*last, false));
    }
    let raw = RawInput {
        screen_rect: Some(preview),
        events,
        ..Default::default()
    };
    ctx.run(raw, |cx| {
        CentralPanel::default().frame(Frame::NONE).show(cx, |ui| {
            app.draw_and_edit_stamps(ui, preview, s);
        });
    })
}
/// Two images of 256x144 output pixels, which is 128x72 on the test preview.
#[cfg(test)]
fn two_images() -> (Context, App, State, [u32; 2]) {
    let ctx = Context::default();
    let app = App::new(&ctx);
    let mut s = State::default();
    let ids = [(0.1, 0.1), (0.8, 0.8)].map(|(x, y)| {
        let id = s.desk.lib.overlay.add_image(String::new());
        let at = s.desk.lib.overlay.place_mut(id).unwrap();
        (at.x, at.y) = (x, y);
        let l = stamp::Layer::from_rgba(256, 144, vec![255; 256 * 144 * 4]).unwrap();
        s.desk.stamps.push((id, Arc::new(l)));
        id
    });
    (ctx, app, s, ids)
}
#[cfg(test)]
fn box_on_preview(s: &State, id: u32) -> Rect {
    let at = s.desk.lib.overlay.place(id).unwrap();
    let preview = Rect::from_min_size(pos2(0., 0.), vec2(640., 360.));
    stamp_rect(preview, 256, 144, at.x, at.y)
}
#[test]
fn overlay_drag_and_corner_resize() {
    let (ctx, mut app, mut s, [a, b]) = two_images();
    let other = s.desk.lib.overlay.images[1].clone();

    // 1. Click center of image and drag right & down
    let c = box_on_preview(&s, a).center();
    drag_on_preview(&mut app, &ctx, &mut s, &[c, c + vec2(100., 60.)]);
    assert_eq!((app.selected_ov, app.open_ov), (Some(a), Some(a)));
    let at = s.desk.lib.overlay.images[0].at.clone();
    assert!(at.x > 0.25 && at.y > 0.25);

    // 2. Grab BottomRight corner and drag outward to enlarge
    let old = s.desk.lib.overlay.images[0].scale;
    let c = box_on_preview(&s, a).right_bottom();
    drag_on_preview(&mut app, &ctx, &mut s, &[c, c + vec2(64., 36.)]);
    let img = &s.desk.lib.overlay.images[0];
    assert!(img.scale > old + 0.05);
    assert!(!img.at.flip_x && !img.at.flip_y);

    // 3. The other image did not change, and a click selects it
    assert!(s.desk.lib.overlay.images[1] == other);
    let c = box_on_preview(&s, b).center();
    drag_on_preview(&mut app, &ctx, &mut s, &[c, c]);
    assert_eq!(app.selected_ov, Some(b));
}
#[test]
fn corner_over_the_opposite_side_mirrors() {
    let flips = |s: &State| {
        let at = &s.desk.lib.overlay.images[0].at;
        (at.flip_x, at.flip_y)
    };
    let corners = [
        (OvHandle::TopLeft, vec2(1., 1.)),
        (OvHandle::TopRight, vec2(-1., 1.)),
        (OvHandle::BottomLeft, vec2(1., -1.)),
        (OvHandle::BottomRight, vec2(-1., -1.)),
    ];
    for (h, inward) in corners {
        for (over, want) in [((2., 0.), (true, false)), ((0., 2.), (false, true)), ((2., 2.), (true, true))] {
            let (ctx, mut app, mut s, [a, _]) = two_images();
            let at = s.desk.lib.overlay.place_mut(a).unwrap();
            (at.x, at.y) = (0.5, 0.5);
            let r = box_on_preview(&s, a);
            let c = corner_pos(r, h);
            // Twice the size inward is as far on the other side of the fixed corner.
            let end = c + vec2(over.0 * 128., over.1 * 72.) * inward;
            drag_on_preview(&mut app, &ctx, &mut s, &[c, c + (end - c) * 0.5, end]);
            assert_eq!(flips(&s), want, "{h:?}");
            assert!((s.desk.lib.overlay.images[0].scale - 0.2).abs() < 0.001);
            // It now lies on the other side of the corner that did not move.
            let moved = box_on_preview(&s, a).center() - r.center();
            let way = |cross: bool, side: f32| if cross { side } else { 0. };
            let to = vec2(way(want.0, 128. * inward.x), way(want.1, 72. * inward.y));
            assert!((moved - to).length() < 0.5, "{h:?} {moved:?} {to:?}");

            // Pulled back in the same movement it is as before, and a second time undoes it.
            let (ctx, mut app, mut s, [a, _]) = two_images();
            let c = corner_pos(box_on_preview(&s, a), h);
            let end = c + vec2(over.0 * 128., over.1 * 72.) * inward;
            drag_on_preview(&mut app, &ctx, &mut s, &[c, end, c]);
            assert_eq!(flips(&s), (false, false));
        }
    }
    // The last pixels before and behind the side do not mirror.
    let (ctx, mut app, mut s, [a, _]) = two_images();
    let r = box_on_preview(&s, a);
    drag_on_preview(&mut app, &ctx, &mut s, &[r.right_bottom(), r.left_bottom() - vec2(CROSS - 1., 0.)]);
    assert_eq!(flips(&s), (false, false));
}
#[test]
fn preview_draws_mirrored_images() {
    let (ctx, mut app, mut s, [a, b]) = two_images();
    let at = s.desk.lib.overlay.place_mut(a).unwrap();
    (at.flip_x, at.flip_y) = (true, true);
    let out = drag_on_preview(&mut app, &ctx, &mut s, &[]);
    // The texture coordinate that ends up in the upper left corner of each image.
    let corner = |id: u32| {
        let tex = app.ov_tex[&id].1.id();
        let r = box_on_preview(&s, id);
        let shapes = ctx.tessellate(out.shapes.clone(), 1.);
        let found = shapes.iter().find_map(|p| match &p.primitive {
            epaint::Primitive::Mesh(m) if m.texture_id == tex => {
                m.vertices.iter().find(|v| (v.pos - r.min).length() < 1.5).map(|v| v.uv)
            }
            _ => None,
        });
        found.unwrap().round()
    };
    assert_eq!(corner(a), pos2(1., 1.));
    assert_eq!(corner(b), pos2(0., 0.));
    // A removed overlay disappears at once, although its layer is still there.
    s.desk.lib.overlay.remove(a);
    s.desk.stamps.remove(0);
    drag_on_preview(&mut app, &ctx, &mut s, &[]);
    assert!(!app.ov_tex.contains_key(&a) && app.ov_tex.contains_key(&b));
}
#[test]
fn settings_upgrade() {
    let mut s =
        parse_settings(br#"{"ip":"192.168.1.222","keys":[65,66,67,68,69,70,71],"stream":2}"#);
    assert_eq!(s.binds[0].label(), "Ctrl + Alt + A");
    assert_eq!(s.stream, 2);
    assert!(!s.onboarded);
    s.onboarded = true;
    s.binds[7] = Bind { key: 118, mods: 4 };
    s.binds[8] = Bind { key: 75, mods: 0 };
    let reload = parse_settings(&serde_json::to_vec(&s).unwrap());
    assert_eq!(reload.binds[7].label(), "Shift + F7");
    assert_eq!(reload.binds[8].label(), "K");
    assert!(reload.onboarded);
}
/// Shows every page of the real window and leaves. Neither the settings nor the account are
/// written: both are equal to what the app would save.
#[test]
#[ignore = "Opens a window for some seconds"]
fn window_pages() {
    use winit::platform::windows::EventLoopBuilderExtWindows;
    struct Probe {
        app: App,
        begin: Instant,
        step: u64,
        done: Arc<Mutex<bool>>,
    }
    impl eframe::App for Probe {
        fn update(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
            for e in ctx.input(|i| i.events.clone()) {
                if let (Event::Screenshot { image, .. }, Some(dir)) = (e, std::env::var_os("KADRAJ_EKRAN")) {
                    let mut v = format!("P6 {} {} 255\n", image.size[0], image.size[1]).into_bytes();
                    v.extend(image.pixels.iter().flat_map(|p| [p.r(), p.g(), p.b()]));
                    let name = format!("ekran{}.ppm", self.step / 2);
                    std::fs::write(std::path::Path::new(&dir).join(name), v).unwrap();
                }
            }
            if self.begin.elapsed() > ms(400 + self.step * 350) {
                // Even steps take a picture of the page that the step before has opened.
                if self.step % 2 == 0 {
                    ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
                }
                match self.step {
                    1 => self.app.arrange = true,
                    3 => self.app.tab = 1,
                    5 => {
                        self.app.tab = 0;
                        self.app.arrange = false;
                        self.app.shared.lock().unwrap().desk.cam.off = true;
                    }
                    7 => {
                        self.app.shared.lock().unwrap().desk.cam.off = false;
                        self.app.leave = true;
                    }
                    9 => {
                        let mut s = self.app.shared.lock().unwrap();
                        assert!(s.run && s.desk.ending);
                        assert_eq!(s.desk.cam.want_off.take(), Some(true));
                        s.desk.cam.off = true;
                    }
                    11 => {
                        assert!(!self.app.shared.lock().unwrap().run);
                        *self.done.lock().unwrap() = true;
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                    _ => {}
                }
                self.step += 1;
            }
            self.app.update(ctx, frame);
            ctx.request_repaint_after(ms(30));
        }
    }
    let done = Arc::new(Mutex::new(false));
    let out = done.clone();
    eframe::run_native(
        "Kadraj test",
        eframe::NativeOptions {
            viewport: ViewportBuilder::default().with_inner_size([1140., 808.]).with_active(false),
            event_loop_builder: Some(Box::new(|b| {
                b.with_any_thread(true);
            })),
            ..Default::default()
        },
        Box::new(move |cc| {
            let mut app = App::new(&cc.egui_ctx);
            app.gpu = preview::Preview::new(cc.gl.as_ref().unwrap()).ok().map(|p| Arc::new(Mutex::new(p)));
            // A saved account equal to the empty one, so that nothing is written.
            app.saved = Some(account::Account { user: "".into(), pass: "".into(), cloud: "".into() });
            let lib = &mut app.cfg.lib;
            (lib.open, lib.shut) = (true, true);
            lib.spots = ["Duvar", "Başlangıç", "Kapı"].map(|n| studio::Spot { name: n.into(), at: (0., 0.) }).into();
            (lib.home, lib.start) = (Some(0), Some(1));
            let mut s = State {
                run: true,
                speed: app.cfg.speed,
                precise: true,
                ptz: "ONVIF hazır".into(),
                frame: Some(video::Pic::blank()),
                ..Default::default()
            };
            s.save_slot(0);
            app.cfg.lib.slots = s.desk.lib.slots.clone();
            let ov = &mut app.cfg.lib.overlay;
            for t in ["Canlı yayın", "Aynalı yazı"] {
                app.open_ov = Some(ov.add_text());
                ov.texts.last_mut().unwrap().text = t.into();
            }
            ov.texts[1].at.flip_x = true;
            ov.add_image("logo.png".into());
            s.desk.stamps = stamp::Cache::default().sync(ov).1;
            app.selected_ov = app.open_ov;
            s.desk.lib = app.cfg.lib.clone();
            s.desk.toast = None;
            (s.desk.cam.alive, s.desk.cam.known, s.desk.cam.night) = (true, true, Some(0));
            app.shared = Arc::new(Mutex::new(s));
            Ok(Box::new(Probe { app, begin: Instant::now(), step: 0, done: out }))
        }),
    )
    .unwrap();
    assert!(*done.lock().unwrap());
}
