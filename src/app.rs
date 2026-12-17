//! The editor window: toolbar, gallery, canvas, properties and status bar.

use crate::builder;
use crate::chat::{self, Backend, Message, Outcome, Who};
use crate::draw::{self, Palette, PainterSink, Show};
use crate::files::{read_limited, set_aside, write_safely};
use crate::recovery::{self, Found, Origin, Session};
use crate::report::{self as rpt, ReportOptions};
use crate::units::Units;
use crate::walls::WallEditor;
use crate::model::{
    category_for, dir, rot, seg_dist, DoorStyle, Gallery, GalleryItem, Obj, Plan, Room, Shape, Wall};
use egui::{
    pos2, vec2, Align2, Color32, Context, CursorIcon, FontId, Key, KeyboardShortcut, Modifiers, PointerButton, Pos2,
    Rect, Sense, Stroke, StrokeKind, Vec2,
};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Instant;

/// Colours of the window chrome, after the original's dark theme tokens.
mod tok {
    use egui::Color32;
    pub const CHROME: Color32 = Color32::from_rgb(0x3b, 0x44, 0x53);
    pub const CHROME_DARK: Color32 = Color32::from_rgb(0x31, 0x38, 0x44);
    pub const PANEL: Color32 = Color32::from_rgb(0x3c, 0x44, 0x52);
    pub const CONTROL: Color32 = Color32::from_rgb(0x50, 0x5a, 0x6d);
    pub const CONTROL_HOVER: Color32 = Color32::from_rgb(0x5c, 0x67, 0x7c);
    pub const TAB_ACTIVE: Color32 = Color32::from_rgb(0x4e, 0x5a, 0x6e);
    pub const BORDER: Color32 = Color32::from_rgb(0x23, 0x29, 0x30);
    pub const GRID_MINOR: Color32 = Color32::from_rgb(0x29, 0x30, 0x3a);
    pub const GRID_MAJOR: Color32 = Color32::from_rgb(0x31, 0x39, 0x45);
    pub const AXIS_X: Color32 = Color32::from_rgb(0x56, 0x28, 0x29);
    pub const AXIS_Y: Color32 = Color32::from_rgb(0x28, 0x4a, 0x2e);
    pub const TEXT: Color32 = Color32::from_rgb(0xd7, 0xdb, 0xe0);
    pub const TEXT_DIM: Color32 = Color32::from_rgb(0xa3, 0xaa, 0xb4);
    pub const ACCENT: Color32 = Color32::from_rgb(0x3d, 0x8b, 0xfd);
    pub const SELECTION: Color32 = Color32::from_rgb(0x4a, 0x8f, 0xff);
    pub const HOVER: Color32 = Color32::from_rgb(0x9c, 0xc6, 0xff);
    pub const GRIP: Color32 = Color32::from_rgb(0x2f, 0x6b, 0xff);
    pub const GRIP_HOT: Color32 = Color32::from_rgb(0xff, 0x3b, 0x3b);
    pub const SNAP: Color32 = Color32::from_rgb(0x2f, 0xd0, 0x62);
    pub const FIELD: Color32 = Color32::from_rgb(0x31, 0x38, 0x44);
    pub const LIST_BG: Color32 = Color32::from_rgb(0x2b, 0x31, 0x3b);
}

/// Interaction rules read from the original program (see MECHANICS.md for addresses).
mod rules {
    /// Wheel points per e-fold of zoom (`delta / 300 * ZOOMFACTOR / 60`, clamped to +-40).
    pub const WHEEL_POINTS: f32 = 300.0;
    pub const ZOOMFACTOR: f32 = 60.0;
    pub const ZOOM_CLAMP: f32 = 40.0;
    /// Grid lines are never closer than this many pixels; spacing grows in steps of 5.
    pub const GRID_MIN_PX: f32 = 8.0;
    pub const GRID_STEP: f32 = 5.0;
    /// A major grid line every 5 minor ones.
    pub const GRID_MAJOR: f32 = 5.0;
    /// Pick box 3 px, used as a 1.5x half size: 4.5 px hit tolerance.
    pub const PICK_TOL_PX: f32 = 3.0 * 1.5;
    /// Object snap aperture: 10 px.
    pub const APERTURE_PX: f32 = 10.0;
    /// Grip size 5: the grip square is 2 x 5 px; the hover area is 2 px larger.
    pub const GRIP_PX: f32 = 5.0;
}

#[derive(Clone)]
enum Tool {
    Select,
    Wall { thickness: f32, start: Option<Pos2> },
    Place(Box<Obj>),
}

#[derive(Clone, Copy)]
enum DragKind {
    Move,
    Grip(usize),
}

struct Drag {
    kind: DragKind,
    idx: usize,
    start: Pos2,
    orig: Obj,
    /// Once the object has moved: whether the plan had unsaved changes before, and its redo steps.
    before: Option<(bool, Vec<Plan>)>,
}

#[derive(Clone, Copy, PartialEq)]
enum Pending {
    New,
    Open,
    Quit,
}

struct View {
    offset: Vec2,
    scale: f32,
    fit: bool,
}

pub struct App {
    plan: Plan,
    path: Option<PathBuf>,
    /// The file at `path` as it was when this plan was read from it or written to it.
    stamp: Option<recovery::Stamp>,
    dirty: bool,
    session: Option<Session>,
    /// Copies from earlier sessions that the person has not decided about yet.
    found: Vec<Found>,
    undo: Vec<Plan>,
    redo: Vec<Plan>,
    prop_undo_armed: bool,
    walls_open: bool,
    walls: WallEditor,
    tool: Tool,
    selected: Option<usize>,
    drag: Option<Drag>,
    view: View,
    gallery: Gallery,
    gallery_path: Option<PathBuf>,
    gallery_filter: String,
    gallery_edit: Option<(Option<usize>, GalleryItem)>,
    grid_on: bool,
    snap_on: bool,
    ortho_on: bool,
    show: Show,
    report_opts: ReportOptions,
    report_open: bool,
    grid: f32,
    wall_thickness: f32,
    cursor: Option<Pos2>,
    snap_mark: Option<Pos2>,
    status: String,
    pending: Option<Pending>,
    allow_close: bool,
    show_help: bool,
    shot: Option<PathBuf>,
    frame: u32,
    shot_requested: bool,
    chat_open: bool,
    chat_input: String,
    chat_log: Vec<Message>,
    chat_rx: Option<(Receiver<Outcome>, Instant)>,
    chat_backend: Backend,
}

/// The app's own settings folder. `FPLAN_CONFIG_DIR` puts it elsewhere, so that a test copy can run
/// without touching the real one.
fn config_folder() -> Option<PathBuf> {
    std::env::var_os("FPLAN_CONFIG_DIR").map(PathBuf::from).or_else(|| dirs::config_dir().map(|d| d.join("fplanbuilder")))
}

