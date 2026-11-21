//! The PDF report: a summary with the whole plan, a zoomed view of each room, and schedules
//! listing every property of every object.

use crate::draw::{self, Palette, Show};
use crate::model::{seg_dist, DoorStyle, Obj, Plan, Room, Shape};
use crate::pdf::{self, Align, Page, PageSink};
use crate::units::Units;
use egui::{pos2, vec2, Color32, Pos2, Rect};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Paper {
    A4,
    A3,
    Letter,
    Tabloid,
}

impl Paper {
    pub const ALL: [Paper; 4] = [Paper::A4, Paper::A3, Paper::Letter, Paper::Tabloid];
    pub fn label(self) -> &'static str {
        match self {
            Paper::A4 => "A4",
            Paper::A3 => "A3",
            Paper::Letter => "US Letter",
            Paper::Tabloid => "US Tabloid (11 x 17)",
        }
    }
    /// Portrait size in points.
    fn size(self) -> (f32, f32) {
        match self {
            Paper::A4 => (595.28, 841.89),
            Paper::A3 => (841.89, 1190.55),
            Paper::Letter => (612.0, 792.0),
            Paper::Tabloid => (792.0, 1224.0),
        }
    }
}

/// What goes into the report.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReportOptions {
    pub title: String,
    pub show: Show,
    pub paper: Paper,
    pub landscape: bool,
    pub summary: bool,
    pub overall_view: bool,
    pub room_views: bool,
    /// Rooms left out of the room views (by their position among the plan's rooms).
    pub skip_rooms: Vec<usize>,
    pub schedules: bool,
    pub black_and_white: bool,
}

impl Default for ReportOptions {
    fn default() -> Self {
        ReportOptions {
            title: "Floor plan report".into(),
            show: Show::default(),
            paper: Paper::A4,
            landscape: true,
            summary: true,
            overall_view: true,
            room_views: true,
            skip_rooms: Vec::new(),
            schedules: true,
            black_and_white: false,
        }
    }
}

const MARGIN: f32 = 36.0;
const TEXT: Color32 = Color32::from_rgb(0x20, 0x24, 0x2a);
const DIM_TEXT: Color32 = Color32::from_rgb(0x5a, 0x60, 0x68);
const RULE: Color32 = Color32::from_rgb(0xc8, 0xcc, 0xd2);
const HEAD_BG: Color32 = Color32::from_rgb(0xe9, 0xed, 0xf2);
const ROOM_TINT: Color32 = Color32::from_rgb(0xff, 0xf7, 0xd6);
/// One drawing "pixel" in points: line widths in the plan scale from screen pixels by this.
const PT_PER_PX: f32 = 0.55;
/// Millimetres on paper per point.
const MM_PER_PT: f32 = 25.4 / 72.0;
const SCALES: [f32; 14] = [10.0, 20.0, 25.0, 50.0, 75.0, 100.0, 125.0, 150.0, 200.0, 250.0, 500.0, 1000.0, 2000.0, 5000.0];

struct Doc {
    pages: Vec<Page>,
    w: f32,
    h: f32,
    y: f32,
    title: String,
}

impl Doc {
    fn page(&mut self) -> &mut Page {
        self.pages.last_mut().expect("a page exists")
    }
    fn new_page(&mut self) {
        let mut p = Page::new(self.w, self.h);
        p.text(MARGIN, MARGIN - 12.0, 8.0, false, DIM_TEXT, Align::Left, &self.title);
        p.line(pos2(MARGIN, MARGIN - 6.0), pos2(self.w - MARGIN, MARGIN - 6.0), 0.5, RULE);
        self.pages.push(p);
        self.y = MARGIN + 8.0;
    }
    fn bottom(&self) -> f32 {
        self.h - MARGIN
    }
    fn ensure(&mut self, space: f32) {
        if self.y + space > self.bottom() {
            self.new_page();
        }
    }
    fn heading(&mut self, text: &str, size: f32) {
        self.ensure(size * 2.5);
        self.y += size;
        let y = self.y;
        self.page().text(MARGIN, y, size, true, TEXT, Align::Left, text);
        self.y += size * 0.6;
    }
    fn note(&mut self, text: &str) {
        self.ensure(14.0);
        self.y += 10.0;
        let y = self.y;
        self.page().text(MARGIN, y, 9.0, false, DIM_TEXT, Align::Left, text);
        self.y += 4.0;
    }

