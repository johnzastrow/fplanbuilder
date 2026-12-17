//! The "Walls and ceiling" editor: one wall seen face on, where the ceiling line is shaped by
//! dragging its corners and breakpoints, or by typing distances and heights.

use crate::app::len_value;
use crate::elevation::{self, Kind, WALLS};
use crate::model::{Break, Plan, Room};
use crate::units::Units;
use egui::{pos2, vec2, Align2, Color32, FontId, Id, Pos2, Rect, Sense, Stroke, StrokeKind};

/// Size of the wall picture, in screen points.
const SIZE: egui::Vec2 = vec2(640.0, 320.0);
/// Breakpoints stay at least this far (mm) from each other and from the corners.
const APART: f32 = 25.4;
/// The most breakpoints a wall may have (the same limit as plan files).
const MOST: usize = 50;
const TOO_TALL: Color32 = Color32::from_rgb(0xb4, 0x23, 0x18);

/// Where a point `at` on wall `from` lands on wall `to`. On the opposite wall it is the same place
/// in the room. On a neighbouring wall it is the same distance from the corner the two share.
fn mirrored(room: &Room, from: usize, to: usize, at: f32) -> f32 {
    if to == (from + 1) % 4 {
        room.wall_length(from) - at
    } else {
        room.wall_length(to) - at
    }
}

/// Put a breakpoint on wall `to`, or change the height of the one already there.
fn put_break(room: &mut Room, to: usize, at: f32, height: f32) -> bool {
    let length = room.wall_length(to);
    if at < APART - 0.5 || at > length - APART + 0.5 {
        return false;
    }
    let wall = room.ceiling_entry(to);
    if let Some(b) = wall.breaks.iter_mut().find(|b| (b.at - at).abs() < APART) {
        *b = Break { at, height };
    } else if wall.breaks.len() < MOST {
        wall.breaks.push(Break { at, height });
        wall.breaks.sort_by(|a, b| a.at.total_cmp(&b.at));
    } else {
        return false;
    }
    true
}

/// Mirror breakpoint `i` of wall `from` onto wall `to`. False if it does not fit there.
fn mirror_point(room: &mut Room, from: usize, i: usize, to: usize) -> bool {
    let profile = room.profile(from);
    let Some(&(at, height)) = profile.get(i + 1).filter(|_| i + 2 < profile.len()) else {
        return false;
    };
    let at = mirrored(room, from, to, at);
    put_break(room, to, at, height)
}

/// Replace wall `to`'s ceiling line with the mirror image of wall `from`'s.
/// Returns how many breakpoints did not fit.
fn mirror_wall(room: &mut Room, from: usize, to: usize) -> usize {
    let profile = room.profile(from);
    let (left, right) = (profile[0].1, profile[profile.len() - 1].1);
    // Mirrored, the left corner takes the right corner's height and the other way round.
    room.set_corner(to, right);
    room.set_corner((to + 1) % 4, left);
    room.ceiling_entry(to).breaks.clear();
    let mut skipped = 0;
    for &(at, height) in &profile[1..profile.len() - 1] {
        let at = mirrored(room, from, to, at);
        if !put_break(room, to, at, height) {
            skipped += 1;
        }
    }
    skipped
}

/// Mirror wall `from`'s whole line onto several walls. `offsets` says which, counted clockwise from
/// `from`: 1, 2 (opposite) and 3. Returns how many breakpoints did not fit, and whether a corner
/// was wanted at two different heights; the opposite wall's then wins.
fn mirror_walls(room: &mut Room, from: usize, offsets: [bool; 3]) -> (usize, bool) {
    let profile = room.profile(from);
    let (left, right) = (profile[0].1, profile[profile.len() - 1].1);
    let mut skipped = 0;
    // The opposite wall goes last so that it has the final say on corners.
    for offset in [1, 3, 2] {
        if offsets[offset - 1] {
            skipped += mirror_wall(room, from, (from + offset) % 4);
        }
    }
    let clash = offsets[1] && (offsets[0] || offsets[2]) && (left - right).abs() >= 1.0;
    (skipped, clash)
}

