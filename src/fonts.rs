//! Fonts installed on this computer: the families for Preferences › Select Font, and the
//! file of one (`font_face`) for the editor text.

use std::sync::OnceLock;

/// Every installed font, scanned once (a few hundred ms) on first use.
fn db() -> &'static fontdb::Database {
    static DB: OnceLock<fontdb::Database> = OnceLock::new();
    DB.get_or_init(|| {
        let mut d = fontdb::Database::new();
        d.load_system_fonts();
        d
    })
}

/// Scan the fonts in the background, so the first use doesn't wait.
pub fn warm_up() {
    std::thread::spawn(|| {
        db();
    });
}

#[derive(Clone, Debug, PartialEq)]
pub struct Family {
    pub name: String,
    /// Every character is the same width (what code is usually set in).
    pub mono: bool,
}

/// Whether egui can draw text with this face: it has glyph outlines (TrueType `glyf` or
/// CFF). Bitmap-only fonts such as macOS's "GB18030 Bitmap" give egui no usable line
/// height (NaN), which broke the editor's layout.
fn has_outlines(data: &[u8], index: u32) -> bool {
    let Ok(face) = ttf_parser::Face::parse(data, index) else {
        return false;
    };
    let raw = face.raw_face();
    face.units_per_em() > 0
        && [b"glyf", b"CFF ", b"CFF2"]
            .iter()
            .any(|t| raw.table(ttf_parser::Tag::from_bytes(t)).is_some())
}

/// Installed font families egui can draw: monospaced ones first, then by name.
pub fn families() -> Vec<Family> {
    let mut map: std::collections::BTreeMap<String, bool> = Default::default();
    for f in db().faces() {
        let Some((name, _)) = f.families.first() else {
            continue;
        };
        // Hidden system fonts on macOS start with a dot.
        if name.starts_with('.') {
            continue;
        }
        if !db().with_face_data(f.id, has_outlines).unwrap_or(false) {
            continue;
        }
        *map.entry(name.clone()).or_default() |= f.monospaced;
    }
    let mut v: Vec<Family> = map
        .into_iter()
        .map(|(name, mono)| Family { name, mono })
        .collect();
    v.sort_by(|a, b| {
        b.mono
            .cmp(&a.mono)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    v
}

/// The regular face of `family`: the font file's bytes and the face's index in it.
pub fn load(family: &str) -> Option<(Vec<u8>, u32)> {
    let names = [fontdb::Family::Name(family)];
    let id = db().query(&fontdb::Query {
        families: &names,
        weight: fontdb::Weight::NORMAL,
        stretch: fontdb::Stretch::Normal,
        style: fontdb::Style::Normal,
    })?;
    // The query falls back to similar fonts; only an exact family counts.
    let face = db().face(id)?;
    if !face
        .families
        .iter()
        .any(|(n, _)| n.eq_ignore_ascii_case(family))
    {
        return None;
    }
    db().with_face_data(id, |data, index| {
        has_outlines(data, index).then(|| (data.to_vec(), index))
    })?
}

/// A face of a variable font set for interface text: its optical size (`opsz`, which
/// otherwise defaults to display sizes on some fonts) at `size`, and its weight (`wght`)
/// at `weight` when given. Axes the face lacks are left out.
pub fn text_coords(data: &[u8], index: u32, size: f32, weight: Option<f32>) -> Vec<([u8; 4], f32)> {
    let Ok(face) = ttf_parser::Face::parse(data, index) else {
        return vec![];
    };
    let mut out = vec![];
    for a in face.variation_axes() {
        let tag = a.tag.to_bytes();
        let want = match &tag {
            b"opsz" => Some(size),
            b"wght" => weight,
            _ => None,
        };
        if let Some(v) = want {
            out.push((tag, v.clamp(a.min_value, a.max_value)));
        }
    }
    out
}

/// The bold face of `family`: the font file's bytes, the face's index in it, and the
/// weight to set when it is a variable font (its bold is a setting of the regular face).
/// None when the family has neither.
pub fn load_bold(family: &str) -> Option<(Vec<u8>, u32, Option<f32>)> {
    let names = [fontdb::Family::Name(family)];
    let id = db().query(&fontdb::Query {
        families: &names,
        weight: fontdb::Weight::BOLD,
        stretch: fontdb::Stretch::Normal,
        style: fontdb::Style::Normal,
    })?;
    let face = db().face(id)?;
    if !face
        .families
        .iter()
        .any(|(n, _)| n.eq_ignore_ascii_case(family))
    {
        return None;
    }
    let heavy = face.weight.0 >= 600;
    db().with_face_data(id, |data, index| {
        if !has_outlines(data, index) {
            return None;
        }
        if heavy {
            return Some((data.to_vec(), index, None));
        }
        let f = ttf_parser::Face::parse(data, index).ok()?;
        let axis = f.variation_axes().into_iter().find(|a| &a.tag.to_bytes() == b"wght")?;
        (axis.max_value >= 600.0).then(|| (data.to_vec(), index, Some(700f32.min(axis.max_value))))
    })?
}

/// The family `ui_font = ""` stands for: this system's own interface font (the first of
/// these that is installed), or None to use the built-in one.
pub fn system_ui_family() -> Option<&'static str> {
    let candidates: &[&str] = if cfg!(target_os = "macos") {
        &["System Font", "Helvetica Neue"]
    } else if cfg!(windows) {
        &["Segoe UI"]
    } else {
        &["Cantarell", "Ubuntu", "Noto Sans", "DejaVu Sans", "Liberation Sans"]
    };
    candidates.iter().copied().find(|name| {
        let names = [fontdb::Family::Name(name)];
        db().query(&fontdb::Query { families: &names, ..Default::default() })
            .and_then(|id| db().face(id))
            .is_some_and(|f| f.families.iter().any(|(n, _)| n.eq_ignore_ascii_case(name)))
    })
}

/// A font for symbols the built-in one lacks: the bundled codicons, with their copy and
/// check icons as 🗐 and ✔ (what the Markdown preview's code blocks draw their copy
/// button with). A fallback after the other fonts, so it only draws those two.
pub fn symbols() -> &'static [u8] {
    static FONT: OnceLock<Vec<u8>> = OnceLock::new();
    FONT.get_or_init(|| {
        let codicons = include_bytes!("../runtime/fonts/codicon.ttf");
        // Glyph ids of codicon's "copy" (U+EBCC) and "check" (U+EAB2).
        let face = ttf_parser::Face::parse(codicons, 0).ok();
        let gid = |c: char| face.as_ref().and_then(|f| f.glyph_index(c)).map(|g| g.0);
        let map: Vec<(char, u16)> = [('\u{2714}', '\u{EAB2}'), ('\u{1F5D0}', '\u{EBCC}')]
            .into_iter()
            .filter_map(|(to, from)| Some((to, gid(from)?)))
            .collect();
        with_cmap(codicons, &map).unwrap_or_default()
    })
}

