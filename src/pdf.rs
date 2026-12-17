//! A small PDF writer: vector paths, clipping and text in the standard Helvetica fonts
//! (WinAnsi encoding, so no font files need embedding). Coordinates passed in are points from
//! the top-left corner of the page; they are flipped to PDF's bottom-left origin here.

use crate::draw::Sink;
use egui::{Color32, Pos2, Rect};
use std::fmt::Write as _;

/// Helvetica advance widths (1/1000 em) for characters 32..=126.
const HELV: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556,
    556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833,
    722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556,
    556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334,
    260, 334, 584,
];

/// Helvetica-Bold advance widths for characters 32..=126.
const HELV_B: [u16; 95] = [
    278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556,
    556, 556, 556, 333, 333, 584, 584, 584, 611, 975, 722, 722, 722, 722, 667, 611, 778, 722, 278, 556, 722, 611, 833,
    722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 333, 278, 333, 584, 556, 333, 556, 611, 556, 611,
    556, 333, 611, 611, 278, 278, 556, 278, 889, 611, 611, 611, 611, 389, 556, 333, 611, 556, 778, 556, 556, 500, 389,
    280, 389, 584,
];

/// Map a character to its WinAnsi byte, or '?' when the font can't show it.
fn win_ansi(c: char) -> u8 {
    let u = c as u32;
    match u {
        0x20..=0x7e => u as u8,
        0xa0..=0xff => u as u8,
        0x2026 => 0x85, // ellipsis
        0x2013 => 0x96, // en dash
        0x2014 => 0x97, // em dash
        0x2018 => 0x91,
        0x2019 => 0x92,
        0x201c => 0x93,
        0x201d => 0x94,
        0x2022 => 0x95, // bullet
        _ => b'?',
    }
}

pub fn text_width(text: &str, size: f32, bold: bool) -> f32 {
    let table = if bold { &HELV_B } else { &HELV };
    let units: u32 = text
        .chars()
        .map(|c| {
            let b = win_ansi(c);
            if (32..=126).contains(&b) {
                table[(b - 32) as usize] as u32
            } else {
                556
            }
        })
        .sum();
    units as f32 * size / 1000.0
}

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// One page being written.
pub struct Page {
    pub w: f32,
    pub h: f32,
    buf: Vec<u8>,
}