/// "top", "top and left", "top, right and left".
fn wall_names(sides: &[usize]) -> String {
    let names: Vec<String> = sides.iter().map(|s| WALLS[*s].to_lowercase()).collect();
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last} walls", rest.join(", ")),
        Some((last, _)) => format!("{last} wall"),
        None => "no walls".into(),
    }
}

pub struct WallEditor {
    pub side: usize,
    /// Which walls to mirror onto, counted clockwise from the one shown: next on the right,
    /// opposite, next on the left.
    mirror_to: [bool; 3],
    /// What the last mirroring did.
    note: String,
    /// Height the picture reaches, held still while a point is dragged so the scale cannot jump.
    top: Option<f32>,
}

impl Default for WallEditor {
    fn default() -> Self {
        WallEditor { side: 0, mirror_to: [false, true, false], note: String::new(), top: None }
    }
}

/// Where millimetres along and up the wall fall on the screen.
struct Map {
    origin: Pos2,
    scale: f32,
}

impl Map {
    fn new(area: Rect, length: f32, top: f32) -> Map {
        let room = area.size() - vec2(80.0, 62.0);
        let scale = (room.x / length.max(1.0)).min(room.y / top.max(1.0));
        Map { origin: pos2(area.center().x - length * scale / 2.0, area.max.y - 34.0), scale }
    }
    fn at(&self, u: f32, z: f32) -> Pos2 {
        pos2(self.origin.x + u * self.scale, self.origin.y - z * self.scale)
    }
    fn back(&self, p: Pos2) -> (f32, f32) {
        ((p.x - self.origin.x) / self.scale, (self.origin.y - p.y) / self.scale)
    }
}

/// Dragged values move in whole inches, or whole centimetres for metric plans.
fn snap(u: Units, mm: f32) -> f32 {
    let step = if u.is_imperial() { 25.4 } else { 10.0 };
    (mm / step).round() * step
}

/// Keep breakpoint `i` between its neighbours.
fn between(breaks: &[Break], i: usize, at: f32, length: f32) -> f32 {
    let low = if i == 0 { 0.0 } else { breaks[i - 1].at } + APART;
    let high = breaks.get(i + 1).map_or(length, |b| b.at) - APART;
    at.clamp(low.min(high), high.max(low))
}

/// Add a breakpoint `at` mm from the left corner, on the ceiling line as it is now.
fn add_break(room: &mut Room, side: usize, at: f32) -> bool {
    let length = room.wall_length(side);
    if length <= 2.0 * APART {
        return false;
    }
    let at = at.clamp(APART, length - APART);
    let height = room.headroom(side, at, at);
    let wall = room.ceiling_entry(side);
    if wall.breaks.len() >= MOST || wall.breaks.iter().any(|b| (b.at - at).abs() < APART) {
        return false;
    }
    wall.breaks.push(Break { at, height });
    wall.breaks.sort_by(|a, b| a.at.total_cmp(&b.at));
    true
}

impl WallEditor {
    /// The whole editor for `room`. Returns true when the room was changed.
    pub fn show(&mut self, ui: &mut egui::Ui, plan: &Plan, room: &mut Room) -> bool {
        let u = plan.units;
        ui.horizontal(|ui| {
            for (side, name) in WALLS.iter().enumerate() {
                if ui.selectable_value(&mut self.side, side, format!("{name} wall")).clicked() {
                    self.note.clear();
                }
            }
        });
        ui.label(
            egui::RichText::new("As you face the wall. Drag a round point to move it. Double-click the ceiling line to add a breakpoint, right-click a breakpoint to remove it.")
                .small(),
        );
        let mut changed = self.picture(ui, plan, room);
        changed |= self.fields(ui, u, room);
        if changed {
            room.tidy_ceilings();
        }
        changed
    }

