//! Where a room's ceiling is low: the ceiling over the whole floor, worked out from the heights
//! entered along the walls, and the part of the floor that lies under less than a given height.
//!
//! The ceiling between the walls is a blend of the four wall lines (a Coons patch). Slopes, ridges
//! and level ceilings come out exactly; other shapes are a sensible estimate (see `estimated`).

use crate::model::{lowest_between, Room};
use crate::sheet::interior;
use egui::{pos2, Pos2};

/// Ceiling heights along one wall, as `Room::profile` gives them.
type Line = Vec<(f32, f32)>;

/// Heights closer than this (mm) count as the same.
const SAME: f32 = 1.0;

/// The ceiling over a room's floor.
struct Ceiling {
    /// Width and depth inside the walls.
    w: f32,
    d: f32,
    /// Top, right, bottom and left walls, each from its left corner as seen from inside.
    walls: [Line; 4],
    /// Top left, then clockwise. Where two walls disagree, the middle of the two.
    corners: [f32; 4],
}

impl Ceiling {
    fn of(room: &Room) -> Ceiling {
        let walls: [Line; 4] = std::array::from_fn(|side| room.profile(side));
        let corners = std::array::from_fn(|c| (walls[c][0].1 + walls[(c + 3) % 4].last().map_or(0.0, |p| p.1)) / 2.0);
        Ceiling { w: room.wall_length(0), d: room.wall_length(1), walls, corners }
    }

    /// Height above a point given from the top left inside corner.
    fn at(&self, x: f32, y: f32) -> f32 {
        let along = |side: usize, u: f32| lowest_between(&self.walls[side], u, u);
        let (s, t) = (x / self.w, y / self.d);
        let mix = |a: f32, b: f32, k: f32| a + (b - a) * k;
        let [tl, tr, br, bl] = self.corners;
        let down = mix(along(0, x), along(2, self.w - x), t);
        let across = mix(along(3, self.d - y), along(1, y), s);
        down + across - mix(mix(tl, tr, s), mix(bl, br, s), t)
    }

    /// Where the ceiling may change direction, across the room or down it, ends included.
    fn stops(&self, across: bool) -> Vec<f32> {
        // The second wall of each pair runs the other way.
        let (there, back, len) = if across { (0, 2, self.w) } else { (1, 3, self.d) };
        let mut all: Vec<f32> = self.walls[there].iter().map(|p| p.0).chain(self.walls[back].iter().map(|p| len - p.0)).collect();
        all.sort_by(f32::total_cmp);
        all.dedup_by(|a, b| (*a - *b).abs() < 0.5);
        all
    }
}

/// The floor of a room that lies under a low ceiling, in plan coordinates.
#[derive(Default)]
pub struct Low {
    pub floor: Vec<Vec<Pos2>>,
    /// Where the ceiling is exactly at the limit.
    pub edge: Vec<[Pos2; 2]>,
    /// Square millimetres.
    pub area: f32,
}

pub fn low_floor(room: &Room, limit: f32) -> Low {
    let mut low = Low::default();
    if room.ceilings.is_empty() && room.ceiling() >= limit {
        return low;
    }
    let c = Ceiling::of(room);
    if c.w < 1.0 || c.d < 1.0 {
        return low;
    }
    let origin = interior(room).min;
    let (xs, ys) = (c.stops(true), c.stops(false));
    // A patch that is not flat is cut up finely; the more patches there are, the less each needs.
    let fine = (96 / xs.len().max(ys.len())).clamp(1, 24);
    for x in xs.windows(2) {
        for y in ys.windows(2) {
            let twist = c.at(x[0], y[0]) + c.at(x[1], y[1]) - c.at(x[1], y[0]) - c.at(x[0], y[1]);
            let n = if twist.abs() < SAME { 1 } else { fine };
            let step = |v: &[f32], i: usize| v[0] + (v[1] - v[0]) * i as f32 / n as f32;
            for i in 0..n {
                for j in 0..n {
                    let (x0, x1, y0, y1) = (step(x, i), step(x, i + 1), step(y, j), step(y, j + 1));
                    let cell = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)].map(|(x, y)| (origin + egui::vec2(x, y), c.at(x, y)));
                    low.add(&cell, limit);
                }
            }
        }
    }
    low
}

impl Low {
    /// Keep the part of one small piece of floor where the ceiling is under the limit.
    fn add(&mut self, cell: &[(Pos2, f32); 4], limit: f32) {
        let mut inside = Vec::new();
        let mut crossed = Vec::new();
        for i in 0..4 {
            let ((a, ha), (b, hb)) = (cell[i], cell[(i + 1) % 4]);
            if ha < limit {
                inside.push(a);
            }
            if (ha < limit) != (hb < limit) {
                let p = a + (b - a) * ((limit - ha) / (hb - ha));
                inside.push(p);
                crossed.push(p);
            }
        }
        let area = polygon_area(&inside);
        if area < 1.0 {
            return;
        }
        self.area += area;
        self.floor.push(inside);
        self.edge.extend(crossed.as_chunks::<2>().0.iter().copied().filter(|p| (p[1] - p[0]).length() > 0.1));
    }
}

fn polygon_area(p: &[Pos2]) -> f32 {
    // Measured from the first point, so that places far from the origin keep their precision.
    let from = p.first().copied().unwrap_or(pos2(0.0, 0.0));
    let twice: f32 = p.windows(2).map(|s| (s[0] - from, s[1] - from)).map(|(a, b)| a.x * b.y - a.y * b.x).sum();
    twice.abs() / 2.0
}