/// `font` (a TrueType file) with its character map replaced by `map` (characters in
/// increasing order → glyph ids): every other table is kept as it is.
fn with_cmap(font: &[u8], map: &[(char, u16)]) -> Option<Vec<u8>> {
    let u16_at = |b: &[u8], i: usize| Some(u16::from_be_bytes(b.get(i..i + 2)?.try_into().ok()?));
    let u32_at = |b: &[u8], i: usize| Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?));
    let n = u16_at(font, 4)? as usize;
    // One format 12 subtable (Windows, full Unicode), a group per character.
    let mut cmap = vec![];
    cmap.extend(0u16.to_be_bytes()); // version
    cmap.extend(1u16.to_be_bytes()); // subtables
    cmap.extend(3u16.to_be_bytes());
    cmap.extend(10u16.to_be_bytes());
    cmap.extend(12u32.to_be_bytes()); // offset
    cmap.extend(12u16.to_be_bytes()); // format
    cmap.extend(0u16.to_be_bytes());
    cmap.extend((16 + 12 * map.len() as u32).to_be_bytes());
    cmap.extend(0u32.to_be_bytes()); // language
    cmap.extend((map.len() as u32).to_be_bytes());
    for &(c, g) in map {
        cmap.extend((c as u32).to_be_bytes());
        cmap.extend((c as u32).to_be_bytes());
        cmap.extend((g as u32).to_be_bytes());
    }
    let mut tables = vec![];
    for i in 0..n {
        let rec = 12 + 16 * i;
        let tag: [u8; 4] = font.get(rec..rec + 4)?.try_into().ok()?;
        let (off, len) = (u32_at(font, rec + 8)? as usize, u32_at(font, rec + 12)? as usize);
        let data = if &tag == b"cmap" { cmap.clone() } else { font.get(off..off + len)?.to_vec() };
        tables.push((tag, data));
    }
    let mut out = font.get(..12)?.to_vec();
    let mut body = vec![];
    let start = 12 + 16 * n;
    for (tag, data) in &tables {
        let mut padded = data.clone();
        padded.resize(data.len().div_ceil(4) * 4, 0);
        let sum = (padded.chunks(4))
            .fold(0u32, |s, w| s.wrapping_add(u32::from_be_bytes(w.try_into().unwrap())));
        out.extend(tag);
        out.extend(sum.to_be_bytes());
        out.extend(((start + body.len()) as u32).to_be_bytes());
        out.extend((data.len() as u32).to_be_bytes());
        body.extend(padded);
    }
    out.extend(body);
    Some(out)
}

