//! Drawing the plan. One set of drawing rules feeds the screen, gallery thumbnails and SVG export
//! through the `Sink` trait, so all three always look alike.

use crate::headroom::low_floor;
use crate::model::{dir, rot, wall_normal, Door, DoorStyle, Fixture, Obj, Plan, Room, Shape, Window};
use egui::{vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Shape as EShape, Stroke, Vec2};
use crate::units::Units;
use std::fmt::Write as _;

/// What to show in a drawing (screen, report pictures, SVG) and the units for its text.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Show {
    pub units: Units,
    pub dimensions: bool,
    pub room_names: bool,
    pub areas: bool,
    pub doors: bool,
    pub door_swings: bool,
    pub windows: bool,
    pub furniture: bool,
    pub furniture_names: bool,
    pub notes: bool,
    /// Shade the floor where the ceiling is lower than `low_limit` (mm).
    pub low_ceilings: bool,
    pub low_limit: f32,
}

impl Default for Show {
    fn default() -> Self {
        Show {
            units: Units::Mm,
            dimensions: true,
            room_names: true,
            areas: true,
            doors: true,
            door_swings: true,
            windows: true,
            furniture: true,
            furniture_names: true,
            notes: true,
            low_ceilings: true,
            low_limit: crate::model::LOW_CEILING,
        }
    }
}

/// Colours for one output. `screen()` follows the original's dark drafting theme.
#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub wall: Color32,
    pub wall_edge: Color32,
    pub door: Color32,
    pub window: Color32,
    pub furniture: Color32,
    pub label: Color32,
    pub label_dim: Color32,
    pub dim: Color32,
    /// Floor under a low ceiling, and the line where it stops being low.
    pub low: Color32,
    pub low_edge: Color32,
}

impl Palette {
    pub fn screen() -> Palette {
        Palette {
            bg: Color32::from_rgb(0x22, 0x28, 0x2f),
            wall: Color32::from_rgb(0x8e, 0x93, 0x9b),
            wall_edge: Color32::from_rgb(0xd7, 0xdb, 0xe0),
            door: Color32::from_rgb(0x2f, 0xd0, 0x62),
            window: Color32::from_rgb(0x4f, 0x7d, 0xff),
            furniture: Color32::from_rgb(0x9a, 0xa1, 0xab),
            label: Color32::from_rgb(0xf2, 0xe3, 0x3a),
            label_dim: Color32::from_rgb(0xe6, 0xd6, 0x6a),
            dim: Color32::from_rgb(0x26, 0xc6, 0xe8),
            low: Color32::from_rgb(0x43, 0x35, 0x30),
            low_edge: Color32::from_rgb(0xd8, 0x8a, 0x4a),
        }
    }
    pub fn paper() -> Palette {
        Palette {
            bg: Color32::WHITE,
            wall: Color32::from_rgb(0x55, 0x58, 0x5e),
            wall_edge: Color32::BLACK,
            door: Color32::from_rgb(0x1b, 0x7a, 0x3a),
            window: Color32::from_rgb(0x1f, 0x4f, 0xc8),
            furniture: Color32::from_rgb(0x70, 0x74, 0x7a),
            label: Color32::from_rgb(0x20, 0x20, 0x20),
            label_dim: Color32::from_rgb(0x50, 0x50, 0x50),
            dim: Color32::from_rgb(0x00, 0x6f, 0x8a),
            low: Color32::from_rgb(0xfa, 0xe6, 0xd3),
            low_edge: Color32::from_rgb(0xb4, 0x53, 0x09),
        }
    }
}

/// Where drawing goes. Coordinates are world millimetres; widths are screen pixels.
pub trait Sink {
    fn fill(&mut self, pts: &[Pos2], color: Color32);
    /// Shade an area made of several pieces as one, so that no seams show between them.
    fn shade(&mut self, pieces: &[Vec<Pos2>], color: Color32) {
        for p in pieces {
            self.fill(p, color);
        }
    }
    fn line(&mut self, pts: &[Pos2], width_px: f32, color: Color32, closed: bool);
    /// Width and height, in world units, that `text` takes up with the same arguments.
    fn text_size(&self, size: f32, _min_px: f32, text: &str) -> Vec2 {
        vec2(text.chars().count() as f32 * size * 0.62, size)
    }
    /// Text centred at `pos`. `size` is world height; `min_px` keeps it readable when zoomed out.
    fn text(&mut self, pos: Pos2, size: f32, min_px: f32, color: Color32, text: &str);
    /// Text for a vertical dimension line. Outputs that can turn text override this.
    fn side_text(&mut self, pos: Pos2, size: f32, min_px: f32, color: Color32, text: &str) {
        self.text(pos, size, min_px, color, text);
    }
    /// World units per screen pixel.
    fn px(&self) -> f32;
    fn wants_text(&self) -> bool {
        true
    }
}