    /// Key / value lines in two columns.
    fn facts(&mut self, rows: &[(String, String)]) {
        let col = (self.w - 2.0 * MARGIN) / 2.0;
        let line = 15.0;
        let per_col = rows.len().div_ceil(2);
        self.ensure(per_col as f32 * line + 6.0);
        let top = self.y;
        for (i, (k, v)) in rows.iter().enumerate() {
            let c = i / per_col.max(1);
            let r = i % per_col.max(1);
            let x = MARGIN + c as f32 * col;
            let y = top + 12.0 + r as f32 * line;
            self.page().text(x, y, 9.5, false, DIM_TEXT, Align::Left, k);
            self.page().text(x + 120.0, y, 9.5, true, TEXT, Align::Left, v);
        }
        self.y = top + per_col as f32 * line + 8.0;
    }

    /// A table with a header row, repeated on each new page.
    fn table(&mut self, title: &str, headers: &[&str], widths: &[f32], rows: &[Vec<String>]) {
        if rows.is_empty() {
            return;
        }
        let total: f32 = widths.iter().sum();
        let avail = self.w - 2.0 * MARGIN;
        let xs: Vec<f32> = widths
            .iter()
            .scan(MARGIN, |x, w| {
                let here = *x;
                *x += w / total * avail;
                Some(here)
            })
            .collect();
        let row_h = 14.0;
        self.heading(title, 12.0);
        let draw_head = |d: &mut Doc| {
            d.ensure(row_h * 2.0);
            let y = d.y;
            let w = d.w;
            d.page().rect_fill(Rect::from_min_max(pos2(MARGIN, y), pos2(w - MARGIN, y + row_h)), HEAD_BG);
            for (h, x) in headers.iter().zip(&xs) {
                d.page().text(x + 3.0, y + 10.0, 8.5, true, TEXT, Align::Left, h);
            }
            d.y += row_h;
        };
        draw_head(self);
        for row in rows {
            if self.y + row_h > self.bottom() {
                self.new_page();
                draw_head(self);
            }
            let y = self.y;
            for (i, (cell, x)) in row.iter().zip(&xs).enumerate() {
                let next = xs.get(i + 1).copied().unwrap_or(self.w - MARGIN);
                let fit = fit_text(cell, next - x - 6.0, 8.5);
                self.page().text(x + 3.0, y + 10.0, 8.5, false, TEXT, Align::Left, &fit);
            }
            let w = self.w;
            self.page().line(pos2(MARGIN, y + row_h), pos2(w - MARGIN, y + row_h), 0.4, RULE);
            self.y += row_h;
        }
        self.y += 6.0;
    }
}

/// Shorten text with an ellipsis so it fits a column.
fn fit_text(s: &str, width: f32, size: f32) -> String {
    if pdf::text_width(s, size, false) <= width {
        return s.to_string();
    }
    let mut out: String = s.to_string();
    while !out.is_empty() && pdf::text_width(&(out.clone() + "…"), size, false) > width {
        out.pop();
    }
    out + "…"
}

/// A plan view fitted to `area` at the largest standard scale that fits. Returns the scale label.
#[allow(clippy::too_many_arguments)]
fn plan_view(page: &mut Page, area: Rect, world: Rect, plan: &Plan, show: &Show, mono: bool, focus: Option<&Room>, overall_dims: bool) -> String {
    let fit = (area.width() / world.width()).min(area.height() / world.height());
    // Paper millimetres per world millimetre at the fitted size, then round to a standard scale.
    let n_fit = 1.0 / (fit * MM_PER_PT);
    let n = SCALES.iter().copied().find(|s| *s >= n_fit).unwrap_or(n_fit.ceil());
    let scale = 1.0 / (n * MM_PER_PT);
    let origin = area.center() - world.center().to_vec2() * scale;
    page.clip(area);
    let pal = Palette::paper();
    {
        let mut sink = PageSink { page: &mut *page, origin, scale, pt_per_px: PT_PER_PX, mono };
        if let Some(r) = focus {
            let h = vec2(r.wall, r.wall) * 0.5;
            let inner = Rect::from_min_max(r.pos + h, r.pos + r.size - h);
            let tint = if mono { Color32::from_gray(235) } else { ROOM_TINT };
            draw::Sink::fill(&mut sink, &[inner.left_top(), inner.right_top(), inner.right_bottom(), inner.left_bottom()], tint);
        }
        draw::draw_plan(&mut sink, &plan.objects, &pal, show);
        if show.dimensions {
            if overall_dims {
                draw::overall_dimensions(&mut sink, plan, &pal, show);
            }
            if let Some(r) = focus {
                draw::object_dimensions(&mut sink, &Obj::Room(r.clone()), &pal, show.units);
            }
        }
    }
    page.unclip();
    page.rect_stroke(area, 0.6, RULE);
    let label = format!("Scale 1:{}", n as u32);
    page.text(area.max.x - 4.0, area.max.y - 5.0, 8.0, false, DIM_TEXT, Align::Right, &label);
    label
}

