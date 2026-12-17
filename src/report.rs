//! The PDF report: a summary with the whole plan, a zoomed view of each room, and schedules
//! listing every property of every object.

use crate::draw::{self, Palette, Show};
use crate::headroom::{estimated, low_floor};
use crate::elevation;
use crate::model::{seg_dist, DoorStyle, Obj, Plan, Room};
use crate::pdf::{self, Align, Page, PageSink};
use crate::sheet;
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
    #[serde(default)]
    pub wall_views: bool,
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
            wall_views: true,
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
/// One drawing "pixel" in points: line widths in the plan scale from screen pixels by this.
const PT_PER_PX: f32 = 0.55;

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
            let fit = fit_text(v, col - 126.0, 9.5);
            self.page().text(x + 120.0, y, 9.5, true, TEXT, Align::Left, &fit);
        }
        self.y = top + per_col as f32 * line + 8.0;
    }

    /// A label and its value, the value wrapping onto further lines rather than being cut off.
    fn labelled(&mut self, key: &str, value: &str) {
        let room = self.w - 2.0 * MARGIN - 120.0;
        let mut lines = vec![String::new()];
        for word in value.split_whitespace() {
            let line = lines.last_mut().expect("a line exists");
            let longer = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if line.is_empty() || pdf::text_width(&longer, 9.5, true) <= room {
                *line = longer;
            } else {
                lines.push(word.to_string());
            }
        }
        for (i, line) in lines.iter().enumerate() {
            self.ensure(14.0);
            let y = self.y + 10.0;
            if i == 0 {
                self.page().text(MARGIN, y, 9.5, false, DIM_TEXT, Align::Left, key);
            }
            let fit = fit_text(line, room, 9.5);
            self.page().text(MARGIN + 120.0, y, 9.5, true, TEXT, Align::Left, &fit);
            self.y += 14.0;
        }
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

/// A view of the whole plan, as large as `area` allows.
/// A one-room plan is dimensioned inside its walls; a larger one by its overall extent.
fn plan_view(page: &mut Page, area: Rect, plan: &Plan, show: &Show, mono: bool) {
    let world = plan.bounds().unwrap_or(Rect::from_min_size(Pos2::ZERO, vec2(10_000.0, 8000.0)));
    // Space for the dimension lines below and to the right of the drawing.
    let (near, far) = (8.0, if show.dimensions { 36.0 } else { 8.0 });
    let space = area.size() - egui::Vec2::splat(near + far);
    let scale = (space.x / world.width()).min(space.y / world.height()).max(1e-6);
    let origin = area.center() - vec2(far - near, far - near) * 0.5 - world.center().to_vec2() * scale;
    page.clip(area);
    let pal = Palette::paper();
    let rooms = rooms_of(plan);
    {
        let drawing = Show { furniture_names: false, ..*show };
        let mut sink = PageSink { page: &mut *page, origin, scale, pt_per_px: PT_PER_PX, mono };
        draw::draw_plan(&mut sink, &plan.objects, &pal, &drawing);
        match rooms.as_slice() {
            [room] if show.dimensions => {
                let inner = sheet::interior(room);
                let off = draw::Sink::px(&sink) * 40.0 + room.wall;
                draw::dimension(&mut sink, inner.left_bottom(), inner.right_bottom(), vec2(0.0, 1.0), off, &pal, show.units);
                draw::dimension(&mut sink, inner.right_top(), inner.right_bottom(), vec2(1.0, 0.0), off, &pal, show.units);
            }
            _ => draw::overall_dimensions(&mut sink, plan, &pal, show),
        }
    }
    if show.furniture && show.furniture_names {
        let color = if mono { Color32::BLACK } else { DIM_TEXT };
        for x in &plan.objects {
            if let Obj::Fixture(f) = x {
                let b = x.bounds();
                let tf = |p: Pos2| origin + p.to_vec2() * scale;
                sheet::name_item(page, Rect::from_min_max(tf(b.min), tf(b.max)), &f.name, color);
            }
        }
    }
    page.unclip();
    page.rect_stroke(area, 0.6, RULE);
}

/// A height, starred when it is the usual one rather than one that was entered.
fn height(u: Units, mm: f32, entered: bool) -> String {
    format!("{}{}", u.len(mm), if entered { "" } else { "*" })
}

/// The room's ceiling height, or its lowest and highest where it varies.
fn ceiling_range(u: Units, r: &Room) -> String {
    let heights: Vec<f32> = (0..4).flat_map(|side| r.profile(side)).map(|p| p.1).collect();
    let low = heights.iter().copied().fold(f32::MAX, f32::min);
    let high = heights.iter().copied().fold(0.0, f32::max);
    if high - low < 1.0 {
        height(u, r.ceiling(), r.height.is_some())
    } else {
        format!("{} to {}", u.len(low), u.len(high))
    }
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

fn at(u: Units, p: Pos2) -> String {
    format!("{}, {}", u.len(p.x), u.len(p.y))
}

/// Rows of the key table under a room drawing, one per piece of furniture.
fn item_rows(plan: &Plan, room: &Room, u: Units) -> Vec<[String; 4]> {
    let inner = sheet::interior(room);
    sheet::items(plan, room)
        .iter()
        .map(|it| {
            let name = if it.fixture.name.is_empty() { "(unnamed)" } else { it.fixture.name.as_str() };
            [
                format!("{}. {name}", it.number),
                format!("{} x {}", u.len(it.footprint.width()), u.len(it.footprint.height())),
                u.len((it.footprint.min.x - inner.min.x).max(0.0)),
                u.len((it.footprint.min.y - inner.min.y).max(0.0)),
            ]
        })
        .collect()
}

/// The key table, in two columns to leave the drawing as tall as possible.
fn key_table(page: &mut Page, top: f32, w: f32, rows: &[[String; 4]]) {
    let col = (w - 2.0 * MARGIN - 12.0) / 2.0;
    let per_col = rows.len().div_ceil(2);
    for (c, chunk) in rows.chunks(per_col.max(1)).enumerate() {
        let x = MARGIN + c as f32 * (col + 12.0);
        let at = [x + 3.0, x + col * 0.34, x + col * 0.64, x + col * 0.82];
        page.rect_fill(Rect::from_min_max(pos2(x, top), pos2(x + col, top + KEY_ROW)), HEAD_BG);
        for (i, head) in ["Furniture", "Width x depth", "From left wall", "From top wall"].iter().enumerate() {
            page.text(at[i], top + 8.5, 7.5, true, TEXT, Align::Left, head);
        }
        for (n, row) in chunk.iter().enumerate() {
            let y = top + KEY_ROW * (n + 1) as f32;
            for (i, cell) in row.iter().enumerate() {
                let next = at.get(i + 1).copied().unwrap_or(x + col);
                let fit = fit_text(cell, next - at[i] - 4.0, 7.5);
                page.text(at[i], y + 8.5, 7.5, false, TEXT, Align::Left, &fit);
            }
            page.line(pos2(x, y + KEY_ROW), pos2(x + col, y + KEY_ROW), 0.3, RULE);
        }
    }
}
const KEY_ROW: f32 = 12.0;

/// How much of a room's floor has full standing height, if some of it has not.
fn standing(r: &Room, show: &Show) -> Option<String> {
    let low = low_floor(r, show.low_limit).area;
    let all = r.area_m2() * 1.0e6;
    (show.low_ceilings && low > all * 0.001).then(|| format!("{} of {}", show.units.area((all - low).max(0.0)), show.units.area(all)))
}

fn rooms_of(plan: &Plan) -> Vec<&Room> {
    plan.objects.iter().filter_map(|x| if let Obj::Room(r) = x { Some(r) } else { None }).collect()
}

/// Build the whole report as PDF bytes.
pub fn build(plan: &Plan, o: &ReportOptions, file_name: &str, date: &str) -> Vec<u8> {
    let o = &ReportOptions { show: Show { low_limit: plan.low_limit(), ..o.show }, ..o.clone() };
    let (pw, ph) = o.paper.size();
    let (w, h) = if o.landscape { (ph, pw) } else { (pw, ph) };
    let title = if o.title.trim().is_empty() { "Floor plan report".to_string() } else { o.title.trim().to_string() };
    let mut d = Doc { pages: Vec::new(), w, h, y: 0.0, title: title.clone() };
    let u = o.show.units;
    let rooms = rooms_of(plan);
    let count = |k: fn(&Obj) -> bool| plan.objects.iter().filter(|x| k(x)).count();
    let meta = format!("{file_name}   |   {date}   |   Units: {}", u.label());

    // ---- summary and overall view ----
    if o.summary || o.overall_view {
        d.new_page();
        d.y += 10.0;
        let y = d.y + 14.0;
        d.page().text(MARGIN, y, 20.0, true, TEXT, Align::Left, &title);
        d.y = y + 6.0;
        d.note(&meta);
        if o.summary {
            let mut facts = vec![
                ("Rooms".to_string(), rooms.len().to_string()),
                ("Total floor area".to_string(), u.area(rooms.iter().map(|r| r.area_m2() * 1.0e6).sum())),
            ];
            let size = |r: &Room| {
                let inner = sheet::interior(r);
                format!("{} x {}", u.len(inner.width()), u.len(inner.height()))
            };
            match rooms.as_slice() {
                [room] => {
                    facts.push(("Inside the walls".into(), size(room)));
                    facts.push(("Ceiling height".into(), height(u, room.ceiling(), room.height.is_some())));
                    if let Some(standing) = standing(room, &o.show) {
                        facts.push((format!("Headroom of {} or more", u.len(o.show.low_limit)), standing));
                    }
                    for c in &room.ceilings {
                        let side = usize::from(c.wall);
                        let points = room.profile(side);
                        let heights: Vec<String> = points.iter().map(|p| u.len(p.1)).collect();
                        facts.push((format!("Ceiling, {} wall", elevation::WALLS[side].to_lowercase()), heights.join(" to ")));
                    }
                }
                _ => {
                    if let Some(b) = plan.shell_bounds() {
                        facts.push(("Overall size".into(), format!("{} x {}", u.len(b.width()), u.len(b.height()))));
                    }
                }
            }
            let counts = [
                ("Doors", count(|x| matches!(x, Obj::Door(_)))),
                ("Windows", count(|x| matches!(x, Obj::Window(_)))),
                ("Furniture items", count(|x| matches!(x, Obj::Fixture(_)))),
                ("Free-standing walls", count(|x| matches!(x, Obj::Wall(_)))),
                ("Notes", count(|x| matches!(x, Obj::Label(_)))),
            ];
            facts.extend(counts.iter().filter(|c| c.1 > 0).map(|c| (c.0.to_string(), c.1.to_string())));
            d.y += 6.0;
            d.facts(&facts);
            // Each room's details, with its furniture listed in full.
            for room in &rooms {
                let name = if room.name.is_empty() { "(unnamed)" } else { room.name.as_str() };
                let openings = |door: bool| {
                    plan.objects
                        .iter()
                        .filter(|x| match x {
                            Obj::Door(dr) => door && sheet::on_wall(room, dr.pos, dr.width).is_some(),
                            Obj::Window(wn) => !door && sheet::on_wall(room, wn.pos, wn.width).is_some(),
                            _ => false,
                        })
                        .count()
                };
                let items: Vec<String> = sheet::items(plan, room).iter().map(|i| i.fixture.name.clone()).collect();
                let items = if items.is_empty() { "-".to_string() } else { items.join(", ") };
                if rooms.len() > 1 {
                    let line = format!("{}, {}, {} door(s), {} window(s)", size(room), u.area(room.area_m2() * 1.0e6), openings(true), openings(false));
                    d.labelled(name, &line);
                    d.labelled("", &items);
                } else {
                    d.labelled("Room", name);
                    d.labelled("Furniture", &items);
                }
            }
            d.y += 4.0;
        }
        if o.overall_view && !plan.objects.is_empty() {
            if d.bottom() - d.y < 220.0 {
                d.new_page();
            }
            d.heading("Whole plan", 12.0);
            if rooms.iter().any(|r| standing(r, &o.show).is_some()) {
                d.note(&format!("Shaded floor has less than {} of headroom.", u.len(o.show.low_limit)));
            }
            let area = Rect::from_min_max(pos2(MARGIN, d.y + 4.0), pos2(w - MARGIN, d.bottom()));
            plan_view(d.page(), area, plan, &o.show, o.black_and_white);
            d.y = d.bottom();
        }
    }

    // ---- one sheet per room ----
    if o.room_views {
        let n_rooms = rooms.len();
        for (i, r) in rooms.iter().enumerate() {
            if o.skip_rooms.contains(&i) {
                continue;
            }
            d.new_page();
            let name = if r.name.is_empty() { "(unnamed)".to_string() } else { r.name.clone() };
            let inner = sheet::interior(r);
            d.heading(&format!("Room {} of {}: {}", i + 1, n_rooms, name), 15.0);
            d.note(&format!(
                "Inside the walls: {} wide x {} deep, {}. Teal lines measure along the walls; orange lines show open floor.",
                u.len(inner.width()),
                u.len(inner.height()),
                u.area(r.area_m2() * 1.0e6)
            ));
            if let Some(standing) = standing(r, &o.show) {
                let limit = u.len(o.show.low_limit);
                let guess = if estimated(r) { " Away from the walls this is an estimate." } else { "" };
                d.note(&format!("Shaded floor has less than {limit} of headroom. Full standing height: {standing}.{guess}"));
            }

            let rows = item_rows(plan, r, u);
            let table_h = if rows.is_empty() { 0.0 } else { KEY_ROW * (rows.len().div_ceil(2) + 1) as f32 + 6.0 };
            // A very long list goes to the next page so the drawing keeps its size.
            let beside = table_h <= (d.bottom() - d.y) * 0.3;
            let bottom = d.bottom() - if beside { table_h } else { 0.0 };
            let area = Rect::from_min_max(pos2(MARGIN, d.y + 2.0), pos2(w - MARGIN, bottom));
            sheet::draw_room(d.page(), area, plan, r, &o.show, o.black_and_white);
            if !rows.is_empty() {
                if beside {
                    key_table(d.page(), bottom + 6.0, w, &rows);
                } else {
                    let cells: Vec<Vec<String>> = rows.iter().map(|r| r.to_vec()).collect();
                    d.new_page();
                    d.table(&format!("Furniture in {name}"), &["Furniture", "Width x depth", "From left wall", "From top wall"], &[18.0, 14.0, 10.0, 10.0], &cells);
                }
            }
            d.y = d.bottom();
        }
    }

    // ---- side views of the walls, two to a page ----
    if o.wall_views {
        for (i, r) in rooms.iter().enumerate() {
            if o.skip_rooms.contains(&i) {
                continue;
            }
            let name = if r.name.is_empty() { "(unnamed)" } else { r.name.as_str() };
            for pair in [[0, 2], [3, 1]] {
                d.new_page();
                d.heading(&format!("{name}: {} and {} walls", elevation::WALLS[pair[0]], elevation::WALLS[pair[1]].to_lowercase()), 15.0);
                d.note("Each wall as you see it standing in the room. Furniture within 12 inches (305 mm) of the wall is shown.");
                let views = pair.map(|side| elevation::view(plan, r, side));
                let area = Rect::from_min_max(pos2(MARGIN, d.y + 4.0), pos2(w - MARGIN, d.bottom() - 12.0));
                let (cells, scale) = elevation::layout(area, &views[0], &views[1]);
                for (cell, view) in cells.iter().zip(&views) {
                    let tallest = views[0].tallest().max(views[1].tallest());
                    elevation::draw(d.page(), *cell, scale, tallest, view, u, o.black_and_white);
                }
                if views.iter().any(|v| v.ceiling_assumed || v.parts.iter().any(|p| p.assumed)) {
                    let y = d.bottom() - 2.0;
                    d.page().text(MARGIN, y, 8.0, false, DIM_TEXT, Align::Left, "* Typical height, not measured. Enter the real one in the app's Properties panel.");
                }
                d.y = d.bottom();
            }
        }
    }

    // ---- schedules ----
    if o.schedules && !plan.objects.is_empty() {
        d.new_page();
        d.heading("Schedules: every object and its properties", 15.0);
        let mut rows = Vec::new();
        for (i, r) in rooms.iter().enumerate() {
            let inner = sheet::interior(r);
            rows.push(vec![
                (i + 1).to_string(),
                if r.name.is_empty() { "(unnamed)".into() } else { r.name.clone() },
                u.len(inner.width()),
                u.len(inner.height()),
                u.area(r.area_m2() * 1.0e6),
                ceiling_range(u, r),
            ]);
        }
        let assumed = plan.objects.iter().any(|o| match o {
            Obj::Room(r) => r.height.is_none(),
            Obj::Door(d) => d.height.is_none(),
            Obj::Window(w) => w.height.is_none() || w.sill.is_none(),
            Obj::Fixture(f) => f.height.is_none(),
            _ => false,
        });
        if assumed {
            d.note("* Typical height, not measured.");
        }
        d.table("Rooms (inside the walls)", &["#", "Name", "Width", "Depth", "Floor area", "Ceiling"], &[3.0, 24.0, 12.0, 12.0, 12.0, 10.0], &rows);

        // The wall and distance from its corner, in the first room the opening belongs to.
        let placed = |p: Pos2, width: f32| -> (String, String, String) {
            let found = rooms.iter().find_map(|r| sheet::on_wall(r, p, width));
            match found {
                Some(a) => (rooms_touching(plan, p, 5.0), a.wall.to_string(), u.len(a.from_corner)),
                None => ("-".into(), "-".into(), "-".into()),
            }
        };

        let mut rows = Vec::new();
        for x in &plan.objects {
            if let Obj::Door(dr) = x {
                let swings = matches!(dr.style, DoorStyle::Single | DoorStyle::Double);
                let swing = if swings { format!("{:.0}°", dr.sweep) } else { "-".into() };
                let hinge = if dr.style == DoorStyle::Single { if dr.hinge_right { "Right" } else { "Left" }.to_string() } else { "-".into() };
                let opens = if !swings { "-" } else if dr.swing_out { "Outward" } else { "Inward" };
                let (room, wall, from) = placed(dr.pos, dr.width);
                rows.push(vec![(rows.len() + 1).to_string(), dr.style.label().into(), u.len(dr.width), height(u, dr.head(), dr.height.is_some()), swing, hinge, opens.into(), room, wall, from]);
            }
        }
        d.table("Doors", &["#", "Style", "Width", "Height", "Swing", "Hinge", "Opens", "Room", "Wall", "From corner"], &[3.0, 12.0, 8.0, 8.0, 6.0, 6.0, 8.0, 16.0, 8.0, 10.0], &rows);

        let mut rows = Vec::new();
        for x in &plan.objects {
            if let Obj::Window(wn) = x {
                let (room, wall, from) = placed(wn.pos, wn.width);
                rows.push(vec![
                    (rows.len() + 1).to_string(),
                    u.len(wn.width),
                    height(u, wn.tall(), wn.height.is_some()),
                    height(u, wn.sill_height(), wn.sill.is_some()),
                    wn.panes.to_string(),
                    if wn.double_glazed { "Double" } else { "Single" }.into(),
                    room,
                    wall,
                    from,
                ]);
            }
        }
        d.table("Windows", &["#", "Width", "Height", "Sill", "Panes", "Glazing", "Room", "Wall", "From corner"], &[3.0, 10.0, 9.0, 9.0, 6.0, 8.0, 20.0, 8.0, 10.0], &rows);

        let mut rows = Vec::new();
        for x in &plan.objects {
            if let Obj::Fixture(f) = x {
                let shape = f.shape_label();
                let foot = x.bounds();
                let home = rooms.iter().find(|r| Rect::from_min_size(r.pos, r.size).contains(f.pos));
                let (left, top) = home.map_or(("-".to_string(), "-".to_string()), |r| {
                    let inner = sheet::interior(r);
                    (u.len((foot.min.x - inner.min.x).max(0.0)), u.len((foot.min.y - inner.min.y).max(0.0)))
                });
                rows.push(vec![
                    (rows.len() + 1).to_string(),
                    f.name.clone(),
                    shape.into(),
                    u.len(f.size.x),
                    u.len(f.size.y),
                    height(u, f.tall(), f.height.is_some()),
                    format!("{:.0}°", f.angle),
                    room_containing(plan, f.pos),
                    left,
                    top,
                ]);
            }
        }
        d.table("Furniture and fittings", &["#", "Name", "Shape", "Width", "Depth", "Height", "Turned", "Room", "From left wall", "From top wall"], &[3.0, 14.0, 8.0, 8.0, 8.0, 8.0, 6.0, 12.0, 10.0, 10.0], &rows);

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
        p.text(MARGIN, h - MARGIN + 18.0, 8.0, false, DIM_TEXT, Align::Left, &format!("Made with Floor Plan Builder {}", crate::VERSION));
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

    #[test]
    fn standing_height_is_given_only_where_some_floor_is_low() {
        let plan = Plan::sample();
        let notes = |show: Show| {
            let bytes = build(&plan, &ReportOptions { show, ..Default::default() }, "sample", "today");
            String::from_utf8_lossy(&bytes).matches("Full standing height").count()
        };
        let show = Show { units: plan.units, ..Show::default() };
        assert_eq!(notes(show), 1, "the bedroom");
        assert_eq!(notes(Show { low_ceilings: false, ..show }), 0);
    }

    #[test]
    fn one_room_plan_has_an_overview_and_a_room_sheet() {
        let mut plan = Plan::sample();
        plan.objects.truncate(1);
        let opts = ReportOptions { schedules: false, ..Default::default() };
        let bytes = build(&plan, &opts, "one", "today");
        // Overview, room sheet and two pages of walls.
        assert_eq!(String::from_utf8_lossy(&bytes).matches("/Type /Page ").count(), 4);
    }
}