/// Draws into an egui painter with a world-to-screen transform.
pub struct PainterSink<'a> {
    pub painter: &'a Painter,
    pub origin: Pos2,
    pub scale: f32,
    pub text: bool,
}

impl PainterSink<'_> {
    pub fn tf(&self, p: Pos2) -> Pos2 {
        self.origin + p.to_vec2() * self.scale
    }
    fn font(&self, size: f32, min_px: f32) -> FontId {
        FontId::proportional((size * self.scale).max(min_px).min(48.0))
    }
}

impl Sink for PainterSink<'_> {
    fn fill(&mut self, pts: &[Pos2], color: Color32) {
        let pts: Vec<Pos2> = pts.iter().map(|p| self.tf(*p)).collect();
        self.painter.add(EShape::convex_polygon(pts, color, Stroke::NONE));
    }
    fn shade(&mut self, pieces: &[Vec<Pos2>], color: Color32) {
        let mut mesh = egui::Mesh::default();
        for piece in pieces {
            let first = mesh.vertices.len() as u32;
            for p in piece {
                mesh.colored_vertex(self.tf(*p), color);
            }
            for i in 2..piece.len() as u32 {
                mesh.add_triangle(first, first + i - 1, first + i);
            }
        }
        self.painter.add(mesh);
    }
    fn line(&mut self, pts: &[Pos2], width_px: f32, color: Color32, closed: bool) {
        let mut pts: Vec<Pos2> = pts.iter().map(|p| self.tf(*p)).collect();
        if closed && pts.len() > 2 {
            pts.push(pts[0]);
        }
        self.painter.add(EShape::line(pts, Stroke::new(width_px, color)));
    }
    fn text(&mut self, pos: Pos2, size: f32, min_px: f32, color: Color32, text: &str) {
        if !self.text {
            return;
        }
        self.painter.text(self.tf(pos), Align2::CENTER_CENTER, text, self.font(size, min_px), color);
    }
    fn side_text(&mut self, pos: Pos2, size: f32, min_px: f32, color: Color32, text: &str) {
        if !self.text {
            return;
        }
        let galley = self.painter.layout_no_wrap(text.into(), self.font(size, min_px), color);
        let half = galley.size() / 2.0;
        // Turned to read upwards about its first corner, which ends up at the bottom left.
        let corner = self.tf(pos) + vec2(-half.y, half.x);
        self.painter.add(egui::epaint::TextShape::new(corner, galley, color).with_angle(-std::f32::consts::FRAC_PI_2));
    }
    fn text_size(&self, size: f32, min_px: f32, text: &str) -> Vec2 {
        let font = self.font(size, min_px);
        let height = font.size;
        let galley = self.painter.layout_no_wrap(text.into(), font, Color32::WHITE);
        vec2(galley.size().x, height) / self.scale.max(1e-6)
    }
    fn px(&self) -> f32 {
        1.0 / self.scale.max(1e-6)
    }
    fn wants_text(&self) -> bool {
        self.text
    }
}

/// Collects SVG elements in world millimetres.
pub struct SvgSink {
    pub body: String,
    /// Millimetres per "pixel" of stroke width.
    pub mm_per_px: f32,
}

fn hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

fn xml_escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&apos;"),
            c if (c as u32) < 0x20 && c != '\t' => {}
            c => o.push(c),
        }
    }
    o
}

fn pts_attr(pts: &[Pos2]) -> String {
    let mut s = String::new();
    for p in pts {
        let _ = write!(s, "{:.1},{:.1} ", p.x, p.y);
    }
    s
}

