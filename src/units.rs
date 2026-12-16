//! Display units. Everything is stored in millimetres; these only change how lengths and areas
//! are shown and typed.

use serde::{Deserialize, Serialize};

pub const MM_PER_INCH: f64 = 25.4;
pub const MM2_PER_FT2: f64 = 92_903.04;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Units {
    #[default]
    Mm,
    Cm,
    M,
    FtIn,
    In,
}

impl Units {
    pub const ALL: [Units; 5] = [Units::Mm, Units::Cm, Units::M, Units::FtIn, Units::In];

    pub fn label(self) -> &'static str {
        match self {
            Units::Mm => "Millimetres",
            Units::Cm => "Centimetres",
            Units::M => "Metres",
            Units::FtIn => "Feet and inches",
            Units::In => "Inches",
        }
    }

    pub fn is_imperial(self) -> bool {
        matches!(self, Units::FtIn | Units::In)
    }

    /// A length for a dimension line (no unit name for mm, like the original's dimension text).
    pub fn dim(self, mm: f32) -> String {
        match self {
            Units::Mm => format!("{:.0}", mm),
            _ => self.len(mm),
        }
    }

    /// A length with its unit.
    pub fn len(self, mm: f32) -> String {
        let mm = mm as f64;
        match self {
            Units::Mm => format!("{:.0} mm", mm),
            Units::Cm => format!("{} cm", trim(mm / 10.0, 1)),
            Units::M => format!("{:.2} m", mm / 1000.0),
            Units::In => format!("{}\"", trim(mm / MM_PER_INCH, 2)),
            Units::FtIn => feet_inches(mm),
        }
    }

    /// A floor area.
    pub fn area(self, mm2: f32) -> String {
        // An empty sum is -0.0, which would print as "-0".
        let mm2 = mm2 + 0.0;
        if self.is_imperial() {
            format!("{:.0} ft²", mm2 as f64 / MM2_PER_FT2)
        } else {
            format!("{:.1} m²", mm2 as f64 / 1.0e6)
        }
    }

    /// Read a typed length back into millimetres. Accepts the current unit's form, plain numbers
    /// in the current unit (inches for feet-and-inches), and explicit units: mm, cm, m, ', ", ft, in.
    pub fn parse(self, s: &str) -> Option<f64> {
        let t = s.trim().to_lowercase().replace(',', ".");
        if t.is_empty() {
            return None;
        }
        // Explicit metric suffixes.
        for (suf, k) in [("mm", 1.0), ("cm", 10.0), ("m", 1000.0)] {
            if let Some(n) = t.strip_suffix(suf) {
                if let Ok(v) = n.trim().parse::<f64>() {
                    return Some(v * k).filter(|v| v.is_finite());
                }
            }
        }
        if t.contains('\'') || t.contains('"') || t.contains("ft") || t.contains("in") {
            return parse_feet_inches(&t);
        }
        let v = parse_number(&t)?;
        let mm = match self {
            Units::Mm => v,
            Units::Cm => v * 10.0,
            Units::M => v * 1000.0,
            Units::In | Units::FtIn => v * MM_PER_INCH,
        };
        Some(mm).filter(|v| v.is_finite())
    }

    /// Drag speed (mm per pixel) that feels natural for the unit.
    pub fn drag_speed(self) -> f64 {
        if self.is_imperial() {
            MM_PER_INCH / 4.0
        } else {
            10.0
        }
    }
}

fn trim(v: f64, decimals: usize) -> String {
    let s = format!("{:.*}", decimals, v);
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

/// Architectural feet and inches to the nearest 1/8 inch, e.g. 12' 6 1/2".
pub fn feet_inches(mm: f64) -> String {
    let neg = mm < 0.0;
    let eighths = (mm.abs() / MM_PER_INCH * 8.0).round() as i64;
    let feet = eighths / 96;
    let rem = eighths % 96;
    let inches = rem / 8;
    let frac = rem % 8;
    let frac_s = match frac {
        0 => String::new(),
        n => {
            let (mut a, mut b) = (n, 8);
            while a % 2 == 0 {
                a /= 2;
                b /= 2;
            }
            format!(" {a}/{b}")
        }
    };
    let sign = if neg { "-" } else { "" };
    if feet > 0 {
        format!("{sign}{feet}' {inches}{frac_s}\"")
    } else {
        format!("{sign}{inches}{frac_s}\"")
    }
}

/// A number that may carry a fraction: "6", "6.5", "6 1/2", "1/2".
fn parse_number(t: &str) -> Option<f64> {
    let t = t.trim();
    if t.is_empty() {
        return Some(0.0);
    }
    let mut total = 0.0;
    for part in t.split_whitespace() {
        if let Some((a, b)) = part.split_once('/') {
            let (a, b) = (a.parse::<f64>().ok()?, b.parse::<f64>().ok()?);
            if b == 0.0 {
                return None;
            }
            total += a / b;
        } else {
            total += part.parse::<f64>().ok()?;
        }
    }
    Some(total)
}

/// "12' 6 1/2\"", "12ft 6in", "12'", "6\"", "12'-6\"" -> millimetres.
fn parse_feet_inches(t: &str) -> Option<f64> {
    let t = t.replace("feet", "'").replace("foot", "'").replace("ft", "'").replace("inches", "\"").replace("inch", "\"").replace("in", "\"");
    let (feet_s, rest) = match t.split_once('\'') {
        Some((f, r)) => (f, r),
        None => ("", t.as_str()),
    };
    let rest = rest.trim().trim_start_matches('-').trim();
    let inch_s = rest.trim_end_matches('"').trim();
    let feet = if feet_s.trim().is_empty() { 0.0 } else { parse_number(feet_s)? };
    let inches = parse_number(inch_s)?;
    let mm = (feet * 12.0 + inches) * MM_PER_INCH;
    Some(mm).filter(|v| v.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feet_and_inches_round_trip_within_an_eighth() {
        for mm in [0.0f64, 12.7, 914.4, 3048.0, 3810.0 + 12.7, 12_345.0] {
            let s = feet_inches(mm);
            let back = Units::FtIn.parse(&s).expect("reads its own output");
            assert!((back - mm).abs() <= MM_PER_INCH / 16.0 + 1e-6, "{mm} -> {s} -> {back}");
        }
    }

    #[test]
    fn typed_forms_are_understood() {
        let ft = |s| Units::FtIn.parse(s).unwrap();
        assert!((ft("10'") - 3048.0).abs() < 1e-6);
        assert!((ft("10ft 6in") - ft("10' 6\"")).abs() < 1e-6);
        assert!(ft("6 1/2\"") > ft("6\""));
        assert!((Units::FtIn.parse("900mm").unwrap() - 900.0).abs() < 1e-6);
        assert!((Units::M.parse("2.5").unwrap() - 2500.0).abs() < 1e-6);
        assert!(Units::Mm.parse("abc").is_none());
    }
}
