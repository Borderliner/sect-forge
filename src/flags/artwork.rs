use std::f32::consts::{PI, TAU};
use std::io::Cursor;

use anyhow::{Context, Result, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::{
    ImageFormat, ImageReader, Rgba, RgbaImage,
    imageops::{self, FilterType},
};
use rpfm_lib::files::pack::Pack;
use serde::{Deserialize, Serialize};

use super::{Flag, SHAPES, texture_path};
use crate::{
    config::Config,
    game::{add, raw},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Design {
    Taiji,
    EightTrigrams,
    Lotus,
    Plum,
    SolarWheel,
    NorthStar,
}

impl Design {
    pub const ALL: [Self; 6] = [
        Self::Taiji,
        Self::EightTrigrams,
        Self::Lotus,
        Self::Plum,
        Self::SolarWheel,
        Self::NorthStar,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Taiji => "Yin and Yang",
            Self::EightTrigrams => "Eight Trigrams",
            Self::Lotus => "Lotus Seal",
            Self::Plum => "Plum Blossom",
            Self::SolarWheel => "Sun Wheel",
            Self::NorthStar => "Northern Star",
        }
    }

    // Work in a unit circle so the same seal scales from a map pin to a battle standard.
    fn ink(self, x: f32, y: f32) -> bool {
        let r = x.hypot(y);
        let theta = y.atan2(x);
        let sector =
            |count: f32| (theta + PI / 2. + PI / count).rem_euclid(TAU / count) - PI / count;
        match self {
            Self::Taiji => {
                let top = x.hypot(y + 0.38);
                let bottom = x.hypot(y - 0.38);
                (0.76..0.81).contains(&r)
                    || (r < 0.76
                        && (bottom < 0.095
                            || (top > 0.095 && (top < 0.38 || (x > 0. && bottom > 0.38)))))
            }
            Self::EightTrigrams => {
                if r < 0.38 {
                    return Self::Taiji.ink(x * 2.15, y * 2.15);
                }
                let a = sector(8.);
                let across = (r * a.sin()).abs();
                let along = r * a.cos();
                let index = ((theta + PI / 2. + PI / 8.).rem_euclid(TAU) / (PI / 4.)) as usize;
                let bits = [7, 3, 5, 1, 0, 4, 2, 6][index % 8];
                (0..3).any(|line| {
                    (along - 0.49 - line as f32 * 0.16).abs() < 0.052
                        && across < 0.177
                        && (bits & (1 << line) != 0 || across > 0.038)
                })
            }
            Self::Lotus => {
                let petal = (4. * sector(8.)).cos().max(0.);
                r < 0.12
                    || (0.17..0.22).contains(&r)
                    || (r > 0.26 && r < 0.3 + 0.57 * petal && (r > 0.17 + 0.53 * petal || r < 0.33))
            }
            Self::Plum => {
                let a = sector(5.);
                let distance = (r * a.cos() - 0.48).hypot(r * a.sin());
                r < 0.09 || (distance < 0.34 && r > 0.16 && !(r < 0.44 && a.abs() < 0.09))
            }
            Self::SolarWheel => {
                r < 0.30
                    || (0.36..0.42).contains(&r)
                    || (r > 0.48 && r < 0.85 - sector(12.).abs() * 1.85)
            }
            Self::NorthStar => {
                let a = sector(4.).abs();
                (r * a.cos() + r * a.sin() * 3. < 0.9 && r > 0.12)
                    || (0.46..0.52).contains(&r)
                    || (x.abs() - 0.48).hypot(y.abs() - 0.48) < 0.075
            }
        }
    }
}

fn colour(hex: &str, fallback: [u8; 3]) -> Rgba<u8> {
    let mut rgb = [0; 3];
    if hex::decode_to_slice(hex.trim().trim_start_matches('#'), &mut rgb).is_err() {
        rgb = fallback
    }
    Rgba([rgb[0], rgb[1], rgb[2], 255])
}

pub(crate) fn decode_png(bytes: &[u8]) -> Result<RgbaImage> {
    ensure!(bytes.len() <= 32 * 1024 * 1024, "Choose a PNG under 32 MB.");
    let reader = || ImageReader::with_format(Cursor::new(bytes), ImageFormat::Png);
    let (w, h) = reader().into_dimensions().context("Read the PNG size")?;
    ensure!(
        w > 0 && h > 0 && w <= 8192 && h <= 8192 && u64::from(w) * u64::from(h) <= 24_000_000,
        "Choose a PNG up to 24 megapixels and 8192 pixels per side."
    );
    let image = reader().decode()?.into_rgba8();
    ensure!(
        image.pixels().any(|p| p[3] > 0),
        "The PNG is completely transparent."
    );
    Ok(image)
}

fn png(image: &RgbaImage) -> Result<Vec<u8>> {
    let mut data = Cursor::new(Vec::new());
    image.write_to(&mut data, ImageFormat::Png)?;
    Ok(data.into_inner())
}

#[cfg(any(feature = "desktop", test))]
pub(crate) fn custom_png(image: &RgbaImage) -> Result<Flag> {
    ensure!(
        image.dimensions() == (512, 512),
        "Frame the flag as a 512 × 512 square."
    );
    ensure!(
        image.pixels().any(|p| p[3] > 0),
        "The selected area is transparent."
    );
    Ok(Flag::Custom(STANDARD.encode(png(image)?)))
}

pub(super) fn decode_custom(data: &str) -> Result<RgbaImage> {
    ensure!(
        data.len() < 2_000_000,
        "The project’s embedded flag is too large."
    );
    let bytes = STANDARD.decode(data).context("Read the embedded flag")?;
    let size = ImageReader::with_format(Cursor::new(&bytes), ImageFormat::Png).into_dimensions()?;
    ensure!(size == (512, 512), "Invalid embedded flag size.");
    decode_png(&bytes)
}

pub(super) fn emblem(flag: &Flag, config: &Config) -> Result<RgbaImage> {
    match flag {
        Flag::Custom(data) => decode_custom(data),
        Flag::Design(design) => {
            let ink = colour(&config.secondary_colour, [211, 173, 108]);
            Ok(RgbaImage::from_fn(512, 512, |x, y| {
                if design.ink(x as f32 / 256. - 1., y as f32 / 256. - 1.) {
                    ink
                } else {
                    Rgba([0; 4])
                }
            }))
        }
        _ => anyhow::bail!("Choose a flag design or PNG."),
    }
}

fn panel(emblem: &RgbaImage, config: &Config, side: u32) -> RgbaImage {
    let base = colour(&config.primary_colour, [163, 68, 52]);
    let trim = colour(&config.secondary_colour, [211, 173, 108]);
    let mut panel = RgbaImage::from_pixel(side, side, base);
    imageops::overlay(
        &mut panel,
        &imageops::resize(emblem, side, side, FilterType::Lanczos3),
        0,
        0,
    );
    for (x, y, pixel) in panel.enumerate_pixels_mut() {
        let edge = x.min(y).min(side - x - 1).min(side - y - 1);
        if edge < side / 40 || (side / 22..side / 18).contains(&edge) {
            *pixel = trim
        }
    }
    panel
}

// The campaign flag and its streamers share a 512px transparent canvas.
fn cloth(emblem: &RgbaImage, config: &Config) -> RgbaImage {
    let mut image = RgbaImage::new(512, 512);
    let primary = colour(&config.primary_colour, [163, 68, 52]);
    let trim = colour(&config.secondary_colour, [211, 173, 108]);
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        if !(76..347).contains(&y) {
            continue;
        }
        let band = (y - 76) / 18;
        if (26..300).contains(&x) || ((13..418).contains(&x) && band % 2 == 0) {
            *pixel = if band % 4 == 0 || x < 26 || (292..300).contains(&x) {
                trim
            } else {
                primary
            };
        }
    }
    imageops::overlay(&mut image, &panel(emblem, config, 260), 33, 81);
    image
}

