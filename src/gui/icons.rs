//! GUI: file and folder icons (built-in drawn badges and icon-package images).

use super::*;

/// Icon images by (file, pixel size, drawn in one colour): an SVG is rendered at the
/// screen's pixel size (sharp at any `ui_scale`); None when it doesn't load.
pub(super) type IconTextures = HashMap<(PathBuf, u32, bool), Option<egui::TextureHandle>>;

/// Size of an icon, in points.
const ICON: f32 = 16.0;

/// Draw an icon image (a built-in logo or a package's PNG or SVG) centred at `at`;
/// returns false when it doesn't load, to fall back to the drawn icon. `one_colour`
/// draws its shape in `tint`; otherwise `tint` only fades it.
pub(super) fn draw_icon_image(
    p: &Painter,
    tex: &mut IconTextures,
    path: &Path,
    at: Pos2,
    tint: Color32,
    one_colour: bool,
) -> bool {
    let px = (ICON * p.ctx().pixels_per_point()).round().max(1.0) as u32;
    let key = (path.to_path_buf(), px, one_colour);
    let t = tex.entry(key).or_insert_with(|| {
        let mut ci = load_icon(path, px)?;
        if one_colour {
            // White with the image's coverage: the tint colours it.
            for c in ci.pixels.iter_mut() {
                let a = c.a();
                *c = Color32::from_rgba_premultiplied(a, a, a, a);
            }
        }
        Some(p.ctx().load_texture(
            format!("icon:{}@{px}", path.display()),
            ci,
            egui::TextureOptions::LINEAR,
        ))
    });
    let Some(t) = t else { return false };
    let r = Rect::from_center_size(at, Vec2::splat(ICON));
    p.image(
        t.id(),
        r,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        tint,
    );
    true
}

/// An icon image as a `px`-pixel square: SVGs (built-in or from a file) rendered to fit
/// it, centred; other images (PNG) as they are.
pub(crate) fn load_icon(path: &Path, px: u32) -> Option<egui::ColorImage> {
    let svg = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("svg"));
    if !svg {
        let img = image::open(path).ok()?.to_rgba8();
        let (w, h) = img.dimensions();
        return Some(egui::ColorImage::from_rgba_unmultiplied(
            [w as usize, h as usize],
            img.as_raw(),
        ));
    }
    let data = match crate::config::builtin_icon(path) {
        Some(b) => std::borrow::Cow::Borrowed(b),
        None => std::borrow::Cow::Owned(std::fs::read(path).ok()?),
    };
    use resvg::{tiny_skia, usvg};
    let tree = usvg::Tree::from_data(
        &data,
        &usvg::Options::default(),
        &usvg::Resolvers::default(),
    )
    .ok()?;
    let size = tree.size();
    let scale = px as f32 / size.width().max(size.height());
    let (w, h) = (size.width() * scale, size.height() * scale);
    let mut pix = tiny_skia::Pixmap::new(px, px)?;
    let at = tiny_skia::Transform::from_row(
        scale,
        0.0,
        0.0,
        scale,
        (px as f32 - w) / 2.0,
        (px as f32 - h) / 2.0,
    );
    resvg::render(&tree, at, &mut pix.as_mut());
    Some(egui::ColorImage::from_rgba_premultiplied(
        [px as usize, px as usize],
        pix.data(),
    ))
}

