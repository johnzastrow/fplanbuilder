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
    /// Ceiling height; `None` until entered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f32>,
    /// Walls along which the ceiling is not simply flat.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ceilings: Vec<WallCeiling>,
}

/// The ceiling along one wall: its height at each corner and at any breakpoints between,
/// joined by straight lines. Left and right are as seen facing the wall from inside the room.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WallCeiling {
    /// 0 top, 1 right, 2 bottom, 3 left (as drawn on the plan).
    pub wall: u8,
    pub left: f32,
    pub right: f32,
    #[serde(default)]
    pub breaks: Vec<Break>,
}

/// A point along a wall where the ceiling changes direction.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Break {
    /// Distance from the left corner, inside the walls.
    pub at: f32,
    pub height: f32,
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
    /// Height of the opening; `None` until entered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Window {
    pub pos: Pos2,
    pub width: f32,
    pub wall: f32,
    pub angle: f32,
    pub panes: u32,
    pub double_glazed: bool,
    /// Floor to the bottom of the window.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sill: Option<f32>,
    /// Height of the window itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f32>,
}

/// Furniture and fittings: a sized outline with a name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fixture {
    pub pos: Pos2,
    pub size: Vec2,
    pub angle: f32,
    pub shape: Shape,
    pub name: String,
    /// How tall the piece is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f32>,
    /// How far off the floor it hangs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raise: Option<f32>,
    /// Corner radius of a rounded shape; `None` for the usual one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f32>,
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
    pub fn head(&self) -> f32 {
        self.height.unwrap_or(DOOR_HEAD)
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

/// Heights used until the real ones are entered, in millimetres.
pub const CEILING: f32 = 96.0 * 25.4;
pub const DOOR_HEAD: f32 = 80.0 * 25.4;
pub const WINDOW_SILL: f32 = 36.0 * 25.4;
pub const WINDOW_TALL: f32 = 48.0 * 25.4;
/// A ceiling under this is low, unless the plan says otherwise (6' 6" on plans in feet or inches).
pub const LOW_CEILING: f32 = 2000.0;
const LOW_CEILING_IMPERIAL: f32 = 78.0 * 25.4;

/// A usual height and height off the floor for a piece of furniture, judged by its name.
pub fn typical_heights(name: &str) -> (f32, f32) {
    let n = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
    let (tall, raise) = if has(&["mirror"]) {
        (48.0, 18.0)
    } else if has(&["tv"]) {
        (24.0, 0.0)
    } else if has(&["tall", "bookcase", "wardrobe", "closet"]) {
        (72.0, 0.0)
    } else if has(&["shel", "counter"]) {
        (36.0, 0.0)
    } else if has(&["bed"]) {
        (24.0, 0.0)
    } else if has(&["trunk"]) {
        (18.0, 0.0)
    } else if has(&["sofa", "couch", "basin", "sink"]) {
        (34.0, 0.0)
    } else if has(&["bath", "tub"]) {
        (22.0, 0.0)
    } else {
        (30.0, 0.0)
    };
    (tall * 25.4, raise * 25.4)
}

impl Room {
    /// Height of the ceiling where nothing else has been entered.
    pub fn ceiling(&self) -> f32 {
        self.height.unwrap_or(CEILING)
    }

    /// Inside length of a wall.
    pub fn wall_length(&self, side: usize) -> f32 {
        let size = if side.is_multiple_of(2) { self.size.x } else { self.size.y };
        (size - self.wall).max(0.0)
    }

    /// The ceiling along a wall as (distance from the left corner, height), corner to corner.
    pub fn profile(&self, side: usize) -> Vec<(f32, f32)> {
        let len = self.wall_length(side);
        let Some(c) = self.ceilings.iter().find(|c| usize::from(c.wall) == side) else {
            return vec![(0.0, self.ceiling()), (len, self.ceiling())];
        };
        let mut between: Vec<(f32, f32)> = c.breaks.iter().filter(|b| b.at > 0.0 && b.at < len).map(|b| (b.at, b.height)).collect();
        between.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut out = vec![(0.0, c.left)];
        out.extend(between);
        out.push((len, c.right));
        out
    }

    /// The entered ceiling of a wall, starting from the flat one if nothing was entered.
    pub fn ceiling_entry(&mut self, side: usize) -> &mut WallCeiling {
        let flat = self.ceiling();
        let i = self.ceilings.iter().position(|c| usize::from(c.wall) == side).unwrap_or_else(|| {
            self.ceilings.push(WallCeiling { wall: (side % 4) as u8, left: flat, right: flat, breaks: Vec::new() });
            self.ceilings.len() - 1
        });
        &mut self.ceilings[i]
    }

    /// Set the height of a room corner: 0 top left, then clockwise. A corner belongs to two walls:
    /// it is the left corner of one and the right corner of the wall before it.
    pub fn set_corner(&mut self, corner: usize, height: f32) {
        self.ceiling_entry(corner % 4).left = height;
        self.ceiling_entry((corner + 3) % 4).right = height;
    }

    /// Whether both walls at a corner give it the same height.
    pub fn corner_agrees(&self, corner: usize) -> bool {
        let left = self.profile(corner % 4).first().map_or(0.0, |p| p.1);
        let right = self.profile((corner + 3) % 4).last().map_or(0.0, |p| p.1);
        (left - right).abs() < 1.0
    }

    /// Forget walls that have ended up flat, so they follow the ceiling height again.
    pub fn tidy_ceilings(&mut self) {
        let flat = self.ceiling();
        self.ceilings.retain(|c| !c.breaks.is_empty() || (c.left - flat).abs() > 0.5 || (c.right - flat).abs() > 0.5);
    }

    /// After the ceiling height changed from `old`, move the points that were at that height.
    pub fn follow_ceiling(&mut self, old: f32) {
        let flat = self.ceiling();
        let follow = |h: &mut f32| {
            if (*h - old).abs() < 1.0 {
                *h = flat;
            }
        };
        for c in &mut self.ceilings {
            follow(&mut c.left);
            follow(&mut c.right);
            c.breaks.iter_mut().for_each(|b| follow(&mut b.height));
        }
    }

    /// Put breakpoints in order from the left corner and drop any past the end of their wall, so
    /// they match `profile` one for one.
    pub fn settle_breaks(&mut self) {
        for side in 0..4 {
            let len = self.wall_length(side);
            for c in self.ceilings.iter_mut().filter(|c| usize::from(c.wall) == side) {
                c.breaks.retain(|b| b.at > 0.0 && b.at < len);
                c.breaks.sort_by(|a, b| a.at.total_cmp(&b.at));
            }
        }
    }

    /// The lowest ceiling along a stretch of wall, from `u0` to `u1` from its left corner.
    pub fn headroom(&self, side: usize, u0: f32, u1: f32) -> f32 {
        lowest_between(&self.profile(side), u0, u1)
    }
}

impl Window {
    pub fn sill_height(&self) -> f32 {
        self.sill.unwrap_or(WINDOW_SILL)
    }
    pub fn tall(&self) -> f32 {
        self.height.unwrap_or(WINDOW_TALL)
    }
}

impl Fixture {
    /// The corner radius used unless one is entered.
    pub fn usual_radius(&self) -> f32 {
        (self.size.x.min(self.size.y) / 2.0 * 0.35).min(200.0)
    }
    /// Never more than half the shorter side.
    pub fn corner_radius(&self) -> f32 {
        self.radius.unwrap_or_else(|| self.usual_radius()).clamp(0.0, (self.size.x.min(self.size.y) / 2.0).max(0.0))
    }
    pub fn is_circle(&self) -> bool {
        self.shape == Shape::Ellipse && (self.size.x - self.size.y).abs() < 0.5
    }
    pub fn shape_label(&self) -> &'static str {
        if self.is_circle() {
            "Circle"
        } else {
            self.shape.label()
        }
    }
    pub fn tall(&self) -> f32 {
        self.height.unwrap_or_else(|| typical_heights(&self.name).0)
    }
    pub fn off_floor(&self) -> f32 {
        self.raise.unwrap_or_else(|| typical_heights(&self.name).1)
    }
}

