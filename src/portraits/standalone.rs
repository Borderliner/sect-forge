use super::{Pack, add, artwork, raw, standalone_composite};
use anyhow::{Context, Result};
use image::{ImageFormat, RgbaImage, imageops};
use std::io::Cursor;

const STILLS: [(&str, [(u32, u32); 2]); 5] = [
    ("halfbody_large", [(312, 250), (499, 400)]),
    ("halfbody_small", [(110, 84), (176, 134)]),
    ("unitcards", [(82, 272), (131, 435)]),
    ("bobbleheads", [(84, 138), (134, 220)]),
    ("mini", [(30, 30), (48, 48)]),
];

pub(super) fn write(
    output: &mut Pack,
    source: &Pack,
    paths: &[String],
    primary: &str,
    root: &str,
    key: &str,
) -> Result<()> {
    let original = raw(source, primary)?;
    let image = artwork::decode(&original).context("Read the complete Workshop artwork")?;
    let (left, top, width, height) = artwork::visible_bounds(&image).context("Empty portrait")?;
    let figure = imageops::crop_imm(&image, left, top, width, height).to_image();

    let mut paths = paths
        .iter()
        .map(|p| p.to_ascii_lowercase())
        .collect::<Vec<_>>();
    paths.sort_by(|a, b| artwork::quality(a).cmp(&artwork::quality(b)));
    paths.dedup();
    for (role, dimensions) in STILLS {
        let authored = paths
            .iter()
            .filter(|path| {
                path.rsplit_once("/stills/").is_some_and(|(_, rel)| {
                    rel.starts_with(role) && rel.as_bytes().get(role.len()) == Some(&b'/')
                })
            })
            .filter_map(|path| {
                let bytes = raw(source, path).ok()?;
                let image = artwork::decode(&bytes)?;
                artwork::visible_bounds(&image)?;
                Some((image, bytes))
            })
            .collect::<Vec<_>>();
        for (index, (width, height)) in dimensions.into_iter().enumerate() {
            let native = authored
                .iter()
                .find(|(image, _)| image.dimensions() == (width, height));
            let generated;
            let bytes = if let Some((_, bytes)) = native {
                bytes
            } else {
                let canvas = if let Some((sibling, _)) = authored
                    .iter()
                    .find(|(image, _)| dimensions.contains(&image.dimensions()))
                {
                    imageops::resize(sibling, width, height, imageops::FilterType::Triangle)
                } else {
                    frame(&figure, role, width, height)
                };
                generated = png(&canvas)?;
                &generated
            };
            let scale = if index == 0 { "" } else { "large/" };
            for role_folder in ["", "faces/"] {
                add(
                    output,
                    &format!("{root}stills/{role}/{role_folder}{scale}{key}.png"),
                    bytes,
                )?;
            }
        }
    }

    for (panel, bound) in [("large_panel", 920), ("small_panel", 550)] {
        let native = paths
            .iter()
            .filter(|p| p.contains(&format!("/{panel}/norm/")))
            .find_map(|path| {
                let bytes = raw(source, path).ok()?;
                let sample = artwork::sample(artwork::decode(&bytes)?);
                artwork::can_show_standalone(path, &sample).then_some(bytes)
            });
        let neutral = if let Some(native) = native {
            native
        } else if primary.contains("/composites/") {
            original.clone()
        } else {
            let image = image::DynamicImage::ImageRgba8(figure.clone());
            let sprite = image.thumbnail(bound / 2 + 120, bound).into_rgba8();
            if panel == "large_panel" {
                // The sidebar also uses this composite and clips it at the tabs.
                // Pad below the figure and to its right to clear the tabs and rank badge.
                let mut canvas = RgbaImage::new(sprite.width() + 96, bound);
                imageops::replace(&mut canvas, &sprite, 0, 0);
                png(&canvas)?
            } else {
                png(&sprite)?
            }
        };
        for mood in ["norm", "happy", "angry"] {
            let composite = standalone_composite(&neutral, mood)?;
            add(
                output,
                &format!("{root}composites/{panel}/{mood}/{mood}.png"),
                &composite,
            )?;
            add(
                output,
                &format!("{root}composites/faces/{key}/{panel}/{mood}/noanim.png"),
                &composite,
            )?;
        }
    }
    Ok(())
}

fn png(image: &RgbaImage) -> Result<Vec<u8>> {
    let mut bytes = Cursor::new(Vec::new());
    image.write_to(&mut bytes, ImageFormat::Png)?;
    Ok(bytes.into_inner())
}

/// The campaign UI samples fixed regions of each canvas. Keep the face at its
/// native height and preserve the illustration's proportions.
fn frame(figure: &RgbaImage, role: &str, width: u32, height: u32) -> RgbaImage {
    let (figure_w, figure_h) = figure.dimensions();
    let full_figure = figure_h * 10 > figure_w * 14;
    let (portion, top, bottom) = match role {
        "mini" => (if full_figure { 22 } else { 58 }, 2, 98),
        "bobbleheads" => (if full_figure { 34 } else { 68 }, 29, 86),
        "halfbody_small" => (if full_figure { 38 } else { 78 }, 24, 100),
        "halfbody_large" => (if full_figure { 53 } else { 100 }, 22, 100),
        _ => (100, 19, 99),
    };
    let crop_h = (figure_h * portion / 100).max(1);
    let crop = imageops::crop_imm(figure, 0, 0, figure_w, crop_h).to_image();
    let (x, y, crop_w, crop_h) = artwork::visible_bounds(&crop).unwrap_or((0, 0, figure_w, crop_h));
    let crop = imageops::crop_imm(&crop, x, y, crop_w, crop_h).to_image();
    let usable_height = (height * (bottom - top) / 100).max(1);
    let scale = (usable_height as f32 / crop.height() as f32).min(if role == "unitcards" {
        f32::INFINITY
    } else {
        width as f32 / crop.width() as f32
    });
    let w = (crop.width() as f32 * scale).round().max(1.) as u32;
    let h = (crop.height() as f32 * scale).round().max(1.) as u32;
    let sprite = imageops::resize(&crop, w, h, imageops::FilterType::Triangle);
    let mut canvas = RgbaImage::new(width, height);
    imageops::overlay(
        &mut canvas,
        &sprite,
        (i64::from(width) - i64::from(w)) / 2,
        i64::from(height * top / 100),
    );
    canvas
}
