//! Colour lists kept between runs, as text.

use crate::entities::document::model::Color;

pub fn hex_list(v: &[Color]) -> String {
    v.iter().map(|c| format!("{:02X}{:02X}{:02X}", c.0, c.1, c.2)).collect::<Vec<_>>().join(",")
}

pub fn parse_colors(s: &str) -> Vec<Color> {
    s.split(',')
        .filter_map(|h| {
            let v = u32::from_str_radix(h.trim().trim_start_matches('#'), 16).ok()?;
            (h.trim().trim_start_matches('#').len() == 6).then(|| Color((v >> 16) as u8, (v >> 8) as u8, v as u8))
        })
        .collect()
}