/// Keep an entered height within bounds; nonsense counts as not entered.
fn clean_height(v: &mut Option<f32>, min: f32, max: f32) {
    *v = v.filter(|h| h.is_finite()).map(|h| h.clamp(min, max));
}

/// The lowest point of a ceiling line, given as (distance, height) points, from `u0` to `u1`.
pub fn lowest_between(p: &[(f32, f32)], u0: f32, u1: f32) -> f32 {
    let height_at = |u: f32| {
        let i = p.iter().position(|q| q.0 >= u).unwrap_or(p.len() - 1).max(1);
        let ((a, ha), (b, hb)) = (p[i - 1], p[i]);
        ha + (hb - ha) * ((u - a) / (b - a).max(1e-3)).clamp(0.0, 1.0)
    };
    p.iter().filter(|q| q.0 > u0 && q.0 < u1).map(|q| q.1).fold(height_at(u0).min(height_at(u1)), f32::min)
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
                // Each wall takes its ceiling along: the top wall becomes the right one, and so on.
                for w in &mut r.ceilings {
                    w.wall = (w.wall + 1) % 4;
                }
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
                clean_height(&mut r.height, 1000.0, 30_000.0);
                r.ceilings.truncate(4);
                for c in &mut r.ceilings {
                    c.wall = c.wall.min(3);
                    c.left = clean_len(c.left, 0.0, 30_000.0, CEILING);
                    c.right = clean_len(c.right, 0.0, 30_000.0, CEILING);
                    c.breaks.truncate(50);
                    for b in &mut c.breaks {
                        b.at = clean_len(b.at, 0.0, 200_000.0, 0.0);
                        b.height = clean_len(b.height, 0.0, 30_000.0, CEILING);
                    }
                }
            }
            Obj::Door(d) => {
                d.pos = clean_pos(d.pos);
                d.width = clean_len(d.width, 200.0, 10_000.0, 900.0);
                d.wall = clean_len(d.wall, 10.0, 2000.0, 200.0);
                d.angle = finite_or(d.angle, 0.0).rem_euclid(360.0);
                d.sweep = clean_len(d.sweep, 10.0, 180.0, 90.0);
                clean_height(&mut d.height, 500.0, 10_000.0);
            }
            Obj::Window(w) => {
                w.pos = clean_pos(w.pos);
                w.width = clean_len(w.width, 200.0, 20_000.0, 1200.0);
                w.wall = clean_len(w.wall, 10.0, 2000.0, 200.0);
                w.angle = finite_or(w.angle, 0.0).rem_euclid(360.0);
                w.panes = w.panes.clamp(1, 8);
                clean_height(&mut w.sill, 0.0, 20_000.0);
                clean_height(&mut w.height, 100.0, 20_000.0);
            }
            Obj::Fixture(f) => {
                f.pos = clean_pos(f.pos);
                f.size = vec2(clean_len(f.size.x, 50.0, 50_000.0, 1000.0), clean_len(f.size.y, 50.0, 50_000.0, 1000.0));
                f.angle = finite_or(f.angle, 0.0).rem_euclid(360.0);
                clean_text(&mut f.name, 120);
                clean_height(&mut f.height, 10.0, 20_000.0);
                clean_height(&mut f.raise, 0.0, 20_000.0);
                clean_height(&mut f.radius, 0.0, 25_000.0);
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
    /// Ceilings under this height count as low; `None` for the usual one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub low_ceiling: Option<f32>,
}