fn rooms_touching(plan: &Plan, p: Pos2, tol: f32) -> String {
    let names: Vec<String> = plan
        .objects
        .iter()
        .filter_map(|o| if let Obj::Room(r) = o { Some(r) } else { None })
        .filter(|r| r.edges().iter().any(|e| seg_dist(p, e.a, e.b).0 <= e.t / 2.0 + tol))
        .map(|r| if r.name.is_empty() { "(unnamed)".to_string() } else { r.name.clone() })
        .collect();
    if names.is_empty() {
        "-".into()
    } else {
        names.join(" / ")
    }
}

fn room_containing(plan: &Plan, p: Pos2) -> String {
    plan.objects
        .iter()
        .filter_map(|o| if let Obj::Room(r) = o { Some(r) } else { None })
        .filter(|r| Rect::from_min_size(r.pos, r.size).contains(p))
        .min_by(|a, b| (a.size.x * a.size.y).total_cmp(&(b.size.x * b.size.y)))
        .map(|r| if r.name.is_empty() { "(unnamed)".to_string() } else { r.name.clone() })
        .unwrap_or_else(|| "-".into())
}

fn yes_no(b: bool) -> String {
    if b { "Yes" } else { "No" }.into()
}

fn at(u: Units, p: Pos2) -> String {
    format!("{}, {}", u.len(p.x), u.len(p.y))
}