/// Draw a file or folder icon centred at `at` (sidebar, tabs, Goto Anything, Problems):
/// the file type's logo or image from icons.toml, else a coloured badge with a short
/// label; folders an open or closed folder. `bg` is what it's drawn on, `fg` the text
/// colour (one-colour logos take it).
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_icon(
    p: &Painter,
    cfg: &crate::config::Config,
    tex: &mut IconTextures,
    at: Pos2,
    name: &str,
    is_dir: bool,
    open: bool,
    alpha: f32,
    bg: Color32,
    fg: Color32,
) {
    if !cfg.editor.file_icons {
        return;
    }
    let fade = |c: Color32| mix(bg, c, alpha);
    let tint = Color32::from_white_alpha((alpha * 255.0) as u8);
    if is_dir {
        let img = if open {
            &cfg.folder_images.1
        } else {
            &cfg.folder_images.0
        };
        if let Some(path) = img
            && draw_icon_image(p, tex, path, at, tint, false)
        {
            return;
        }
    } else if let Some(d) = cfg.icon_for(name)
        && let Some(path) = d.image.as_ref()
    {
        let one = match d.tint.as_deref() {
            None => None,
            Some("text") => Some(fg),
            Some(h) => {
                crate::config::parse_hex_color(h).map(|(r, g, b)| Color32::from_rgb(r, g, b))
            }
        };
        let col = one.map_or(tint, &fade);
        if draw_icon_image(p, tex, Path::new(path), at, col, one.is_some()) {
            return;
        }
    }
    let hex = |s: Option<&str>, d: Color32| {
        s.and_then(crate::config::parse_hex_color)
            .map(|(r, g, b)| Color32::from_rgb(r, g, b))
            .unwrap_or(d)
    };
    if is_dir {
        let col = fade(hex(
            cfg.folder_color.as_deref(),
            Color32::from_rgb(0x8F, 0xA1, 0xB3),
        ));
        let body = Rect::from_center_size(at + Vec2::new(0.0, 1.0), Vec2::new(14.0, 10.0));
        // Tab on the top-left edge.
        p.rect_filled(
            Rect::from_min_size(body.min - Vec2::new(0.0, 2.0), Vec2::new(6.0, 3.0)),
            1.0,
            col,
        );
        if open {
            p.rect_filled(body, 1.5, mix(bg, col, 0.55));
            // The open flap, slanted forward.
            let top = body.top() + 3.5;
            p.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(body.left() + 2.5, top),
                    Pos2::new(body.right() + 1.0, top),
                    Pos2::new(body.right() - 1.5, body.bottom()),
                    Pos2::new(body.left(), body.bottom()),
                ],
                col,
                Stroke::NONE,
            ));
        } else {
            p.rect_filled(body, 1.5, col);
        }
        return;
    }
    let def = cfg.icon_for(name);
    let label = def.map(|d| d.label.as_str()).unwrap_or("");
    let base = hex(
        def.map(|d| d.color.as_str()),
        Color32::from_rgb(0x7D, 0x85, 0x90),
    );
    let col = fade(base);
    if label.is_empty() {
        // Plain document with a folded corner.
        let r = Rect::from_center_size(at, Vec2::new(10.0, 13.0));
        let k = 3.5;
        p.add(egui::Shape::convex_polygon(
            vec![
                r.left_top(),
                Pos2::new(r.right() - k, r.top()),
                Pos2::new(r.right(), r.top() + k),
                r.right_bottom(),
                r.left_bottom(),
            ],
            col,
            Stroke::NONE,
        ));
        return;
    }
    let font = FontId::proportional(if label.chars().count() >= 3 { 7.5 } else { 8.5 });
    let galley = p.layout_no_wrap(label.to_string(), font, Color32::WHITE);
    let w = (galley.size().x + 5.0).max(14.0);
    let r = Rect::from_center_size(at, Vec2::new(w, 13.0));
    p.rect_filled(r, 3.0, col);
    // Dark text on light badges, light text on dark ones.
    let lum = 0.299 * base.r() as f32 + 0.587 * base.g() as f32 + 0.114 * base.b() as f32;
    let ink = if lum > 140.0 {
        Color32::from_rgb(0x1E, 0x1E, 0x1E)
    } else {
        Color32::WHITE
    };
    let pos = r.center() - galley.size() / 2.0;
    // Short labels are drawn twice, a hair apart, for a semi-bold look; three letters
    // would smudge together, so they stay regular.
    if label.chars().count() < 3 {
        p.galley(pos + Vec2::new(0.35, 0.0), galley.clone(), fade(ink));
    }
    p.galley(pos, galley, fade(ink));
}