/// The on-disk document.
#[derive(Serialize, Deserialize)]
pub struct PlanFile {
    pub format: String,
    pub version: u32,
    #[serde(default)]
    pub units: crate::units::Units,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub low_ceiling: Option<f32>,
    pub objects: Vec<Obj>,
}

pub const FILE_FORMAT: &str = "fplanbuilder-plan";
/// Raise this when a plan file changes in a way that older versions of the app would lose.
pub const FILE_VERSION: u32 = 1;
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

    /// The height under which a ceiling counts as low.
    pub fn low_limit(&self) -> f32 {
        self.low_ceiling.unwrap_or(if self.units.is_imperial() { LOW_CEILING_IMPERIAL } else { LOW_CEILING })
    }

    pub fn bounds(&self) -> Option<Rect> {
        self.objects.iter().map(|o| o.bounds()).reduce(|a, b| a.union(b))
    }

    pub fn total_area_m2(&self) -> f32 {
        self.objects.iter().filter_map(|o| if let Obj::Room(r) = o { Some(r.area_m2()) } else { None }).sum()
    }

    pub fn to_json(&self) -> Result<String, String> {
        let f = PlanFile { format: FILE_FORMAT.into(), version: FILE_VERSION, units: self.units, low_ceiling: self.low_ceiling, objects: self.objects.clone() };
        serde_json::to_string_pretty(&f).map_err(|e| e.to_string())
    }

    pub fn from_json(text: &str) -> Result<Plan, String> {
        // Looked at first, because a newer file may not even read as one of ours.
        #[derive(Deserialize)]
        struct Head {
            format: String,
            version: u64,
        }
        if serde_json::from_str::<Head>(text).is_ok_and(|h| h.format == FILE_FORMAT && h.version > u64::from(FILE_VERSION)) {
            return Err("This plan was made by a newer version of Floor Plan Builder. Update the app to open it.".into());
        }
        let f: PlanFile = serde_json::from_str(text).map_err(|e| format!("Not a floor plan file: {e}"))?;
        if f.format != FILE_FORMAT {
            return Err("This file is not a floor plan made by this app.".into());
        }
        if f.objects.len() > MAX_OBJECTS {
            return Err("The plan has too many objects to open.".into());
        }
        let mut p = Plan { objects: f.objects, units: f.units, low_ceiling: f.low_ceiling };
        clean_height(&mut p.low_ceiling, 500.0, 5000.0);
        for o in &mut p.objects {
            o.sanitize();
        }
        Ok(p)
    }

    /// The model home the app opens with: three furnished rooms with every height entered and a
    /// bedroom ceiling that slopes down to a low wall. Designed in inches.
    pub fn sample() -> Plan {
        const WALL: f32 = 6.0;
        let mm = |inches: f32| inches * 25.4;
        let at = |x: f32, y: f32| pos2(mm(x), mm(y));
        let room = |x: f32, y: f32, w: f32, d: f32, name: &str, ceiling: f32| Room {
            pos: at(x, y),
            size: vec2(mm(w), mm(d)),
            wall: mm(WALL),
            name: name.into(),
            show_area: true,
            height: Some(mm(ceiling)),
            ceilings: Vec::new(),
        };
        let door = |x: f32, y: f32, width: f32, angle: f32, hinge_right: bool, swing_out: bool| {
            let (pos, width, wall) = (at(x, y), mm(width), mm(WALL));
            Obj::Door(Door { pos, width, wall, angle, style: DoorStyle::Single, hinge_right, swing_out, sweep: 90.0, height: Some(mm(80.0)) })
        };
        let window = |x: f32, y: f32, width: f32, angle: f32, sill: f32, height: f32| {
            let (pos, width, wall) = (at(x, y), mm(width), mm(WALL));
            Obj::Window(Window { pos, width, wall, angle, panes: 2, double_glazed: true, sill: Some(mm(sill)), height: Some(mm(height)) })
        };
        // Centre, width and depth on the plan, then height and height off the floor.
        let fix = |name: &str, shape: Shape, x: f32, y: f32, w: f32, d: f32, tall: f32, raise: f32| {
            let (pos, size) = (at(x, y), vec2(mm(w), mm(d)));
            Obj::Fixture(Fixture { pos, size, angle: 0.0, shape, name: name.into(), height: Some(mm(tall)), raise: Some(mm(raise)), radius: None })
        };

        // The bedroom's right-hand wall is low; the ceiling climbs to full height 4 feet in.
        let mut bedroom = room(276.0, 120.0, 192.0, 192.0, "Bedroom", 96.0);
        bedroom.set_corner(1, mm(60.0));
        bedroom.set_corner(2, mm(60.0));
        let across = bedroom.wall_length(0);
        bedroom.ceiling_entry(0).breaks.push(Break { at: across - mm(48.0), height: mm(96.0) });
        bedroom.ceiling_entry(2).breaks.push(Break { at: mm(48.0), height: mm(96.0) });

        use Shape::{Ellipse, Rect as Square, Rounded};
        Plan {
            units: crate::units::Units::FtIn,
            low_ceiling: None,
            objects: vec![
                Obj::Room(room(0.0, 0.0, 276.0, 312.0, "Living / Dining", 108.0)),
                Obj::Room(room(276.0, 0.0, 192.0, 120.0, "Bath", 96.0)),
                Obj::Room(bedroom),
                door(60.0, 0.0, 36.0, 0.0, false, false),
                door(276.0, 160.0, 32.0, 270.0, true, true),
                door(330.0, 120.0, 30.0, 0.0, false, false),
                window(80.0, 312.0, 60.0, 180.0, 30.0, 54.0),
                window(196.0, 312.0, 60.0, 180.0, 30.0, 54.0),
                window(372.0, 312.0, 60.0, 180.0, 36.0, 48.0),
                window(0.0, 210.0, 60.0, 270.0, 36.0, 48.0),
                window(468.0, 60.0, 36.0, 90.0, 48.0, 24.0),
                fix("Sofa", Rounded, 22.0, 210.0, 36.0, 84.0, 34.0, 0.0),
                fix("Coffee table", Rounded, 72.0, 210.0, 24.0, 48.0, 18.0, 0.0),
                fix("TV stand", Square, 264.0, 240.0, 18.0, 60.0, 24.0, 0.0),
                fix("Dining table", Square, 170.0, 70.0, 72.0, 40.0, 30.0, 0.0),
                fix("Chair", Rounded, 122.0, 70.0, 18.0, 18.0, 34.0, 0.0),
                fix("Chair", Rounded, 218.0, 70.0, 18.0, 18.0, 34.0, 0.0),
                fix("Bookcase", Square, 266.0, 60.0, 14.0, 48.0, 72.0, 0.0),
                fix("Bath tub", Rounded, 449.0, 62.0, 32.0, 66.0, 20.0, 0.0),
                fix("WC", Ellipse, 404.0, 17.0, 18.0, 28.0, 30.0, 0.0),
                fix("Vanity sink", Rounded, 354.0, 14.0, 36.0, 22.0, 34.0, 0.0),
                fix("Mirror", Square, 354.0, 4.0, 30.0, 2.0, 30.0, 46.0),
                fix("Towel cabinet", Square, 283.0, 66.0, 8.0, 24.0, 30.0, 48.0),
                fix("Linen shelves", Square, 436.0, 110.0, 36.0, 14.0, 60.0, 0.0),
                fix("Bed", Square, 425.0, 222.0, 80.0, 60.0, 24.0, 0.0),
                fix("Nightstand", Square, 456.0, 182.0, 18.0, 18.0, 24.0, 0.0),
                fix("Dresser", Square, 396.0, 133.0, 48.0, 20.0, 34.0, 0.0),
                fix("Wardrobe", Square, 291.0, 258.0, 24.0, 48.0, 72.0, 0.0),
                fix("Desk", Square, 372.0, 297.0, 48.0, 24.0, 30.0, 0.0),
                fix("Desk chair", Rounded, 372.0, 272.0, 18.0, 18.0, 34.0, 0.0),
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
            Obj::Room(Room { pos: pos2(0.0, 0.0), size: vec2(w, d), wall: 200.0, name: name.into(), show_area: true, height: None, ceilings: Vec::new() })
        };
        add("Square room 3 x 3 m", "Rooms", room(3000.0, 3000.0, "Room"));
        add("Square room 4 x 4 m", "Rooms", room(4000.0, 4000.0, "Room"));
        add("Bedroom 4 x 3.5 m", "Rooms", room(4000.0, 3500.0, "Bedroom"));
        add("Living room 6 x 4.5 m", "Rooms", room(6000.0, 4500.0, "Living"));
        add("Bathroom 2.5 x 2 m", "Rooms", room(2500.0, 2000.0, "Bath"));
        add("Hallway 1.2 x 4 m", "Rooms", room(1200.0, 4000.0, "Hall"));
        let door = |w: f32, style: DoorStyle| {
            Obj::Door(Door { pos: pos2(0.0, 0.0), width: w, wall: 200.0, angle: 0.0, style, hinge_right: false, swing_out: false, sweep: 90.0, height: None })
        };
        add("Door 900", "Doors", door(900.0, DoorStyle::Single));
        add("Door 800", "Doors", door(800.0, DoorStyle::Single));
        add("Wide door 1000", "Doors", door(1000.0, DoorStyle::Single));
        add("Double door 1600", "Doors", door(1600.0, DoorStyle::Double));
        add("Sliding door 1800", "Doors", door(1800.0, DoorStyle::Sliding));
        add("Open doorway 900", "Doors", door(900.0, DoorStyle::Opening));
        let window = |w: f32, panes: u32| {
            Obj::Window(Window { pos: pos2(0.0, 0.0), width: w, wall: 200.0, angle: 0.0, panes, double_glazed: true, sill: None, height: None })
        };
        add("Window 2000", "Windows", window(2000.0, 2));
        add("Window 1400", "Windows", window(1400.0, 2));
        add("Window 1000", "Windows", window(1000.0, 1));
        add("Picture window 3000", "Windows", window(3000.0, 3));
        let fix = |w: f32, d: f32, shape: Shape, name: &str| {
            Obj::Fixture(Fixture { pos: pos2(0.0, 0.0), size: vec2(w, d), angle: 0.0, shape, name: name.into(), height: None, raise: None, radius: None })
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

    /// A gallery file holding just this item, for sharing.
    pub fn single(item: &GalleryItem) -> Gallery {
        Gallery { format: GALLERY_FORMAT.into(), items: vec![item.clone()] }
    }

    /// Add items that are not here already. Returns how many were added and how many skipped.
    pub fn merge(&mut self, items: Vec<GalleryItem>) -> (usize, usize) {
        let (mut added, mut skipped) = (0, 0);
        for item in items {
            if self.items.iter().any(|i| i.name == item.name && i.category == item.category && i.obj == item.obj) {
                skipped += 1;
            } else {
                self.items.push(item);
                added += 1;
            }
        }
        (added, skipped)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_single_item_can_be_shared_and_is_not_added_twice() {
        let mut item = Gallery::defaults().items.into_iter().find(|i| i.name == "Sofa").unwrap();
        item.name = "Curved sofa".into();
        if let Obj::Fixture(f) = &mut item.obj {
            f.radius = Some(300.0);
        }
        let text = Gallery::single(&item).to_json().unwrap();
        let shared = Gallery::from_json(&text).unwrap();
        assert_eq!(shared.items, vec![item]);
        let mut mine = Gallery::defaults();
        assert_eq!(mine.merge(shared.items.clone()), (1, 0));
        assert_eq!(mine.merge(shared.items), (0, 1));
    }

    #[test]
    fn corner_radius_is_bounded_and_a_round_oval_is_a_circle() {
        let Some(Obj::Fixture(mut f)) = Gallery::defaults().items.into_iter().find(|i| i.name == "Round table").map(|i| i.obj) else { panic!() };
        assert!(f.is_circle());
        f.shape = Shape::Rounded;
        assert_eq!(f.corner_radius(), 175.0, "17.5% of the 1000 mm side");
        f.radius = Some(9000.0);
        assert_eq!(f.corner_radius(), 500.0);
        assert!(!f.is_circle());
    }

    #[test]
    fn ceiling_runs_straight_between_breakpoints() {
        let room = Room {
            pos: pos2(0.0, 0.0),
            size: vec2(4100.0, 3100.0),
            wall: 100.0,
            name: "A".into(),
            show_area: true,
            height: Some(2400.0),
            ceilings: vec![WallCeiling { wall: 0, left: 1200.0, right: 2400.0, breaks: vec![Break { at: 1000.0, height: 2400.0 }] }],
        };
        assert_eq!(room.profile(0), vec![(0.0, 1200.0), (1000.0, 2400.0), (4000.0, 2400.0)]);
        assert_eq!(room.headroom(0, 500.0, 2000.0), 1800.0);
        assert_eq!(room.headroom(0, 1500.0, 2000.0), 2400.0);
        assert_eq!(room.profile(2), vec![(0.0, 2400.0), (4000.0, 2400.0)]);
    }

    #[test]
    fn turning_a_room_takes_its_ceiling_along() {
        let Some(mut o) = Plan::sample().objects.into_iter().find(|o| matches!(o, Obj::Room(r) if !r.ceilings.is_empty())) else { panic!("a sloped room") };
        if let Obj::Room(r) = &mut o {
            r.size.x += 1000.0;
        }
        let walls = |o: &Obj| -> Vec<_> { if let Obj::Room(r) = o { (0..4).map(|s| r.profile(s)).collect() } else { Vec::new() } };
        let (start, before) = (o.clone(), walls(&o));
        o.rotate90();
        let after = walls(&o);
        for side in 0..4 {
            assert_eq!(after[(side + 1) % 4], before[side], "wall {side}");
        }
        (0..3).for_each(|_| o.rotate90());
        assert_eq!(walls(&o), walls(&start), "four quarter turns");
    }

    #[test]
    fn a_plan_from_a_newer_version_is_refused() {
        let newer = r#"{"format":"fplanbuilder-plan","version":2,"objects":[{"type":"Stairs"}]}"#;
        assert!(Plan::from_json(newer).is_err_and(|e| e.contains("newer version")));
        assert!(Plan::from_json(&Plan::sample().to_json().expect("saves")).is_ok());
    }

    #[test]
    fn old_plans_open_and_stay_free_of_guessed_heights() {
        let text = r#"{"format":"fplanbuilder-plan","version":1,"units":"FtIn","objects":[
            {"type":"Room","pos":{"x":0,"y":0},"size":{"x":4000,"y":3000},"wall":100,"name":"A","show_area":true}]}"#;
        let plan = Plan::from_json(text).expect("opens");
        let Obj::Room(r) = &plan.objects[0] else { panic!("a room") };
        assert_eq!((r.height, r.ceiling()), (None, CEILING));
        assert!(!plan.to_json().expect("saves").contains("height"));
    }
}
