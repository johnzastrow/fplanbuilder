//! Plan data: the building parts, their size parameters, hit testing and the gallery.
//! All lengths are millimetres; angles are degrees. World Y grows downwards (screen-like).

use egui::{pos2, vec2, Pos2, Rect, Vec2};
use serde::{Deserialize, Serialize};

/// Rotate a vector by `deg` degrees.
pub fn rot(v: Vec2, deg: f32) -> Vec2 {
    let (s, c) = deg.to_radians().sin_cos();
    vec2(v.x * c - v.y * s, v.x * s + v.y * c)
}

/// Unit vector along an angle.
pub fn dir(deg: f32) -> Vec2 {
    rot(vec2(1.0, 0.0), deg)
}

/// Distance from `p` to segment `a`-`b`, plus the clamped parameter (0..1) of the closest point.
pub fn seg_dist(p: Pos2, a: Pos2, b: Pos2) -> (f32, f32) {
    let ab = b - a;
    let len2 = ab.length_sq();
    let t = if len2 <= f32::EPSILON { 0.0 } else { ((p - a).dot(ab) / len2).clamp(0.0, 1.0) };
    ((a + ab * t - p).length(), t)
}

fn finite_or(v: f32, d: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        d
    }
}

fn clean_pos(p: Pos2) -> Pos2 {
    pos2(finite_or(p.x, 0.0).clamp(-1.0e7, 1.0e7), finite_or(p.y, 0.0).clamp(-1.0e7, 1.0e7))
}

fn clean_len(v: f32, min: f32, max: f32, d: f32) -> f32 {
    finite_or(v, d).clamp(min, max)
}