#[cfg(any(feature = "desktop", test))]
pub(crate) fn preview(flag: &Flag, config: &Config) -> Result<RgbaImage> {
    Ok(icon(&cloth(&emblem(flag, config)?, config), 256))
}

pub(super) fn campaign_emblem(ui: &RgbaImage) -> RgbaImage {
    let side = ui.width().min(ui.height());
    imageops::crop_imm(ui, side / 12, side / 4, side / 2, side / 2).to_image()
}

fn encode_dds(image: &RgbaImage) -> Result<Vec<u8>> {
    let format = dds::Format::BC3_UNORM;
    let size = dds::Size::new(image.width(), image.height());
    let header = dds::header::Header::new_image(size.width, size.height, format).with_mipmaps();
    let mut data = Vec::new();
    let mut encoder = dds::Encoder::new(&mut data, format, &header)?;
    encoder.encoding.quality = dds::CompressionQuality::Fast;
    encoder.mipmaps.generate = true;
    encoder.write_surface(
        dds::ImageView::new(image.as_raw(), size, dds::ColorFormat::RGBA_U8).unwrap(),
    )?;
    encoder.finish()?;
    Ok(data)
}

fn icon(cloth: &RgbaImage, size: u32) -> RgbaImage {
    let cropped = imageops::crop_imm(cloth, 8, 72, 416, 280).to_image();
    let mut icon = RgbaImage::new(size, size);
    let width = size * 244 / 256;
    let height = size * 164 / 256;
    let resized = imageops::resize(&cropped, width, height, FilterType::Lanczos3);
    imageops::overlay(
        &mut icon,
        &resized,
        ((size - width) / 2).into(),
        ((size - height) / 2).into(),
    );
    icon
}