fn n(v: f32) -> String {
    if !v.is_finite() {
        return "0".into();
    }
    let s = format!("{:.2}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-" || s == "-0" {
        "0".into()
    } else {
        s.to_string()
    }
}

fn rgb(c: Color32) -> String {
    format!("{} {} {}", n(c.r() as f32 / 255.0), n(c.g() as f32 / 255.0), n(c.b() as f32 / 255.0))
}

impl Page {
    pub fn new(w: f32, h: f32) -> Page {
        Page { w, h, buf: Vec::new() }
    }

    fn op(&mut self, s: &str) {
        self.buf.extend_from_slice(s.as_bytes());
        self.buf.push(b'\n');
    }

    fn y(&self, y: f32) -> f32 {
        self.h - y
    }

    fn path(&mut self, pts: &[Pos2]) {
        let mut s = String::new();
        for (i, p) in pts.iter().enumerate() {
            let _ = write!(s, "{} {} {} ", n(p.x), n(self.y(p.y)), if i == 0 { "m" } else { "l" });
        }
        self.op(&s);
    }

    pub fn fill_poly(&mut self, pts: &[Pos2], color: Color32) {
        if pts.len() < 3 {
            return;
        }
        self.op(&format!("{} rg", rgb(color)));
        self.path(pts);
        self.op("h f");
    }

    /// Fill several pieces as one shape.
    pub fn fill_pieces(&mut self, pieces: &[Vec<Pos2>], color: Color32) {
        self.op(&format!("{} rg", rgb(color)));
        for p in pieces.iter().filter(|p| p.len() > 2) {
            self.path(p);
            self.op("h");
        }
        self.op("f");
    }

    pub fn stroke(&mut self, pts: &[Pos2], width: f32, color: Color32, closed: bool) {
        if pts.len() < 2 {
            return;
        }
        self.op(&format!("{} RG {} w 1 J 1 j", rgb(color), n(width)));
        self.path(pts);
        self.op(if closed { "h S" } else { "S" });
    }

    pub fn rect_fill(&mut self, r: Rect, color: Color32) {
        self.op(&format!("{} rg {} {} {} {} re f", rgb(color), n(r.min.x), n(self.y(r.max.y)), n(r.width()), n(r.height())));
    }

    pub fn rect_stroke(&mut self, r: Rect, width: f32, color: Color32) {
        self.op(&format!("{} RG {} w {} {} {} {} re S", rgb(color), n(width), n(r.min.x), n(self.y(r.max.y)), n(r.width()), n(r.height())));
    }

    pub fn line(&mut self, a: Pos2, b: Pos2, width: f32, color: Color32) {
        self.stroke(&[a, b], width, color, false);
    }

    /// Text with its baseline at `y`.
    #[allow(clippy::too_many_arguments)] // Every one of them says something different about the text.
    pub fn text(&mut self, x: f32, y: f32, size: f32, bold: bool, color: Color32, align: Align, text: &str) {
        let w = text_width(text, size, bold);
        let x = match align {
            Align::Left => x,
            Align::Center => x - w / 2.0,
            Align::Right => x - w,
        };
        let head = format!("BT /{} {} Tf {} rg {} {} Td ", if bold { "F2" } else { "F1" }, n(size), rgb(color), n(x), n(self.y(y)));
        self.buf.extend_from_slice(head.as_bytes());
        self.literal(text);
        self.buf.extend_from_slice(b" Tj ET\n");
    }

    /// A PDF string: the text in WinAnsi with its delimiters escaped.
    fn literal(&mut self, text: &str) {
        self.buf.push(b'(');
        for c in text.chars() {
            match win_ansi(c) {
                b'(' => self.buf.extend_from_slice(b"\\("),
                b')' => self.buf.extend_from_slice(b"\\)"),
                b'\\' => self.buf.extend_from_slice(b"\\\\"),
                b => self.buf.push(b),
            }
        }
        self.buf.push(b')');
    }

    /// Text reading upwards, centred on `y`, with its baseline at `x`.
    pub fn text_up(&mut self, x: f32, y: f32, size: f32, color: Color32, text: &str) {
        let start = y + text_width(text, size, false) / 2.0;
        let head = format!("BT /F1 {} Tf {} rg 0 1 -1 0 {} {} Tm ", n(size), rgb(color), n(x), n(self.y(start)));
        self.buf.extend_from_slice(head.as_bytes());
        self.literal(text);
        self.buf.extend_from_slice(b" Tj ET\n");
    }

    /// Restrict drawing to `r` until `unclip`.
    pub fn clip(&mut self, r: Rect) {
        self.op(&format!("q {} {} {} {} re W n", n(r.min.x), n(self.y(r.max.y)), n(r.width()), n(r.height())));
    }

    pub fn unclip(&mut self) {
        self.op("Q");
    }
}

/// Draws plan geometry (world millimetres) into a rectangle of a page.
pub struct PageSink<'a> {
    pub page: &'a mut Page,
    pub origin: Pos2,
    pub scale: f32,
    /// Points per drawing "pixel" (line widths and minimum text sizes).
    pub pt_per_px: f32,
    pub mono: bool,
}

impl PageSink<'_> {
    fn tf(&self, p: Pos2) -> Pos2 {
        self.origin + p.to_vec2() * self.scale
    }
    /// Text height on the page.
    fn points(&self, size: f32, min_px: f32) -> f32 {
        (size * self.scale).max(min_px * self.pt_per_px * 0.8).min(28.0)
    }
    fn color(&self, c: Color32) -> Color32 {
        if !self.mono {
            return c;
        }
        // Black and white: keep light fills (wall grey, paper) light, make lines black.
        let lum = 0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32;
        if lum > 200.0 {
            c
        } else {
            Color32::BLACK
        }
    }
}