#[cfg(test)]
mod tests {
    /// The symbols font maps 🗐 and ✔ to codicon's copy and check icons, and egui loads it.
    #[test]
    fn symbols_font_has_the_copy_and_check_icons() {
        let f = ttf_parser::Face::parse(super::symbols(), 0).expect("parses");
        assert!(f.glyph_index('\u{1F5D0}').is_some());
        assert!(f.glyph_index('\u{2714}').is_some());
        assert!(f.glyph_index('a').is_none(), "only those two");
    }

    /// The system's interface font is found, with a bold face (macOS's is a variable font:
    /// its bold is a weight setting of the one face).
    #[test]
    fn system_ui_font_has_a_bold_face() {
        let found = super::system_ui_family();
        #[cfg(any(target_os = "macos", windows))]
        assert!(found.is_some(), "every Mac and PC has one");
        let Some(f) = found else {
            return;
        };
        let (_, _, weight) = super::load_bold(f).expect("bold");
        if f == "System Font" {
            assert_eq!(weight, Some(700.0));
        }
        if let Some((data, index)) = super::load(f) {
            let c = super::text_coords(&data, index, 14.0, Some(700.0));
            if f == "System Font" {
                assert!(c.contains(&(*b"wght", 700.0)) && c.contains(&(*b"opsz", 17.0)), "{c:?}");
            }
        }
    }

    /// Every installed family loads into egui and draws text without panicking (what
    /// previewing fonts in Select Font does). Slow: scans and loads every font.
    #[test]
    #[ignore]
    fn every_installed_font_loads_into_egui() {
        use eframe::egui;
        let mut bad = vec![];
        for f in super::families() {
            let Some((bytes, index)) = super::load(&f.name) else {
                continue;
            };
            let r = std::panic::catch_unwind(|| {
                let ctx = egui::Context::default();
                let mut defs = egui::FontDefinitions::default();
                let mut fd = egui::FontData::from_owned(bytes);
                fd.index = index;
                defs.font_data
                    .insert("x".into(), std::sync::Arc::new(fd));
                defs.families
                    .entry(egui::FontFamily::Monospace)
                    .or_default()
                    .insert(0, "x".into());
                ctx.set_fonts(defs);
                for _ in 0..2 {
                    let _ = ctx.run_ui(Default::default(), |ui| {
                        ui.label(egui::RichText::new("fn main() { let x = 1; } ½ → ✓").monospace());
                    });
                }
            });
            if r.is_err() {
                bad.push(f.name.clone());
            }
        }
        assert!(bad.is_empty(), "fonts that crash egui: {bad:?}");
    }

    /// Every family offered has a usable row height and glyph width, as the editor
    /// measures them (a bitmap-only font gave NaN and crashed the editor).
    #[test]
    fn font_metrics_are_finite() {
        use eframe::egui;
        let mut bad = vec![];
        for f in super::families() {
            let Some((bytes, index)) = super::load(&f.name) else {
                continue;
            };
            let ctx = egui::Context::default();
            let mut defs = egui::FontDefinitions::default();
            let mut fd = egui::FontData::from_owned(bytes);
            fd.index = index;
            defs.font_data.insert("x".into(), std::sync::Arc::new(fd));
            defs.families
                .entry(egui::FontFamily::Monospace)
                .or_default()
                .insert(0, "x".into());
            ctx.set_fonts(defs);
            let mut m = (0.0, 0.0);
            for _ in 0..2 {
                let mut out = ctx.run_ui(Default::default(), |ui| {
                    let font = egui::FontId::monospace(14.0);
                    m = ui.ctx().fonts_mut(|x| (x.glyph_width(&font, 'M'), x.row_height(&font)));
                });
                out.textures_delta.clear();
            }
            if !(m.0 > 0.0 && m.0.is_finite() && m.1 > 0.0 && m.1.is_finite()) {
                bad.push((f.name.clone(), m));
            }
        }
        assert!(bad.is_empty(), "fonts with unusable metrics: {bad:?}");
    }
}