impl Sink for SvgSink {
    fn fill(&mut self, pts: &[Pos2], color: Color32) {
        let _ = writeln!(self.body, r#"<polygon points="{}" fill="{}"/>"#, pts_attr(pts), hex(color));
    }
    fn shade(&mut self, pieces: &[Vec<Pos2>], color: Color32) {
        let path: String = pieces.iter().map(|p| format!("M{}Z ", pts_attr(p))).collect();
        let _ = writeln!(self.body, r#"<path d="{path}" fill="{}"/>"#, hex(color));
    }
    fn line(&mut self, pts: &[Pos2], width_px: f32, color: Color32, closed: bool) {
        let tag = if closed { "polygon" } else { "polyline" };
        let _ = writeln!(
            self.body,
            r#"<{tag} points="{}" fill="none" stroke="{}" stroke-width="{:.1}" stroke-linejoin="round"/>"#,
            pts_attr(pts),
            hex(color),
            width_px * self.mm_per_px
        );
    }
    fn text(&mut self, pos: Pos2, size: f32, _min_px: f32, color: Color32, text: &str) {
        let _ = writeln!(
            self.body,
            r#"<text x="{:.1}" y="{:.1}" font-size="{:.0}" font-family="sans-serif" text-anchor="middle" dominant-baseline="middle" fill="{}">{}</text>"#,
            pos.x,
            pos.y,
            size,
            hex(color),
            xml_escape(text)
        );
    }
    fn side_text(&mut self, pos: Pos2, size: f32, _min_px: f32, color: Color32, text: &str) {
        let _ = writeln!(
            self.body,
            r#"<text transform="translate({:.1} {:.1}) rotate(-90)" font-size="{:.0}" font-family="sans-serif" text-anchor="middle" dominant-baseline="middle" fill="{}">{}</text>"#,
            pos.x,
            pos.y,
            size,
            hex(color),
            xml_escape(text)
        );
    }
    fn px(&self) -> f32 {
        self.mm_per_px
    }
}

fn quad(a: Pos2, b: Pos2, half: f32) -> [Pos2; 4] {
    let n = wall_normal(a, b) * half;
    [a + n, b + n, b - n, a - n]
}

/// A wall band from a to b, extended by half its thickness at each end so corners close.
fn wall_band(s: &mut dyn Sink, a: Pos2, b: Pos2, t: f32, pal: &Palette) {
    let d = (b - a).normalized();
    if !d.is_finite() {
        return;
    }
    let ext = d * (t / 2.0);
    s.fill(&quad(a - ext, b + ext, t / 2.0), pal.wall);
}

fn arc(center: Pos2, r: f32, a0: f32, a1: f32) -> Vec<Pos2> {
    let n = (((a1 - a0).abs() / 5.0).ceil() as usize).clamp(2, 72);
    (0..=n).map(|i| center + dir(a0 + (a1 - a0) * i as f32 / n as f32) * r).collect()
}

fn local(pos: Pos2, angle: f32, x: f32, y: f32) -> Pos2 {
    pos + rot(vec2(x, y), angle)
}

/// Clears the wall where an opening sits and draws the jamb lines.
fn opening_gap(s: &mut dyn Sink, pos: Pos2, angle: f32, w: f32, t: f32, pal: &Palette) {
    let px = s.px();
    let hw = w / 2.0;
    let ht = t / 2.0 + px * 1.5;
    let pts = [local(pos, angle, -hw, -ht), local(pos, angle, hw, -ht), local(pos, angle, hw, ht), local(pos, angle, -hw, ht)];
    s.fill(&pts, pal.bg);
    let jt = t / 2.0;
    s.line(&[local(pos, angle, -hw, -jt), local(pos, angle, -hw, jt)], 1.2, pal.wall_edge, false);
    s.line(&[local(pos, angle, hw, -jt), local(pos, angle, hw, jt)], 1.2, pal.wall_edge, false);
}

pub fn draw_door(s: &mut dyn Sink, d: &Door, pal: &Palette, show: &Show) {
    opening_gap(s, d.pos, d.angle, d.width, d.wall, pal);
    if !show.doors {
        return;
    }
    if !show.door_swings && matches!(d.style, DoorStyle::Single | DoorStyle::Double) {
        // Closed leaf only.
        let hw = d.width / 2.0;
        s.line(&[local(d.pos, d.angle, -hw, 0.0), local(d.pos, d.angle, hw, 0.0)], 2.2, pal.door, false);
        return;
    }
    let side = d.side();
    let hw = d.width / 2.0;
    let face = side * d.wall / 2.0;
    // One leaf hinged at local x = hx, swinging `sweep` degrees towards `side`.
    let leaf = |s: &mut dyn Sink, hx: f32, len: f32| {
        let hinge = local(d.pos, d.angle, hx, face);
        let closed = if hx < 0.0 { 0.0 } else { 180.0 };
        let turn = if hx < 0.0 { side } else { -side };
        let open = closed + turn * d.sweep;
        let a0 = d.angle + closed;
        let a1 = d.angle + open;
        s.line(&[hinge, hinge + dir(a1) * len], 2.2, pal.door, false);
        s.line(&arc(hinge, len, a0, a1), 1.0, pal.door, false);
    };
    match d.style {
        DoorStyle::Single => leaf(s, if d.hinge_right { hw } else { -hw }, d.width),
        DoorStyle::Double => {
            leaf(s, -hw, hw);
            leaf(s, hw, hw);
        }
        DoorStyle::Sliding => {
            let q = d.wall / 4.0;
            let o = d.width * 0.05;
            let p1 = [local(d.pos, d.angle, -hw, -q), local(d.pos, d.angle, o, -q), local(d.pos, d.angle, o, 0.0), local(d.pos, d.angle, -hw, 0.0)];
            let p2 = [local(d.pos, d.angle, -o, 0.0), local(d.pos, d.angle, hw, 0.0), local(d.pos, d.angle, hw, q), local(d.pos, d.angle, -o, q)];
            s.line(&p1, 1.6, pal.door, true);
            s.line(&p2, 1.6, pal.door, true);
        }
        DoorStyle::Opening => {
            let px = s.px();
            let dash = (d.wall * 0.5).max(px * 4.0);
            let mut x = -hw;
            while x < hw {
                let x1 = (x + dash * 0.6).min(hw);
                s.line(&[local(d.pos, d.angle, x, 0.0), local(d.pos, d.angle, x1, 0.0)], 1.0, pal.door, false);
                x += dash;
            }
        }
    }
}

pub fn draw_window(s: &mut dyn Sink, w: &Window, pal: &Palette) {
    opening_gap(s, w.pos, w.angle, w.width, w.wall, pal);
    let hw = w.width / 2.0;
    let ht = w.wall / 2.0;
    let frame = [local(w.pos, w.angle, -hw, -ht), local(w.pos, w.angle, hw, -ht), local(w.pos, w.angle, hw, ht), local(w.pos, w.angle, -hw, ht)];
    s.line(&frame, 1.4, pal.window, true);
    let glass: &[f32] = if w.double_glazed { &[-w.wall / 8.0, w.wall / 8.0] } else { &[0.0] };
    for y in glass {
        s.line(&[local(w.pos, w.angle, -hw, *y), local(w.pos, w.angle, hw, *y)], 1.4, pal.window, false);
    }
    for i in 1..w.panes {
        let x = -hw + w.width * i as f32 / w.panes as f32;
        s.line(&[local(w.pos, w.angle, x, -ht), local(w.pos, w.angle, x, ht)], 1.2, pal.window, false);
    }
}

pub fn fixture_outline(f: &Fixture) -> Vec<Pos2> {
    let (hx, hy) = (f.size.x / 2.0, f.size.y / 2.0);
    let pts: Vec<Vec2> = match f.shape {
        Shape::Rect => vec![vec2(-hx, -hy), vec2(hx, -hy), vec2(hx, hy), vec2(-hx, hy)],
        Shape::Ellipse => (0..48).map(|i| dir(i as f32 * 7.5) * 1.0).map(|v| vec2(v.x * hx, v.y * hy)).collect(),
        Shape::Rounded => {
            let r = f.corner_radius();
            let mut v = Vec::new();
            for (cx, cy, a0) in [(hx - r, hy - r, 0.0), (-hx + r, hy - r, 90.0), (-hx + r, -hy + r, 180.0), (hx - r, -hy + r, 270.0)] {
                for i in 0..=6 {
                    v.push(vec2(cx, cy) + dir(a0 + i as f32 * 15.0) * r);
                }
            }
            v
        }
    };
    pts.into_iter().map(|v| f.pos + rot(v, f.angle)).collect()
}

pub fn draw_fixture(s: &mut dyn Sink, f: &Fixture, pal: &Palette, show: &Show) {
    let pts = fixture_outline(f);
    s.line(&pts, 1.2, pal.furniture, true);
    if f.name.eq_ignore_ascii_case("bed") {
        // Pillow line across the head end for beds.
        let hy = f.size.y / 2.0;
        let y = -hy + (f.size.y * 0.15).min(350.0);
        s.line(&[local(f.pos, f.angle, -f.size.x / 2.0, y), local(f.pos, f.angle, f.size.x / 2.0, y)], 1.0, pal.furniture, false);
    }
    if s.wants_text() && show.furniture_names && !f.name.is_empty() {
        let size = (f.size.x.min(f.size.y) * 0.22).clamp(80.0, 220.0);
        if f.size.x.min(f.size.y) / s.px() > 28.0 {
            s.text(f.pos, size, 8.0, pal.furniture, &f.name);
        }
    }
}

/// A room's name with its floor area beneath. The name shrinks to fit between the walls as long as
/// it stays readable; the area is left out where there is no space for both.
fn draw_room_label(s: &mut dyn Sink, r: &Room, pal: &Palette, show: &Show) {
    const SMALLEST_PX: f32 = 8.0;
    let c = r.pos + r.size * 0.5;
    let big = (r.size.x.min(r.size.y) * 0.09).clamp(180.0, 380.0);
    let space = (r.size - vec2(r.wall, r.wall)) * 0.96;
    // The height to write `text` at so that it fits across the room, and its width then.
    let fit = |s: &dyn Sink, size: f32, min_px: f32, text: &str| {
        let full = s.text_size(size, min_px, text);
        let height = (full.y * (space.x / full.x.max(1.0)).min(1.0)).max((s.px() * SMALLEST_PX).min(full.y));
        vec2(full.x * height / full.y.max(1e-3), height)
    };
    let name = Some(r.name.to_uppercase()).filter(|n| show.room_names && !n.is_empty());
    let name = name.map(|n| (fit(s, big, 11.0, &n), n));
    let area = (show.areas && r.show_area).then(|| show.units.area(r.area_m2() * 1.0e6));
    let area = area.map(|a| (fit(s, big * 0.6, 9.0, &a), a));
    match (name, area) {
        (Some((n, name)), Some((a, area))) if a.x <= space.x && (n.y + a.y) * 1.2 <= space.y => {
            // Spaced by the size the text really has, which zooming out does not shrink.
            let apart = (n.y + a.y) * 0.625;
            s.text(c - vec2(0.0, apart * 0.45), n.y, 0.0, pal.label, &name);
            s.text(c + vec2(0.0, apart * 0.55), a.y, 0.0, pal.label_dim, &area);
        }
        (Some((n, name)), _) => s.text(c, n.y, 0.0, pal.label, &name),
        (None, Some((a, area))) => s.text(c, a.y, 0.0, pal.label_dim, &area),
        (None, None) => {}
    }
}

/// Draws a whole plan in layers: low ceilings, walls, openings, furniture, then labels.
pub fn draw_plan(s: &mut dyn Sink, objs: &[Obj], pal: &Palette, show: &Show) {
    if show.low_ceilings {
        for o in objs {
            if let Obj::Room(r) = o {
                let low = low_floor(r, show.low_limit);
                if !low.floor.is_empty() {
                    s.shade(&low.floor, pal.low);
                    low.edge.iter().for_each(|e| s.line(e, 1.2, pal.low_edge, false));
                }
            }
        }
    }
    for o in objs {
        match o {
            Obj::Room(r) => {
                for e in r.edges() {
                    wall_band(s, e.a, e.b, e.t, pal);
                }
            }
            Obj::Wall(w) => wall_band(s, w.a, w.b, w.thickness, pal),
            _ => {}
        }
    }
    for o in objs {
        match o {
            Obj::Door(d) => draw_door(s, d, pal, show),
            Obj::Window(w) if show.windows => draw_window(s, w, pal),
            _ => {}
        }
    }
    for o in objs {
        if let (Obj::Fixture(f), true) = (o, show.furniture) {
            draw_fixture(s, f, pal, show);
        }
    }
    if s.wants_text() {
        for o in objs {
            match o {
                Obj::Room(r) => draw_room_label(s, r, pal, show),
                Obj::Label(l) if show.notes => s.text(l.pos, l.size, 9.0, pal.label, &l.text),
                _ => {}
            }
        }
    }
}

/// A dimension line between a and b, pushed out along `normal` by `off`, with slash ticks.
pub fn dimension(s: &mut dyn Sink, a: Pos2, b: Pos2, normal: Vec2, off: f32, pal: &Palette, units: Units) {
    let len = (b - a).length();
    if len < 1.0 {
        return;
    }
    let px = s.px();
    let da = a + normal * off;
    let db = b + normal * off;
    let gap = px * 4.0;
    let over = px * 6.0;
    s.line(&[a + normal * gap, da + normal * over], 0.8, pal.dim, false);
    s.line(&[b + normal * gap, db + normal * over], 0.8, pal.dim, false);
    let d = (db - da).normalized();
    s.line(&[da - d * over, db + d * over], 1.0, pal.dim, false);
    let tick = (d + normal).normalized() * px * 5.0;
    for p in [da, db] {
        s.line(&[p - tick, p + tick], 1.6, pal.dim, false);
    }
    let mid = da + (db - da) * 0.5 + normal * px * 9.0;
    if len / px > 30.0 {
        if d.x.abs() < d.y.abs() {
            s.side_text(mid, px * 12.0, 11.0, pal.dim, &units.dim(len));
        } else {
            s.text(mid, px * 12.0, 11.0, pal.dim, &units.dim(len));
        }
    }
}

/// Overall width and depth of the building shell, like the original's outer dimension strings.
pub fn overall_dimensions(s: &mut dyn Sink, plan: &Plan, pal: &Palette, show: &Show) {
    if !show.dimensions {
        return;
    }
    let u = show.units;
    if let Some(b) = plan.shell_bounds() {
        let off = s.px() * 46.0;
        if b.width() > 1.0 {
            dimension(s, b.left_bottom(), b.right_bottom(), vec2(0.0, 1.0), off, pal, u);
        }
        if b.height() > 1.0 {
            dimension(s, b.right_top(), b.right_bottom(), vec2(1.0, 0.0), off, pal, u);
        }
    }
}

/// Dimensions for one object (shown on the selected object).
pub fn object_dimensions(s: &mut dyn Sink, o: &Obj, pal: &Palette, units: Units) {
    let off = s.px() * 24.0;
    match o {
        Obj::Room(r) => {
            let c = r.corners();
            dimension(s, c[0], c[1], vec2(0.0, -1.0), off + r.wall / 2.0, pal, units);
            dimension(s, c[3], c[0], vec2(-1.0, 0.0), off + r.wall / 2.0, pal, units);
        }
        Obj::Wall(w) => {
            dimension(s, w.a, w.b, wall_normal(w.a, w.b), off + w.thickness / 2.0, pal, units);
        }
        Obj::Door(_) | Obj::Window(_) => {
            let (pos, angle, width, wall) = match o {
                Obj::Door(d) => (d.pos, d.angle, d.width, d.wall),
                Obj::Window(w) => (w.pos, w.angle, w.width, w.wall),
                _ => return,
            };
            let a = local(pos, angle, -width / 2.0, 0.0);
            let b = local(pos, angle, width / 2.0, 0.0);
            let n = -rot(vec2(0.0, 1.0), angle);
            dimension(s, a, b, n, off + wall / 2.0, pal, units);
        }
        Obj::Fixture(f) => {
            let a = local(f.pos, f.angle, -f.size.x / 2.0, -f.size.y / 2.0);
            let b = local(f.pos, f.angle, f.size.x / 2.0, -f.size.y / 2.0);
            let c = local(f.pos, f.angle, -f.size.x / 2.0, f.size.y / 2.0);
            dimension(s, a, b, -rot(vec2(0.0, 1.0), f.angle), off, pal, units);
            dimension(s, c, a, -rot(vec2(1.0, 0.0), f.angle), off, pal, units);
        }
        Obj::Label(_) => {}
    }
}

/// Short wall stubs either side of a door or window, so thumbnails show it in context.
pub fn context_walls(o: &Obj) -> Vec<Obj> {
    let (pos, angle, width, wall) = match o {
        Obj::Door(d) => (d.pos, d.angle, d.width, d.wall),
        Obj::Window(w) => (w.pos, w.angle, w.width, w.wall),
        _ => return Vec::new(),
    };
    let ext = width * 0.35;
    vec![Obj::Wall(crate::model::Wall {
        a: local(pos, angle, -width / 2.0 - ext, 0.0),
        b: local(pos, angle, width / 2.0 + ext, 0.0),
        thickness: wall,
    })]
}

/// Draws an object fitted into `rect` (gallery tiles).
pub fn thumbnail(painter: &Painter, rect: Rect, obj: &Obj, pal: &Palette) {
    let mut objs = context_walls(obj);
    objs.push(obj.clone());
    let mut b = objs.iter().map(|o| o.bounds()).reduce(|a, b| a.union(b)).unwrap_or(Rect::from_min_size(Pos2::ZERO, vec2(1.0, 1.0)));
    if b.width() < 1.0 || b.height() < 1.0 {
        b = b.expand(500.0);
    }
    let inner = rect.shrink(6.0);
    let scale = (inner.width() / b.width()).min(inner.height() / b.height());
    let origin = inner.center() - b.center().to_vec2() * scale;
    let mut sink = PainterSink { painter, origin, scale, text: matches!(obj, Obj::Label(_)) };
    draw_plan(&mut sink, &objs, pal, &Show { low_ceilings: false, ..Show::default() });
}

/// Whole plan as an SVG document on white paper (sizes in millimetres).
pub fn to_svg(plan: &Plan, show: &Show) -> String {
    let pal = Palette::paper();
    let mut sink = SvgSink { body: String::new(), mm_per_px: 12.0 };
    draw_plan(&mut sink, &plan.objects, &pal, show);
    overall_dimensions(&mut sink, plan, &pal, show);
    let b = plan.bounds().unwrap_or(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 1000.0))).expand(1200.0);
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{:.0} {:.0} {:.0} {:.0}\" width=\"{:.0}mm\" height=\"{:.0}mm\">\n<rect x=\"{:.0}\" y=\"{:.0}\" width=\"{:.0}\" height=\"{:.0}\" fill=\"#ffffff\"/>\n{}</svg>\n",
        b.min.x,
        b.min.y,
        b.width(),
        b.height(),
        b.width() / 50.0,
        b.height() / 50.0,
        b.min.x,
        b.min.y,
        b.width(),
        b.height(),
        sink.body
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Notes down the text it is asked to draw, at a scale with `px` world units to the pixel.
    struct Notes {
        px: f32,
        text: Vec<(Pos2, Vec2, String)>,
    }

