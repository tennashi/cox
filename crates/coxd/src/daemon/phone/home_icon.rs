//! The icon a phone draws of the page on its home screen: Cox's app
//! icon as PNGs, since an iPhone takes no SVG for it and draws a dark
//! square instead.
//!
//! The app icon is drawn for macOS, as a rounded square with room around
//! it for its shadow. A phone paints black wherever a home screen icon is
//! clear, and rounds the corners itself, so what it is given here is the
//! square alone, to its edges, with nothing clear in it.

use std::sync::OnceLock;

use anyhow::Context as _;

/// The icons, each by its path and the pixels of its side:
/// `/apple-touch-icon.png` is where an iPhone looks by itself, and the
/// others are the sizes a manifest is to name.
pub(super) const ICONS: &[(&str, u32)] = &[
    ("/apple-touch-icon.png", 180),
    ("/icon-192.png", 192),
    ("/icon-512.png", 512),
];

/// What turns the app icon into its square alone: each text of the SVG
/// that is of the room around the square, its corners, its shadow or the
/// light along its rim, and what takes its place.
const TO_THE_EDGES: &[(&str, &str)] = &[
    ("viewBox=\"0 0 1024 1024\"", "viewBox=\"100 100 824 824\""),
    (" filter=\"url(#shadow)\"", ""),
    (" rx=\"185\"", ""),
    ("stroke-opacity=\"0.08\"", "stroke-opacity=\"0\""),
];

/// The PNG of the icon at `path`, if it is one of the [`ICONS`]: drawn
/// once, the first time a phone asks for it.
pub(super) fn png(path: &str) -> Option<&'static [u8]> {
    static DRAWN: OnceLock<Vec<(&'static str, Vec<u8>)>> = OnceLock::new();
    let (at, _) = ICONS.iter().find(|(at, _)| *at == path)?;
    DRAWN
        .get_or_init(|| {
            let icon = include_str!("../../../assets/app-icon.svg");
            ICONS
                .iter()
                .filter_map(|(at, side)| match draw(icon, *side) {
                    Ok(png) => Some((*at, png)),
                    Err(why) => {
                        tracing::error!("the home screen icon {at} cannot be drawn: {why:#}");
                        None
                    }
                })
                .collect()
        })
        .iter()
        .find(|(drawn, _)| drawn == at)
        .map(|(_, png)| png.as_slice())
}

/// The app icon `svg` as a PNG of `side` pixels: its square alone, to
/// the edges.
fn draw(svg: &str, side: u32) -> anyhow::Result<Vec<u8>> {
    use resvg::{tiny_skia, usvg};

    let mut square = svg.to_owned();
    for (from, to) in TO_THE_EDGES {
        anyhow::ensure!(square.contains(from), "the app icon has no `{from}`");
        square = square.replace(from, to);
    }
    let tree = usvg::Tree::from_str(&square, &usvg::Options::default())
        .context("the app icon cannot be read")?;
    let mut pixmap = tiny_skia::Pixmap::new(side, side).context("a square of no size")?;
    #[expect(clippy::cast_precision_loss, reason = "a few hundred pixels")]
    let scale = side as f32 / tree.size().width();
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    Ok(pixmap.encode_png()?)
}

#[cfg(test)]
mod tests {
    use super::{ICONS, png};

    #[test]
    fn each_icon_is_a_square_of_its_size_with_nothing_clear_for_a_phone_to_paint_black() {
        for (at, side) in ICONS {
            let png = png(at).unwrap_or_else(|| panic!("{at} is not drawn"));
            let icon = image::load_from_memory_with_format(png, image::ImageFormat::Png)
                .unwrap()
                .to_rgba8();
            assert_eq!(icon.dimensions(), (*side, *side), "{at}");
            let clear = icon.pixels().filter(|pixel| pixel[3] != 255).count();
            assert_eq!(clear, 0, "{at} has pixels that are not opaque");

            // The corners and the edges are the icon's ground, as it is at
            // the middle of the same row, and not the black of a shadow.
            let last = side - 1;
            for (x, y) in [(0, 0), (last, 0), (0, last), (last, last), (0, side / 2)] {
                let edge = icon.get_pixel(x, y);
                let inside = icon.get_pixel(side / 8, y);
                for channel in 0..3 {
                    assert!(
                        edge[channel].abs_diff(inside[channel]) <= 2,
                        "{at} at {x},{y}: {edge:?} is not the ground {inside:?}"
                    );
                }
                assert_ne!(&edge.0[..3], &[0, 0, 0], "{at} at {x},{y}");
            }
        }
    }

    #[test]
    fn the_icon_keeps_what_the_app_icon_draws() {
        // The wake of the app icon is teal: more green than red, far from
        // the ground, where the C is thickest, at its left.
        let icon = image::load_from_memory(png("/icon-512.png").unwrap())
            .unwrap()
            .to_rgba8();
        let wake = icon.get_pixel(512 * 150 / 824, 256);
        assert!(wake[1] > 150 && wake[1] > wake[0], "{wake:?}");
    }

    #[test]
    fn no_other_path_is_an_icon() {
        assert_eq!(png("/icon.svg"), None);
        assert_eq!(png("/icon-512.png?"), None);
    }
}