fn clean_text(s: &mut String, max: usize) {
    if s.chars().count() > max {
        *s = s.chars().take(max).collect();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DoorStyle {
    #[default]
    Single,
    Double,
    Sliding,
    Opening,
}

impl DoorStyle {
    pub const ALL: [DoorStyle; 4] = [DoorStyle::Single, DoorStyle::Double, DoorStyle::Sliding, DoorStyle::Opening];
    pub fn label(self) -> &'static str {
        match self {
            DoorStyle::Single => "Single swing",
            DoorStyle::Double => "Double swing",
            DoorStyle::Sliding => "Sliding",
            DoorStyle::Opening => "Open doorway",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Shape {
    #[default]
    Rect,
    Rounded,
    Ellipse,
}

impl Shape {
    pub const ALL: [Shape; 3] = [Shape::Rect, Shape::Rounded, Shape::Ellipse];
    pub fn label(self) -> &'static str {
        match self {
            Shape::Rect => "Rectangle",
            Shape::Rounded => "Rounded",
            Shape::Ellipse => "Oval",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wall {
    pub a: Pos2,
    pub b: Pos2,
    pub thickness: f32,
}

/// A rectangular room. Its walls run centred on the rectangle outline, so two rooms that share
/// an edge share one wall.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Room {
    pub pos: Pos2,
    pub size: Vec2,
    pub wall: f32,
    pub name: String,
    pub show_area: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Door {
    /// Centre of the opening on the wall centre line.
    pub pos: Pos2,
    pub width: f32,
    pub wall: f32,
    pub angle: f32,
    pub style: DoorStyle,
    pub hinge_right: bool,
    pub swing_out: bool,
    /// How far the leaf opens, in degrees (the drawn sweep).
    pub sweep: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Window {
    pub pos: Pos2,
    pub width: f32,
    pub wall: f32,
    pub angle: f32,
    pub panes: u32,
    pub double_glazed: bool,
}

/// Furniture and fittings: a sized outline with a name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fixture {
    pub pos: Pos2,
    pub size: Vec2,
    pub angle: f32,
    pub shape: Shape,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Label {
    pub pos: Pos2,
    pub text: String,
    pub size: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Obj {
    Wall(Wall),
    Room(Room),
    Door(Door),
    Window(Window),
    Fixture(Fixture),
    Label(Label),
}

/// A wall centre-line segment that doors and windows can sit in.
#[derive(Clone, Copy, Debug)]
pub struct Seg {
    pub a: Pos2,
    pub b: Pos2,
    pub t: f32,
}

impl Room {
    pub fn corners(&self) -> [Pos2; 4] {
        let p = self.pos;
        [p, p + vec2(self.size.x, 0.0), p + self.size, p + vec2(0.0, self.size.y)]
    }
    /// Edges clockwise (on screen), so each edge's local +Y points into the room.
    pub fn edges(&self) -> [Seg; 4] {
        let c = self.corners();
        let t = self.wall;
        [
            Seg { a: c[0], b: c[1], t },
            Seg { a: c[1], b: c[2], t },
            Seg { a: c[2], b: c[3], t },
            Seg { a: c[3], b: c[0], t },
        ]
    }
    /// Clear floor area inside the walls, in square metres.
    pub fn area_m2(&self) -> f32 {
        (self.size.x - self.wall).max(0.0) * (self.size.y - self.wall).max(0.0) / 1.0e6
    }
}

impl Door {
    /// Side the leaf swings to in local coordinates: +1 (local +Y) or -1.
    pub fn side(&self) -> f32 {
        if self.swing_out {
            -1.0
        } else {
            1.0
        }
    }
    /// How far the leaves reach out of the wall.
    pub fn reach(&self) -> f32 {
        match self.style {
            DoorStyle::Single => self.width,
            DoorStyle::Double => self.width / 2.0,
            _ => 0.0,
        }
    }
}

impl Obj {
    pub fn kind_name(&self) -> &'static str {
        match self {
            Obj::Wall(_) => "Wall",
            Obj::Room(_) => "Room",
            Obj::Door(_) => "Door",
            Obj::Window(_) => "Window",
            Obj::Fixture(_) => "Furniture",
            Obj::Label(_) => "Label",
        }
    }

    pub fn is_opening(&self) -> bool {
        matches!(self, Obj::Door(_) | Obj::Window(_))
    }

    pub fn center(&self) -> Pos2 {
        match self {
            Obj::Wall(w) => w.a + (w.b - w.a) * 0.5,
            Obj::Room(r) => r.pos + r.size * 0.5,
            Obj::Door(d) => d.pos,
            Obj::Window(w) => w.pos,
            Obj::Fixture(f) => f.pos,
            Obj::Label(l) => l.pos,
        }
    }

    pub fn translate(&mut self, d: Vec2) {
        match self {
            Obj::Wall(w) => {
                w.a += d;
                w.b += d;
            }
            Obj::Room(r) => r.pos += d,
            Obj::Door(o) => o.pos += d,
            Obj::Window(o) => o.pos += d,
            Obj::Fixture(o) => o.pos += d,
            Obj::Label(o) => o.pos += d,
        }
    }

    /// Turn a quarter turn clockwise about the object's centre.
    pub fn rotate90(&mut self) {
        match self {
            Obj::Wall(w) => {
                let c = w.a + (w.b - w.a) * 0.5;
                w.a = c + rot(w.a - c, 90.0);
                w.b = c + rot(w.b - c, 90.0);
            }
            Obj::Room(r) => {
                let c = r.pos + r.size * 0.5;
                r.size = vec2(r.size.y, r.size.x);
                r.pos = c - r.size * 0.5;
            }
            Obj::Door(d) => d.angle = (d.angle + 90.0).rem_euclid(360.0),
            Obj::Window(w) => w.angle = (w.angle + 90.0).rem_euclid(360.0),
            Obj::Fixture(f) => f.angle = (f.angle + 90.0).rem_euclid(360.0),
            Obj::Label(_) => {}
        }
    }

    /// Flip which side a door opens to (or turn a window/furniture round).
    pub fn flip(&mut self) {
        match self {
            Obj::Door(d) => d.swing_out = !d.swing_out,
            Obj::Window(w) => w.angle = (w.angle + 180.0).rem_euclid(360.0),
            Obj::Fixture(f) => f.angle = (f.angle + 180.0).rem_euclid(360.0),
            _ => {}
        }
    }

    pub fn flip_hinge(&mut self) {
        if let Obj::Door(d) = self {
            d.hinge_right = !d.hinge_right;
        }
    }

    /// Points that make up the object's extent (world).
    pub fn outline_points(&self) -> Vec<Pos2> {
        match self {
            Obj::Wall(w) => {
                let n = wall_normal(w.a, w.b) * (w.thickness / 2.0);
                vec![w.a + n, w.b + n, w.b - n, w.a - n]
            }
            Obj::Room(r) => {
                let h = vec2(r.wall, r.wall) * 0.5;
                vec![r.pos - h, r.pos + r.size + h]
            }
            Obj::Door(d) => {
                let (y0, y1) = if d.side() > 0.0 {
                    (-d.wall / 2.0, d.wall / 2.0 + d.reach())
                } else {
                    (-d.wall / 2.0 - d.reach(), d.wall / 2.0)
                };
                local_box(d.pos, d.angle, -d.width / 2.0, d.width / 2.0, y0, y1)
            }
            Obj::Window(w) => local_box(w.pos, w.angle, -w.width / 2.0, w.width / 2.0, -w.wall / 2.0, w.wall / 2.0),
            Obj::Fixture(f) => {
                local_box(f.pos, f.angle, -f.size.x / 2.0, f.size.x / 2.0, -f.size.y / 2.0, f.size.y / 2.0)
            }
            Obj::Label(l) => {
                let hw = l.size * 0.3 * l.text.chars().count().max(1) as f32;
                vec![l.pos - vec2(hw, l.size * 0.6), l.pos + vec2(hw, l.size * 0.6)]
            }
        }
    }

    pub fn bounds(&self) -> Rect {
        Rect::from_points(&self.outline_points())
    }

    /// Hit test with a tolerance in world units. Returns a priority (lower wins) when hit.
    pub fn hit(&self, p: Pos2, tol: f32) -> Option<u8> {
        match self {
            Obj::Door(d) => {
                let l = rot(p - d.pos, -d.angle);
                let (y0, y1) = if d.side() > 0.0 {
                    (-d.wall / 2.0, d.wall / 2.0 + d.reach())
                } else {
                    (-d.wall / 2.0 - d.reach(), d.wall / 2.0)
                };
                (l.x.abs() <= d.width / 2.0 + tol && l.y >= y0 - tol && l.y <= y1 + tol).then_some(0)
            }
            Obj::Window(w) => {
                let l = rot(p - w.pos, -w.angle);
                (l.x.abs() <= w.width / 2.0 + tol && l.y.abs() <= w.wall / 2.0 + tol).then_some(0)
            }
            Obj::Label(_) => self.bounds().expand(tol).contains(p).then_some(1),
            Obj::Fixture(f) => {
                let l = rot(p - f.pos, -f.angle);
                (l.x.abs() <= f.size.x / 2.0 + tol && l.y.abs() <= f.size.y / 2.0 + tol).then_some(2)
            }
            Obj::Wall(w) => (seg_dist(p, w.a, w.b).0 <= w.thickness / 2.0 + tol).then_some(3),
            Obj::Room(r) => {
                let on_wall = r.edges().iter().any(|e| seg_dist(p, e.a, e.b).0 <= r.wall / 2.0 + tol);
                if on_wall {
                    Some(4)
                } else if Rect::from_min_size(r.pos, r.size).contains(p) {
                    Some(5)
                } else {
                    None
                }
            }
        }
    }

    /// Clamp every value to something sensible (used after loading files and after edits).
    pub fn sanitize(&mut self) {
        match self {
            Obj::Wall(w) => {
                w.a = clean_pos(w.a);
                w.b = clean_pos(w.b);
                w.thickness = clean_len(w.thickness, 10.0, 2000.0, 100.0);
            }
            Obj::Room(r) => {
                r.pos = clean_pos(r.pos);
                r.size = vec2(clean_len(r.size.x, 300.0, 200_000.0, 3000.0), clean_len(r.size.y, 300.0, 200_000.0, 3000.0));
                r.wall = clean_len(r.wall, 10.0, 2000.0, 200.0);
                clean_text(&mut r.name, 120);
            }
            Obj::Door(d) => {
                d.pos = clean_pos(d.pos);
                d.width = clean_len(d.width, 200.0, 10_000.0, 900.0);
                d.wall = clean_len(d.wall, 10.0, 2000.0, 200.0);
                d.angle = finite_or(d.angle, 0.0).rem_euclid(360.0);
                d.sweep = clean_len(d.sweep, 10.0, 180.0, 90.0);
            }
            Obj::Window(w) => {
                w.pos = clean_pos(w.pos);
                w.width = clean_len(w.width, 200.0, 20_000.0, 1200.0);
                w.wall = clean_len(w.wall, 10.0, 2000.0, 200.0);
                w.angle = finite_or(w.angle, 0.0).rem_euclid(360.0);
                w.panes = w.panes.clamp(1, 8);
            }
            Obj::Fixture(f) => {
                f.pos = clean_pos(f.pos);
                f.size = vec2(clean_len(f.size.x, 50.0, 50_000.0, 1000.0), clean_len(f.size.y, 50.0, 50_000.0, 1000.0));
                f.angle = finite_or(f.angle, 0.0).rem_euclid(360.0);
                clean_text(&mut f.name, 120);
            }
            Obj::Label(l) => {
                l.pos = clean_pos(l.pos);
                l.size = clean_len(l.size, 50.0, 5000.0, 300.0);
                clean_text(&mut l.text, 200);
            }
        }
    }
}

/// Unit normal of a wall (left of a->b on screen).
pub fn wall_normal(a: Pos2, b: Pos2) -> Vec2 {
    let d = (b - a).normalized();
    if d.is_finite() {
        vec2(-d.y, d.x)
    } else {
        vec2(0.0, 1.0)
    }
}

fn local_box(pos: Pos2, angle: f32, x0: f32, x1: f32, y0: f32, y1: f32) -> Vec<Pos2> {
    [vec2(x0, y0), vec2(x1, y0), vec2(x1, y1), vec2(x0, y1)].iter().map(|v| pos + rot(*v, angle)).collect()
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    pub objects: Vec<Obj>,
    /// Units the person works in (display only; values are always millimetres).
    #[serde(default)]
    pub units: crate::units::Units,
}

/// The on-disk document.
#[derive(Serialize, Deserialize)]
pub struct PlanFile {
    pub format: String,
    pub version: u32,
    #[serde(default)]
    pub units: crate::units::Units,
    pub objects: Vec<Obj>,
}

pub const FILE_FORMAT: &str = "fplanbuilder-plan";
pub const MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;
pub const MAX_OBJECTS: usize = 200_000;

impl Plan {
    /// Extent of the building shell (room and wall centre lines), for the overall dimensions.
    pub fn shell_bounds(&self) -> Option<Rect> {
        let mut r: Option<Rect> = None;
        for o in &self.objects {
            let b = match o {
                Obj::Wall(w) => Rect::from_two_pos(w.a, w.b),
                Obj::Room(rm) => Rect::from_min_size(rm.pos, rm.size),
                _ => continue,
            };
            r = Some(r.map_or(b, |x| x.union(b)));
        }
        r
    }

    pub fn bounds(&self) -> Option<Rect> {
        self.objects.iter().map(|o| o.bounds()).reduce(|a, b| a.union(b))
    }

    pub fn total_area_m2(&self) -> f32 {
        self.objects.iter().filter_map(|o| if let Obj::Room(r) = o { Some(r.area_m2()) } else { None }).sum()
    }

    pub fn to_json(&self) -> Result<String, String> {
        let f = PlanFile { format: FILE_FORMAT.into(), version: 1, units: self.units, objects: self.objects.clone() };
        serde_json::to_string_pretty(&f).map_err(|e| e.to_string())
    }

    pub fn from_json(text: &str) -> Result<Plan, String> {
        let f: PlanFile = serde_json::from_str(text).map_err(|e| format!("Not a floor plan file: {e}"))?;
        if f.format != FILE_FORMAT {
            return Err("This file is not a floor plan made by this app.".into());
        }
        if f.objects.len() > MAX_OBJECTS {
            return Err("The plan has too many objects to open.".into());
        }
        let mut p = Plan { objects: f.objects, units: f.units };
        for o in &mut p.objects {
            o.sanitize();
        }
        Ok(p)
    }

    /// A small two-bedroom-style sample so the app opens on something to edit.
    pub fn sample() -> Plan {
        let room = |x: f32, y: f32, w: f32, d: f32, name: &str| {
            Obj::Room(Room { pos: pos2(x, y), size: vec2(w, d), wall: 200.0, name: name.into(), show_area: true })
        };
        let door = |x: f32, y: f32, width: f32, angle: f32, hinge_right: bool, swing_out: bool| {
            Obj::Door(Door { pos: pos2(x, y), width, wall: 200.0, angle, style: DoorStyle::Single, hinge_right, swing_out, sweep: 90.0 })
        };
        let window = |x: f32, y: f32, width: f32, angle: f32| {
            Obj::Window(Window { pos: pos2(x, y), width, wall: 200.0, angle, panes: 2, double_glazed: true })
        };
        let fix = |x: f32, y: f32, w: f32, d: f32, angle: f32, shape: Shape, name: &str| {
            Obj::Fixture(Fixture { pos: pos2(x, y), size: vec2(w, d), angle, shape, name: name.into() })
        };
        Plan {
            units: crate::units::Units::Mm,
            objects: vec![
                room(0.0, 0.0, 7000.0, 8000.0, "Living / Dining"),
                room(7000.0, 0.0, 5000.0, 3000.0, "Bath"),
                room(7000.0, 3000.0, 5000.0, 5000.0, "Bedroom"),
                door(1500.0, 0.0, 1000.0, 0.0, false, false),
                door(7000.0, 4100.0, 900.0, 270.0, true, true),
                door(8200.0, 3000.0, 800.0, 0.0, false, false),
                window(2500.0, 8000.0, 2000.0, 180.0),
                window(5200.0, 8000.0, 2000.0, 180.0),
                window(9600.0, 8000.0, 2000.0, 180.0),
                window(0.0, 5300.0, 2000.0, 270.0),
                window(12000.0, 1500.0, 1400.0, 90.0),
                fix(3300.0, 1900.0, 2200.0, 900.0, 0.0, Shape::Rounded, "Sofa"),
                fix(3500.0, 5600.0, 1600.0, 900.0, 0.0, Shape::Rect, "Table"),
                fix(9500.0, 6880.0, 1600.0, 2000.0, 0.0, Shape::Rect, "Bed"),
                fix(11350.0, 1500.0, 750.0, 1700.0, 0.0, Shape::Rounded, "Bath tub"),
                fix(9800.0, 450.0, 400.0, 650.0, 0.0, Shape::Ellipse, "WC"),
                fix(10700.0, 400.0, 600.0, 450.0, 0.0, Shape::Rounded, "Basin"),
            ],
        }
    }
}

/// One drop-in object in the gallery: a named template with its size parameters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GalleryItem {
    pub name: String,
    pub category: String,
    pub obj: Obj,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Gallery {
    pub format: String,
    pub items: Vec<GalleryItem>,
}

pub const GALLERY_FORMAT: &str = "fplanbuilder-gallery";
pub const CATEGORIES: [&str; 6] = ["Walls", "Rooms", "Doors", "Windows", "Furniture", "Notes"];

impl Gallery {
    pub fn defaults() -> Gallery {
        let mut items = Vec::new();
        let mut add = |name: &str, category: &str, obj: Obj| items.push(GalleryItem { name: name.into(), category: category.into(), obj });
        let wall = |t: f32| Obj::Wall(Wall { a: pos2(0.0, 0.0), b: pos2(3000.0, 0.0), thickness: t });
        add("Outer wall 200", "Walls", wall(200.0));
        add("Inner wall 100", "Walls", wall(100.0));
        add("Partition 75", "Walls", wall(75.0));
        let room = |w: f32, d: f32, name: &str| {
            Obj::Room(Room { pos: pos2(0.0, 0.0), size: vec2(w, d), wall: 200.0, name: name.into(), show_area: true })
        };
        add("Square room 3 x 3 m", "Rooms", room(3000.0, 3000.0, "Room"));
        add("Square room 4 x 4 m", "Rooms", room(4000.0, 4000.0, "Room"));
        add("Bedroom 4 x 3.5 m", "Rooms", room(4000.0, 3500.0, "Bedroom"));
        add("Living room 6 x 4.5 m", "Rooms", room(6000.0, 4500.0, "Living"));
        add("Bathroom 2.5 x 2 m", "Rooms", room(2500.0, 2000.0, "Bath"));
        add("Hallway 1.2 x 4 m", "Rooms", room(1200.0, 4000.0, "Hall"));
        let door = |w: f32, style: DoorStyle| {
            Obj::Door(Door { pos: pos2(0.0, 0.0), width: w, wall: 200.0, angle: 0.0, style, hinge_right: false, swing_out: false, sweep: 90.0 })
        };
        add("Door 900", "Doors", door(900.0, DoorStyle::Single));
        add("Door 800", "Doors", door(800.0, DoorStyle::Single));
        add("Wide door 1000", "Doors", door(1000.0, DoorStyle::Single));
        add("Double door 1600", "Doors", door(1600.0, DoorStyle::Double));
        add("Sliding door 1800", "Doors", door(1800.0, DoorStyle::Sliding));
        add("Open doorway 900", "Doors", door(900.0, DoorStyle::Opening));
        let window = |w: f32, panes: u32| {
            Obj::Window(Window { pos: pos2(0.0, 0.0), width: w, wall: 200.0, angle: 0.0, panes, double_glazed: true })
        };
        add("Window 2000", "Windows", window(2000.0, 2));
        add("Window 1400", "Windows", window(1400.0, 2));
        add("Window 1000", "Windows", window(1000.0, 1));
        add("Picture window 3000", "Windows", window(3000.0, 3));
        let fix = |w: f32, d: f32, shape: Shape, name: &str| {
            Obj::Fixture(Fixture { pos: pos2(0.0, 0.0), size: vec2(w, d), angle: 0.0, shape, name: name.into() })
        };
        add("Double bed", "Furniture", fix(1600.0, 2000.0, Shape::Rect, "Bed"));
        add("Single bed", "Furniture", fix(900.0, 2000.0, Shape::Rect, "Bed"));
        add("Sofa", "Furniture", fix(2200.0, 900.0, Shape::Rounded, "Sofa"));
        add("Table", "Furniture", fix(1600.0, 900.0, Shape::Rect, "Table"));
        add("Round table", "Furniture", fix(1000.0, 1000.0, Shape::Ellipse, "Table"));
        add("Bath tub", "Furniture", fix(1700.0, 750.0, Shape::Rounded, "Bath tub"));
        add("Toilet", "Furniture", fix(400.0, 650.0, Shape::Ellipse, "WC"));
        add("Basin", "Furniture", fix(600.0, 450.0, Shape::Rounded, "Basin"));
        add("Kitchen counter", "Furniture", fix(2400.0, 600.0, Shape::Rect, "Counter"));
        add("Text label", "Notes", Obj::Label(Label { pos: pos2(0.0, 0.0), text: "Note".into(), size: 300.0 }));
        Gallery { format: GALLERY_FORMAT.into(), items }
    }

    pub fn from_json(text: &str) -> Result<Gallery, String> {
        let mut g: Gallery = serde_json::from_str(text).map_err(|e| format!("Not a gallery file: {e}"))?;
        if g.format != GALLERY_FORMAT {
            return Err("This file is not a gallery made by this app.".into());
        }
        g.items.truncate(5000);
        for it in &mut g.items {
            clean_text(&mut it.name, 80);
            clean_text(&mut it.category, 40);
            it.obj.sanitize();
        }
        Ok(g)
    }

    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| e.to_string())
    }

    /// Categories in display order: the standard ones first, then any the person added.
    pub fn categories(&self) -> Vec<String> {
        let mut out: Vec<String> = CATEGORIES.iter().map(|s| s.to_string()).collect();
        for it in &self.items {
            if !out.contains(&it.category) {
                out.push(it.category.clone());
            }
        }
        out
    }
}

/// Default category for an object kind when saving it to the gallery.
pub fn category_for(o: &Obj) -> &'static str {
    match o {
        Obj::Wall(_) => "Walls",
        Obj::Room(_) => "Rooms",
        Obj::Door(_) => "Doors",
        Obj::Window(_) => "Windows",
        Obj::Fixture(_) => "Furniture",
        Obj::Label(_) => "Notes",
    }
}