    impl Sink for Notes {
        fn fill(&mut self, _: &[Pos2], _: Color32) {}
        fn line(&mut self, _: &[Pos2], _: f32, _: Color32, _: bool) {}
        fn text(&mut self, pos: Pos2, size: f32, min_px: f32, _: Color32, text: &str) {
            self.text.push((pos, self.text_size(size, min_px, text), text.into()));
        }
        fn text_size(&self, size: f32, min_px: f32, text: &str) -> Vec2 {
            let h = size.max(min_px * self.px);
            vec2(text.chars().count() as f32 * h * 0.62, h)
        }
        fn px(&self) -> f32 {
            self.px
        }
    }

    #[test]
    fn room_names_and_areas_never_overlap_at_any_zoom() {
        let plan = Plan::sample();
        let show = Show { units: Units::FtIn, furniture: false, ..Show::default() };
        for px in [5.0, 20.0, 50.0, 80.0, 120.0, 300.0] {
            let mut s = Notes { px, text: Vec::new() };
            draw_plan(&mut s, &plan.objects, &Palette::paper(), &show);
            let boxes: Vec<Rect> = s.text.iter().map(|(p, size, _)| Rect::from_center_size(*p, *size)).collect();
            for room in plan.objects.iter().filter_map(|o| if let Obj::Room(r) = o { Some(Rect::from_min_size(r.pos, r.size)) } else { None }) {
                let own: Vec<&Rect> = boxes.iter().filter(|b| room.contains(b.center())).collect();
                assert!(!own.is_empty(), "every room keeps its name at {px}");
                if let [a, b] = own[..] {
                    assert!(!a.intersect(*b).is_positive(), "name and area overlap at {px}: {:?}", s.text);
                }
            }
        }
        let mut near = Notes { px: 10.0, text: Vec::new() };
        draw_plan(&mut near, &plan.objects, &Palette::paper(), &show);
        assert_eq!(near.text.len(), 6, "close up, all three rooms show a name and an area");
    }

    #[test]
    fn low_ceilings_are_shaded_in_the_svg_unless_switched_off() {
        let plan = Plan::sample();
        let show = Show { low_limit: plan.low_limit(), ..Show::default() };
        let shade = hex(Palette::paper().low);
        assert_eq!(to_svg(&plan, &show).matches(&shade).count(), 1, "only the bedroom is low");
        assert!(!to_svg(&plan, &Show { low_ceilings: false, ..show }).contains(&shade));
    }
}
