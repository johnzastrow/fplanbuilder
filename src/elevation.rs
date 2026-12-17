//! Side views of a room's walls: each wall as seen by someone standing in the room facing it,
//! with its doors, windows and the furniture standing against it.

use crate::model::{lowest_between, Obj, Plan, Room};
use crate::pdf::{self, Align, Page};
use crate::sheet::{self, dimension, label_item, spread, DIM_SIZE};
use crate::units::Units;
use egui::{pos2, vec2, Color32, Pos2, Rect};

/// Furniture this close to a wall (mm) counts as standing against it.
const AGAINST: f32 = 305.0;

const INK: Color32 = Color32::from_rgb(0x20, 0x24, 0x2a);
const WALL: Color32 = Color32::from_rgb(0x55, 0x58, 0x5e);
const DIM: Color32 = Color32::from_rgb(0x00, 0x6f, 0x8a);
const WINDOW: Color32 = Color32::from_rgb(0x1f, 0x4f, 0xc8);
const DOOR: Color32 = Color32::from_rgb(0x1b, 0x7a, 0x3a);
const TOO_TALL: Color32 = Color32::from_rgb(0xb4, 0x23, 0x18);

/// Room edges in order, as they are named in the report.
pub const WALLS: [&str; 4] = ["Top", "Right", "Bottom", "Left"];

/// Something on a wall view: left and right from the viewer's left corner, bottom and top from the floor.
pub struct Part {
    pub u0: f32,
    pub u1: f32,
    pub z0: f32,
    pub z1: f32,
    /// A height that nobody has entered yet.
    pub assumed: bool,
    pub kind: Kind,
}

pub enum Kind {
    Door,
    Window,
    /// Number, name, distance from the wall, and whether it is too tall for the ceiling there.
    Furniture(usize, String, f32, bool),
}

pub struct View {
    pub side: usize,
    pub width: f32,
    /// Ceiling height along the wall: (distance from the left corner, height).
    pub profile: Vec<(f32, f32)>,
    /// Height of the flat part.
    pub ceiling: f32,
    pub ceiling_assumed: bool,
    pub parts: Vec<Part>,
}

impl View {
    /// The highest thing drawn: ceiling or anything on the wall.
    pub fn tallest(&self) -> f32 {
        let highest = self.profile.iter().map(|p| p.1).fold(0.0, f32::max);
        self.parts.iter().map(|p| p.z1).fold(highest, f32::max)
    }
}

pub fn view(plan: &Plan, room: &Room, side: usize) -> View {
    let inner = sheet::interior(room);
    let width = if side.is_multiple_of(2) { inner.width() } else { inner.height() };
    // Distance from the viewer's left corner: facing the bottom or left wall turns the plan round.
    let along = |p: Pos2| match side {
        0 => p.x - inner.min.x,
        1 => p.y - inner.min.y,
        2 => inner.max.x - p.x,
        _ => inner.max.y - p.y,
    };
    let mut parts = Vec::new();
    for o in &plan.objects {
        let (pos, w, z0, z1, assumed, kind) = match o {
            Obj::Door(d) => (d.pos, d.width, 0.0, d.head(), d.height.is_none(), Kind::Door),
            Obj::Window(w) => (w.pos, w.width, w.sill_height(), w.sill_height() + w.tall(), w.height.is_none() || w.sill.is_none(), Kind::Window),
            _ => continue,
        };
        if sheet::edge_of(room, pos) == Some(side) {
            let c = along(pos);
            parts.push(Part { u0: (c - w / 2.0).clamp(0.0, width), u1: (c + w / 2.0).clamp(0.0, width), z0, z1, assumed, kind });
        }
    }
    for it in sheet::items(plan, room) {
        let f = it.footprint;
        let gap = match side {
            0 => f.min.y - inner.min.y,
            1 => inner.max.x - f.max.x,
            2 => inner.max.y - f.max.y,
            _ => f.min.x - inner.min.x,
        };
        if gap > AGAINST {
            continue;
        }
        let (a, b) = if side.is_multiple_of(2) { (along(f.min), along(f.max)) } else { (along(pos2(0.0, f.min.y)), along(pos2(0.0, f.max.y))) };
        let fx = it.fixture;
        parts.push(Part {
            u0: a.min(b).clamp(0.0, width),
            u1: a.max(b).clamp(0.0, width),
            z0: fx.off_floor(),
            z1: fx.off_floor() + fx.tall(),
            assumed: fx.height.is_none(),
            kind: Kind::Furniture(
                it.number,
                fx.name.clone(),
                gap,
                fx.off_floor() + fx.tall() > room.headroom(side, a.min(b).max(0.0), a.max(b).min(width)) + 1.0,
            ),
        });
    }
    let profile = room.profile(side);
    View { side, width, profile, ceiling: room.ceiling(), ceiling_assumed: room.height.is_none(), parts }
}