pub(super) fn write_campaign(
    output: &mut Pack,
    directory: &str,
    emblem: &RgbaImage,
    config: &Config,
) -> Result<()> {
    let cloth = cloth(emblem, config);
    for size in [24, 64, 256] {
        add(
            output,
            &format!("{directory}/mon_{size}.png"),
            &png(&icon(&cloth, size))?,
        )?;
    }
    add(
        output,
        &format!("{directory}/ui_flag.dds"),
        &encode_dds(&cloth)?,
    )?;
    // Declarations and battle previews draw this layer over the whole flag.
    // The streamers are already painted on the cloth.
    let tassle = RgbaImage::new(cloth.width(), cloth.height());
    add(
        output,
        &format!("{directory}/ui_flag_tassle.dds"),
        &encode_dds(&tassle)?,
    )
}

pub(super) fn battle(game: &Pack, emblem: &RgbaImage, config: &Config) -> Result<Vec<u8>> {
    // Shape 0 has separate front and reverse panels above the pole and attachment UVs.
    let bytes = raw(game, &texture_path(0, SHAPES[0]))?;
    let mut decoder = dds::Decoder::new(bytes.as_slice())?;
    let size = decoder.main_size();
    ensure!(
        size == dds::Size::new(1024, 512),
        "Unsupported battle flag texture layout."
    );
    let mut atlas = RgbaImage::new(1024, 512);
    decoder.read_surface(
        dds::ImageViewMut::new(atlas.as_mut(), size, dds::ColorFormat::RGBA_U8).unwrap(),
    )?;
    let base = colour(&config.primary_colour, [163, 68, 52]);
    let trim = colour(&config.secondary_colour, [211, 173, 108]);
    for (x, y, pixel) in atlas.enumerate_pixels_mut() {
        if y >= 370 {
            continue;
        }
        let border = !(29..342).contains(&y) || (340..684).contains(&x) && (x / 27) % 2 == 0;
        *pixel = if border { trim } else { base };
    }
    let face = panel(emblem, config, 270);
    for x in [51, 705] {
        imageops::overlay(&mut atlas, &face, x, 69)
    }
    encode_dds(&atlas)
}