impl Sink for PageSink<'_> {
    fn fill(&mut self, pts: &[Pos2], color: Color32) {
        let p: Vec<Pos2> = pts.iter().map(|p| self.tf(*p)).collect();
        let c = if self.mono && color != Color32::WHITE { Color32::from_gray(150) } else { color };
        self.page.fill_poly(&p, c);
    }
    fn shade(&mut self, pieces: &[Vec<Pos2>], color: Color32) {
        let pieces: Vec<Vec<Pos2>> = pieces.iter().map(|p| p.iter().map(|q| self.tf(*q)).collect()).collect();
        self.page.fill_pieces(&pieces, if self.mono { Color32::from_gray(225) } else { color });
    }
    fn text_size(&self, size: f32, min_px: f32, text: &str) -> egui::Vec2 {
        let pt = self.points(size, min_px);
        egui::vec2(text_width(text, pt, false), pt) / self.scale.max(1e-9)
    }
    fn line(&mut self, pts: &[Pos2], width_px: f32, color: Color32, closed: bool) {
        let p: Vec<Pos2> = pts.iter().map(|p| self.tf(*p)).collect();
        let c = self.color(color);
        self.page.stroke(&p, width_px * self.pt_per_px, c, closed);
    }
    fn text(&mut self, pos: Pos2, size: f32, min_px: f32, color: Color32, text: &str) {
        let pt = self.points(size, min_px);
        let p = self.tf(pos);
        let c = self.color(color);
        self.page.text(p.x, p.y + pt * 0.35, pt, false, c, Align::Center, text);
    }
    fn side_text(&mut self, pos: Pos2, size: f32, min_px: f32, color: Color32, text: &str) {
        let pt = self.points(size, min_px);
        let p = self.tf(pos);
        let c = self.color(color);
        self.page.text_up(p.x + pt * 0.35, p.y, pt, c, text);
    }
    fn px(&self) -> f32 {
        self.pt_per_px / self.scale.max(1e-9)
    }
}

/// Assemble the pages into a PDF file.
pub fn finish(pages: &[Page], title: &str) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let mut offsets: Vec<usize> = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n");
    let page_count = pages.len();
    // Objects: 1 catalog, 2 pages, 3 Helvetica, 4 Helvetica-Bold, 5 info, then page + content pairs.
    let first_page = 6;
    let kids: Vec<String> = (0..page_count).map(|i| format!("{} 0 R", first_page + i * 2)).collect();
    let mut objs: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), page_count).into_bytes(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_vec(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>".to_vec(),
    ];
    let safe_title: String = title.chars().filter(|c| c.is_ascii() && !matches!(c, '(' | ')' | '\\')).collect();
    objs.push(format!("<< /Title ({safe_title}) /Producer (Floor Plan Builder) >>").into_bytes());
    for (i, p) in pages.iter().enumerate() {
        let content_id = first_page + i * 2 + 1;
        objs.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents {} 0 R >>",
                n(p.w),
                n(p.h),
                content_id
            )
            .into_bytes(),
        );
        let mut c = format!("<< /Length {} >>\nstream\n", p.buf.len()).into_bytes();
        c.extend_from_slice(&p.buf);
        c.extend_from_slice(b"\nendstream");
        objs.push(c);
    }
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(o);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for off in offsets {
        out.extend_from_slice(format!("{:010} 00000 n \n", off).as_bytes());
    }
    out.extend_from_slice(
        format!("trailer\n<< /Size {} /Root 1 0 R /Info 5 0 R >>\nstartxref\n{}\n%%EOF\n", objs.len() + 1, xref).as_bytes(),
    );
    out
}
