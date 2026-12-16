//! The dimensioned room drawing used by the report: furniture labelled with its size, door and
//! window positions along each wall, interior sizes, and the main stretches of open floor.
//! Every measurement is taken inside the walls, which is what a tape measure reads.

use crate::draw::{self, Palette, Show};
use crate::model::{seg_dist, Fixture, Obj, Plan, Room};
use crate::pdf::{self, Align, Page, PageSink};
use crate::units::Units;
use egui::{pos2, vec2, Color32, Pos2, Rect};

/// Open floor narrower than this (mm) is not called out.
const MIN_GAP: f32 = 300.0;
const MAX_CLEARANCES: usize = 4;

const DIM: Color32 = Color32::from_rgb(0x00, 0x6f, 0x8a);
const OPEN: Color32 = Color32::from_rgb(0xb4, 0x53, 0x09);
const INK: Color32 = Color32::from_rgb(0x20, 0x24, 0x2a);

/// The floor inside a room's walls.
pub fn interior(r: &Room) -> Rect {
    let h = vec2(r.wall, r.wall) * 0.5;
    Rect::from_min_max(r.pos + h, r.pos + r.size - h)
}

/// A piece of furniture standing in the room.
pub struct Item<'a> {
    /// Number shared by the drawing and the lists: its place among all furniture in the plan.
    pub number: usize,
    pub fixture: &'a Fixture,
    /// The floor it covers, as drawn (turned pieces swap width and depth).
    pub footprint: Rect,
}

pub fn items<'a>(plan: &'a Plan, room: &Room) -> Vec<Item<'a>> {
    let inside = Rect::from_min_size(room.pos, room.size);
    plan.objects
        .iter()
        .filter_map(|o| if let Obj::Fixture(f) = o { Some((o, f)) } else { None })
        .enumerate()
        .filter(|(_, (_, f))| inside.contains(f.pos))
        .map(|(i, (o, f))| Item { number: i + 1, fixture: f, footprint: o.bounds() })
        .collect()
}

/// Which wall of a room a door or window sits in, and where.
pub struct OnWall {
    pub wall: &'static str,
    /// Interior corner (left for top and bottom walls, top for side walls) to the opening.
    pub from_corner: f32,
}

const WALL_NAMES: [&str; 4] = ["Top", "Right", "Bottom", "Left"];

pub fn edge_of(room: &Room, p: Pos2) -> Option<usize> {
    room.edges().iter().position(|e| seg_dist(p, e.a, e.b).0 <= e.t / 2.0 + 5.0)
}

pub fn on_wall(room: &Room, pos: Pos2, width: f32) -> Option<OnWall> {
    let side = edge_of(room, pos)?;
    let inner = interior(room);
    let from_corner = if side % 2 == 0 { pos.x - width / 2.0 - inner.min.x } else { pos.y - width / 2.0 - inner.min.y };
    Some(OnWall { wall: WALL_NAMES[side], from_corner: from_corner.max(0.0) })
}

/// A straight stretch of open floor, from one thing to the next.
#[derive(Debug, Clone, Copy)]
pub struct Gap {
    pub a: Pos2,
    pub b: Pos2,
    /// Length of the face-to-face overlap: the longer, the more the gap matters.
    span: f32,
}

impl Gap {
    pub fn len(&self) -> f32 {
        (self.b - self.a).length()
    }
}