/// Whether the ceiling away from the walls is a guess. It is certain when it is a plane, or when
/// two facing walls have the same shape and the other two are level (a slope or a ridge).
pub fn estimated(room: &Room) -> bool {
    if room.ceilings.is_empty() {
        return false;
    }
    let c = Ceiling::of(room);
    let level = |side: usize| c.walls[side].iter().all(|p| (p.1 - c.walls[side][0].1).abs() < SAME);
    let straight = |side: usize| {
        let w = &c.walls[side];
        let (a, b) = (w[0], w[w.len() - 1]);
        w.iter().all(|p| (p.1 - (a.1 + (b.1 - a.1) * p.0 / b.0.max(1.0))).abs() < SAME)
    };
    let alike = |a: usize, b: usize, len: f32| {
        let same = |u: f32| (lowest_between(&c.walls[a], u, u) - lowest_between(&c.walls[b], len - u, len - u)).abs() < SAME;
        c.walls[a].iter().all(|p| same(p.0)) && c.walls[b].iter().all(|p| same(len - p.0))
    };
    let plane = (0..4).all(straight) && (c.corners[0] + c.corners[2] - c.corners[1] - c.corners[3]).abs() < SAME;
    let sure = plane || (alike(0, 2, c.w) && level(1) && level(3)) || (alike(1, 3, c.d) && level(0) && level(2));
    !(sure && (0..4).all(|i| room.corner_agrees(i)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Break, Obj, Plan};
    use egui::vec2;

    const IN: f32 = 25.4;

    fn room() -> Room {
        Room { pos: pos2(1000.0, 500.0), size: vec2(4100.0, 3100.0), wall: 100.0, name: "A".into(), show_area: true, height: Some(2400.0), ceilings: Vec::new() }
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < b.abs() * 0.002 + 1.0
    }

    #[test]
    fn the_model_home_bedroom_is_low_along_its_low_wall() {
        let plan = Plan::sample();
        let Some(Obj::Room(r)) = plan.objects.iter().find(|o| matches!(o, Obj::Room(r) if r.name == "Bedroom")) else { panic!("a bedroom") };
        // By hand: the ceiling climbs from 60 to 96 inches over 48, so it reaches 78 inches (6' 6")
        // 24 inches from the low wall. The floor is 186 inches deep inside the walls.
        let low = low_floor(r, 78.0 * IN);
        assert!(close(low.area, 24.0 * 186.0 * IN * IN), "{}", low.area / IN / IN);
        let x = interior(r).max.x - 24.0 * IN;
        assert!(!low.edge.is_empty() && low.edge.iter().flatten().all(|p| (p.x - x).abs() < 1.0), "{:?}", low.edge);
        assert!(low.floor.iter().flatten().all(|p| p.x > x - 1.0 && interior(r).expand(0.5).contains(*p)));
        assert!(!estimated(r));
    }

    #[test]
    fn a_flat_ceiling_is_all_low_or_not_at_all() {
        let mut r = room();
        assert_eq!(low_floor(&r, 2000.0).area, 0.0);
        r.height = Some(1900.0);
        let low = low_floor(&r, 2000.0);
        assert!(close(low.area, r.area_m2() * 1.0e6));
        assert!(low.edge.is_empty(), "there is no line where it stops being low");
    }

    #[test]
    fn a_ridge_is_low_along_both_sides() {
        let mut r = room();
        (0..4).for_each(|c| r.set_corner(c, 1500.0));
        for side in [1, 3] {
            r.ceiling_entry(side).breaks.push(Break { at: 1500.0, height: 3000.0 });
        }
        // It climbs 1 in 1 from both long walls, so 500 mm along each is under 2000.
        let low = low_floor(&r, 2000.0);
        assert!(close(low.area, 2.0 * 500.0 * 4000.0), "{}", low.area);
        assert!(!estimated(&r));
    }

    #[test]
    fn the_ceiling_meets_every_wall_and_a_guess_is_called_one() {
        let mut r = room();
        r.set_corner(1, 1200.0);
        r.ceiling_entry(0).breaks.push(Break { at: 1000.0, height: 2600.0 });
        let c = Ceiling::of(&r);
        for k in 0..=8 {
            let (x, y) = (c.w * k as f32 / 8.0, c.d * k as f32 / 8.0);
            let on = |side: usize, u: f32| lowest_between(&c.walls[side], u, u);
            assert!((c.at(x, 0.0) - on(0, x)).abs() < 0.5 && (c.at(c.w, y) - on(1, y)).abs() < 0.5);
            assert!((c.at(x, c.d) - on(2, c.w - x)).abs() < 0.5 && (c.at(0.0, y) - on(3, c.d - y)).abs() < 0.5);
        }
        assert!(estimated(&r));
        let low = low_floor(&r, 2000.0);
        assert!(low.area > 0.0 && low.area < r.area_m2() * 1.0e6);
    }

    #[test]
    fn a_sloping_plane_is_exact() {
        let mut r = room();
        r.set_corner(0, 1000.0);
        r.set_corner(3, 1000.0);
        r.set_corner(1, 3000.0);
        r.set_corner(2, 3000.0);
        assert!(!estimated(&r));
        assert!(close(low_floor(&r, 2000.0).area, 2000.0 * 3000.0));
    }
}
