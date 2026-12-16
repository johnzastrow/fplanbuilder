//! Pictures for the item builder: the item from above and, for things with a height, from the
//! front, each with its sizes.

use crate::draw::{self, Palette};
use crate::model::{Obj, Shape};
use crate::units::Units;
use egui::{pos2, vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Stroke, StrokeKind};

const SIZE: egui::Vec2 = vec2(300.0, 180.0);
const DIM: Color32 = Color32::from_rgb(0x22, 0xc3, 0xe6);
/// Room around the drawing for the size lines and their labels.
const LEFT: f32 = 62.0;
const RIGHT: f32 = 62.0;
const TOP: f32 = 26.0;
const BOTTOM: f32 = 34.0;

/// A size line with end ticks, and its label beside it.
fn measure(p: &Painter, a: Pos2, b: Pos2, text: String, label: Pos2, anchor: Align2) {
    let line = Stroke::new(1.0_f32, DIM);
    p.line_segment([a, b], line);
    let across = if (a.y - b.y).abs() < 0.5 { vec2(0.0, 4.0) } else { vec2(4.0, 0.0) };
    p.line_segment([a - across, a + across], line);
    p.line_segment([b - across, b + across], line);
    p.text(label, anchor, text, FontId::proportional(11.0), DIM);
}

fn frame(ui: &mut egui::Ui, title: &str, pal: &Palette) -> (Rect, Painter) {
    ui.label(egui::RichText::new(title).small().strong());
    let (area, _) = ui.allocate_exact_size(SIZE, Sense::hover());
    let painter = ui.painter_at(area);
    painter.rect_filled(area, 3.0, pal.bg);
    (area, painter)
}

/// Points per millimetre that fit `w` by `h` millimetres inside the margins of `area`.
fn fit(area: Rect, w: f32, h: f32) -> (f32, Pos2) {
    let inner = Rect::from_min_max(area.min + vec2(LEFT, TOP), area.max - vec2(RIGHT, BOTTOM));
    ((inner.width() / w.max(1.0)).min(inner.height() / h.max(1.0)), inner.center())
}

/// From above, with width and depth (or the diameter of a circle).
fn above(ui: &mut egui::Ui, obj: &Obj, u: Units) {
    let pal = Palette::screen();
    let (area, p) = frame(ui, "From above", &pal);
    let Obj::Fixture(f) = obj else {
        draw::thumbnail(&p, area, obj, &pal);
        return;
    };
    let pts = draw::fixture_outline(f);
    let bounds = Rect::from_points(&pts);
    let (scale, centre) = fit(area, bounds.width(), bounds.height());
    let at = |q: Pos2| centre + (q - bounds.center()) * scale;
    let shape: Vec<Pos2> = pts.iter().map(|q| at(*q)).collect();
    p.add(egui::Shape::closed_line(shape, Stroke::new(1.5_f32, pal.furniture)));
    let r = Rect::from_min_max(at(bounds.min), at(bounds.max));
    let y = r.max.y + 12.0;
    let wide = if f.is_circle() { format!("diameter {}", u.dim(bounds.width())) } else { u.dim(bounds.width()) };
    measure(&p, pos2(r.min.x, y), pos2(r.max.x, y), wide, pos2(r.center().x, y + 4.0), Align2::CENTER_TOP);
    if !f.is_circle() {
        let x = r.min.x - 10.0;
        measure(&p, pos2(x, r.min.y), pos2(x, r.max.y), u.dim(bounds.height()), pos2(x - 6.0, r.center().y), Align2::RIGHT_CENTER);
    }
    if f.shape == Shape::Rounded {
        let text = format!("corner radius {}", u.dim(f.corner_radius()));
        p.text(pos2(area.center().x, area.min.y + 6.0), Align2::CENTER_TOP, text, FontId::proportional(11.0), DIM);
    }
}

/// From the front: how wide and tall it is, and how far off the floor.
fn front(ui: &mut egui::Ui, obj: &Obj, u: Units) {
    let (width, tall, raise) = match obj {
        Obj::Fixture(f) => (Rect::from_points(&draw::fixture_outline(f)).width(), f.tall(), f.off_floor()),
        Obj::Door(d) => (d.width, d.head(), 0.0),
        Obj::Window(w) => (w.width, w.tall(), w.sill_height()),
        _ => return,
    };
    let pal = Palette::screen();
    let (area, p) = frame(ui, "From the front", &pal);
    let (scale, centre) = fit(area, width, tall + raise);
    let floor = centre.y + (tall + raise) * scale / 2.0;
    let r = Rect::from_min_max(pos2(centre.x - width * scale / 2.0, floor - (tall + raise) * scale), pos2(centre.x + width * scale / 2.0, floor - raise * scale));
    p.rect_stroke(r, 0.0, Stroke::new(1.5_f32, pal.furniture), StrokeKind::Inside);
    p.line_segment([pos2(area.min.x + 20.0, floor), pos2(area.max.x - 20.0, floor)], Stroke::new(2.5_f32, pal.wall));
    let y = floor + 12.0;
    measure(&p, pos2(r.min.x, y), pos2(r.max.x, y), u.dim(width), pos2(r.center().x, y + 4.0), Align2::CENTER_TOP);
    let x = r.min.x - 10.0;
    measure(&p, pos2(x, r.min.y), pos2(x, r.max.y), u.dim(tall), pos2(x - 6.0, r.center().y), Align2::RIGHT_CENTER);
    if raise > 1.0 {
        let x = r.max.x + 10.0;
        measure(&p, pos2(x, r.max.y), pos2(x, floor), u.dim(raise), pos2(x + 6.0, (r.max.y + floor) / 2.0), Align2::LEFT_CENTER);
    }
}

/// Both pictures of an item, one above the other.
pub fn preview(ui: &mut egui::Ui, obj: &Obj, u: Units) {
    ui.vertical(|ui| {
        above(ui, obj, u);
        front(ui, obj, u);
    });
}