/// Build the whole report as PDF bytes.
pub fn build(plan: &Plan, o: &ReportOptions, file_name: &str, date: &str) -> Vec<u8> {
    let (pw, ph) = o.paper.size();
    let (w, h) = if o.landscape { (ph, pw) } else { (pw, ph) };
    let title = if o.title.trim().is_empty() { "Floor plan report".to_string() } else { o.title.trim().to_string() };
    let mut d = Doc { pages: Vec::new(), w, h, y: 0.0, title: title.clone() };
    let u = o.show.units;
    let rooms: Vec<&Room> = plan.objects.iter().filter_map(|x| if let Obj::Room(r) = x { Some(r) } else { None }).collect();
    let count = |k: fn(&Obj) -> bool| plan.objects.iter().filter(|x| k(x)).count();
    let world_all = plan.bounds().unwrap_or(Rect::from_min_size(Pos2::ZERO, vec2(10_000.0, 8000.0)));

    // ---- summary and overall view ----
    if o.summary || o.overall_view {
        d.new_page();
        d.y += 10.0;
        let y = d.y + 14.0;
        d.page().text(MARGIN, y, 20.0, true, TEXT, Align::Left, &title);
        d.y = y + 6.0;
        d.note(&format!("{file_name}   |   {date}   |   Units: {}", u.label()));
        if o.summary {
            let mut facts = vec![
                ("Rooms".to_string(), rooms.len().to_string()),
                ("Total floor area".to_string(), u.area(rooms.iter().map(|r| r.area_m2() * 1.0e6).sum())),
            ];
            if let Some(b) = plan.shell_bounds() {
                facts.push(("Overall size".into(), format!("{} x {}", u.len(b.width()), u.len(b.height()))));
            }
            facts.push(("Doors".into(), count(|x| matches!(x, Obj::Door(_))).to_string()));
            facts.push(("Windows".into(), count(|x| matches!(x, Obj::Window(_))).to_string()));
            facts.push(("Furniture items".into(), count(|x| matches!(x, Obj::Fixture(_))).to_string()));
            facts.push(("Free-standing walls".into(), count(|x| matches!(x, Obj::Wall(_))).to_string()));
            facts.push(("Notes".into(), count(|x| matches!(x, Obj::Label(_))).to_string()));
            d.y += 6.0;
            d.facts(&facts);
        }
        if o.overall_view && !plan.objects.is_empty() {
            if d.bottom() - d.y < 220.0 {
                d.new_page();
            }
            d.heading("Whole plan", 12.0);
            let area = Rect::from_min_max(pos2(MARGIN, d.y + 4.0), pos2(w - MARGIN, d.bottom()));
            let pad = world_all.width().max(world_all.height()) * 0.06 + 1200.0;
            plan_view(d.page(), area, world_all.expand(pad), plan, &o.show, o.black_and_white, None, true);
            d.y = d.bottom();
        }
    }

    // ---- one page per room ----
    if o.room_views {
        let n_rooms = rooms.len();
        for (i, r) in rooms.iter().enumerate() {
            if o.skip_rooms.contains(&i) {
                continue;
            }
            d.new_page();
            let name = if r.name.is_empty() { "(unnamed)".to_string() } else { r.name.clone() };
            d.heading(&format!("Room {} of {}: {}", i + 1, n_rooms, name), 15.0);
            let inside = Rect::from_min_size(r.pos, r.size);
            let mut doors = 0;
            let mut windows = 0;
            let mut items: Vec<String> = Vec::new();
            for x in &plan.objects {
                match x {
                    Obj::Door(dr) if r.edges().iter().any(|e| seg_dist(dr.pos, e.a, e.b).0 <= e.t / 2.0 + 5.0) => doors += 1,
                    Obj::Window(wn) if r.edges().iter().any(|e| seg_dist(wn.pos, e.a, e.b).0 <= e.t / 2.0 + 5.0) => windows += 1,
                    Obj::Fixture(f) if inside.contains(f.pos) => items.push(f.name.clone()),
                    _ => {}
                }
            }
            let facts = vec![
                ("Width".to_string(), u.len(r.size.x)),
                ("Depth".to_string(), u.len(r.size.y)),
                ("Clear inside".to_string(), format!("{} x {}", u.len((r.size.x - r.wall).max(0.0)), u.len((r.size.y - r.wall).max(0.0)))),
                ("Floor area".to_string(), u.area(r.area_m2() * 1.0e6)),
                ("Wall thickness".to_string(), u.len(r.wall)),
                ("Doors / windows".to_string(), format!("{doors} / {windows}")),
                ("Position (left, top)".to_string(), at(u, r.pos)),
                ("Furniture".to_string(), if items.is_empty() { "-".into() } else { items.join(", ") }),
            ];
            d.facts(&facts);
            let area = Rect::from_min_max(pos2(MARGIN, d.y + 6.0), pos2(w - MARGIN, d.bottom()));
            let world = inside.expand(r.wall / 2.0 + 1500.0);
            plan_view(d.page(), area, world, plan, &o.show, o.black_and_white, Some(r), false);
            d.y = d.bottom();
        }
    }

    // ---- schedules ----
    if o.schedules && !plan.objects.is_empty() {
        d.new_page();
        d.heading("Schedules: every object and its properties", 15.0);
        let mut rows = Vec::new();
        for (i, r) in rooms.iter().enumerate() {
            rows.push(vec![
                (i + 1).to_string(),
                if r.name.is_empty() { "(unnamed)".into() } else { r.name.clone() },
                u.len(r.size.x),
                u.len(r.size.y),
                u.len(r.wall),
                u.area(r.area_m2() * 1.0e6),
                yes_no(r.show_area),
                at(u, r.pos),
            ]);
        }
        d.table("Rooms", &["#", "Name", "Width", "Depth", "Wall", "Floor area", "Area shown", "Left, top"], &[3.0, 14.0, 9.0, 9.0, 8.0, 9.0, 7.0, 16.0], &rows);

        let mut rows = Vec::new();
        for x in &plan.objects {
            if let Obj::Door(dr) = x {
                let swing = match dr.style {
                    DoorStyle::Single | DoorStyle::Double => format!("{:.0}°", dr.sweep),
                    _ => "-".into(),
                };
                let hinge = if dr.style == DoorStyle::Single { if dr.hinge_right { "Right" } else { "Left" }.to_string() } else { "-".into() };
                rows.push(vec![
                    (rows.len() + 1).to_string(),
                    dr.style.label().into(),
                    u.len(dr.width),
                    u.len(dr.wall),
                    swing,
                    hinge,
                    if dr.swing_out { "Outward" } else { "Inward" }.into(),
                    format!("{:.0}°", dr.angle),
                    rooms_touching(plan, dr.pos, 5.0),
                    at(u, dr.pos),
                ]);
            }
        }
        d.table("Doors", &["#", "Style", "Width", "Wall", "Swing", "Hinge", "Opens", "Direction", "Between", "Centre"], &[3.0, 10.0, 8.0, 7.0, 6.0, 6.0, 7.0, 7.0, 16.0, 15.0], &rows);

        let mut rows = Vec::new();
        for x in &plan.objects {
            if let Obj::Window(wn) = x {
                rows.push(vec![
                    (rows.len() + 1).to_string(),
                    u.len(wn.width),
                    u.len(wn.wall),
                    wn.panes.to_string(),
                    if wn.double_glazed { "Double" } else { "Single" }.into(),
                    format!("{:.0}°", wn.angle),
                    rooms_touching(plan, wn.pos, 5.0),
                    at(u, wn.pos),
                ]);
            }
        }
        d.table("Windows", &["#", "Width", "Wall", "Panes", "Glazing", "Direction", "Room", "Centre"], &[3.0, 9.0, 8.0, 6.0, 8.0, 8.0, 18.0, 16.0], &rows);

        let mut rows = Vec::new();
        for x in &plan.objects {
            if let Obj::Fixture(f) = x {
                let shape = match f.shape {
                    Shape::Rect => "Rectangle",
                    Shape::Rounded => "Rounded",
                    Shape::Ellipse => "Oval",
                };
                rows.push(vec![
                    (rows.len() + 1).to_string(),
                    f.name.clone(),
                    shape.into(),
                    u.len(f.size.x),
                    u.len(f.size.y),
                    format!("{:.0}°", f.angle),
                    room_containing(plan, f.pos),
                    at(u, f.pos),
                ]);
            }
        }
        d.table("Furniture and fittings", &["#", "Name", "Shape", "Width", "Depth", "Turned", "Room", "Centre"], &[3.0, 12.0, 8.0, 8.0, 8.0, 6.0, 14.0, 16.0], &rows);

        let mut rows = Vec::new();
        for x in &plan.objects {
            if let Obj::Wall(wl) = x {
                rows.push(vec![(rows.len() + 1).to_string(), u.len((wl.b - wl.a).length()), u.len(wl.thickness), at(u, wl.a), at(u, wl.b)]);
            }
        }
        d.table("Free-standing walls", &["#", "Length", "Thickness", "Start", "End"], &[3.0, 10.0, 10.0, 18.0, 18.0], &rows);

        let mut rows = Vec::new();
        for x in &plan.objects {
            if let Obj::Label(l) = x {
                rows.push(vec![(rows.len() + 1).to_string(), l.text.clone(), u.len(l.size), at(u, l.pos)]);
            }
        }
        d.table("Notes", &["#", "Text", "Text height", "Position"], &[3.0, 30.0, 10.0, 18.0], &rows);
    }

    if d.pages.is_empty() {
        d.new_page();
        d.note("Nothing was chosen for this report.");
    }
    // Page numbers, now that the total is known.
    let total = d.pages.len();
    for (i, p) in d.pages.iter_mut().enumerate() {
        p.text(w - MARGIN, h - MARGIN + 18.0, 8.0, false, DIM_TEXT, Align::Right, &format!("Page {} of {}", i + 1, total));
        p.text(MARGIN, h - MARGIN + 18.0, 8.0, false, DIM_TEXT, Align::Left, "Made with Floor Plan Builder");
    }
    pdf::finish(&d.pages, &title)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_has_a_page_per_room_and_is_a_pdf() {
        let plan = Plan::sample();
        let rooms = plan.objects.iter().filter(|o| matches!(o, Obj::Room(_))).count();
        let opts = ReportOptions { schedules: false, ..Default::default() };
        let bytes = build(&plan, &opts, "sample", "today");
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.starts_with("%PDF-"));
        assert!(text.trim_end().ends_with("%%EOF"));
        let pages = text.matches("/Type /Page ").count();
        assert!(pages > rooms, "summary page plus one per room");
        let fewer = build(&plan, &ReportOptions { schedules: false, skip_rooms: vec![0], ..Default::default() }, "s", "t");
        assert!(String::from_utf8_lossy(&fewer).matches("/Type /Page ").count() < pages, "skipping a room drops its page");
    }
}