fn style(ctx: &Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = tok::PANEL;
    v.window_fill = tok::CHROME;
    v.extreme_bg_color = tok::FIELD;
    v.faint_bg_color = tok::LIST_BG;
    v.override_text_color = Some(tok::TEXT);
    v.selection.bg_fill = tok::ACCENT;
    v.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, tok::BORDER);
    v.widgets.inactive.weak_bg_fill = tok::CONTROL;
    v.widgets.inactive.bg_fill = tok::CONTROL;
    v.widgets.hovered.weak_bg_fill = tok::CONTROL_HOVER;
    v.widgets.hovered.bg_fill = tok::CONTROL_HOVER;
    v.widgets.active.weak_bg_fill = tok::TAB_ACTIVE;
    v.window_stroke = Stroke::new(1.0_f32, tok::BORDER);
    // Always dark, whatever the system theme, like the original.
    ctx.options_mut(|o| o.theme_preference = egui::ThemePreference::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, v.clone());
    ctx.set_visuals_of(egui::Theme::Light, v);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = vec2(6.0, 5.0);
        s.spacing.button_padding = vec2(8.0, 3.0);
    });
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, shot: Option<PathBuf>, file: Option<PathBuf>) -> App {
        style(&cc.egui_ctx);
        let folder = config_folder();
        let taking_picture = shot.is_some();
        let mut app = App::start(folder.as_ref().map(|d| d.join("gallery.json")), shot, file);
        if let Some(d) = folder.filter(|_| !taking_picture) {
            app.start_recovery(&d.join("recovery"));
        }
        app
    }

    /// The app before any window exists.
    fn start(mut gallery_path: Option<PathBuf>, shot: Option<PathBuf>, file: Option<PathBuf>) -> App {
        let mut status = String::from("Ready. Pick something from the gallery and click on the plan to drop it in.");
        let gallery = match gallery_path.clone().filter(|p| p.exists()) {
            Some(p) => match read_limited(&p).and_then(|t| Gallery::from_json(&t)) {
                Ok(g) => g,
                Err(e) => {
                    // The next save must not overwrite what may still be recoverable.
                    status = match set_aside(&p) {
                        Ok(kept) => format!("Your saved gallery could not be read, so the standard one is used. The old file was kept as {} ({e})", kept.display()),
                        Err(why) => {
                            gallery_path = None;
                            format!("Your saved gallery could not be read or moved aside ({why}). Gallery changes will not be saved this time. ({e})")
                        }
                    };
                    Gallery::defaults()
                }
            },
            None => Gallery::defaults(),
        };
        let sample = Plan::sample();
        let show = Show { units: sample.units, ..Show::default() };
        let mut app = App {
            plan: sample,
            path: None,
            stamp: None,
            dirty: false,
            session: None,
            found: Vec::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            prop_undo_armed: false,
            walls_open: false,
            walls: WallEditor::default(),
            tool: Tool::Select,
            selected: None,
            drag: None,
            view: View { offset: Vec2::ZERO, scale: 0.05, fit: true },
            gallery,
            gallery_path,
            gallery_filter: String::new(),
            gallery_edit: None,
            grid_on: true,
            snap_on: true,
            ortho_on: true,
            show,
            // Plans in feet and inches are most likely printed on US paper.
            report_opts: ReportOptions { paper: if show.units.is_imperial() { rpt::Paper::Letter } else { rpt::Paper::A4 }, ..ReportOptions::default() },
            report_open: false,
            grid: 50.0,
            wall_thickness: 100.0,
            cursor: None,
            snap_mark: None,
            status,
            pending: None,
            allow_close: false,
            show_help: false,
            shot: shot.clone(),
            frame: 0,
            shot_requested: false,
            chat_open: true,
            chat_input: String::new(),
            chat_log: Vec::new(),
            chat_rx: None,
            chat_backend: Backend::Auto,
        };
        let how = match chat::resolve(Backend::Auto) {
            Ok(b) => format!("Using {}.", b.label()),
            Err(e) => e,
        };
        app.chat_log.push(Message {
            who: Who::Note,
            text: format!("Describe a floor plan in your own words and the assistant draws it here. {how}"),
        });
        if let Some(f) = file {
            app.open_path(f);
        }
        if shot.is_some() && std::env::var_os("FPLAN_SHOT_REPORT").is_some() {
            // Picture of the report window (for checking its layout).
            app.open_report();
        }
        if shot.is_some() {
            // Show the parameters of a door in the picture.
            app.selected = app.plan.objects.iter().position(|o| matches!(o, Obj::Door(_)));
        }
        app
    }

    // ---------- recovery copies ----------

    fn start_recovery(&mut self, folder: &std::path::Path) {
        self.found = recovery::left_behind(folder);
        match Session::start(folder) {
            Ok(s) => self.session = Some(s),
            Err(e) => self.status = format!("Recovery copies are off, so save often: {e}"),
        }
    }

    fn keep_copy(&mut self, ctx: &Context) {
        let Some(s) = &mut self.session else { return };
        if let Some(e) = s.error() {
            self.status = format!("Could not keep a recovery copy, so save often: {e}");
        }
        let origin = Origin { path: self.path.clone(), stamp: self.stamp };
        if let Some(wait) = s.keep(&self.plan, &origin, self.dirty, Instant::now()) {
            // Nothing else wakes the window while nobody touches it.
            ctx.request_repaint_after(wait);
        }
    }

    /// Open a copy as a plan with unsaved changes.
    fn recover(&mut self, found: Found) {
        let plan = match &found.plan {
            Ok(p) => p.clone(),
            Err(e) => {
                self.status = format!("This copy cannot be read: {e}");
                return;
            }
        };
        self.new_plan();
        self.plan = plan;
        self.dirty = true;
        let name = found.name();
        self.status = match found.origin.path.clone() {
            Some(p) if found.origin.stamp.is_some() && recovery::stamp(&p) == found.origin.stamp => {
                self.path = Some(p);
                self.stamp = found.origin.stamp;
                format!("Recovered {name}. It is not saved yet.")
            }
            // Without a path, Save asks where to put it and cannot overwrite the changed file.
            Some(p) => format!("Recovered {name}, but {} was changed, moved or deleted since. Save will ask for a new name.", p.display()),
            None => "Recovered an untitled plan. It is not saved yet.".into(),
        };
        if let Some(s) = &mut self.session {
            s.adopt(&self.plan, found);
        }
    }

    fn recovery_window(&mut self, ctx: &Context) {
        if self.found.is_empty() {
            return;
        }
        let (mut open, mut delete, mut later) = (None, None, false);
        egui::Modal::new(egui::Id::new("recovery")).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.heading("Recover unsaved work");
            ui.label("Floor Plan Builder closed before these changes were saved.");
            ui.add_space(6.0);
            egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                for (i, f) in self.found.iter().enumerate() {
                    ui.separator();
                    let name = ui.strong(f.name());
                    if let Some(p) = &f.origin.path {
                        name.on_hover_text(p.display().to_string());
                    }
                    match &f.plan {
                        Ok(p) => ui.label(format!("Copy from {}, {} objects", f.saved, p.objects.len())),
                        Err(e) => ui.label(format!("This copy cannot be read: {e}")),
                    };
                    ui.horizontal(|ui| {
                        if ui.add_enabled(f.plan.is_ok(), egui::Button::new("Recover")).clicked() {
                            open = Some(i);
                        }
                        if ui.button("Delete").on_hover_text("Delete this copy for good. The plan file itself is not touched.").clicked() {
                            delete = Some(i);
                        }
                    });
                }
            });
            ui.separator();
            later = ui.button("Decide later").on_hover_text("Keep the copies and ask again at the next start").clicked();
        });
        if let Some(i) = open {
            let f = self.found.remove(i);
            // Any others stay on disk for the next start.
            self.found.clear();
            self.recover(f);
        } else if let Some(i) = delete {
            if let Err(e) = self.found.remove(i).delete() {
                self.status = format!("Could not delete the copy: {e}");
            }
        } else if later {
            self.found.clear();
        }
    }

    // ---------- document ----------

    fn push_undo(&mut self) {
        self.undo.push(self.plan.clone());
        if self.undo.len() > 200 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = true;
    }

    fn undo(&mut self) {
        if let Some(p) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.plan, p));
            self.selected = None;
            self.dirty = true;
            self.status = "Undone.".into();
        }
    }

    fn redo(&mut self) {
        if let Some(p) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.plan, p));
            self.selected = None;
            self.dirty = true;
            self.status = "Redone.".into();
        }
    }

    fn new_plan(&mut self) {
        self.drop_request();
        self.plan = Plan { units: self.plan.units, ..Plan::default() };
        self.path = None;
        self.stamp = None;
        self.dirty = false;
        self.undo.clear();
        self.redo.clear();
        self.selected = None;
        self.view.fit = true;
        self.status = "New empty plan. Start with a room from the gallery or draw walls.".into();
    }

    fn open_path(&mut self, path: PathBuf) {
        // Taken before reading: a change made meanwhile is then noticed later, not missed.
        let stamp = recovery::stamp(&path);
        match read_limited(&path).and_then(|t| Plan::from_json(&t)) {
            Ok(p) => {
                self.stamp = stamp;
                self.drop_request();
                self.plan = p;
                self.status = format!("Opened {}.", path.display());
                self.path = Some(path);
                self.dirty = false;
                self.undo.clear();
                self.redo.clear();
                self.selected = None;
                self.view.fit = true;
            }
            Err(e) => self.status = e,
        }
    }

    fn open_dialog(&mut self) {
        if let Some(p) = rfd::FileDialog::new().add_filter("Floor plan", &["fplan", "json"]).pick_file() {
            self.open_path(p);
        }
    }

    fn save(&mut self, save_as: bool) {
        let path = match (&self.path, save_as) {
            (Some(p), false) => Some(p.clone()),
            _ => rfd::FileDialog::new().add_filter("Floor plan", &["fplan"]).set_file_name("plan.fplan").save_file(),
        };
        let Some(path) = path else { return };
        match self.plan.to_json().and_then(|t| write_safely(&path, t)) {
            Ok(()) => {
                self.status = format!("Saved {}.", path.display());
                self.stamp = recovery::stamp(&path);
                self.path = Some(path);
                self.dirty = false;
            }
            Err(e) => self.status = format!("Could not save: {e}"),
        }
    }

    fn export_svg(&mut self) {
        if let Some(path) = rfd::FileDialog::new().add_filter("SVG drawing", &["svg"]).set_file_name("plan.svg").save_file() {
            match write_safely(&path, draw::to_svg(&self.plan, &self.screen_show())) {
                Ok(()) => self.status = format!("Exported {} (scale 1:50).", path.display()),
                Err(e) => self.status = format!("Could not export: {e}"),
            }
        }
    }

    fn request(&mut self, p: Pending) {
        if self.dirty {
            self.pending = Some(p);
        } else {
            self.do_pending(p);
        }
    }

    fn do_pending(&mut self, p: Pending) {
        match p {
            Pending::New => self.new_plan(),
            Pending::Open => self.open_dialog(),
            Pending::Quit => self.allow_close = true,
        }
    }

    // ---------- gallery ----------

    /// Returns whether it was saved; if not, the status says why.
    fn save_gallery(&mut self) -> bool {
        let Some(path) = self.gallery_path.clone() else {
            self.status = "Gallery changes last only until you close the app, because the gallery file cannot be used.".into();
            return false;
        };
        let res = self
            .gallery
            .to_json()
            .and_then(|t| {
                if let Some(dir) = path.parent() {
                    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
                }
                write_safely(&path, t)
            });
        if let Err(e) = &res {
            self.status = format!("Could not save the gallery: {e}");
        }
        res.is_ok()
    }

    fn start_item(&mut self, item: &GalleryItem) {
        self.selected = None;
        match &item.obj {
            Obj::Wall(w) => {
                self.wall_thickness = w.thickness;
                self.tool = Tool::Wall { thickness: w.thickness, start: None };
                self.status = format!("{}: click to start a wall, click again for each corner. Double-click or Esc to finish.", item.name);
            }
            o => {
                self.tool = Tool::Place(Box::new(o.clone()));
                self.status = format!("{}: click on the plan to drop it in. R turns it, F flips, Esc stops.", item.name);
            }
        }
    }

    // ---------- editing selection ----------

    fn delete_selected(&mut self) {
        if let Some(i) = self.selected.take() {
            if i < self.plan.objects.len() {
                self.push_undo();
                let o = self.plan.objects.remove(i);
                self.status = format!("Deleted {}.", o.kind_name().to_lowercase());
            }
        }
    }

    fn duplicate_selected(&mut self) {
        if let Some(i) = self.selected {
            if let Some(o) = self.plan.objects.get(i).cloned() {
                self.push_undo();
                let mut o = o;
                o.translate(vec2(500.0, 500.0));
                self.plan.objects.push(o);
                self.selected = Some(self.plan.objects.len() - 1);
            }
        }
    }

    fn modify_selected(&mut self, f: impl Fn(&mut Obj)) {
        if let Tool::Place(o) = &mut self.tool {
            f(o);
            return;
        }
        if let Some(i) = self.selected {
            if i < self.plan.objects.len() {
                self.push_undo();
                f(&mut self.plan.objects[i]);
            }
        }
    }

    // ---------- snapping ----------

    fn snap_grid(&self, p: Pos2) -> Pos2 {
        if self.snap_on && self.grid > 0.0 {
            pos2((p.x / self.grid).round() * self.grid, (p.y / self.grid).round() * self.grid)
        } else {
            p
        }
    }

    /// Snap a point to wall ends and room corners nearby, else to the grid.
    fn snap_point(&mut self, p: Pos2, exclude: Option<usize>) -> Pos2 {
        let tol = rules::APERTURE_PX / self.view.scale;
        let mut best: Option<(f32, Pos2)> = None;
        for (i, o) in self.plan.objects.iter().enumerate() {
            if Some(i) == exclude {
                continue;
            }
            let pts: Vec<Pos2> = match o {
                Obj::Wall(w) => vec![w.a, w.b],
                Obj::Room(r) => r.corners().to_vec(),
                _ => continue,
            };
            for q in pts {
                let d = (q - p).length();
                if d < tol && best.is_none_or(|(bd, _)| d < bd) {
                    best = Some((d, q));
                }
            }
        }
        if let Some((_, q)) = best {
            self.snap_mark = Some(q);
            q
        } else {
            self.snap_grid(p)
        }
    }

    fn ortho(&self, from: Pos2, p: Pos2) -> Pos2 {
        if !self.ortho_on {
            return p;
        }
        let d = p - from;
        if d.x.abs() >= d.y.abs() {
            pos2(p.x, from.y)
        } else {
            pos2(from.x, p.y)
        }
    }

    /// Where an object lands when dropped or moved with its centre at `p`.
    fn place(&mut self, mut o: Obj, p: Pos2, exclude: Option<usize>) -> Obj {
        match &mut o {
            Obj::Door(_) | Obj::Window(_) => {
                let width = match &o {
                    Obj::Door(d) => d.width,
                    Obj::Window(w) => w.width,
                    _ => 0.0,
                };
                // Find the nearest wall to sit in.
                let tol = (20.0 / self.view.scale).max(250.0);
                let mut best: Option<(f32, crate::model::Seg)> = None;
                for (i, obj) in self.plan.objects.iter().enumerate() {
                    if Some(i) == exclude {
                        continue;
                    }
                    let segs: Vec<crate::model::Seg> = match obj {
                        Obj::Wall(w) => vec![crate::model::Seg { a: w.a, b: w.b, t: w.thickness }],
                        Obj::Room(r) => r.edges().to_vec(),
                        _ => continue,
                    };
                    for s in segs {
                        let (d, _) = seg_dist(p, s.a, s.b);
                        if d <= s.t / 2.0 + tol && best.is_none_or(|(bd, _)| d < bd) {
                            best = Some((d, s));
                        }
                    }
                }
                if let Some((_, s)) = best {
                    let len = (s.b - s.a).length();
                    let dv = (s.b - s.a) / len.max(1e-3);
                    let mut t = (p - s.a).dot(dv);
                    if self.snap_on {
                        t = (t / self.grid.max(1.0)).round() * self.grid.max(1.0);
                    }
                    t = if len >= width { t.clamp(width / 2.0, len - width / 2.0) } else { len / 2.0 };
                    let pos = s.a + dv * t;
                    let angle = dv.y.atan2(dv.x).to_degrees().rem_euclid(360.0);
                    match &mut o {
                        Obj::Door(d) => {
                            d.pos = pos;
                            d.angle = angle;
                            d.wall = s.t;
                        }
                        Obj::Window(w) => {
                            w.pos = pos;
                            w.angle = angle;
                            w.wall = s.t;
                        }
                        _ => {}
                    }
                } else {
                    let c = self.snap_grid(p);
                    let d = c - o.center();
                    o.translate(d);
                }
            }
            Obj::Room(r) => {
                r.pos = self.snap_grid(p - r.size * 0.5);
                // Line up with corners of rooms and walls nearby.
                let tol = rules::APERTURE_PX / self.view.scale;
                let mut best: Option<(f32, Vec2)> = None;
                for (i, obj) in self.plan.objects.iter().enumerate() {
                    if Some(i) == exclude {
                        continue;
                    }
                    let pts: Vec<Pos2> = match obj {
                        Obj::Wall(w) => vec![w.a, w.b],
                        Obj::Room(rr) => rr.corners().to_vec(),
                        _ => continue,
                    };
                    for c in r.corners() {
                        for q in &pts {
                            let d = (*q - c).length();
                            if d < tol && best.is_none_or(|(bd, _)| d < bd) {
                                best = Some((d, *q - c));
                            }
                        }
                    }
                }
                if let Some((_, d)) = best {
                    r.pos += d;
                }
            }
            Obj::Wall(w) => {
                let a = self.snap_grid(p - (w.b - w.a) * 0.5);
                let d = a - w.a;
                w.a += d;
                w.b += d;
            }
            _ => {
                let c = self.snap_grid(p);
                let d = c - o.center();
                o.translate(d);
            }
        }
        o
    }

    fn grips(o: &Obj) -> Vec<Pos2> {
        match o {
            Obj::Wall(w) => vec![w.a, w.b],
            Obj::Room(r) => r.corners().to_vec(),
            Obj::Door(d) => vec![d.pos - dir(d.angle) * (d.width / 2.0), d.pos + dir(d.angle) * (d.width / 2.0)],
            Obj::Window(w) => vec![w.pos - dir(w.angle) * (w.width / 2.0), w.pos + dir(w.angle) * (w.width / 2.0)],
            Obj::Fixture(f) => vec![f.pos + rot(f.size * 0.5, f.angle)],
            Obj::Label(_) => vec![],
        }
    }

    fn apply_grip(&mut self, orig: &Obj, g: usize, p: Pos2, idx: usize) -> Obj {
        let mut o = orig.clone();
        match &mut o {
            Obj::Wall(w) => {
                let other = if g == 0 { w.b } else { w.a };
                let q = self.snap_point(p, Some(idx));
                let q = if self.snap_mark.is_some() { q } else { self.ortho(other, q) };
                if g == 0 {
                    w.a = q;
                } else {
                    w.b = q;
                }
            }
            Obj::Room(r) => {
                let c = r.corners();
                let fixed = c[(g + 2) % 4];
                let q = self.snap_point(p, Some(idx));
                let rect = Rect::from_two_pos(fixed, q);
                r.pos = rect.min;
                r.size = vec2(rect.width().max(500.0), rect.height().max(500.0));
                if q.x < fixed.x && rect.width() < 500.0 {
                    r.pos.x = fixed.x - 500.0;
                }
                if q.y < fixed.y && rect.height() < 500.0 {
                    r.pos.y = fixed.y - 500.0;
                }
            }
            Obj::Door(d) => {
                let w = 2.0 * (p - d.pos).dot(dir(d.angle)).abs();
                d.width = ((w / 50.0).round() * 50.0).max(300.0);
            }
            Obj::Window(win) => {
                let w = 2.0 * (p - win.pos).dot(dir(win.angle)).abs();
                win.width = ((w / 50.0).round() * 50.0).max(300.0);
            }
            Obj::Fixture(f) => {
                let l = rot(p - f.pos, -f.angle);
                let snap = |v: f32| ((2.0 * v.abs() / 50.0).round() * 50.0).max(100.0);
                f.size = vec2(snap(l.x), snap(l.y));
            }
            Obj::Label(_) => {}
        }
        o
    }

    fn hit(&self, p: Pos2) -> Option<usize> {
        let tol = rules::PICK_TOL_PX / self.view.scale;
        let mut best: Option<(u8, f32, usize)> = None;
        for (i, o) in self.plan.objects.iter().enumerate().rev() {
            if let Some(pri) = o.hit(p, tol) {
                let area = o.bounds().area();
                if best.is_none_or(|(bp, ba, _)| pri < bp || (pri == bp && area < ba)) {
                    best = Some((pri, area, i));
                }
            }
        }
        best.map(|b| b.2)
    }

    // ---------- view ----------

    fn fit(&mut self, rect: Rect) {
        let b = self.plan.bounds().unwrap_or(Rect::from_min_size(Pos2::ZERO, vec2(10_000.0, 8000.0)));
        let b = b.expand(b.width().max(b.height()) * 0.08 + 800.0);
        self.view.scale = (rect.width() / b.width()).min(rect.height() / b.height()).clamp(0.002, 5.0);
        self.view.offset = rect.size() * 0.5 - b.center().to_vec2() * self.view.scale;
        self.view.fit = false;
    }

    fn to_world(&self, rect: Rect, s: Pos2) -> Pos2 {
        ((s - rect.min - self.view.offset) / self.view.scale).to_pos2()
    }

    fn origin(&self, rect: Rect) -> Pos2 {
        rect.min + self.view.offset
    }

    fn draw_grid(&self, painter: &egui::Painter, rect: Rect) {
        painter.rect_filled(rect, 0.0, Palette::screen().bg);
        if !self.grid_on {
            return;
        }
        let s = self.view.scale;
        let w0 = self.to_world(rect, rect.min);
        let w1 = self.to_world(rect, rect.max);
        let mut minor = self.grid.max(10.0);
        let mut guard = 0;
        while minor * s < rules::GRID_MIN_PX && guard < 40 {
            minor *= rules::GRID_STEP;
            guard += 1;
        }
        let major = minor * rules::GRID_MAJOR;
        let o = self.origin(rect);
        for (step, color) in [(minor, tok::GRID_MINOR), (major, tok::GRID_MAJOR)] {
            let mut x = (w0.x / step).floor() * step;
            while x <= w1.x {
                let sx = o.x + x * s;
                painter.line_segment([pos2(sx, rect.top()), pos2(sx, rect.bottom())], Stroke::new(1.0_f32, color));
                x += step;
            }
            let mut y = (w0.y / step).floor() * step;
            while y <= w1.y {
                let sy = o.y + y * s;
                painter.line_segment([pos2(rect.left(), sy), pos2(rect.right(), sy)], Stroke::new(1.0_f32, color));
                y += step;
            }
        }
        painter.line_segment([pos2(rect.left(), o.y), pos2(rect.right(), o.y)], Stroke::new(1.0_f32, tok::AXIS_X));
        painter.line_segment([pos2(o.x, rect.top()), pos2(o.x, rect.bottom())], Stroke::new(1.0_f32, tok::AXIS_Y));
    }

    fn highlight(&self, painter: &egui::Painter, rect: Rect, o: &Obj, color: Color32) {
        let sink = PainterSink { painter, origin: self.origin(rect), scale: self.view.scale, text: false };
        let pts: Vec<Pos2> = match o {
            Obj::Room(r) => {
                let h = vec2(r.wall, r.wall) * 0.5;
                let b = Rect::from_min_max(r.pos - h, r.pos + r.size + h);
                vec![b.left_top(), b.right_top(), b.right_bottom(), b.left_bottom()]
            }
            Obj::Fixture(f) => draw::fixture_outline(f),
            Obj::Label(_) => {
                let b = o.bounds();
                vec![b.left_top(), b.right_top(), b.right_bottom(), b.left_bottom()]
            }
            _ => o.outline_points(),
        };
        let mut s: Vec<Pos2> = pts.iter().map(|p| sink.tf(*p)).collect();
        s.push(s[0]);
        painter.add(egui::Shape::dashed_line(&s, Stroke::new(1.5_f32, color), 6.0, 4.0));
    }

    // ---------- canvas ----------

    fn canvas(&mut self, ui: &mut egui::Ui) {
        let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Other, true, "Floor plan drawing area"));
        if self.view.fit {
            self.fit(rect);
        }
        let painter = ui.painter_at(rect);
        self.snap_mark = None;

        // Zoom about the pointer, pan with the middle or right button.
        if let Some(hp) = resp.hover_pos() {
            let (scroll, zoom) = ui.input(|i| (i.raw_scroll_delta.y, i.zoom_delta()));
            let k = rules::ZOOMFACTOR / 60.0;
            let f = (scroll / rules::WHEEL_POINTS * k).clamp(-rules::ZOOM_CLAMP, rules::ZOOM_CLAMP).exp() * zoom;
            if (f - 1.0).abs() > 1e-4 {
                let w = self.to_world(rect, hp);
                self.view.scale = (self.view.scale * f).clamp(0.002, 5.0);
                self.view.offset = hp - rect.min - w.to_vec2() * self.view.scale;
            }
        }
        if resp.dragged_by(PointerButton::Middle) || resp.dragged_by(PointerButton::Secondary) {
            self.view.offset += resp.drag_delta();
        }

        let hover = resp.hover_pos().map(|p| self.to_world(rect, p));
        self.cursor = hover;
        let press = ui.input(|i| i.pointer.press_origin()).map(|p| self.to_world(rect, p));

        let tool = self.tool.clone();
        match tool {
            Tool::Select => self.select_input(&resp, hover, press),
            Tool::Wall { thickness, start } => {
                if resp.clicked() {
                    if let Some(h) = hover {
                        let mut p = self.snap_point(h, None);
                        if let Some(s) = start {
                            if self.snap_mark.is_none() {
                                p = self.ortho(s, p);
                            }
                            if (p - s).length() > 1.0 {
                                self.push_undo();
                                self.plan.objects.push(Obj::Wall(Wall { a: s, b: p, thickness }));
                            }
                        }
                        self.tool = Tool::Wall { thickness, start: Some(p) };
                    }
                }
                if resp.double_clicked() || resp.secondary_clicked() {
                    if start.is_none() && resp.secondary_clicked() {
                        self.tool = Tool::Select;
                    } else {
                        self.tool = Tool::Wall { thickness, start: None };
                    }
                }
            }
            Tool::Place(o) => {
                if resp.clicked() {
                    if let Some(h) = hover {
                        let placed = self.place((*o).clone(), h, None);
                        self.push_undo();
                        self.plan.objects.push(placed);
                        self.status = format!("Placed a {}. Click again to add another, Esc to stop.", o.kind_name().to_lowercase());
                    }
                }
                if resp.secondary_clicked() {
                    self.tool = Tool::Select;
                }
            }
        }

        // ---- drawing ----
        self.draw_grid(&painter, rect);
        let pal = Palette::screen();
        let mut sink = PainterSink { painter: &painter, origin: self.origin(rect), scale: self.view.scale, text: true };
        let show = self.screen_show();
        draw::draw_plan(&mut sink, &self.plan.objects, &pal, &show);
        if self.show.dimensions {
            draw::overall_dimensions(&mut sink, &self.plan, &pal, &show);
        }

        if let (Tool::Select, Some(h)) = (&self.tool, hover) {
            if self.drag.is_none() {
                if let Some(i) = self.hit(h) {
                    if Some(i) != self.selected {
                        self.highlight(&painter, rect, &self.plan.objects[i], tok::HOVER);
                    }
                }
            }
        }
        if let Some(i) = self.selected.filter(|i| *i < self.plan.objects.len()) {
            let o = self.plan.objects[i].clone();
            self.highlight(&painter, rect, &o, tok::SELECTION);
            let mut sink = PainterSink { painter: &painter, origin: self.origin(rect), scale: self.view.scale, text: true };
            draw::object_dimensions(&mut sink, &o, &pal, self.plan.units);
            let hot = hover.and_then(|h| self.grip_at(rect, h));
            for (g, p) in Self::grips(&o).iter().enumerate() {
                let sp = sink.tf(*p);
                let c = if hot == Some(g) { tok::GRIP_HOT } else { tok::GRIP };
                painter.rect_filled(Rect::from_center_size(sp, Vec2::splat(rules::GRIP_PX * 2.0)), 0.0, c);
                painter.rect_stroke(Rect::from_center_size(sp, Vec2::splat(rules::GRIP_PX * 2.0)), 0.0, Stroke::new(1.0_f32, Color32::WHITE), StrokeKind::Outside);
            }
            if hot.is_some() {
                ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
            }
        }

        // Previews for the active tool.
        let tool = self.tool.clone();
        match tool {
            Tool::Wall { thickness, start } => {
                if let Some(h) = hover {
                    let mut p = self.snap_point(h, None);
                    if let Some(s) = start {
                        if self.snap_mark.is_none() {
                            p = self.ortho(s, p);
                        }
                        let ghost = Obj::Wall(Wall { a: s, b: p, thickness });
                        let mut sink = PainterSink { painter: &painter, origin: self.origin(rect), scale: self.view.scale, text: true };
                        let mut gp = pal;
                        gp.wall = Color32::from_rgba_unmultiplied(0x8e, 0x93, 0x9b, 150);
                        draw::draw_plan(&mut sink, std::slice::from_ref(&ghost), &gp, &self.screen_show());
                        draw::object_dimensions(&mut sink, &ghost, &pal, self.plan.units);
                    }
                    let sp = self.origin(rect) + p.to_vec2() * self.view.scale;
                    painter.line_segment([sp - vec2(8.0, 0.0), sp + vec2(8.0, 0.0)], Stroke::new(1.0_f32, tok::TEXT));
                    painter.line_segment([sp - vec2(0.0, 8.0), sp + vec2(0.0, 8.0)], Stroke::new(1.0_f32, tok::TEXT));
                }
            }
            Tool::Place(o) => {
                if let Some(h) = hover {
                    let ghost = self.place((*o).clone(), h, None);
                    let mut sink = PainterSink { painter: &painter, origin: self.origin(rect), scale: self.view.scale, text: true };
                    draw::draw_plan(&mut sink, std::slice::from_ref(&ghost), &pal, &self.screen_show());
                    draw::object_dimensions(&mut sink, &ghost, &pal, self.plan.units);
                    self.highlight(&painter, rect, &ghost, tok::ACCENT);
                }
            }
            Tool::Select => {}
        }
        if let Some(m) = self.snap_mark {
            let sp = self.origin(rect) + m.to_vec2() * self.view.scale;
            painter.rect_stroke(Rect::from_center_size(sp, vec2(12.0, 12.0)), 0.0, Stroke::new(2.0_f32, tok::SNAP), StrokeKind::Middle);
        }

        // Scale bar in the corner.
        let bar_mm = [100.0, 250.0, 500.0, 1000.0, 2000.0, 5000.0, 10_000.0, 20_000.0]
            .into_iter()
            .find(|m| m * self.view.scale >= 70.0)
            .unwrap_or(50_000.0);
        let bx = rect.left_bottom() + vec2(18.0, -20.0);
        let len = bar_mm * self.view.scale;
        painter.line_segment([bx, bx + vec2(len, 0.0)], Stroke::new(2.0_f32, tok::TEXT_DIM));
        painter.line_segment([bx - vec2(0.0, 5.0), bx + vec2(0.0, 5.0)], Stroke::new(1.0_f32, tok::TEXT_DIM));
        painter.line_segment([bx + vec2(len, -5.0), bx + vec2(len, 5.0)], Stroke::new(1.0_f32, tok::TEXT_DIM));
        let label = if bar_mm >= 1000.0 { format!("{} m", bar_mm / 1000.0) } else { format!("{bar_mm} mm") };
        painter.text(bx + vec2(len / 2.0, -9.0), Align2::CENTER_BOTTOM, label, FontId::proportional(11.0), tok::TEXT_DIM);
    }

    fn grip_at(&self, rect: Rect, h: Pos2) -> Option<usize> {
        let i = self.selected?;
        let o = self.plan.objects.get(i)?;
        let tol = (rules::GRIP_PX + 2.0) / self.view.scale;
        let _ = rect;
        Self::grips(o).iter().position(|g| (*g - h).length() <= tol)
    }

    /// Show the dragged object where it is now. The undo step is taken at its first real change.
    fn drag_to(&mut self, idx: usize, moved: Obj) {
        if self.plan.objects.get(idx).is_none_or(|o| *o == moved) {
            return;
        }
        if self.drag.as_ref().is_some_and(|d| d.before.is_none()) {
            let before = (self.dirty, std::mem::take(&mut self.redo));
            self.push_undo();
            if let Some(d) = &mut self.drag {
                d.before = Some(before);
            }
        }
        self.plan.objects[idx] = moved;
    }

    /// Finish a drag. If the object ended where it began, it is as if nothing happened.
    fn end_drag(&mut self) {
        let Some(d) = self.drag.take() else { return };
        if let (Some((dirty, redo)), true) = (d.before, self.plan.objects.get(d.idx) == Some(&d.orig)) {
            self.undo.pop();
            self.redo = redo;
            self.dirty = dirty;
        }
    }

    fn select_input(&mut self, resp: &egui::Response, hover: Option<Pos2>, press: Option<Pos2>) {
        if resp.drag_started_by(PointerButton::Primary) {
            if let Some(p) = press {
                let grip = self.selected.and_then(|i| {
                    let o = self.plan.objects.get(i)?;
                    let tol = (rules::GRIP_PX + 2.0) / self.view.scale;
                    Self::grips(o).iter().position(|g| (*g - p).length() <= tol).map(|g| (i, g))
                });
                if let Some((i, g)) = grip {
                    self.drag = Some(Drag { kind: DragKind::Grip(g), idx: i, start: p, orig: self.plan.objects[i].clone(), before: None });
                } else if let Some(i) = self.hit(p) {
                    self.selected = Some(i);
                    self.drag = Some(Drag { kind: DragKind::Move, idx: i, start: p, orig: self.plan.objects[i].clone(), before: None });
                }
            }
        }
        if resp.dragged_by(PointerButton::Primary) {
            if let (Some(d), Some(h)) = (self.drag.as_ref(), hover) {
                let (kind, idx, start, orig) = (d.kind, d.idx, d.start, d.orig.clone());
                let moved = match kind {
                    DragKind::Move => {
                        let target = orig.center() + (h - start);
                        self.place(orig, target, Some(idx))
                    }
                    DragKind::Grip(g) => self.apply_grip(&orig, g, h, idx),
                };
                self.drag_to(idx, moved);
            }
        }
        if resp.drag_stopped() {
            self.end_drag();
        }
        if resp.clicked() {
            self.selected = hover.and_then(|h| self.hit(h));
            if let Some(i) = self.selected {
                self.status = format!("Selected {}. Drag to move, use the blue squares to resize, edit sizes on the right.", self.plan.objects[i].kind_name().to_lowercase());
            }
        }
    }

    // ---------- panels ----------

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button("New").on_hover_text("New plan (Ctrl+N)").clicked() {
                self.request(Pending::New);
            }
            if ui.button("Open").on_hover_text("Open a plan (Ctrl+O)").clicked() {
                self.request(Pending::Open);
            }
            if ui.button("Save").on_hover_text("Save (Ctrl+S)").clicked() {
                self.save(false);
            }
            if ui.button("Report (PDF)").on_hover_text("Make a PDF report with plan views and every property").clicked() {
                self.open_report();
            }
            if ui.button("Export SVG").on_hover_text("Save a 1:50 drawing for printing").clicked() {
                self.export_svg();
            }
            ui.separator();
            if ui.add_enabled(!self.undo.is_empty(), egui::Button::new("Undo")).on_hover_text("Ctrl+Z").clicked() {
                self.undo();
            }
            if ui.add_enabled(!self.redo.is_empty(), egui::Button::new("Redo")).on_hover_text("Ctrl+Shift+Z").clicked() {
                self.redo();
            }
            ui.separator();
            let is_sel = matches!(self.tool, Tool::Select);
            if ui.selectable_label(is_sel, "Select").on_hover_text("Select and move (V)").clicked() {
                self.tool = Tool::Select;
            }
            let is_wall = matches!(self.tool, Tool::Wall { .. });
            if ui.selectable_label(is_wall, "Draw walls").on_hover_text("Click corner to corner (W)").clicked() {
                self.tool = Tool::Wall { thickness: self.wall_thickness, start: None };
                self.selected = None;
            }
            ui.label("Wall thickness");
            let mut t = self.wall_thickness;
            if len_value(ui, self.plan.units, &mut t, 10.0, 2000.0).changed() {
                self.wall_thickness = t;
                if let Tool::Wall { thickness, .. } = &mut self.tool {
                    *thickness = t;
                }
            }
            ui.separator();
            let has = self.selected.is_some() || matches!(self.tool, Tool::Place(_));
            if ui.add_enabled(has, egui::Button::new("Turn")).on_hover_text("Turn a quarter turn (R)").clicked() {
                self.modify_selected(Obj::rotate90);
            }
            if ui.add_enabled(has, egui::Button::new("Flip")).on_hover_text("Flip the side a door opens to (F)").clicked() {
                self.modify_selected(Obj::flip);
            }
            if ui.add_enabled(has, egui::Button::new("Swap hinge")).on_hover_text("Move a door's hinge to the other side (H)").clicked() {
                self.modify_selected(Obj::flip_hinge);
            }
            if ui.add_enabled(self.selected.is_some(), egui::Button::new("Duplicate")).on_hover_text("Ctrl+D").clicked() {
                self.duplicate_selected();
            }
            if ui.add_enabled(self.selected.is_some(), egui::Button::new("Delete")).on_hover_text("Delete key").clicked() {
                self.delete_selected();
            }
            ui.separator();
            if ui.button("Fit view").on_hover_text("Show the whole plan (Z)").clicked() {
                self.view.fit = true;
            }
            if ui.selectable_label(self.chat_open, "Assistant").on_hover_text("Describe a plan in words and let an AI draw it").clicked() {
                self.chat_open = !self.chat_open;
            }
            if ui.button("Help").clicked() {
                self.show_help = !self.show_help;
            }
        });
    }

    fn gallery_panel(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.heading("Gallery");
        ui.label(egui::RichText::new("Click an item, then click on the plan. Right-click an item to edit it.").color(tok::TEXT_DIM).small());
        ui.add(egui::TextEdit::singleline(&mut self.gallery_filter).hint_text("Search the gallery"));
        ui.add_space(4.0);
        if ui.add_sized([ui.available_width(), 26.0], egui::Button::new("Build an item...")).on_hover_text("Make a new gallery item with your own shape and sizes").clicked() {
            self.gallery_edit = Some((None, new_item()));
        }
        ui.add_space(4.0);
        let filter = self.gallery_filter.to_lowercase();
        let pal = Palette::screen();
        let active_name = match &self.tool {
            Tool::Place(o) => self.gallery.items.iter().position(|it| it.obj == **o),
            _ => None,
        };
        let mut start: Option<usize> = None;
        let mut action: Option<(usize, &'static str)> = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).max_height(ui.available_height() - 92.0).show(ui, |ui| {
            ui.spacing_mut().indent = 6.0;
            for cat in self.gallery.categories() {
                let idxs: Vec<usize> = self
                    .gallery
                    .items
                    .iter()
                    .enumerate()
                    .filter(|(_, it)| it.category == cat && (filter.is_empty() || it.name.to_lowercase().contains(&filter)))
                    .map(|(i, _)| i)
                    .collect();
                if idxs.is_empty() {
                    continue;
                }
                egui::CollapsingHeader::new(egui::RichText::new(&cat).strong()).default_open(true).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                        for i in idxs {
                            let it = &self.gallery.items[i];
                            let (r, resp) = ui.allocate_exact_size(vec2(100.0, 86.0), Sense::click());
                            let name = it.name.clone();
                            resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("{name}, gallery item")));
                            let on = active_name == Some(i);
                            let bg = if on {
                                tok::TAB_ACTIVE
                            } else if resp.hovered() {
                                tok::CONTROL
                            } else {
                                tok::LIST_BG
                            };
                            let p = ui.painter_at(r);
                            p.rect_filled(r, 4.0, bg);
                            let thumb = Rect::from_min_size(r.min + vec2(4.0, 4.0), vec2(92.0, 56.0));
                            p.rect_filled(thumb, 3.0, pal.bg);
                            draw::thumbnail(&p, thumb, &it.obj, &pal);
                            if on || resp.has_focus() {
                                p.rect_stroke(r, 4.0, Stroke::new(1.5_f32, tok::ACCENT), StrokeKind::Inside);
                            }
                            p.text(
                                pos2(r.center().x, r.bottom() - 13.0),
                                Align2::CENTER_CENTER,
                                truncate(&it.name, 16),
                                FontId::proportional(11.5),
                                tok::TEXT,
                            );
                            let resp = resp.on_hover_text(format!("{}\nClick to place. Right-click to edit.", it.name));
                            if resp.clicked() {
                                start = Some(i);
                            }
                            resp.context_menu(|ui| {
                                if ui.button("Edit sizes and name").clicked() {
                                    action = Some((i, "edit"));
                                    ui.close_menu();
                                }
                                if ui.button("Duplicate").clicked() {
                                    action = Some((i, "dup"));
                                    ui.close_menu();
                                }
                                if ui.button("Export this item...").clicked() {
                                    action = Some((i, "export"));
                                    ui.close_menu();
                                }
                                if ui.button("Remove from gallery").clicked() {
                                    action = Some((i, "del"));
                                    ui.close_menu();
                                }
                            });
                        }
                    });
                });
            }
        });
        if let Some(i) = start {
            let it = self.gallery.items[i].clone();
            self.start_item(&it);
        }
        if let Some((i, what)) = action {
            match what {
                "edit" => self.gallery_edit = Some((Some(i), self.gallery.items[i].clone())),
                "export" => self.export_item(&self.gallery.items[i].clone()),
                "dup" => {
                    let mut it = self.gallery.items[i].clone();
                    it.name = format!("{} copy", it.name);
                    self.gallery.items.insert(i + 1, it);
                    self.save_gallery();
                }
                _ => {
                    let it = self.gallery.items.remove(i);
                    self.status = format!("Removed \"{}\" from the gallery.", it.name);
                    self.save_gallery();
                }
            }
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            let sel = self.selected.and_then(|i| self.plan.objects.get(i)).cloned();
            if ui.add_enabled(sel.is_some(), egui::Button::new("Add selected")).on_hover_text("Save the selected object, with its sizes, as a new gallery item").clicked() {
                if let Some(mut o) = sel {
                    let c = o.center();
                    o.translate(-c.to_vec2());
                    let name = match &o {
                        Obj::Room(r) => format!("{} {:.1} x {:.1} m", r.name, r.size.x / 1000.0, r.size.y / 1000.0),
                        Obj::Fixture(f) => f.name.clone(),
                        Obj::Door(d) => format!("Door {:.0}", d.width),
                        Obj::Window(w) => format!("Window {:.0}", w.width),
                        Obj::Wall(w) => format!("Wall {:.0}", w.thickness),
                        Obj::Label(l) => l.text.clone(),
                    };
                    let item = GalleryItem { name, category: category_for(&o).into(), obj: o };
                    self.gallery_edit = Some((None, item));
                }
            }
            if ui.button("Import").on_hover_text("Add items from a gallery file").clicked() {
                if let Some(p) = rfd::FileDialog::new().add_filter("Gallery", &["json"]).pick_file() {
                    match read_limited(&p).and_then(|t| Gallery::from_json(&t)) {
                        Ok(g) => {
                            let (added, skipped) = self.gallery.merge(g.items);
                            if self.save_gallery() {
                                self.status = format!("Imported {added} gallery items.");
                                if skipped > 0 {
                                    self.status += &format!(" {skipped} were in the gallery already.");
                                }
                            }
                        }
                        Err(e) => self.status = e,
                    }
                }
            }
            if ui.button("Export").on_hover_text("Save the gallery to share it").clicked() {
                if let Some(p) = rfd::FileDialog::new().add_filter("Gallery", &["json"]).set_file_name("gallery.json").save_file() {
                    match self.gallery.to_json().and_then(|t| write_safely(&p, t)) {
                        Ok(()) => self.status = format!("Exported the gallery to {}.", p.display()),
                        Err(e) => self.status = format!("Could not export the gallery: {e}"),
                    }
                }
            }
            if ui.button("Reset").on_hover_text("Go back to the standard gallery").clicked() {
                self.gallery = Gallery::defaults();
                if self.save_gallery() {
                    self.status = "The gallery is back to the standard items.".into();
                }
            }
        });
    }

    fn properties_panel(&mut self, ui: &mut egui::Ui) {
        let units = self.plan.units;
        ui.add_space(4.0);
        ui.heading("Properties");
        ui.add_space(2.0);
        let sel = self.selected.filter(|i| *i < self.plan.objects.len());
        if let Some(i) = sel {
            let mut o = self.plan.objects[i].clone();
            ui.label(egui::RichText::new(o.kind_name()).strong().color(tok::HOVER));
            ui.add_space(4.0);
            let changed = edit_obj(ui, &mut o, "props", self.plan.units);
            if changed {
                o.sanitize();
                if !self.prop_undo_armed {
                    self.push_undo();
                    self.prop_undo_armed = true;
                }
                self.dirty = true;
                self.plan.objects[i] = o.clone();
            }
            if let Obj::Room(r) = &o {
                ui.add_space(6.0);
                let low = crate::headroom::low_floor(r, self.plan.low_limit()).area;
                if low > 0.0 {
                    let standing = units.area((r.area_m2() * 1.0e6 - low).max(0.0));
                    ui.label(format!("Headroom of {} or more: {standing}", units.len(self.plan.low_limit())));
                }
                if ui.button("Walls and ceiling...").on_hover_text("See each wall face on and shape a sloped ceiling").clicked() {
                    self.walls_open = true;
                }
            }
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button("Turn").clicked() {
                    self.modify_selected(Obj::rotate90);
                }
                if o.is_opening() && ui.button("Flip").clicked() {
                    self.modify_selected(Obj::flip);
                }
                if matches!(o, Obj::Door(_)) && ui.button("Swap hinge").clicked() {
                    self.modify_selected(Obj::flip_hinge);
                }
                if ui.button("Duplicate").clicked() {
                    self.duplicate_selected();
                }
                if ui.button("Delete").clicked() {
                    self.delete_selected();
                }
            });
        } else if let Tool::Place(o) = &mut self.tool {
            ui.label(egui::RichText::new(format!("New {}", o.kind_name().to_lowercase())).strong().color(tok::HOVER));
            ui.label(egui::RichText::new("Set its sizes here before you click on the plan.").small().color(tok::TEXT_DIM));
            ui.add_space(4.0);
            if edit_obj(ui, o, "ghost", units) {
                o.sanitize();
            }
        } else {
            ui.label(egui::RichText::new("Nothing selected").color(tok::TEXT_DIM));
            ui.add_space(6.0);
            let rooms = self.plan.objects.iter().filter(|o| matches!(o, Obj::Room(_))).count();
            let count = |k: fn(&Obj) -> bool| self.plan.objects.iter().filter(|o| k(o)).count();
            egui::Grid::new("summary").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
                ui.label("Rooms");
                ui.label(rooms.to_string());
                ui.end_row();
                ui.label("Doors");
                ui.label(count(|o| matches!(o, Obj::Door(_))).to_string());
                ui.end_row();
                ui.label("Windows");
                ui.label(count(|o| matches!(o, Obj::Window(_))).to_string());
                ui.end_row();
                ui.label("Floor area");
                ui.label(self.plan.units.area(self.plan.total_area_m2() * 1.0e6));
                ui.end_row();
                if let Some(b) = self.plan.shell_bounds() {
                    ui.label("Overall size");
                    ui.label(format!("{:.2} x {:.2} m", b.width() / 1000.0, b.height() / 1000.0));
                    ui.end_row();
                }
            });
            ui.add_space(8.0);
            let room_list: Vec<(usize, String, f32)> = self
                .plan
                .objects
                .iter()
                .enumerate()
                .filter_map(|(i, o)| if let Obj::Room(r) = o { Some((i, r.name.clone(), r.area_m2())) } else { None })
                .collect();
            if !room_list.is_empty() {
                ui.label(egui::RichText::new("Room schedule").strong());
                egui::Grid::new("rooms").num_columns(2).striped(true).spacing([12.0, 3.0]).show(ui, |ui| {
                    for (i, name, area) in room_list {
                        if ui.link(if name.is_empty() { "(unnamed)".to_string() } else { name }).clicked() {
                            self.selected = Some(i);
                        }
                        ui.label(self.plan.units.area(area * 1.0e6));
                        ui.end_row();
                    }
                });
            }
            ui.add_space(10.0);
            ui.label(egui::RichText::new("Drawing aids").strong());
            ui.checkbox(&mut self.grid_on, "Show grid (F7)");
            ui.checkbox(&mut self.snap_on, "Snap to grid (F9)");
            ui.checkbox(&mut self.ortho_on, "Straight walls only (F8)");
            ui.checkbox(&mut self.show.dimensions, "Show overall dimensions");
            ui.horizontal(|ui| {
                ui.label("Units");
                self.units_combo(ui, "units_props");
            });
            ui.add_space(6.0);
            ui.label(egui::RichText::new("Show on the plan").strong());
            show_checks(ui, &mut self.show);
            ui.horizontal(|ui| {
                ui.label("Low means under");
                let mut limit = self.plan.low_limit();
                let mut to = self.plan.low_ceiling;
                if len_value(ui, self.plan.units, &mut limit, 500.0, 5000.0).changed() {
                    to = Some(limit);
                }
                if to.is_some() && ui.small_button("Reset").on_hover_text("Go back to the usual height").clicked() {
                    to = None;
                }
                if to != self.plan.low_ceiling {
                    if !self.prop_undo_armed {
                        self.push_undo();
                        self.prop_undo_armed = true;
                    }
                    self.plan.low_ceiling = to;
                }
            });
            ui.horizontal(|ui| {
                ui.label("Grid step");
                len_value(ui, self.plan.units, &mut self.grid, 5.0, 1000.0);
            });
        }
        if !ui.ctx().input(|i| i.pointer.any_down()) && ui.ctx().memory(|m| m.focused().is_none()) {
            self.prop_undo_armed = false;
        }
    }

    /// The wall editor for the selected room; it closes when something else is selected.
    fn walls_window(&mut self, ctx: &Context) {
        if !self.walls_open {
            return;
        }
        let Some((i, Obj::Room(mut room))) = self.selected.and_then(|i| self.plan.objects.get(i).map(|o| (i, o.clone()))) else {
            self.walls_open = false;
            return;
        };
        let mut open = true;
        let mut changed = false;
        let title = if room.name.is_empty() { "Walls and ceiling".to_string() } else { format!("Walls and ceiling: {}", room.name) };
        egui::Window::new(title).id(egui::Id::new("walls_window")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            changed = self.walls.show(ui, &self.plan, &mut room);
        });
        if changed {
            let mut o = Obj::Room(room);
            o.sanitize();
            // One undo step for a whole drag or a whole typed value.
            if !self.prop_undo_armed {
                self.push_undo();
                self.prop_undo_armed = true;
            }
            self.dirty = true;
            self.plan.objects[i] = o;
        }
        self.walls_open = open;
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            match self.cursor {
                Some(c) => ui.monospace(format!("X {:>12}  Y {:>12}", self.plan.units.len(c.x), self.plan.units.len(c.y))),
                None => ui.monospace(format!("X {:>12}  Y {:>12}", "-", "-")),
            };
            ui.separator();
            ui.toggle_value(&mut self.grid_on, "Grid");
            ui.toggle_value(&mut self.snap_on, "Snap");
            ui.toggle_value(&mut self.ortho_on, "Straight");
            ui.toggle_value(&mut self.show.dimensions, "Dimensions");
            self.units_combo(ui, "units_status");
            ui.separator();
            ui.label(egui::RichText::new(format!("Version {}", crate::VERSION)).color(tok::TEXT));
            ui.separator();
            ui.label(egui::RichText::new(&self.status).color(tok::TEXT_DIM));
        });
    }

    /// Save one gallery item to its own file, which Import reads.
    fn export_item(&mut self, item: &GalleryItem) {
        let file = format!("{}.gallery.json", file_stem(&item.name));
        let Some(p) = rfd::FileDialog::new().add_filter("Gallery", &["json"]).set_file_name(file).save_file() else {
            return;
        };
        match Gallery::single(item).to_json().and_then(|t| write_safely(&p, t)) {
            Ok(()) => self.status = format!("Exported \"{}\" to {}.", item.name, p.display()),
            Err(e) => self.status = format!("Could not export the item: {e}"),
        }
    }

    fn gallery_editor(&mut self, ctx: &Context) {
        let Some((idx, mut item)) = self.gallery_edit.take() else { return };
        let mut open = true;
        let mut done: Option<bool> = None;
        let mut another = false;
        let mut export = false;
        let cats = self.gallery.categories();
        egui::Window::new(if idx.is_some() { "Edit gallery item" } else { "Build an item" })
            .id(egui::Id::new("item_builder"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                ui.set_width(300.0);
                egui::Grid::new("gal_meta").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                    ui.label("Name");
                    ui.text_edit_singleline(&mut item.name);
                    ui.end_row();
                    ui.label("Group");
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("gal_cat").selected_text(item.category.clone()).show_ui(ui, |ui| {
                            for c in &cats {
                                ui.selectable_value(&mut item.category, c.clone(), c);
                            }
                        });
                        ui.add(egui::TextEdit::singleline(&mut item.category).desired_width(90.0).hint_text("or type a new one"));
                    });
                    ui.end_row();
                    ui.label("Kind");
                    let mut kind = item.obj.kind_name();
                    egui::ComboBox::from_id_salt("gal_kind").selected_text(kind).show_ui(ui, |ui| {
                        for k in ["Wall", "Room", "Door", "Window", "Furniture", "Label"] {
                            ui.selectable_value(&mut kind, k, k);
                        }
                    });
                    if kind != item.obj.kind_name() {
                        item.obj = template_of(kind);
                    }
                    ui.end_row();
                });
                ui.separator();
                edit_obj(ui, &mut item.obj, "gal", self.plan.units);
                });
                // A gap, not a separator: in a row a separator takes all the height there is.
                ui.add_space(12.0);
                builder::preview(ui, &item.obj, self.plan.units);
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Save to gallery").clicked() {
                        done = Some(true);
                    }
                    if ui.button("Save and add another").on_hover_text("Save this one and start the next with the same settings").clicked() {
                        done = Some(true);
                        another = true;
                    }
                    if ui.button("Export...").on_hover_text("Save just this item to a file to share").clicked() {
                        export = true;
                    }
                    if ui.button("Cancel").clicked() {
                        done = Some(false);
                    }
                });
            });
        if export {
            let mut shared = item.clone();
            shared.obj.sanitize();
            self.export_item(&shared);
        }
        match (done, open) {
            (Some(true), _) => {
                item.obj.sanitize();
                if item.name.trim().is_empty() {
                    item.name = item.obj.kind_name().into();
                }
                if item.category.trim().is_empty() {
                    item.category = category_for(&item.obj).into();
                }
                let name = item.name.clone();
                let next = another.then(|| (None, item.clone()));
                match idx {
                    Some(i) if i < self.gallery.items.len() => self.gallery.items[i] = item,
                    _ => self.gallery.items.push(item),
                }
                if self.save_gallery() {
                    self.status = format!("Saved \"{name}\" in the gallery.");
                }
                self.gallery_edit = next;
            }
            (Some(false), _) | (None, false) => {}
            (None, true) => self.gallery_edit = Some((idx, item)),
        }
    }

    fn shortcuts(&mut self, ctx: &Context) {
        let cmd = |k| KeyboardShortcut::new(Modifiers::COMMAND, k);
        let cmd_shift = |k| KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, k);
        // While typing, undo, redo and the like belong to the text box.
        let typing = ctx.wants_keyboard_input();
        let (redo, redo_y, undo, save, open, new, dup) = ctx.input_mut(|i| {
            (
                !typing && i.consume_shortcut(&cmd_shift(Key::Z)),
                !typing && i.consume_shortcut(&cmd(Key::Y)),
                !typing && i.consume_shortcut(&cmd(Key::Z)),
                i.consume_shortcut(&cmd(Key::S)),
                i.consume_shortcut(&cmd(Key::O)),
                i.consume_shortcut(&cmd(Key::N)),
                !typing && i.consume_shortcut(&cmd(Key::D)),
            )
        });
        if redo || redo_y {
            self.redo();
        } else if undo {
            self.undo();
        }
        if save {
            self.save(false);
        }
        if open {
            self.request(Pending::Open);
        }
        if new {
            self.request(Pending::New);
        }
        if dup {
            self.duplicate_selected();
        }
        if typing {
            return;
        }
        let pressed = |k| ctx.input(|i| i.key_pressed(k) && i.modifiers.is_none());
        if pressed(Key::Escape) {
            match &self.tool {
                Tool::Wall { thickness, start: Some(_) } => self.tool = Tool::Wall { thickness: *thickness, start: None },
                Tool::Select => self.selected = None,
                _ => self.tool = Tool::Select,
            }
        }
        if pressed(Key::Delete) || pressed(Key::Backspace) {
            self.delete_selected();
        }
        if pressed(Key::V) {
            self.tool = Tool::Select;
        }
        if pressed(Key::W) {
            self.tool = Tool::Wall { thickness: self.wall_thickness, start: None };
            self.selected = None;
        }
        if pressed(Key::R) {
            self.modify_selected(Obj::rotate90);
        }
        if pressed(Key::F) {
            self.modify_selected(Obj::flip);
        }
        if pressed(Key::H) {
            self.modify_selected(Obj::flip_hinge);
        }
        if pressed(Key::Z) {
            self.view.fit = true;
        }
        if pressed(Key::F7) {
            self.grid_on = !self.grid_on;
        }
        if pressed(Key::F8) {
            self.ortho_on = !self.ortho_on;
        }
        if pressed(Key::F9) {
            self.snap_on = !self.snap_on;
        }
        // Arrow keys nudge the selection by one grid step.
        let step = self.grid.max(10.0);
        for (k, d) in [(Key::ArrowLeft, vec2(-step, 0.0)), (Key::ArrowRight, vec2(step, 0.0)), (Key::ArrowUp, vec2(0.0, -step)), (Key::ArrowDown, vec2(0.0, step))] {
            if pressed(k) && self.selected.is_some() {
                self.modify_selected(|o| o.translate(d));
            }
        }
    }

    fn dialogs(&mut self, ctx: &Context) {
        if let Some(p) = self.pending {
            let mut choice: Option<bool> = None;
            egui::Window::new("Unsaved changes").collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
                ui.label("This plan has changes that are not saved.");
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Save first").clicked() {
                        self.save(false);
                        choice = Some(!self.dirty);
                    }
                    if ui.button("Discard changes").clicked() {
                        choice = Some(true);
                    }
                    if ui.button("Cancel").clicked() {
                        self.pending = None;
                    }
                });
            });
            if choice == Some(true) {
                self.pending = None;
                // The plan counts as changed until a new one has really taken its place: the
                // person may still cancel the file dialog.
                self.do_pending(p);
                if p == Pending::Quit {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        if self.show_help {
            egui::Window::new("How to use").open(&mut self.show_help).default_width(360.0).show(ctx, |ui| {
                ui.label(egui::RichText::new(format!("Floor Plan Builder version {}", crate::VERSION)).strong());
                ui.separator();
                for (k, v) in [
                    ("Gallery item", "Click it, then click on the plan to drop it in"),
                    ("Doors, windows", "Snap into the nearest wall and take its thickness"),
                    ("Draw walls (W)", "Click corner to corner; double-click or Esc ends"),
                    ("Select (V)", "Click to select, drag to move"),
                    ("Blue squares", "Drag to resize"),
                    ("Walls and ceiling", "Select a room, then use the button under Properties"),
                    ("R / F / H", "Turn / flip opening side / swap door hinge"),
                    ("Arrow keys", "Nudge the selection by one grid step"),
                    ("Delete", "Remove the selection"),
                    ("Mouse wheel", "Zoom; drag with right or middle button to pan"),
                    ("Z", "Fit the whole plan in view"),
                    ("Ctrl+Z / Ctrl+Shift+Z", "Undo / redo"),
                    ("F7 / F8 / F9", "Grid / straight walls / snap"),
                ] {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(k).strong());
                        ui.label(v);
                    });
                }
            });
        }
    }

    // ---------- units, show options, report ----------

    /// What the plan view shows, in the plan's units.
    fn screen_show(&self) -> Show {
        Show { units: self.plan.units, low_limit: self.plan.low_limit(), ..self.show }
    }

    fn units_combo(&mut self, ui: &mut egui::Ui, id: &str) {
        let mut u = self.plan.units;
        egui::ComboBox::from_id_salt(id).selected_text(u.label()).show_ui(ui, |ui| {
            for x in Units::ALL {
                ui.selectable_value(&mut u, x, x.label());
            }
        });
        if u != self.plan.units {
            self.plan.units = u;
            self.dirty = true;
            self.status = format!("Sizes are now shown in {}. You can still type any unit, e.g. 900mm or 3' 6\".", u.label().to_lowercase());
        }
    }

    fn open_report(&mut self) {
        self.report_opts.show = self.screen_show();
        if self.report_opts.title.trim().is_empty() || self.report_opts.title == "Floor plan report" {
            if let Some(n) = self.path.as_ref().and_then(|p| p.file_stem()) {
                self.report_opts.title = format!("Floor plan report: {}", n.to_string_lossy());
            }
        }
        let rooms = self.plan.objects.iter().filter(|o| matches!(o, Obj::Room(_))).count();
        self.report_opts.skip_rooms.retain(|i| *i < rooms);
        self.report_open = true;
    }

    fn save_report(&mut self) {
        let stem = self.path.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "plan".into());
        let Some(path) = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).set_file_name(format!("{stem}-report.pdf")).save_file() else {
            return;
        };
        let file_name = self.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "Untitled plan".into());
        let date = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
        let bytes = rpt::build(&self.plan, &self.report_opts, &file_name, &date);
        match write_safely(&path, bytes) {
            Ok(()) => {
                self.status = format!("Saved the report to {}.", path.display());
                self.report_open = false;
            }
            Err(e) => self.status = format!("Could not save the report: {e}"),
        }
    }

    fn report_window(&mut self, ctx: &Context) {
        if !self.report_open {
            return;
        }
        let mut open = true;
        let mut save = false;
        let mut cancel = false;
        let rooms: Vec<String> = self
            .plan
            .objects
            .iter()
            .filter_map(|o| if let Obj::Room(r) = o { Some(if r.name.is_empty() { "(unnamed)".to_string() } else { r.name.clone() }) } else { None })
            .collect();
        egui::Window::new("Report (PDF)")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(640.0)
            .show(ctx, |ui| {
                let o = &mut self.report_opts;
                ui.horizontal(|ui| {
                    ui.label("Title");
                    ui.add(egui::TextEdit::singleline(&mut o.title).desired_width(420.0));
                });
                ui.horizontal(|ui| {
                    ui.label("Paper");
                    egui::ComboBox::from_id_salt("rep_paper").selected_text(o.paper.label()).show_ui(ui, |ui| {
                        for p in rpt::Paper::ALL {
                            ui.selectable_value(&mut o.paper, p, p.label());
                        }
                    });
                    ui.checkbox(&mut o.landscape, "Landscape");
                    ui.separator();
                    ui.label("Units");
                    egui::ComboBox::from_id_salt("rep_units").selected_text(o.show.units.label()).show_ui(ui, |ui| {
                        for u in Units::ALL {
                            ui.selectable_value(&mut o.show.units, u, u.label());
                        }
                    });
                    ui.checkbox(&mut o.black_and_white, "Black and white");
                });
                ui.separator();
                ui.columns(3, |cols| {
                    cols[0].label(egui::RichText::new("Pages").strong());
                    cols[0].checkbox(&mut o.summary, "Summary of the plan");
                    cols[0].checkbox(&mut o.overall_view, "Whole plan view");
                    cols[0].checkbox(&mut o.room_views, "A zoomed view of each room");
                    cols[0].checkbox(&mut o.wall_views, "A side view of each wall");
                    cols[0].checkbox(&mut o.schedules, "Lists of every object and its properties");
                    cols[1].label(egui::RichText::new("Rooms to zoom into").strong());
                    if rooms.is_empty() {
                        cols[1].label(egui::RichText::new("No rooms in this plan").color(tok::TEXT_DIM));
                    }
                    egui::ScrollArea::vertical().id_salt("rep_rooms").max_height(170.0).show(&mut cols[1], |ui| {
                        for (i, name) in rooms.iter().enumerate() {
                            let mut on = !o.skip_rooms.contains(&i);
                            if ui.add_enabled(o.room_views || o.wall_views, egui::Checkbox::new(&mut on, name)).changed() {
                                if on {
                                    o.skip_rooms.retain(|x| *x != i);
                                } else {
                                    o.skip_rooms.push(i);
                                }
                            }
                        }
                    });
                    cols[2].label(egui::RichText::new("Show in the pictures").strong());
                    show_checks(&mut cols[2], &mut o.show);
                });
                ui.separator();
                ui.label(egui::RichText::new("Preview of the whole plan").small().color(tok::TEXT_DIM));
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 230.0), Sense::hover());
                let p = ui.painter_at(r);
                let pal = Palette::paper();
                p.rect_filled(r, 2.0, pal.bg);
                if let Some(b) = self.plan.bounds() {
                    // Dimension lines and their text reach about 64 px past the plan, below and to the right.
                    let beside = if o.show.dimensions { 66.0 } else { 10.0 };
                    let inner = Rect::from_min_max(r.min + vec2(10.0, 10.0), r.max - vec2(beside, beside));
                    let scale = (inner.width() / b.width()).min(inner.height() / b.height());
                    let origin = inner.center() - b.center().to_vec2() * scale;
                    let mut sink = PainterSink { painter: &p, origin, scale, text: true };
                    let mut pv = pal;
                    if o.black_and_white {
                        pv.door = Color32::BLACK;
                        pv.window = Color32::BLACK;
                        pv.furniture = Color32::BLACK;
                        pv.label = Color32::BLACK;
                        pv.label_dim = Color32::BLACK;
                        pv.dim = Color32::BLACK;
                        pv.wall = Color32::from_gray(150);
                        pv.low = Color32::from_gray(225);
                        pv.low_edge = Color32::BLACK;
                    }
                    draw::draw_plan(&mut sink, &self.plan.objects, &pv, &o.show);
                    draw::overall_dimensions(&mut sink, &self.plan, &pv, &o.show);
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let any = o.summary || o.overall_view || o.room_views || o.wall_views || o.schedules;
                    if ui.add_enabled(any, egui::Button::new("Save PDF...")).clicked() {
                        save = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                    let pages = usize::from(o.summary || o.overall_view)
                        + rooms.len().saturating_sub(o.skip_rooms.len()) * (usize::from(o.room_views) + 2 * usize::from(o.wall_views))
                        + usize::from(o.schedules);
                    ui.label(egui::RichText::new(format!("About {pages} page(s) or more")).small().color(tok::TEXT_DIM));
                });
            });
        if save {
            self.save_report();
        }
        if cancel || !open {
            self.report_open = false;
        }
    }

    // ---------- plan assistant ----------

    fn send_chat(&mut self) {
        let text = self.chat_input.trim().to_string();
        if text.is_empty() || self.chat_rx.is_some() {
            return;
        }
        let text: String = text.chars().take(4000).collect();
        match chat::resolve(self.chat_backend) {
            Ok(b) => {
                let prompt = chat::build_prompt(&text, &self.plan, &self.gallery, &self.chat_log);
                self.chat_log.push(Message { who: Who::Person, text });
                self.chat_rx = Some((chat::start(b, prompt), Instant::now()));
                self.chat_input.clear();
                self.status = format!("Asking {} to draw the plan...", b.label());
            }
            Err(e) => self.chat_log.push(Message { who: Who::Note, text: e }),
        }
    }

    /// Stop waiting for an answer: it was asked about a plan that is being closed.
    fn drop_request(&mut self) {
        if self.chat_rx.take().is_some() {
            self.chat_log.push(Message { who: Who::Note, text: "The plan was closed, so the assistant's answer about it will not be used.".into() });
        }
    }

    fn poll_chat(&mut self, ctx: &Context) {
        let Some((rx, _)) = &self.chat_rx else { return };
        match rx.try_recv() {
            Ok(Ok((reply, via))) => {
                self.chat_rx = None;
                self.apply_reply(reply, via);
                // Leave the message box, so that Ctrl+Z takes the drawing back.
                ctx.memory_mut(|m| m.stop_text_input());
            }
            Ok(Err(e)) => {
                self.chat_rx = None;
                self.chat_log.push(Message { who: Who::Note, text: e });
                self.status = "The assistant could not draw that.".into();
            }
            Err(TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(200)),
            Err(TryRecvError::Disconnected) => {
                self.chat_rx = None;
                self.chat_log.push(Message { who: Who::Note, text: "The assistant stopped without an answer.".into() });
            }
        }
    }

    /// Put the AI's objects into the plan as one undoable step. Doors and windows are snapped
    /// into the nearest wall so small position errors still land in a wall.
    fn apply_reply(&mut self, reply: chat::Reply, via: &str) {
        if reply.objects.is_empty() {
            let msg = if reply.message.is_empty() { "The assistant did not change the plan.".to_string() } else { reply.message };
            self.chat_log.push(Message { who: Who::Assistant, text: msg });
            return;
        }
        self.push_undo();
        let replace = reply.mode.eq_ignore_ascii_case("replace");
        if replace {
            self.plan.objects.clear();
        }
        let (openings, others): (Vec<Obj>, Vec<Obj>) = reply.objects.into_iter().partition(|o| o.is_opening());
        let n = openings.len() + others.len();
        self.plan.objects.extend(others);
        for o in openings {
            let c = o.center();
            let placed = self.place(o, c, None);
            self.plan.objects.push(placed);
        }
        self.selected = None;
        self.tool = Tool::Select;
        self.view.fit = true;
        if !reply.message.is_empty() {
            self.chat_log.push(Message { who: Who::Assistant, text: reply.message });
        }
        self.chat_log.push(Message {
            who: Who::Note,
            text: format!("{} {n} objects with {via}. Undo (Ctrl+Z) takes it back.", if replace { "Drew the plan:" } else { "Added" }),
        });
        if reply.unreadable > 0 {
            self.chat_log.push(Message { who: Who::Note, text: format!("{} more could not be read and were left out. Check the plan.", reply.unreadable) });
        }
        self.status = "The assistant updated the plan.".into();
    }

    fn chat_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Plan assistant").strong());
            ui.label(egui::RichText::new("Describe a floor plan and an AI draws it with walls, doors and windows you can edit.").small().color(tok::TEXT_DIM))
                .on_hover_text("Your message, the current plan and your gallery are sent to Anthropic. Nothing is sent until you press Send.");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Hide").clicked() {
                    self.chat_open = false;
                }
                if ui.small_button("Clear").on_hover_text("Clear the conversation").clicked() {
                    self.chat_log.truncate(1);
                }
                egui::ComboBox::from_id_salt("chat_backend").selected_text(self.chat_backend.label()).show_ui(ui, |ui| {
                    for b in Backend::ALL {
                        ui.selectable_value(&mut self.chat_backend, b, b.label());
                    }
                });
                ui.label(egui::RichText::new("AI").small().color(tok::TEXT_DIM));
            });
        });
        let input_h = 34.0;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            .max_height((ui.available_height() - input_h).max(40.0))
            .show(ui, |ui| {
                for m in &self.chat_log {
                    let (who, color) = match m.who {
                        Who::Person => ("You", tok::HOVER),
                        Who::Assistant => ("Assistant", Color32::from_rgb(0xf2, 0xe3, 0x3a)),
                        Who::Note => ("", tok::TEXT_DIM),
                    };
                    ui.horizontal_wrapped(|ui| {
                        if !who.is_empty() {
                            ui.label(egui::RichText::new(format!("{who}:")).strong().color(color));
                        }
                        let t = egui::RichText::new(&m.text);
                        ui.label(if m.who == Who::Note { t.italics().color(tok::TEXT_DIM) } else { t });
                    });
                }
                if let Some((_, started)) = &self.chat_rx {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(egui::RichText::new(format!("Drawing... {} s", started.elapsed().as_secs())).color(tok::TEXT_DIM));
                    });
                }
            });
        ui.horizontal(|ui| {
            let busy = self.chat_rx.is_some();
            let w = (ui.available_width() - 70.0).max(100.0);
            let r = ui.add_enabled(
                !busy,
                egui::TextEdit::singleline(&mut self.chat_input)
                    .desired_width(w)
                    .hint_text("e.g. A 10 x 8 m flat: living room, kitchen, two bedrooms and a bath, windows on the south side"),
            );
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if ui.add_enabled(!busy && !self.chat_input.trim().is_empty(), egui::Button::new("Send")).clicked() || enter {
                self.send_chat();
                r.request_focus();
            }
        });
    }

    fn screenshot(&mut self, ctx: &Context) {
        let Some(path) = self.shot.clone() else { return };
        self.frame += 1;
        ctx.request_repaint();
        if self.frame >= 120 && !self.shot_requested {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            self.shot_requested = true;
        }
        let images: Vec<std::sync::Arc<egui::ColorImage>> = ctx.input(|i| {
            i.raw
                .events
                .iter()
                .filter_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None })
                .collect()
        });
        if let Some(img) = images.first() {
            let [w, h] = img.size;
            let bytes: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
            if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Err(e) = image::save_buffer(&path, &bytes, w as u32, h as u32, image::ColorType::Rgba8) {
                eprintln!("could not save screenshot: {e}");
            }
            self.allow_close = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if self.frame > 900 {
            eprintln!("screenshot never arrived");
            self.allow_close = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

/// The item the builder starts with.
fn new_item() -> GalleryItem {
    let obj = Obj::Fixture(crate::model::Fixture { pos: Pos2::ZERO, size: vec2(1000.0, 600.0), angle: 0.0, shape: Shape::Rect, name: "Item".into(), height: None, raise: None, radius: None });
    GalleryItem { name: "New item".into(), category: "Furniture".into(), obj }
}

/// A file name made from an item's name: letters, digits, spaces, hyphens and underscores only.
fn file_stem(name: &str) -> String {
    let clean: String = name.chars().filter(|c| c.is_alphanumeric() || " -_".contains(*c)).take(60).collect();
    let clean = clean.trim();
    if clean.is_empty() {
        "item".into()
    } else {
        clean.into()
    }
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(n - 1).collect();
        t.push('…');
        t
    }
}

fn template_of(kind: &str) -> Obj {
    Gallery::defaults()
        .items
        .into_iter()
        .find(|it| it.obj.kind_name() == kind)
        .map(|it| it.obj)
        .unwrap_or(Obj::Room(Room { pos: Pos2::ZERO, size: vec2(3000.0, 3000.0), wall: 200.0, name: "Room".into(), show_area: true, height: None, ceilings: Vec::new() }))
}

/// A length field shown and typed in the plan's units; the value stays in millimetres.
pub(crate) fn len_value(ui: &mut egui::Ui, u: Units, v: &mut f32, min: f32, max: f32) -> egui::Response {
    ui.add(
        egui::DragValue::new(v)
            .speed(u.drag_speed())
            .range(min..=max)
            .custom_formatter(move |n, _| u.len(n as f32))
            .custom_parser(move |t| u.parse(t)),
    )
    .on_hover_text("Type a size in any unit, e.g. 900mm, 2.4m, 8' 6\" or 34\"")
}

fn mm(ui: &mut egui::Ui, u: Units, label: &str, v: &mut f32, min: f32, max: f32) -> bool {
    ui.label(label);
    let r = len_value(ui, u, v, min, max);
    ui.end_row();
    r.changed()
}

/// A height that may not have been entered yet: shows the usual value until it is.
fn height_row(ui: &mut egui::Ui, u: Units, label: &str, v: &mut Option<f32>, typical: f32) -> bool {
    ui.label(label);
    let mut changed = false;
    ui.horizontal(|ui| {
        let mut h = v.unwrap_or(typical);
        if len_value(ui, u, &mut h, 0.0, 30_000.0).changed() {
            *v = Some(h);
            changed = true;
        }
        if v.is_none() {
            ui.label(egui::RichText::new("typical").small().color(tok::TEXT_DIM));
        } else if ui.small_button("Reset").on_hover_text("Go back to the typical value").clicked() {
            *v = None;
            changed = true;
        }
    });
    ui.end_row();
    changed
}

/// The show/hide switches shared by the plan and the report.
fn show_checks(ui: &mut egui::Ui, s: &mut Show) {
    ui.checkbox(&mut s.dimensions, "Dimensions");
    ui.checkbox(&mut s.room_names, "Room names");
    ui.checkbox(&mut s.areas, "Room areas");
    ui.checkbox(&mut s.doors, "Doors");
    ui.add_enabled(s.doors, egui::Checkbox::new(&mut s.door_swings, "Door swings"));
    ui.checkbox(&mut s.windows, "Windows");
    ui.checkbox(&mut s.furniture, "Furniture");
    ui.add_enabled(s.furniture, egui::Checkbox::new(&mut s.furniture_names, "Furniture names"));
    ui.checkbox(&mut s.notes, "Notes");
    ui.checkbox(&mut s.low_ceilings, "Low ceilings").on_hover_text("Shade the floor where the ceiling is too low to stand");
}

fn deg(ui: &mut egui::Ui, label: &str, v: &mut f32, min: f32, max: f32) -> bool {
    ui.label(label);
    let r = ui.add(egui::DragValue::new(v).speed(1.0).range(min..=max).suffix("°"));
    ui.end_row();
    r.changed()
}

/// The size parameters of an object, as an editable form. Returns true when something changed.
fn edit_obj(ui: &mut egui::Ui, o: &mut Obj, id: &str, u: Units) -> bool {
    let mut c = false;
    egui::Grid::new(format!("edit_{id}")).num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| match o {
        Obj::Room(r) => {
            ui.label("Name");
            c |= ui.text_edit_singleline(&mut r.name).changed();
            ui.end_row();
            c |= mm(ui, u, "Width", &mut r.size.x, 300.0, 200_000.0);
            c |= mm(ui, u, "Depth", &mut r.size.y, 300.0, 200_000.0);
            c |= mm(ui, u, "Wall thickness", &mut r.wall, 10.0, 2000.0);
            let old = r.ceiling();
            if height_row(ui, u, "Ceiling height", &mut r.height, crate::model::CEILING) {
                r.follow_ceiling(old);
                c = true;
            }
            c |= mm(ui, u, "Left (X)", &mut r.pos.x, -1e7, 1e7);
            c |= mm(ui, u, "Top (Y)", &mut r.pos.y, -1e7, 1e7);
            ui.label("Show area");
            c |= ui.checkbox(&mut r.show_area, "").changed();
            ui.end_row();
            ui.label("Floor area");
            ui.label(u.area(r.area_m2() * 1.0e6));
            ui.end_row();
        }
        Obj::Door(d) => {
            ui.label("Style");
            egui::ComboBox::from_id_salt(format!("dstyle_{id}")).selected_text(d.style.label()).show_ui(ui, |ui| {
                for s in DoorStyle::ALL {
                    c |= ui.selectable_value(&mut d.style, s, s.label()).changed();
                }
            });
            ui.end_row();
            c |= mm(ui, u, "Width", &mut d.width, 200.0, 10_000.0);
            c |= height_row(ui, u, "Height", &mut d.height, crate::model::DOOR_HEAD);
            c |= mm(ui, u, "Wall thickness", &mut d.wall, 10.0, 2000.0);
            if matches!(d.style, DoorStyle::Single | DoorStyle::Double) {
                c |= deg(ui, "Swing angle", &mut d.sweep, 10.0, 180.0);
            }
            if d.style == DoorStyle::Single {
                ui.label("Hinge");
                ui.horizontal(|ui| {
                    c |= ui.radio_value(&mut d.hinge_right, false, "Left").changed();
                    c |= ui.radio_value(&mut d.hinge_right, true, "Right").changed();
                });
                ui.end_row();
            }
            ui.label("Opens");
            ui.horizontal(|ui| {
                c |= ui.radio_value(&mut d.swing_out, false, "Inward").changed();
                c |= ui.radio_value(&mut d.swing_out, true, "Outward").changed();
            });
            ui.end_row();
            c |= deg(ui, "Direction", &mut d.angle, 0.0, 359.0);
        }
        Obj::Window(w) => {
            c |= mm(ui, u, "Width", &mut w.width, 200.0, 20_000.0);
            c |= height_row(ui, u, "Height", &mut w.height, crate::model::WINDOW_TALL);
            c |= height_row(ui, u, "Sill height", &mut w.sill, crate::model::WINDOW_SILL);
            c |= mm(ui, u, "Wall thickness", &mut w.wall, 10.0, 2000.0);
            ui.label("Panes");
            c |= ui.add(egui::DragValue::new(&mut w.panes).range(1..=8)).changed();
            ui.end_row();
            ui.label("Double glazing");
            c |= ui.checkbox(&mut w.double_glazed, "").changed();
            ui.end_row();
            c |= deg(ui, "Direction", &mut w.angle, 0.0, 359.0);
        }
        Obj::Wall(w) => {
            let mut len = (w.b - w.a).length();
            c |= mm(ui, u, "Thickness", &mut w.thickness, 10.0, 2000.0);
            if mm(ui, u, "Length", &mut len, 10.0, 200_000.0) {
                let d = (w.b - w.a).normalized();
                let d = if d.is_finite() { d } else { vec2(1.0, 0.0) };
                w.b = w.a + d * len;
                c = true;
            }
            c |= mm(ui, u, "Start X", &mut w.a.x, -1e7, 1e7);
            c |= mm(ui, u, "Start Y", &mut w.a.y, -1e7, 1e7);
            c |= mm(ui, u, "End X", &mut w.b.x, -1e7, 1e7);
            c |= mm(ui, u, "End Y", &mut w.b.y, -1e7, 1e7);
        }
        Obj::Fixture(f) => {
            // The builder has the gallery's own name field above this one.
            ui.label(if id == "gal" { "Name on plan" } else { "Name" });
            c |= ui.text_edit_singleline(&mut f.name).changed();
            ui.end_row();
            ui.label("Shape");
            let circle = f.is_circle();
            egui::ComboBox::from_id_salt(format!("shape_{id}")).selected_text(f.shape_label()).show_ui(ui, |ui| {
                for s in Shape::ALL {
                    if ui.selectable_label(f.shape == s && !circle, s.label()).clicked() {
                        f.shape = s;
                        // An oval with equal sides would still be a circle.
                        if circle && s == Shape::Ellipse {
                            f.size.y = f.size.x * 0.6;
                        }
                        c = true;
                    }
                }
                if ui.selectable_label(circle, "Circle").clicked() {
                    f.shape = Shape::Ellipse;
                    f.size = Vec2::splat(f.size.x.min(f.size.y));
                    c = true;
                }
            });
            ui.end_row();
            if f.is_circle() {
                if mm(ui, u, "Diameter", &mut f.size.x, 50.0, 50_000.0) {
                    f.size.y = f.size.x;
                    c = true;
                }
            } else {
                c |= mm(ui, u, "Width", &mut f.size.x, 50.0, 50_000.0);
                c |= mm(ui, u, "Depth", &mut f.size.y, 50.0, 50_000.0);
            }
            if f.shape == Shape::Rounded {
                let usual = f.usual_radius();
                c |= height_row(ui, u, "Corner radius", &mut f.radius, usual);
            }
            let (tall, raise) = crate::model::typical_heights(&f.name);
            c |= height_row(ui, u, "Height", &mut f.height, tall);
            c |= height_row(ui, u, "Off the floor", &mut f.raise, raise);
            c |= deg(ui, "Direction", &mut f.angle, 0.0, 359.0);
        }
        Obj::Label(l) => {
            ui.label("Text");
            c |= ui.text_edit_singleline(&mut l.text).changed();
            ui.end_row();
            c |= mm(ui, u, "Text height", &mut l.size, 50.0, 5000.0);
        }
    });
    c
}

impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        if self.shot.is_none() && ctx.input(|i| i.viewport().close_requested()) && self.dirty && !self.allow_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.pending = Some(Pending::Quit);
        }
        let title = format!(
            "Floor Plan Builder {} - {}{}",
            crate::VERSION,
            self.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "Untitled".into()),
            if self.dirty { " *" } else { "" }
        );
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
        if self.found.is_empty() {
            self.shortcuts(ctx);
        }

        egui::TopBottomPanel::top("toolbar")
            .frame(egui::Frame::default().fill(tok::CHROME).inner_margin(egui::Margin::symmetric(8, 6)))
            .show(ctx, |ui| self.toolbar(ui));
        egui::TopBottomPanel::bottom("status")
            .frame(egui::Frame::default().fill(tok::CHROME_DARK).inner_margin(egui::Margin::symmetric(8, 4)))
            .show(ctx, |ui| self.status_bar(ui));
        egui::SidePanel::left("gallery")
            .default_width(244.0)
            .min_width(140.0)
            .frame(egui::Frame::default().fill(tok::PANEL).inner_margin(egui::Margin::symmetric(8, 4)))
            .show(ctx, |ui| self.gallery_panel(ui));
        egui::SidePanel::right("properties")
            .default_width(270.0)
            .min_width(200.0)
            .frame(egui::Frame::default().fill(tok::PANEL).inner_margin(egui::Margin::symmetric(10, 4)))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| self.properties_panel(ui));
            });
        if self.chat_open {
            egui::TopBottomPanel::bottom("chat")
                .resizable(true)
                .default_height(190.0)
                .min_height(120.0)
                .frame(egui::Frame::default().fill(tok::CHROME_DARK).inner_margin(egui::Margin::symmetric(10, 6)))
                .show(ctx, |ui| self.chat_panel(ui));
        }
        self.poll_chat(ctx);
        egui::CentralPanel::default().frame(egui::Frame::default().fill(Palette::screen().bg)).show(ctx, |ui| self.canvas(ui));

        self.gallery_editor(ctx);
        self.dialogs(ctx);
        self.report_window(ctx);
        self.walls_window(ctx);
        self.recovery_window(ctx);
        self.keep_copy(ctx);
        self.screenshot(ctx);
    }

    /// The window closes in the normal way; after a crash this does not run and the copy stays.
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if !self.dirty || self.allow_close {
            if let Some(s) = self.session.take() {
                s.finish();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::tests::folder;

    fn app() -> App {
        App::start(None, None, None)
    }

    fn reply(mode: &str) -> chat::Reply {
        chat::Reply { message: String::new(), mode: mode.into(), objects: Plan::sample().objects[..1].to_vec(), unreadable: 0 }
    }

    /// One frame with some keys pressed, with or without a text box holding the focus.
    fn keys(app: &mut App, typing: bool, key: Key) {
        let ctx = Context::default();
        let mut text = String::new();
        let press = egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND };
        for events in [vec![], vec![], vec![press]] {
            let input = egui::RawInput { events, modifiers: Modifiers::COMMAND, ..Default::default() };
            let _ = ctx.run(input, |ctx| {
                app.shortcuts(ctx);
                egui::CentralPanel::default().show(ctx, |ui| {
                    let r = ui.text_edit_singleline(&mut text);
                    if typing {
                        r.request_focus();
                    }
                });
            });
        }
    }

    #[test]
    fn a_damaged_gallery_is_kept_when_the_next_one_is_saved() {
        let dir = folder("gallery");
        let path = dir.join("gallery.json");
        std::fs::write(&path, "{ my items, cut sho").expect("writes");
        let mut app = App::start(Some(path.clone()), None, None);
        assert!(app.status.contains("could not be read"), "{}", app.status);
        assert!(app.save_gallery());
        assert!(Gallery::from_json(&read_limited(&path).expect("reads")).is_ok());
        let kept: Vec<String> = std::fs::read_dir(&dir)
            .expect("lists")
            .map(|e| e.expect("entry").path())
            .filter(|p| *p != path)
            .map(|p| std::fs::read_to_string(p).expect("reads"))
            .collect();
        assert_eq!(kept, ["{ my items, cut sho"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_plan_stays_unsaved_until_another_takes_its_place() {
        let dir = folder("open");
        let mut app = app();
        app.push_undo();
        app.open_path(dir.join("missing.fplan"));
        assert!(app.dirty, "nothing was opened, so the changes are still unsaved");
        app.do_pending(Pending::New);
        assert!(!app.dirty && app.plan.objects.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_crash_gives_the_plan_back_and_a_changed_file_is_not_overwritten() {
        let dir = folder("recover");
        let (copies, file) = (dir.join("recovery"), dir.join("home.fplan"));
        std::fs::write(&file, Plan::sample().to_json().expect("json")).expect("writes");
        let crash = || {
            let mut a = app();
            a.start_recovery(&copies);
            a.open_path(file.clone());
            a.selected = Some(0);
            a.delete_selected();
            let origin = Origin { path: a.path.clone(), stamp: a.stamp };
            let s = a.session.as_mut().expect("a session");
            let now = Instant::now();
            s.keep(&a.plan, &origin, true, now);
            s.keep(&a.plan, &origin, true, now + recovery::EVERY);
            a.plan.clone()
        };
        let next_start = || {
            let mut b = app();
            b.start_recovery(&copies);
            let f = b.found.remove(0);
            b.recover(f);
            b
        };

        let lost = crash();
        let mut b = next_start();
        assert_eq!((&b.plan, b.dirty, b.path.as_ref()), (&lost, true, Some(&file)));
        // Closed normally after choosing to discard: nothing is left.
        b.allow_close = true;
        eframe::App::on_exit(&mut b, None);
        assert!(recovery::left_behind(&copies).is_empty());

        crash();
        std::fs::write(&file, "someone else's newer version").expect("writes");
        let b = next_start();
        assert_eq!((&b.plan, b.dirty, b.path.as_ref()), (&lost, true, None));
        assert!(b.status.contains("changed"), "{}", b.status);
        drop(b);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_answer_about_a_closed_plan_is_not_used() {
        let mut app = app();
        let (tx, rx) = std::sync::mpsc::channel();
        app.chat_rx = Some((rx, Instant::now()));
        app.new_plan();
        assert!(tx.send(Ok((reply("replace"), "test"))).is_err(), "nobody is listening any more");
        app.poll_chat(&Context::default());
        assert!(app.plan.objects.is_empty());
    }

    #[test]
    fn an_answer_about_the_open_plan_is_used_and_can_be_undone() {
        let mut app = app();
        let (tx, rx) = std::sync::mpsc::channel();
        app.chat_rx = Some((rx, Instant::now()));
        tx.send(Ok((reply("replace"), "test"))).expect("sends");
        app.poll_chat(&Context::default());
        assert_eq!(app.plan.objects.len(), 1);
        app.undo();
        assert_eq!(app.plan, Plan::sample());
    }

    #[test]
    fn a_drag_that_ends_where_it_began_changes_nothing() {
        let mut app = app();
        app.redo.push(Plan::default());
        let orig = app.plan.objects[0].clone();
        let start = |app: &mut App| app.drag = Some(Drag { kind: DragKind::Move, idx: 0, start: Pos2::ZERO, orig: orig.clone(), before: None });
        let mut moved = orig.clone();
        moved.translate(vec2(100.0, 0.0));

        start(&mut app);
        app.drag_to(0, orig.clone());
        app.end_drag();
        assert_eq!((app.dirty, app.undo.len(), app.redo.len()), (false, 0, 1));

        start(&mut app);
        app.drag_to(0, moved.clone());
        app.drag_to(0, orig.clone());
        app.end_drag();
        assert_eq!((app.dirty, app.undo.len(), app.redo.len()), (false, 0, 1));

        start(&mut app);
        app.drag_to(0, moved.clone());
        app.end_drag();
        assert_eq!((app.dirty, app.undo.len(), app.redo.len()), (true, 1, 0));
        app.undo();
        assert_eq!(app.plan.objects[0], orig);
    }

    #[test]
    fn undo_and_duplicate_leave_the_plan_alone_while_typing() {
        let mut app = app();
        app.push_undo();
        app.selected = Some(0);
        let count = app.plan.objects.len();
        keys(&mut app, true, Key::Z);
        keys(&mut app, true, Key::D);
        assert_eq!((app.undo.len(), app.plan.objects.len()), (1, count));
        keys(&mut app, false, Key::D);
        assert_eq!(app.plan.objects.len(), count + 1);
        keys(&mut app, false, Key::Z);
        assert_eq!(app.plan.objects.len(), count);
    }
}
