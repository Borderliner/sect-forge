use std::{collections::HashMap, sync::Arc};

use gpui::RenderImage;
use image::{Frame, ImageFormat, RgbaImage, imageops};
use rpfm_lib::files::pack::Pack;

use crate::{config::WARLORDS, game};

pub(super) fn load(pack: &Pack) -> HashMap<&'static str, Arc<RenderImage>> {
    WARLORDS
        .iter()
        .filter_map(|warlord| {
            let id = warlord.portrait.as_str();
            let mut pixels = portrait(pack, id)?;
            for pixel in pixels.pixels_mut() {
                pixel.0.swap(0, 2); // GPUI takes BGRA.
            }
            Some((id, Arc::new(RenderImage::new([Frame::new(pixels)]))))
        })
        .collect()
}

fn portrait(pack: &Pack, id: &str) -> Option<RgbaImage> {
    ["bobbleheads/large", "bobbleheads", "mini/large", "mini"]
        .into_iter()
        .find_map(|variant| {
            let path = format!("ui/characters/{id}/stills/{variant}/{id}.png");
            let bytes = game::raw(pack, &path).ok()?;
            let image = image::load_from_memory_with_format(&bytes, ImageFormat::Png)
                .ok()?
                .into_rgba8();
            if !variant.starts_with("bobbleheads") {
                return Some(image);
            }
            // The large headshots share a 134 × 220 canvas with space above the headdress.
            // Frame the face in a 96 × 96 square, proportionally for the smaller variant.
            let (width, height) = image.dimensions();
            let side = (width * 96 / 134).clamp(1, width.min(height));
            let x = (width - side) / 2;
            let y = (height * 2 / 5).min(height - side);
            Some(imageops::crop_imm(&image, x, y, side, side).to_image())
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageEncoder, Rgba, codecs::png::PngEncoder};

    #[test]
    fn map_pins_prefer_a_face_crop_and_fall_back_to_square_miniatures() {
        let mut pack = game::new_pack("portraits.pack");
        let add = |pack: &mut Pack, variant: &str, image: RgbaImage| {
            let mut bytes = Vec::new();
            PngEncoder::new(&mut bytes)
                .write_image(
                    image.as_raw(),
                    image.width(),
                    image.height(),
                    image::ExtendedColorType::Rgba8,
                )
                .unwrap();
            game::add(
                pack,
                &format!("ui/characters/leader/stills/{variant}/leader.png"),
                &bytes,
            )
            .unwrap();
        };
        add(&mut pack, "mini/large", RgbaImage::new(48, 48));
        game::add(
            &mut pack,
            "ui/characters/leader/stills/bobbleheads/large/leader.png",
            b"invalid",
        )
        .unwrap();
        assert_eq!(portrait(&pack, "leader").unwrap().dimensions(), (48, 48));

        let face = RgbaImage::from_fn(134, 220, |x, y| Rgba([x as u8, y as u8, 0, 255]));
        add(&mut pack, "bobbleheads/large", face);
        let pin = portrait(&pack, "leader").unwrap();
        assert_eq!(pin.dimensions(), (96, 96));
        assert_eq!(pin.get_pixel(48, 48), &Rgba([67, 136, 0, 255]));
    }
}