/// The main gaps between furniture, and between furniture and walls.
pub fn clearances(inner: Rect, boxes: &[Rect]) -> Vec<Gap> {
    let mut found: Vec<(usize, usize, bool, Gap)> = Vec::new();
    for (i, b) in boxes.iter().enumerate() {
        for (horizontal, forward) in [(true, true), (true, false), (false, true), (false, false)] {
            // Work along one axis: `along` is the direction of the gap, `across` the face.
            let along = |r: &Rect| if horizontal { (r.min.x, r.max.x) } else { (r.min.y, r.max.y) };
            let across = |r: &Rect| if horizontal { (r.min.y, r.max.y) } else { (r.min.x, r.max.x) };
            let (near, far) = along(b);
            let face = if forward { far } else { near };
            let (lo, hi) = (across(b).0.max(across(&inner).0), across(b).1.min(across(&inner).1));
            let wall = if forward { along(&inner).1 } else { along(&inner).0 };
            let mut hit = (if forward { wall - face } else { face - wall }, usize::MAX - usize::from(forward), lo, hi);
            for (j, other) in boxes.iter().enumerate() {
                let (olo, ohi) = (across(other).0.max(lo), across(other).1.min(hi));
                // A piece that overlaps the face and carries on past it blocks the way: no gap there.
                let beyond = if forward { along(other).1 > face + 1.0 } else { along(other).0 < face - 1.0 };
                let dist = if forward { along(other).0 - face } else { face - along(other).1 };
                let dist = dist.max(0.0);
                if j != i && ohi - olo > 50.0 && beyond && dist < hit.0 {
                    hit = (dist, j, olo, ohi);
                }
            }
            let (dist, j, lo, hi) = hit;
            if dist < MIN_GAP || hi - lo <= 50.0 {
                continue;
            }
            let mid = (lo + hi) / 2.0;
            let (from, to) = if forward { (face, face + dist) } else { (face - dist, face) };
            let (a, c) = if horizontal { (pos2(from, mid), pos2(to, mid)) } else { (pos2(mid, from), pos2(mid, to)) };
            let key = (i.min(j), i.max(j), horizontal);
            if !found.iter().any(|f| (f.0, f.1, f.2) == key) {
                found.push((key.0, key.1, key.2, Gap { a, b: c, span: hi - lo }));
            }
        }
    }
    found.sort_by(|a, b| b.3.span.total_cmp(&a.3.span).then(b.3.len().total_cmp(&a.3.len())));
    let mut out: Vec<Gap> = Vec::new();
    for (_, _, _, g) in found {
        // Skip a line that nearly repeats one already chosen.
        let near = out.iter().any(|o| {
            let horizontal = (g.a.y - g.b.y).abs() < 1.0;
            let same_way = horizontal == ((o.a.y - o.b.y).abs() < 1.0);
            let close = if horizontal { (o.a.y - g.a.y).abs() < 600.0 && (o.a.x - g.a.x).abs() < 600.0 } else { (o.a.x - g.a.x).abs() < 600.0 && (o.a.y - g.a.y).abs() < 600.0 };
            same_way && close
        });
        if !near && out.len() < MAX_CLEARANCES {
            out.push(g);
        }
    }
    out
}

pub const DIM_SIZE: f32 = 7.5;

/// A dimension between two points on a horizontal or vertical line, with its label.
/// `ext` is where the extension lines start (the thing measured). The label sits above or left
/// of the line, or below or right of it when `after`; `along` moves it off the middle.
#[allow(clippy::too_many_arguments)]
pub fn dimension(page: &mut Page, a: Pos2, b: Pos2, ext: Option<f32>, color: Color32, text: &str, after: bool, along: Option<f32>) {
    let vertical = (a.x - b.x).abs() < (a.y - b.y).abs();
    let tick = vec2(2.5, -2.5);
    page.line(a, b, 0.6, color);
    for p in [a, b] {
        page.line(p - tick, p + tick, 0.9, color);
        if let Some(e) = ext {
            let from = if vertical { pos2(e, p.y) } else { pos2(p.x, e) };
            page.line(from, p, 0.3, color);
        }
    }
    let mid = a + (b - a) * 0.5;
    // Distance from the line to the text baseline on the chosen side.
    let below = DIM_SIZE * 0.72 + 2.5;
    if vertical {
        page.text_up(mid.x + if after { below } else { -2.5 }, along.unwrap_or(mid.y), DIM_SIZE, color, text);
    } else {
        page.text(along.unwrap_or(mid.x), mid.y + if after { below } else { -2.5 }, DIM_SIZE, false, color, Align::Center, text);
    }
}