    fn picture(&mut self, ui: &mut egui::Ui, plan: &Plan, room: &mut Room) -> bool {
        let (u, side) = (plan.units, self.side);
        // Points are picked out by their place in the line, so the stored ones must match it.
        room.settle_breaks();
        let (area, canvas) = ui.allocate_exact_size(SIZE, Sense::click());
        let view = elevation::view(plan, room, side);
        let length = view.width;
        let top = self.top.unwrap_or_else(|| view.tallest().max(room.ceiling()) + 305.0);
        let map = Map::new(area, length, top);
        let painter = ui.painter_at(area);
        let font = |size: f32| FontId::proportional(size);
        let ink = Color32::from_rgb(0x20, 0x24, 0x2a);
        painter.rect_filled(area, 4.0, Color32::WHITE);

        // What stands on the wall, for reference.
        for part in &view.parts {
            let r = Rect::from_min_max(map.at(part.u0, part.z1), map.at(part.u1, part.z0));
            let (color, name, fill) = match &part.kind {
                Kind::Door => (Color32::from_rgb(0x1b, 0x7a, 0x3a), "Doorway".to_string(), Color32::TRANSPARENT),
                Kind::Window => (Color32::from_rgb(0x1f, 0x4f, 0xc8), "Window".to_string(), Color32::TRANSPARENT),
                Kind::Furniture(number, name, _, too_tall) => {
                    let color = if *too_tall { TOO_TALL } else { Color32::from_gray(0x80) };
                    (color, format!("{number} {name}"), Color32::from_gray(0xee))
                }
            };
            // A doorway or window that runs into the ceiling is marked like furniture that does.
            let crosses = !matches!(part.kind, Kind::Furniture(..)) && part.z1 > room.headroom(side, part.u0, part.u1) + 1.0;
            let (color, name) = if crosses { (TOO_TALL, format!("{name}: crosses the ceiling")) } else { (color, name) };
            painter.rect(r, 0.0, fill, Stroke::new(1.2_f32, color), StrokeKind::Inside);
            painter.with_clip_rect(r.intersect(area)).text(r.center(), Align2::CENTER_CENTER, name, font(11.0), color);
        }

        let profile = room.profile(side);
        let line: Vec<Pos2> = profile.iter().map(|(at, z)| map.at(*at, *z)).collect();
        let floor = map.origin.y;
        for p in [line[0], line[line.len() - 1]] {
            painter.line_segment([p, pos2(p.x, floor)], Stroke::new(2.0_f32, Color32::from_gray(0x55)));
        }
        painter.line_segment([map.at(0.0, 0.0), map.at(length, 0.0)], Stroke::new(3.0_f32, Color32::from_gray(0x55)));
        painter.add(egui::Shape::line(line.clone(), Stroke::new(2.5_f32, ink)));
        // Distances between the points, along the floor.
        for (i, pair) in profile.windows(2).enumerate() {
            let (a, b) = (map.at(pair[0].0, 0.0).x, map.at(pair[1].0, 0.0).x);
            painter.line_segment([pos2(a, floor + 2.0), pos2(a, floor + 9.0)], Stroke::new(1.0_f32, ink));
            painter.line_segment([pos2(b, floor + 2.0), pos2(b, floor + 9.0)], Stroke::new(1.0_f32, ink));
            let y = floor + if i % 2 == 0 { 10.0 } else { 21.0 };
            painter.text(pos2((a + b) / 2.0, y), Align2::CENTER_TOP, u.dim(pair[1].0 - pair[0].0), font(11.0), ink);
        }

        let mut changed = false;
        let mut dragging = false;
        let mut remove = None;
        let last = profile.len() - 1;
        for (k, p) in line.iter().enumerate() {
            let corner = k == 0 || k == last;
            let id = Id::new(("ceiling_point", side, k == 0, if k == last { usize::MAX } else { k }));
            let handle = ui.interact(Rect::from_center_size(*p, vec2(18.0, 18.0)), id, Sense::click_and_drag());
            let hot = handle.hovered() || handle.dragged();
            painter.circle(*p, if hot { 8.0 } else { 6.0 }, if hot { Color32::from_rgb(0xff, 0x3b, 0x3b) } else { Color32::from_rgb(0x2f, 0x6b, 0xff) }, Stroke::new(1.5_f32, Color32::WHITE));
            painter.text(*p - vec2(0.0, 10.0), Align2::CENTER_BOTTOM, u.dim(profile[k].1), font(12.0), ink);
            let cursor = if corner { egui::CursorIcon::ResizeVertical } else { egui::CursorIcon::Grab };
            let handle = handle.on_hover_cursor(cursor);
            if !corner && handle.secondary_clicked() {
                remove = Some(k - 1);
            }
            if !handle.dragged_by(egui::PointerButton::Primary) {
                continue;
            }
            dragging = true;
            let Some(pointer) = handle.interact_pointer_pos() else { continue };
            let (at, z) = map.back(pointer);
            let height = snap(u, z).clamp(0.0, 30_000.0);
            if corner {
                let which = if k == 0 { side } else { (side + 1) % 4 };
                if (height - profile[k].1).abs() > 0.5 {
                    room.set_corner(which, height);
                    changed = true;
                }
            } else {
                let wall = room.ceiling_entry(side);
                if let Some(at) = (k - 1 < wall.breaks.len()).then(|| between(&wall.breaks, k - 1, snap(u, at), length)) {
                    let b = &mut wall.breaks[k - 1];
                    if (b.at - at).abs() > 0.5 || (b.height - height).abs() > 0.5 {
                        *b = Break { at, height };
                        changed = true;
                    }
                }
            }
        }
        self.top = dragging.then_some(top);

        if let Some(i) = remove {
            let wall = room.ceiling_entry(side);
            if i < wall.breaks.len() {
                wall.breaks.remove(i);
                changed = true;
            }
        }
        if canvas.double_clicked() {
            if let Some(pointer) = canvas.interact_pointer_pos() {
                let (at, _) = map.back(pointer);
                let on_line = map.at(at, room.headroom(side, at, at)).y;
                if at > 0.0 && at < length && (pointer.y - on_line).abs() <= 12.0 {
                    changed |= add_break(room, side, snap(u, at));
                }
            }
        }
        changed
    }

