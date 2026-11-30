use image::{DynamicImage, ImageFormat, RgbaImage, imageops};
use rpfm_lib::files::pack::Pack;

use crate::game::raw;

// Within each image role prefer neutral expressions and higher-resolution files.
pub(crate) fn quality(path: &str) -> (u8, bool, bool, bool, usize, &str) {
    let role = if path.ends_with("/face.png") {
        8
    } else if path.contains("/large_panel/") || path.contains("/fullbody_large/") {
        0
    } else if path.contains("/stills/large/") {
        1
    } else if path.contains("/halfbody_large/") {
        2
    } else if path.contains("/small_panel/") {
        3
    } else if path.contains("/halfbody_small/") {
        4
    } else if path.contains("/unitcards/") {
        5
    } else if path.contains("/mini/") {
        7
    } else {
        6
    };
    (
        role,
        path.contains("/angry/") || path.contains("/happy/"),
        path.contains("/faces/") && !path.ends_with("/noanim.png"),
        !path.contains("/large/") && !path.ends_with("/noanim.png"),
        path.len(),
        path,
    )
}

pub(crate) fn decode(bytes: &[u8]) -> Option<RgbaImage> {
    Some(
        image::load_from_memory_with_format(bytes, ImageFormat::Png)
            .ok()?
            .into_rgba8(),
    )
}

pub(super) fn visible_bounds(image: &RgbaImage) -> Option<(u32, u32, u32, u32)> {
    let (mut left, mut top, mut right, mut bottom) = (image.width(), image.height(), 0, 0);
    for (x, y, pixel) in image.enumerate_pixels() {
        if pixel[3] >= 96 {
            left = left.min(x);
            top = top.min(y);
            right = right.max(x + 1);
            bottom = bottom.max(y + 1);
        }
    }
    (right > left && bottom > top).then(|| (left, top, right - left, bottom - top))
}

pub(crate) fn sample(image: RgbaImage) -> RgbaImage {
    DynamicImage::ImageRgba8(image)
        .thumbnail(144, 144)
        .into_rgba8()
}

/// A large transparent face sprite can include hair, shadows and black cutouts.
/// Measure the visible middle-lower part of the figure, where its clothes should be.
pub(crate) fn has_outfit(image: &RgbaImage) -> bool {
    let Some((x, y, width, height)) = visible_bounds(image) else {
        return false;
    };
    if width < 9 || height < 14 {
        return false;
    }
    let top = y + height * 53 / 100;
    let bottom = y + height * 80 / 100;
    let area = width * (bottom - top);
    let mut solid = 0;
    let mut painted = 0;
    for row in top..bottom {
        for column in x..x + width {
            let pixel = image.get_pixel(column, row);
            if pixel[3] >= 96 {
                solid += 1;
                if pixel.0[..3].iter().any(|channel| *channel >= 30) {
                    painted += 1;
                }
            }
        }
    }
    solid * 100 >= area * 15 && painted * 100 >= area * 7
}

fn substantial_face(image: &RgbaImage) -> bool {
    visible_bounds(image).is_some_and(|(_, y, width, height)| {
        width * 100 >= image.width() * 22
            && height * 100 >= image.height() * 53
            && (y + height) * 100 >= image.height() * 68
    })
}

pub(crate) fn can_show_standalone(path: &str, sample: &RgbaImage) -> bool {
    quality(path).0 < 5
        && (!path.contains("/faces/") || substantial_face(sample))
        && has_outfit(sample)
}

pub(super) fn best_standalone(pack: &Pack, paths: &[String]) -> Option<String> {
    let mut candidates = paths
        .iter()
        .map(|path| path.to_ascii_lowercase())
        .collect::<Vec<_>>();
    candidates.sort_by(|a, b| quality(a).cmp(&quality(b)));
    candidates.dedup();
    candidates
        .into_iter()
        .filter(|path| quality(path).0 < 5)
        .find(|path| {
            raw(pack, path)
                .ok()
                .and_then(|bytes| decode(&bytes))
                .is_some_and(|image| {
                    image.width().max(image.height()) >= 72
                        && can_show_standalone(path, &sample(image))
                })
        })
}

pub(crate) fn crop(image: &RgbaImage) -> Option<RgbaImage> {
    let (x, y, width, height) = visible_bounds(image)?;
    let margin = height.div_ceil(28);
    let left = x.saturating_sub(margin);
    let top = y.saturating_sub(margin);
    let right = (x + width + margin).min(image.width());
    let bottom = (y + height + margin).min(image.height());
    Some(imageops::crop_imm(image, left, top, right - left, bottom - top).to_image())
}