/// Centres for a row of labels, each as near its own middle as it can be without overlapping.
/// `labels` holds (wanted centre, width), in order along the line.
pub fn spread(labels: &[(f32, f32)]) -> Vec<f32> {
    const PAD: f32 = 3.0;
    let mut at: Vec<f32> = labels.iter().map(|l| l.0).collect();
    for _ in 0..50 {
        let mut moved = false;
        for i in 1..at.len() {
            let need = (labels[i - 1].1 + labels[i].1) / 2.0 + PAD - (at[i] - at[i - 1]);
            if need > 0.1 {
                at[i - 1] -= need / 2.0;
                at[i] += need / 2.0;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    at
}

/// A line of text placed by its centre, turned to read upwards when `up`.
fn centred(page: &mut Page, c: Pos2, size: f32, color: Color32, up: bool, text: &str) {
    if up {
        page.text_up(c.x + size * 0.35, c.y, size, color, text);
    } else {
        page.text(c.x, c.y + size * 0.35, size, false, color, Align::Center, text);
    }
}

/// Write the number, name and size inside a piece of furniture, as much as fits.
pub fn label_item(page: &mut Page, r: Rect, room_mid: Pos2, number: usize, name: &str, size_text: &str, color: Color32) {
    let full = vec![format!("{number}. {name}"), size_text.to_string()];
    let short = vec![number.to_string(), size_text.to_string()];
    let id = vec![number.to_string()];
    for lines in [&full, &short, &id] {
        for size in [10.0f32, 9.0, 8.0, 7.0, 6.0] {
            let wide = lines.iter().map(|l| pdf::text_width(l, size, false)).fold(0.0, f32::max) + 4.0;
            let tall = lines.len() as f32 * size * 1.2 + 1.0;
            for up in [false, true] {
                let (w, h) = if up { (r.height(), r.width()) } else { (r.width(), r.height()) };
                if wide > w || tall > h {
                    continue;
                }
                let step = size * 1.2;
                let first = -(lines.len() as f32 - 1.0) * step / 2.0;
                for (i, line) in lines.iter().enumerate() {
                    let off = first + i as f32 * step;
                    let at = if up { r.center() + vec2(off, 0.0) } else { r.center() + vec2(0.0, off) };
                    centred(page, at, size, color, up, line);
                }
                return;
            }
        }
    }
    // Too thin for any text: put the number beside it, on the side facing the middle of the room.
    let c = r.center();
    let at = if r.width() >= r.height() {
        pos2(c.x, if c.y < room_mid.y { r.max.y + 6.0 } else { r.min.y - 6.0 })
    } else {
        pos2(if c.x < room_mid.x { r.max.x + 6.0 } else { r.min.x - 6.0 }, c.y)
    };
    centred(page, at, 7.0, color, false, &number.to_string());
}

/// Write a name inside a piece of furniture, turned if need be; left out when it can't fit.
pub fn name_item(page: &mut Page, r: Rect, name: &str, color: Color32) {
    for size in [10.0f32, 9.0, 8.0, 7.0, 6.0] {
        for up in [false, true] {
            let (w, h) = if up { (r.height(), r.width()) } else { (r.width(), r.height()) };
            if pdf::text_width(name, size, false) + 4.0 <= w && size * 1.2 + 1.0 <= h {
                centred(page, r.center(), size, color, up, name);
                return;
            }
        }
    }
}

/// The largest drawing of a room that fits `area`: points per world millimetre, and where the
/// world origin lands. Each side keeps only the space its own dimension lines and doors need.
pub fn fit(area: Rect, plan: &Plan, room: &Room, show: &Show) -> (f32, Pos2) {
    // Sides in wall order: top, right, bottom, left.
    let mut chained = [false; 4];
    let mut reach = [0.0f32; 4];
    for o in &plan.objects {
        match o {
            Obj::Door(d) => {
                if let Some(side) = edge_of(room, d.pos) {
                    chained[side] |= show.doors;
                    // How far the leaf reaches outside this room.
                    let outside = o.bounds();
                    let outer = Rect::from_min_size(room.pos, room.size).expand(room.wall / 2.0);
                    let past = [outer.min.y - outside.min.y, outside.max.x - outer.max.x, outside.max.y - outer.max.y, outer.min.x - outside.min.x];
                    reach[side] = reach[side].max(past[side]).max(0.0);
                    let _ = d;
                }
            }
            Obj::Window(w) => {
                if let Some(side) = edge_of(room, w.pos) {
                    chained[side] |= show.windows;
                }
            }
            _ => {}
        }
    }
    // Top and left always carry the room's overall size; a chain adds a second line.
    let text: [f32; 4] = std::array::from_fn(|side| {
        if !show.dimensions {
            4.0
        } else if side == 0 || side == 3 {
            if chained[side] { 43.0 } else { 24.0 }
        } else if chained[side] {
            24.0
        } else {
            4.0
        }
    });
    let size = room.size + vec2(room.wall, room.wall);
    let mut m = text;
    let mut scale = 1e-6f32;
    // A door's reach depends on the scale, which depends on the margins: settle it in a few passes.
    for _ in 0..8 {
        scale = ((area.width() - m[1] - m[3]) / size.x).min((area.height() - m[0] - m[2]) / size.y).max(1e-6);
        m = std::array::from_fn(|side| text[side].max(reach[side] * scale + 4.0));
    }
    let middle = area.center() + vec2(m[3] - m[1], m[0] - m[2]) * 0.5;
    (scale, middle - (room.pos + room.size * 0.5).to_vec2() * scale)
}

/// Draw one room into `area`, as large as it will go.
#[allow(clippy::too_many_arguments)]
pub fn draw_room(page: &mut Page, area: Rect, plan: &Plan, room: &Room, show: &Show, mono: bool) {
    let u: Units = show.units;
    let (scale, origin) = fit(area, plan, room, show);
    let tf = |p: Pos2| origin + p.to_vec2() * scale;
    let (dim, open, ink) = if mono { (Color32::BLACK, Color32::from_gray(90), Color32::BLACK) } else { (DIM, OPEN, INK) };
    let inner = interior(room);
    let in_pt = Rect::from_min_max(tf(inner.min), tf(inner.max));
    let found = items(plan, room);
    let around = Rect::from_min_size(room.pos, room.size);
    let here: Vec<Obj> = plan
        .objects
        .iter()
        .filter(|o| match o {
            Obj::Room(r) => r == room,
            Obj::Door(d) => edge_of(room, d.pos).is_some(),
            Obj::Window(w) => edge_of(room, w.pos).is_some(),
            _ => around.contains(o.center()),
        })
        .cloned()
        .collect();

    page.clip(area);
    {
        let pictures = Show { furniture_names: false, room_names: false, areas: false, ..*show };
        let mut sink = PageSink { page: &mut *page, origin, scale, pt_per_px: 0.55, mono };
        draw::draw_plan(&mut sink, &here, &Palette::paper(), &pictures);
    }

    if show.furniture {
        for it in &found {
            let r = Rect::from_min_max(tf(it.footprint.min), tf(it.footprint.max));
            let size_text = format!("{} x {}", u.dim(it.footprint.width()), u.dim(it.footprint.height()));
            let name = if show.furniture_names { it.fixture.name.as_str() } else { "" };
            label_item(page, r, in_pt.center(), it.number, name, &size_text, ink);
        }
    }

    if show.dimensions {
        // Doors and windows along each wall: corner, opening, corner.
        let openings: Vec<(Pos2, f32)> = plan
            .objects
            .iter()
            .filter_map(|o| match o {
                Obj::Door(d) if show.doors => Some((d.pos, d.width)),
                Obj::Window(w) if show.windows => Some((w.pos, w.width)),
                _ => None,
            })
            .collect();
        let half = room.wall * scale / 2.0;
        let outer = Rect::from_min_max(tf(room.pos), tf(room.pos + room.size)).expand(half);
        let mut chained = [false; 4];
        for side in 0..4 {
            let horizontal = side % 2 == 0;
            let (start, end) = if horizontal { (inner.min.x, inner.max.x) } else { (inner.min.y, inner.max.y) };
            let mut stops = vec![start, end];
            for (p, w) in &openings {
                if edge_of(room, *p) == Some(side) {
                    let c = if horizontal { p.x } else { p.y };
                    stops.push((c - w / 2.0).clamp(start, end));
                    stops.push((c + w / 2.0).clamp(start, end));
                }
            }
            if stops.len() == 2 {
                continue;
            }
            chained[side] = true;
            stops.sort_by(f32::total_cmp);
            // Where the chain line runs, and where its extension lines start.
            let (line, ext) = match side {
                0 => (outer.min.y - 13.0, outer.min.y - 1.0),
                1 => (outer.max.x + 13.0, outer.max.x + 1.0),
                2 => (outer.max.y + 13.0, outer.max.y + 1.0),
                _ => (outer.min.x - 13.0, outer.min.x - 1.0),
            };
            let point = |mm: f32| if horizontal { pos2(tf(pos2(mm, 0.0)).x, line) } else { pos2(line, tf(pos2(0.0, mm)).y) };
            let parts: Vec<(Pos2, Pos2, String)> =
                stops.windows(2).filter(|s| s[1] - s[0] >= 3.0).map(|s| (point(s[0]), point(s[1]), u.dim(s[1] - s[0]))).collect();
            let wanted: Vec<(f32, f32)> = parts
                .iter()
                .map(|(a, b, text)| {
                    let mid = *a + (*b - *a) * 0.5;
                    (if horizontal { mid.x } else { mid.y }, pdf::text_width(text, DIM_SIZE, false))
                })
                .collect();
            for ((a, b, text), at) in parts.iter().zip(spread(&wanted)) {
                dimension(page, *a, *b, Some(ext), dim, text, side == 1 || side == 2, Some(at));
            }
        }
        // Interior width along the top and depth down the left.
        let y = outer.min.y - if chained[0] { 32.0 } else { 13.0 };
        dimension(page, pos2(in_pt.min.x, y), pos2(in_pt.max.x, y), Some(outer.min.y - 1.0), dim, &u.dim(inner.width()), false, None);
        let x = outer.min.x - if chained[3] { 32.0 } else { 13.0 };
        dimension(page, pos2(x, in_pt.min.y), pos2(x, in_pt.max.y), Some(outer.min.x - 1.0), dim, &u.dim(inner.height()), false, None);

        if show.furniture {
            let boxes: Vec<Rect> = found.iter().map(|i| i.footprint).collect();
            for g in clearances(inner, &boxes) {
                dimension(page, tf(g.a), tf(g.b), None, open, &u.dim(g.len()), false, None);
            }
        }
    }
    page.unclip();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gap_between_two_pieces_and_to_the_wall() {
        let inner = Rect::from_min_max(pos2(0.0, 0.0), pos2(4000.0, 3000.0));
        let boxes = [
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1000.0, 3000.0)),
            Rect::from_min_max(pos2(2500.0, 0.0), pos2(3500.0, 3000.0)),
        ];
        let lens: Vec<f32> = clearances(inner, &boxes).iter().map(Gap::len).collect();
        assert!(lens.contains(&1500.0), "between the pieces: {lens:?}");
        assert!(lens.contains(&500.0), "from the second piece to the wall: {lens:?}");
    }

    #[test]
    fn overlapping_piece_leaves_no_gap_through_it() {
        let inner = Rect::from_min_max(pos2(0.0, 0.0), pos2(4000.0, 3000.0));
        let desk = Rect::from_min_max(pos2(0.0, 0.0), pos2(1000.0, 1500.0));
        let trunk = Rect::from_min_max(pos2(0.0, 1450.0), pos2(800.0, 2200.0));
        for g in clearances(inner, &[desk, trunk]) {
            let through = Rect::from_two_pos(g.a, g.b).intersect(trunk.shrink(1.0));
            assert!(!through.is_positive(), "{g:?} crosses the trunk");
            let vertical = (g.a.x - g.b.x).abs() < 1.0;
            assert!(!(vertical && g.a.x < 800.0 && g.a.y.min(g.b.y) < 1450.0), "{g:?} crosses the trunk");
        }
    }

    #[test]
    fn crowded_labels_are_spread_apart() {
        let at = spread(&[(10.0, 40.0), (20.0, 40.0), (200.0, 40.0)]);
        assert!(at[1] - at[0] >= 42.9, "{at:?}");
        assert_eq!(at[2], 200.0);
    }

    #[test]
    fn opening_is_measured_from_the_inside_corner() {
        let room = Room { pos: pos2(0.0, 0.0), size: vec2(4000.0, 3000.0), wall: 100.0, name: "A".into(), show_area: true, height: None, ceilings: Vec::new() };
        let at = on_wall(&room, pos2(1000.0, 0.0), 900.0).expect("on the top wall");
        assert_eq!(at.wall, "Top");
        assert!((at.from_corner - 500.0).abs() < 0.01);
    }
}