    fn fields(&mut self, ui: &mut egui::Ui, u: Units, room: &mut Room) -> bool {
        let side = self.side;
        let length = room.wall_length(side);
        let profile = room.profile(side);
        let mut changed = false;
        let mut remove = None;
        let mut mirror = None;
        let chosen = self.mirror_to;
        let targets: Vec<usize> = (1..4).filter(|o| chosen[o - 1]).map(|o| (side + o) % 4).collect();
        egui::ScrollArea::vertical().max_height(150.0).show(ui, |ui| {
            egui::Grid::new("ceiling_points").num_columns(4).spacing([10.0, 4.0]).show(ui, |ui| {
                ui.label("");
                ui.label("From left corner");
                ui.label("Height");
                ui.end_row();
                let corner = |ui: &mut egui::Ui, room: &mut Room, label: &str, at: f32, which: usize, mut height: f32| {
                    ui.label(label);
                    ui.label(u.dim(at));
                    let edited = len_value(ui, u, &mut height, 0.0, 30_000.0).changed();
                    if edited {
                        room.set_corner(which, height);
                    }
                    ui.end_row();
                    edited
                };
                changed |= corner(ui, room, "Left corner", 0.0, side, profile[0].1);
                for i in 0..profile.len() - 2 {
                    let (mut at, mut height) = profile[i + 1];
                    ui.label(format!("Breakpoint {}", i + 1));
                    let moved = len_value(ui, u, &mut at, APART, (length - APART).max(APART)).changed();
                    let raised = len_value(ui, u, &mut height, 0.0, 30_000.0).changed();
                    if moved || raised {
                        // The rows are in the order the points are drawn, which is left to right.
                        let wall = room.ceiling_entry(side);
                        wall.breaks.sort_by(|a, b| a.at.total_cmp(&b.at));
                        if let Some(b) = wall.breaks.get_mut(i) {
                            *b = Break { at, height };
                            changed = true;
                        }
                    }
                    ui.horizontal(|ui| {
                        if ui.small_button("Mirror").on_hover_text(format!("Copy this point to the {}", wall_names(&targets))).clicked() {
                            mirror = Some(i);
                        }
                        if ui.small_button("Remove").clicked() {
                            remove = Some(i);
                        }
                    });
                    ui.end_row();
                }
                changed |= corner(ui, room, "Right corner", length, (side + 1) % 4, profile[profile.len() - 1].1);
            });
        });
        if let Some(i) = remove {
            let wall = room.ceiling_entry(side);
            wall.breaks.sort_by(|a, b| a.at.total_cmp(&b.at));
            if i < wall.breaks.len() {
                wall.breaks.remove(i);
                changed = true;
            }
        }
        ui.horizontal(|ui| {
            if ui.button("Add breakpoint").clicked() {
                // In the middle of the widest gap between points.
                let widest = profile.windows(2).max_by(|a, b| (a[1].0 - a[0].0).total_cmp(&(b[1].0 - b[0].0)));
                if let Some(gap) = widest {
                    changed |= add_break(room, side, (gap[0].0 + gap[1].0) / 2.0);
                }
            }
            if ui.add_enabled(!room.ceilings.is_empty(), egui::Button::new("Make the whole ceiling flat")).clicked() {
                room.ceilings.clear();
                changed = true;
            }
        });
        ui.horizontal(|ui| {
            ui.label("Mirror to");
            for (offset, place) in [(2, "opposite"), (3, "left side"), (1, "right side")] {
                let wall = WALLS[(side + offset) % 4];
                ui.checkbox(&mut self.mirror_to[offset - 1], format!("{wall} ({place})"));
            }
        });
        let targets: Vec<usize> = (1..4).filter(|o| self.mirror_to[o - 1]).map(|o| (side + o) % 4).collect();
        let whole = ui
            .add_enabled(!targets.is_empty(), egui::Button::new("Mirror the whole line"))
            .on_hover_text("Replaces the corners and breakpoints of the ticked walls with a mirror image of this one")
            .clicked();
        if whole {
            let (skipped, clash) = mirror_walls(room, side, self.mirror_to);
            self.note = format!("Mirrored to the {}.", wall_names(&targets));
            if skipped > 0 {
                self.note += &format!(" {skipped} breakpoint(s) did not fit.");
            }
            if clash {
                self.note += " A shared corner cannot match both, so the opposite wall's height was used.";
            }
            changed = true;
        }
        if let Some(i) = mirror {
            let (mut added, mut missed) = (Vec::new(), Vec::new());
            for &to in &targets {
                if mirror_point(room, side, i, to) {
                    added.push(to);
                    changed = true;
                } else {
                    missed.push(to);
                }
            }
            self.note = if targets.is_empty() { "Tick a wall to mirror to.".into() } else { String::new() };
            if !added.is_empty() {
                self.note = format!("Breakpoint {} added to the {}.", i + 1, wall_names(&added));
            }
            if !missed.is_empty() {
                self.note += &format!(" It does not fit on the {}.", wall_names(&missed));
            }
        }
        if !self.note.is_empty() {
            ui.label(egui::RichText::new(&self.note).small());
        }
        for which in [side, (side + 1) % 4] {
            if !room.corner_agrees(which) {
                ui.colored_label(Color32::from_rgb(0xff, 0xb0, 0x60), "A corner has a different height on the next wall. Set it again here to match them.");
                break;
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, RawInput};

    fn room() -> Room {
        Room { pos: pos2(0.0, 0.0), size: vec2(4100.0, 3100.0), wall: 100.0, name: "A".into(), show_area: true, height: Some(2400.0), ceilings: Vec::new() }
    }

    /// Run the editor for one frame and report where its picture is.
    fn frame(ctx: &egui::Context, editor: &mut WallEditor, plan: &Plan, room: &mut Room, events: Vec<Event>) -> Rect {
        let mut area = Rect::NOTHING;
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 800.0))), events, ..Default::default() };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                area = Rect::from_min_size(ui.cursor().min, SIZE);
                editor.picture(ui, plan, room);
            });
        });
        area
    }

    fn drag(from: (f32, f32), to: (f32, f32), room: &mut Room) {
        let (ctx, mut editor, plan) = (egui::Context::default(), WallEditor::default(), Plan::default());
        let area = frame(&ctx, &mut editor, &plan, room, Vec::new());
        let map = Map::new(area, room.wall_length(0), room.ceiling() + 305.0);
        let (a, b) = (map.at(from.0, from.1), map.at(to.0, to.1));
        let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        for events in [vec![Event::PointerMoved(a)], vec![button(a, true)], vec![Event::PointerMoved(b)], vec![Event::PointerMoved(b)], vec![button(b, false)]] {
            frame(&ctx, &mut editor, &plan, room, events);
        }
    }

    #[test]
    fn dragging_a_corner_lowers_it_on_both_walls() {
        let mut r = room();
        drag((0.0, 2400.0), (0.0, 1200.0), &mut r);
        assert!((r.profile(0)[0].1 - 1200.0).abs() <= 6.0, "{:?}", r.profile(0));
        assert_eq!(r.profile(3).last().map(|p| p.1), r.profile(0).first().map(|p| p.1), "same corner, seen from the left wall");
        assert!(r.corner_agrees(0));
    }

    #[test]
    fn dragging_a_breakpoint_moves_it_along_and_down() {
        let mut r = room();
        assert!(add_break(&mut r, 0, 1000.0));
        drag((1000.0, 2400.0), (2000.0, 1800.0), &mut r);
        let p = r.profile(0);
        assert_eq!(p.len(), 3);
        assert!((p[1].0 - 2000.0).abs() <= 20.0 && (p[1].1 - 1800.0).abs() <= 20.0, "{p:?}");
    }

    #[test]
    fn dragging_moves_the_point_under_the_pointer_whatever_order_they_are_stored_in() {
        let mut r = room();
        r.ceiling_entry(0).breaks = [(3000.0, 2400.0), (9000.0, 2000.0), (1000.0, 2400.0)].map(|(at, height)| Break { at, height }).to_vec();
        drag((1000.0, 2400.0), (1500.0, 1800.0), &mut r);
        let p = r.profile(0);
        assert_eq!(p.len(), 4, "{p:?}");
        assert!((p[1].0 - 1500.0).abs() <= 20.0 && (p[1].1 - 1800.0).abs() <= 20.0, "{p:?}");
        assert_eq!(p[2], (3000.0, 2400.0));
    }

    #[test]
    fn a_point_cannot_be_dragged_past_the_corner_of_a_room_that_was_made_smaller() {
        let mut r = room();
        r.ceiling_entry(0).breaks = [(3000.0, 2400.0), (9000.0, 2000.0)].map(|(at, height)| Break { at, height }).to_vec();
        drag((3000.0, 2400.0), (4100.0, 2400.0), &mut r);
        let p = r.profile(0);
        assert_eq!(p.len(), 3, "{p:?}");
        assert!(p[1].0 < r.wall_length(0));
    }

    #[test]
    fn a_wall_mirrored_to_the_opposite_one_matches_it_across_the_room() {
        let mut r = room();
        r.set_corner(1, 1500.0);
        assert!(put_break(&mut r, 0, 3000.0, 2400.0));
        assert_eq!(mirror_wall(&mut r, 0, 2), 0);
        let p = r.profile(2);
        assert_eq!(p, vec![(0.0, 1500.0), (1000.0, 2400.0), (4000.0, 2400.0)]);
        assert!((0..4).all(|c| r.corner_agrees(c)));
    }

    #[test]
    fn a_point_mirrored_to_a_neighbour_keeps_its_distance_from_the_shared_corner() {
        let mut r = room();
        assert!(put_break(&mut r, 0, 3000.0, 2000.0));
        assert!(mirror_point(&mut r, 0, 0, 1), "right wall");
        assert_eq!(r.profile(1)[1], (1000.0, 2000.0));
        assert!(!mirror_point(&mut r, 0, 0, 3), "3000 from the shared corner is past the end of the 3000 mm left wall");
    }

    #[test]
    fn several_walls_can_be_mirrored_at_once() {
        let mut r = room();
        r.set_corner(1, 1500.0);
        assert!(put_break(&mut r, 0, 2000.0, 2400.0));
        let (_, clash) = mirror_walls(&mut r, 0, [true, false, true]);
        assert!(!clash, "the two side walls share no corner");
        assert_eq!(r.profile(1).len(), 3);
        assert_eq!(r.profile(3).len(), 3);
        let (_, clash) = mirror_walls(&mut r, 0, [true, true, true]);
        assert!(clash);
        assert_eq!(r.profile(2), vec![(0.0, 1500.0), (2000.0, 2400.0), (4000.0, 2400.0)], "the opposite wall wins");
        assert!((0..4).all(|c| r.corner_agrees(c)));
    }

    #[test]
    fn a_breakpoint_cannot_pass_its_neighbour() {
        let breaks = vec![Break { at: 1000.0, height: 1.0 }, Break { at: 2000.0, height: 1.0 }];
        assert!(between(&breaks, 0, 3000.0, 4000.0) < 2000.0);
        assert!(between(&breaks, 1, 0.0, 4000.0) > 1000.0);
    }
}