// Space around a wall drawing, in points.
const LEFT: f32 = 30.0;
const RIGHT: f32 = 42.0;
const TOP: f32 = 34.0;
const BOTTOM: f32 = 40.0;

/// The most points per millimetre at which `view` fits a cell of this size.
pub fn scale_for(view: &View, cell: egui::Vec2) -> f32 {
    let tallest = view.tallest();
    ((cell.x - LEFT - RIGHT) / view.width.max(1.0)).min((cell.y - TOP - BOTTOM) / tallest.max(1.0)).max(1e-6)
}

fn outline(page: &mut Page, r: Rect, width: f32, color: Color32) {
    page.stroke(&[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()], width, color, true);
}

/// Draw one wall into `cell` at `scale` points per millimetre.
pub fn draw(page: &mut Page, cell: Rect, scale: f32, tallest: f32, view: &View, u: Units, mono: bool) {
    let ink = |c: Color32| if mono { Color32::BLACK } else { c };
    let w = view.width * scale;
    let start = view.profile.first().map_or(view.ceiling, |p| p.1);
    let end = view.profile.last().map_or(view.ceiling, |p| p.1);
    let highest = view.profile.iter().map(|p| p.1).fold(0.0, f32::max);
    let left = cell.center().x - w / 2.0;
    let spare = (cell.height() - TOP - BOTTOM - tallest * scale).max(0.0);
    let cell = cell.shrink2(vec2(0.0, spare / 2.0));
    let floor = cell.max.y - BOTTOM;
    let at = |mm_u: f32, mm_z: f32| pos2(left + mm_u * scale, floor - mm_z * scale);
    let rect = |p: &Part| Rect::from_min_max(at(p.u0, p.z1), at(p.u1, p.z0));
    let star = |assumed: bool| if assumed { "*" } else { "" };

    let title = format!("{} wall, as you face it", WALLS[view.side]);
    page.text(cell.center().x, cell.min.y + 9.0, 10.0, true, INK, Align::Center, &title);
    let wall = Rect::from_min_max(at(0.0, highest), at(view.width, 0.0));
    let mut shape: Vec<Pos2> = view.profile.iter().map(|(u, z)| at(*u, *z)).collect();
    shape.extend([at(view.width, 0.0), at(0.0, 0.0)]);
    page.stroke(&shape, 1.0, ink(WALL), true);
    page.line(pos2(wall.min.x - 8.0, floor), pos2(wall.max.x + 8.0, floor), 2.0, ink(WALL));

    for p in &view.parts {
        let r = rect(p);
        if !matches!(p.kind, Kind::Furniture(..)) && p.z1 > lowest_between(&view.profile, p.u0, p.u1) + 1.0 {
            page.text(r.center().x, r.max.y - 5.0, 7.5, true, ink(TOO_TALL), Align::Center, "crosses the ceiling");
        }
        match p.kind {
            Kind::Door => outline(page, r, 1.2, ink(DOOR)),
            Kind::Window => {
                outline(page, r, 1.2, ink(WINDOW));
                page.line(r.center_top(), r.center_bottom(), 0.6, ink(WINDOW));
            }
            Kind::Furniture(..) => {}
        }
    }
    // Pieces further from the wall are nearer the viewer, so they are drawn last.
    let mut furniture: Vec<(&Part, usize, &str, f32, bool)> =
        view.parts.iter().filter_map(|p| if let Kind::Furniture(n, name, gap, tall) = &p.kind { Some((p, *n, name.as_str(), *gap, *tall)) } else { None }).collect();
    furniture.sort_by(|a, b| a.3.total_cmp(&b.3));
    for (p, number, name, _, too_tall) in furniture {
        let r = rect(p);
        page.rect_fill(r, Color32::WHITE);
        outline(page, r, if too_tall { 1.8 } else { 0.8 }, ink(if too_tall { TOO_TALL } else { INK }));
        if too_tall {
            page.text(r.center().x, r.min.y - 3.0, 7.5, true, ink(TOO_TALL), Align::Center, "too tall for the ceiling here");
        }
        let size = format!("{} x {}{}", u.dim(p.u1 - p.u0), u.dim(p.z1 - p.z0), star(p.assumed));
        label_item(page, r, wall.center(), number, name, &size, ink(INK));
    }
    // Opening names sit near the top of the opening, above most furniture.
    for p in &view.parts {
        let r = rect(p);
        let mut lines = vec![format!("{} x {}{}", u.dim(p.u1 - p.u0), u.dim(p.z1 - p.z0), star(p.assumed))];
        match p.kind {
            Kind::Door => lines.insert(0, "Doorway".to_string()),
            Kind::Window => {
                lines.insert(0, "Window".to_string());
                lines.push(format!("sill {}{}", u.dim(p.z0), star(p.assumed)));
            }
            Kind::Furniture(..) => continue,
        }
        for (i, line) in lines.iter().enumerate() {
            if pdf::text_width(line, 8.0, false) + 4.0 <= r.width() {
                page.text(r.center().x, r.min.y + 11.0 + i as f32 * 9.5, 8.0, false, ink(INK), Align::Center, line);
            }
        }
    }

    // Widths along the floor: corner, opening, corner; then the whole wall.
    let mut stops = vec![0.0, view.width];
    for p in view.parts.iter().filter(|p| !matches!(p.kind, Kind::Furniture(..))) {
        stops.extend([p.u0, p.u1]);
    }
    let chained = stops.len() > 2;
    if chained {
        stops.sort_by(f32::total_cmp);
        let parts: Vec<(f32, f32)> = stops.windows(2).filter(|s| s[1] - s[0] >= 3.0).map(|s| (s[0], s[1])).collect();
        let wanted: Vec<(f32, f32)> =
            parts.iter().map(|(a, b)| (at((a + b) / 2.0, 0.0).x, pdf::text_width(&u.dim(b - a), DIM_SIZE, false))).collect();
        for ((a, b), x) in parts.iter().zip(spread(&wanted)) {
            let y = floor + 13.0;
            dimension(page, pos2(at(*a, 0.0).x, y), pos2(at(*b, 0.0).x, y), Some(floor + 1.0), ink(DIM), &u.dim(b - a), true, Some(x));
        }
    }
    let y = floor + if chained { 31.0 } else { 13.0 };
    dimension(page, pos2(left, y), pos2(left + w, y), Some(floor + 1.0), ink(DIM), &u.dim(view.width), true, None);

    // Ceiling height at each corner.
    let flat_star = star(view.ceiling_assumed);
    let corner = |h: f32| format!("{}{}", u.dim(h), if (h - view.ceiling).abs() < 1.0 { flat_star } else { "" });
    let x = wall.min.x - 13.0;
    dimension(page, pos2(x, at(0.0, start).y), pos2(x, floor), Some(wall.min.x - 1.0), ink(DIM), &corner(start), false, None);
    // Each breakpoint: a dashed drop to the floor with its height, and its place along the top.
    if view.profile.len() > 2 {
        for (place, height) in &view.profile[1..view.profile.len() - 1] {
            let top = at(*place, *height);
            let mut y = top.y;
            while y < floor {
                page.line(pos2(top.x, y), pos2(top.x, (y + 4.0).min(floor)), 0.4, ink(DIM));
                y += 7.0;
            }
            if (height - start).abs() > 1.0 && (height - end).abs() > 1.0 {
                page.text_up(top.x - 2.5, top.y + 34.0, DIM_SIZE, ink(DIM), &u.dim(*height));
            }
        }
        let wanted: Vec<(f32, f32)> = view
            .profile
            .windows(2)
            .map(|s| (at((s[0].0 + s[1].0) / 2.0, 0.0).x, pdf::text_width(&u.dim(s[1].0 - s[0].0), DIM_SIZE, false)))
            .collect();
        let y = wall.min.y - 8.0;
        for (s, x) in view.profile.windows(2).zip(spread(&wanted)) {
            dimension(page, pos2(at(s[0].0, 0.0).x, y), pos2(at(s[1].0, 0.0).x, y), None, ink(DIM), &u.dim(s[1].0 - s[0].0), false, Some(x));
        }
    }
    // Heights of the first window (or else the first doorway) on the right.
    let first = |window: bool| view.parts.iter().find(|p| matches!((&p.kind, window), (Kind::Window, true) | (Kind::Door, false)));
    let opening = first(true).or_else(|| first(false));
    // The right corner's height, outside any chain of opening heights.
    if (end - start).abs() > 1.0 {
        let x = wall.max.x + if opening.is_some() { 29.0 } else { 13.0 };
        dimension(page, pos2(x, at(0.0, end).y), pos2(x, floor), Some(wall.max.x + 1.0), ink(DIM), &corner(end), true, None);
    }
    if let Some(p) = opening {
        let x = wall.max.x + 13.0;
        let mut marks = vec![0.0, p.z0, p.z1, end.max(p.z1)];
        marks.dedup_by(|a, b| (*a - *b).abs() < 3.0);
        for m in marks.windows(2) {
            let text = format!("{}{}", u.dim(m[1] - m[0]), star(p.assumed));
            dimension(page, pos2(x, at(0.0, m[1]).y), pos2(x, at(0.0, m[0]).y), Some(wall.max.x + 1.0), ink(DIM), &text, true, None);
        }
    }
}

