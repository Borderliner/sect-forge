use super::*;
use crate::{export::row, unlocks::Sources};
use image::{ImageFormat, imageops};
use rpfm_lib::files::Container;

// The faction picker draws the fallback display-set image alone. The campaign also
// draws the separate face layer. Give this character a private, precomposed fallback.
pub(super) fn write(
    game: &Pack,
    campaign: &[&Pack],
    source: Option<&Pack>,
    output: &mut Pack,
    key: &str,
    art: &mut Row,
) -> Result<bool> {
    let fallback = field(art, "fallback_composite_display");
    if fallback.is_empty() || fallback == "EMPTY" {
        return Ok(false);
    }
    let packs: Vec<_> = std::iter::once(game)
        .chain(campaign.iter().copied())
        .chain(source)
        .collect();
    let sets = Sources::new(game, packs.iter().skip(1).copied())
        .effective("ui_display_set_items", &["set", "image"])?;
    let mut members = Vec::new();
    let mut has_composite = false;
    let folder = format!(
        "ui/characters/{}/",
        field(art, "portrait").trim_matches('/')
    );
    let card = field(art, "card");
    for entry in sets.iter().filter(|r| field(r, "set") == fallback) {
        let body = field(entry, "image");
        let alias = format!("{key}_fallback_{}", members.len());
        let find = |path: &str| -> Result<Option<Vec<u8>>> {
            std::iter::once(&*output)
                .chain(packs.iter().rev().copied())
                .find(|p| p.file(path, true).is_some())
                .map(|p| raw(p, path))
                .transpose()
        };
        let mut assets = Vec::new();
        let mut composed = false;
        for size in PORTRAIT_STILLS {
            for scale in ["", "large/"] {
                let still = format!("{folder}stills/{size}/");
                let Some(mut image) = find(&format!("{still}{scale}{body}.png"))? else {
                    continue;
                };
                if let Some(face) = find(&format!("{still}faces/{scale}{card}.png"))?
                    && let Some(composite) = layer_face(&face, &image)?
                {
                    image = composite;
                    composed |= *size == "bobbleheads";
                }
                assets.push((format!("{still}{scale}{alias}.png"), image));
            }
        }
        if composed {
            has_composite = true;
            // Preserve the original composite metadata and animation for larger panels.
            let prefix = format!("{folder}composites/{body}/").to_lowercase();
            let mut animations = BTreeMap::new();
            for pack in &packs {
                for path in pack.files().keys().filter(|p| {
                    p.get(..prefix.len())
                        .is_some_and(|s| s.eq_ignore_ascii_case(&prefix))
                }) {
                    animations.insert(path[prefix.len()..].to_lowercase(), (*pack, path));
                }
            }
            for (suffix, (provider, path)) in animations {
                assets.push((
                    format!("{folder}composites/{alias}/{suffix}"),
                    raw(provider, path)?,
                ));
            }
            for (path, bytes) in assets {
                add(output, &path, &bytes)?;
            }
            members.push(row! {"set": key, "image": alias});
        } else {
            members.push(row! {"set": key, "image": body});
        }
    }
    if !has_composite {
        return Ok(false);
    }
    add_rows(output, "ui_display_sets", key, vec![row! {"key":key}])?;
    add_rows(output, "ui_display_set_items", key, members)?;
    set(art, "fallback_composite_display", key);
    Ok(true)
}

pub(crate) fn layer_face(face: &[u8], outfit: &[u8]) -> Result<Option<Vec<u8>>> {
    let mut face = image::load_from_memory_with_format(face, ImageFormat::Png)?.into_rgba8();
    let outfit = image::load_from_memory_with_format(outfit, ImageFormat::Png)?.into_rgba8();
    if face.dimensions() != outfit.dimensions() {
        return Ok(None);
    }
    imageops::overlay(&mut face, &outfit, 0, 0);
    let mut result = Cursor::new(Vec::new());
    face.write_to(&mut result, ImageFormat::Png)?;
    Ok(Some(result.into_inner()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires an installed Three Kingdoms campaign"]
    fn layered_founder_has_a_complete_faction_selection_image() -> Result<()> {
        let game =
            game::Game::open(&game::discover_game().context("Three Kingdoms installation")?)?;
        let portrait = catalog(&game.pack, None)?
            .into_iter()
            .find(|p| p.key == "3k_main_art_set_generic_male_48_general_wood")
            .context("Yun Wei's Wood portrait")?;
        let mut pack = game::new_pack("test.pack");
        let key = export(
            &game.pack, None, &mut pack, "test", 1, &portrait, "wood", None,
        )?
        .key;
        let art = &game::rows_at(&pack, &game::db_path(ARTS, "test"))?[0];
        assert_eq!(field(art, "fallback_composite_display"), key);
        let member = &game::rows_at(&pack, &game::db_path("ui_display_set_items", &key))?[0];
        assert_eq!(field(member, "set"), key);
        let read = |p: &Pack, path: &str| -> Result<_> {
            Ok(image::load_from_memory_with_format(&raw(p, path)?, ImageFormat::Png)?.into_rgba8())
        };
        let root = "ui/characters/wood/male/stills/bobbleheads";
        for scale in ["", "large/"] {
            let original =
                format!("{root}/{scale}3k_main_ancillary_armour_heavy_iron_common_shared_male.png");
            assert!(pack.file(&original, true).is_none());
            let outfit = read(&game.pack, &original)?;
            let face = read(
                &game.pack,
                &format!("{root}/faces/{scale}{}.png", field(art, "card")),
            )?;
            let composed = read(
                &pack,
                &format!("{root}/{scale}{}.png", field(member, "image")),
            )?;
            assert_eq!(outfit.dimensions(), composed.dimensions());
            let (x, y, _) = face
                .enumerate_pixels()
                .find(|(x, y, pixel)| pixel[3] == 255 && outfit.get_pixel(*x, *y)[3] == 0)
                .context("face visible through the helmet opening")?;
            assert_eq!(composed.get_pixel(x, y), face.get_pixel(x, y));
            assert!(
                outfit
                    .enumerate_pixels()
                    .filter(|(_, _, p)| p[3] == 255)
                    .all(|(x, y, p)| composed.get_pixel(x, y) == p)
            );
        }
        Ok(())
    }
}