/// Two walls to a page, stacked or side by side, whichever draws them larger. They share a scale.
pub fn layout(area: Rect, a: &View, b: &View) -> ([Rect; 2], f32) {
    let gap = 12.0;
    let stacked = vec2(area.width(), (area.height() - gap) / 2.0);
    let beside = vec2((area.width() - gap) / 2.0, area.height());
    let fit = |cell: egui::Vec2| scale_for(a, cell).min(scale_for(b, cell));
    let (cell, step) = if fit(stacked) >= fit(beside) { (stacked, vec2(0.0, stacked.y + gap)) } else { (beside, vec2(beside.x + gap, 0.0)) };
    ([Rect::from_min_size(area.min, cell), Rect::from_min_size(area.min + step, cell)], fit(cell))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Break, Fixture, Shape, WallCeiling, Window};

    fn plan() -> (Plan, Room) {
        let room = Room { pos: pos2(0.0, 0.0), size: vec2(4100.0, 3100.0), wall: 100.0, name: "A".into(), show_area: true, height: None, ceilings: Vec::new() };
        let shelf = Fixture { pos: pos2(550.0, 250.0), size: vec2(1000.0, 400.0), angle: 0.0, shape: Shape::Rect, name: "Tall Shelves".into(), height: None, raise: None, radius: None };
        let window = Window { pos: pos2(1050.0, 3100.0), width: 1000.0, wall: 100.0, angle: 180.0, panes: 2, double_glazed: true, sill: None, height: Some(1000.0) };
        (Plan { objects: vec![Obj::Room(room.clone()), Obj::Fixture(shelf), Obj::Window(window)], ..Default::default() }, room)
    }

    #[test]
    fn bottom_wall_is_seen_the_other_way_round() {
        let (plan, room) = plan();
        let v = view(&plan, &room, 2);
        let w = &v.parts[0];
        // 1000 mm window centred 1000 mm from the plan's left inside face is near the viewer's right.
        assert!((w.u0 - 2500.0).abs() < 0.1 && (w.u1 - 3500.0).abs() < 0.1, "{} {}", w.u0, w.u1);
        assert!(w.assumed, "the sill has not been entered");
    }

    #[test]
    fn the_ceiling_shapes_a_wall_and_flags_tall_furniture() {
        let (mut plan, mut room) = plan();
        room.ceilings = vec![WallCeiling { wall: 0, left: 1200.0, right: 2400.0, breaks: vec![Break { at: 2000.0, height: 2400.0 }] }];
        plan.objects[0] = Obj::Room(room.clone());
        let top = view(&plan, &room, 0);
        assert_eq!(top.profile.len(), 3);
        assert!(top.parts.iter().any(|p| matches!(p.kind, Kind::Furniture(_, _, _, true))), "6 ft shelves under the slope");
    }

    #[test]
    fn everything_in_the_model_home_fits_under_its_ceilings() {
        let plan = Plan::sample();
        for o in &plan.objects {
            let Obj::Room(room) = o else { continue };
            assert!((0..4).all(|c| room.corner_agrees(c)));
            for side in 0..4 {
                let v = view(&plan, room, side);
                for p in &v.parts {
                    assert!(!p.assumed, "{}: every height is entered", room.name);
                    assert!(p.z1 <= lowest_between(&v.profile, p.u0, p.u1) + 1.0, "{} wall {side}", room.name);
                }
            }
        }
    }

    #[test]
    fn only_furniture_by_the_wall_is_shown() {
        let (plan, room) = plan();
        assert_eq!(view(&plan, &room, 0).parts.len(), 1, "shelves stand against the top wall");
        assert_eq!(view(&plan, &room, 3).parts.len(), 1, "and against the left wall");
        assert!(view(&plan, &room, 1).parts.is_empty());
    }
}
