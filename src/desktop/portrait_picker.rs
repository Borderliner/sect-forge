use std::{collections::HashMap, sync::Arc};

use image::ImageFormat;
use rpfm_lib::files::{Container, pack::Pack};
use sha2::{Digest, Sha256};

use super::{Portrait, asset, game};

pub(super) struct Gallery {
    pub rows: Vec<Portrait>,
    pub groups: Vec<Vec<usize>>,
    pub previews: HashMap<String, Preview>,
    pub workshop_id: Option<usize>,
}

#[derive(Clone)]
pub(super) struct Preview {
    pub uri: String,
    pub kind: &'static str,
    digest: [u8; 32],
    longest_side: u32,
}

// Within the same kind prefer a neutral, large, complete image over an expression or face layer.
fn quality(path: &str) -> (u8, bool, bool, bool, usize, &str) {
    let face_layer = path.ends_with("/face.png");
    let role = if face_layer {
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

fn read_preview(pack: &Pack, id: usize, path: &str) -> Option<Preview> {
    let bytes = game::raw(pack, path).ok()?;
    let mut pixels = image::load_from_memory_with_format(&bytes, ImageFormat::Png)
        .ok()?
        .into_rgba8();
    let longest_side = pixels.width().max(pixels.height());
    if longest_side <= 1 {
        return None;
    }
    let mut visible = false;
    for pixel in pixels.pixels_mut() {
        if pixel[3] == 0 {
            pixel.0 = [0; 4];
        } else {
            visible = true;
        }
    }
    if !visible {
        return None;
    }
    let mut hash = Sha256::new();
    hash.update(pixels.width().to_le_bytes());
    hash.update(pixels.height().to_le_bytes());
    hash.update(pixels.as_raw());
    let kind = match quality(path).0 {
        5 => "Unit card",
        6 | 7 => "Headshot",
        8 => "Face layer",
        _ => "Portrait",
    };
    Some(Preview {
        uri: asset(id, path),
        kind,
        digest: hash.finalize().into(),
        longest_side,
    })
}

impl Gallery {
    pub fn new(
        rows: Vec<Portrait>,
        packs: &[(usize, Arc<Pack>)],
        workshop_id: Option<usize>,
    ) -> Self {
        let mut cache = HashMap::new();
        let mut previews = HashMap::new();
        let mut groups = Vec::<Vec<usize>>::new();
        let mut by_art = HashMap::new();
        for (index, row) in rows.iter().enumerate() {
            let mut preview = None;
            // A Workshop replacement can depict a different person than the underlying game asset.
            // Search its own artwork first, then the effective campaign files for the registered card.
            for (paths, only_workshop) in [(&row.mod_paths, true), (&row.game_paths, false)] {
                let mut paths: Vec<_> = paths.iter().map(|p| p.to_ascii_lowercase()).collect();
                paths.sort_by(|a, b| quality(a).cmp(&quality(b)));
                paths.dedup();
                let mut miniature: Option<Preview> = None;
                for path in paths {
                    let Some((id, pack)) = packs
                        .iter()
                        .rev()
                        .filter(|(id, _)| !only_workshop || Some(*id) == workshop_id)
                        .find(|(_, p)| p.file(&path, true).is_some())
                    else {
                        continue;
                    };
                    let found = cache
                        .entry((*id, path.clone()))
                        .or_insert_with(|| read_preview(pack, *id, &path));
                    if let Some(pic) = found {
                        // A miniature or placeholder can occupy a slot intended for a full panel.
                        if pic.longest_side >= 72 {
                            preview = Some(pic.clone());
                            break;
                        }
                        if miniature
                            .as_ref()
                            .is_none_or(|best| best.longest_side < pic.longest_side)
                        {
                            miniature = Some(pic.clone());
                        }
                    }
                }
                preview = preview.or(miniature);
                if preview.is_some() {
                    break;
                }
            }
            if let Some(pic) = preview {
                let group = *by_art.entry(pic.digest).or_insert_with(|| {
                    groups.push(Vec::new());
                    groups.len() - 1
                });
                groups[group].push(index);
                previews.insert(row.key.clone(), pic);
            } else {
                groups.push(vec![index]);
            }
        }
        Self {
            rows,
            groups,
            previews,
            workshop_id,
        }
    }
    pub fn find(&self, key: &str) -> Option<&Portrait> {
        self.rows.iter().find(|p| p.matches_key(key))
    }
    pub fn tiles(
        &self,
        variant_group: Option<usize>,
        gender: &str,
        query: &str,
        show_incomplete: bool,
        selected: Option<&str>,
    ) -> Vec<(&Portrait, usize, usize)> {
        let mut matches = Vec::new();
        for (group_index, members) in self.groups.iter().enumerate() {
            if variant_group.is_some_and(|g| g != group_index) {
                continue;
            }
            let mut preferred: Option<&Portrait> = None;
            for &index in members {
                let item = &self.rows[index];
                let selectable = item.can_export && self.previews.contains_key(&item.key);
                if (!show_incomplete && !selectable && variant_group.is_none())
                    || (gender != "All" && gender != item.gender)
                    || !super::matches_text(
                        query,
                        &[&item.label, &item.search, &item.key, item.gender],
                    )
                {
                    continue;
                }
                if variant_group.is_some() {
                    matches.push((item, group_index, 1));
                } else if preferred.is_none_or(|previous| {
                    (Some(item.key.as_str()) == selected, selectable)
                        > (Some(previous.key.as_str()) == selected, previous.can_export)
                }) {
                    preferred = Some(item);
                }
            }
            if let Some(item) = preferred {
                matches.push((item, group_index, members.len()));
            }
        }
        matches
    }

    pub fn detail(&self, item: &Portrait) -> &'static str {
        match self.previews.get(&item.key).map(|p| p.kind) {
            None => "No visible artwork",
            Some("Unit card") if !item.can_export => "Unit card only",
            Some("Headshot") if !item.can_export => "Headshot only",
            Some("Face layer") if !item.can_export => "Face layer only",
            _ if !item.can_export => "No campaign character",
            _ => item.gender,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::{Config, Officer},
        expanded, export, portraits, trom,
    };
    use anyhow::{Context, Result};

    #[test]
    fn groups_visible_art_preserves_variants_and_searches_aliases() -> Result<()> {
        use crate::export::row;
        let mut base = game::new_pack("base.pack");
        let mut records = game::new_pack("campaign.pack");
        let mut workshop = game::new_pack("art.pack");
        let mut sets = Vec::new();
        let mut arts = Vec::new();
        for (id, name) in ["first", "second"].into_iter().enumerate() {
            sets.push(row! {"art_set_id":name, "agent_type":"general","is_male":true});
            arts.push(row!{"id":id+1,"art_set_id":name,"has_come_of_age":true,"portrait":name,"card":name});
        }
        for (table, rows) in [
            ("campaign_character_art_sets", sets),
            ("campaign_character_arts", arts),
        ] {
            game::add_rows(&mut base, table, "data__", rows[..1].to_vec())?;
            game::add_rows(&mut records, table, "characters", rows)?;
        }
        let art = |comment: &str| -> Result<Vec<u8>> {
            let mut bytes = Vec::new();
            let mut png = png::Encoder::new(&mut bytes, 80, 2);
            png.set_color(png::ColorType::Rgba);
            png.add_text_chunk("Comment".into(), comment.into())?;
            png.write_header()?
                .write_image_data(&[55, 88, 22, 255].repeat(160))?;
            Ok(bytes)
        };
        for name in ["first", "second", "unmatched"] {
            game::add(
                &mut workshop,
                &format!("ui/characters/{name}/stills/unitcards/large/{name}.png"),
                &art(name)?,
            )?;
        }
        game::add(
            &mut workshop,
            "ui/characters/first/composites/large_panel/norm/noanim.png",
            include_bytes!("../data/blank.png"),
        )?;
        game::add(
            &mut workshop,
            "ui/characters/empty/stills/unitcards/empty.png",
            include_bytes!("../data/blank.png"),
        )?;
        let rows = portraits::campaign_catalog(&base, &[&records], Some(&workshop))?;
        let gallery = Gallery::new(
            rows,
            &[
                (0, Arc::new(base)),
                (1, Arc::new(records)),
                (2, Arc::new(workshop)),
            ],
            Some(2),
        );
        let tiles = gallery.tiles(None, "All", "", false, Some("second"));
        assert_eq!(tiles.len(), 1);
        let (chosen, group, count) = tiles[0];
        assert_eq!((chosen.key.as_str(), count), ("second", 3));
        assert!(gallery.previews["first"].uri.contains("/unitcards/large/"));
        assert_eq!(
            gallery.tiles(None, "All", "first", false, None)[0].0.key,
            "first"
        );
        assert_eq!(gallery.tiles(Some(group), "All", "", false, None).len(), 3);
        assert_eq!(gallery.tiles(None, "All", "", true, None).len(), 2);
        let unmatched = gallery.tiles(None, "All", "unmatched", true, None)[0].0;
        assert_eq!(gallery.detail(unmatched), "Unit card only");
        assert!(gallery.tiles(None, "Female", "", false, None).is_empty());
        Ok(())
    }

    #[test]
    #[ignore = "requires Three Kingdoms, TROM, 190 Expanded and the AW Workshop packs"]
    fn installed_aw_picker_and_exports_for_founder_and_officer() -> Result<()> {
        let game = game::Game::open(&game::discover_game().context("Three Kingdoms")?)?;
        let workshop = game::workshop_packs();
        let output = tempfile::tempdir()?;
        for (name, campaign, people) in [
            (
                "AW RGGRBG_MTU.pack",
                "Vanilla",
                [
                    "sad_artsets/sad_shi_jiejin_water",
                    "sad_artsets/sad_shi_mengjuan_water",
                ],
            ),
            (
                "AW-Design All in One 3 Historical Figures.pack",
                "TROM",
                [
                    "3k_mtu_hero_special_metal_jian_yong/3k_mtu_hero_special_metal_jian_yong",
                    "3k_mtu_hero_special_water_yan_xiang/3k_mtu_hero_special_water_yan_xiang",
                ],
            ),
            (
                "AW-Design All in One 3 190 expansion.pack",
                "190 Expanded",
                [
                    "3k_main_hero_special_bao_xin_metal/sad_bao_xin_metal",
                    "3k_main_hero_special_bao_dan_water/sad_bao_dan_water",
                ],
            ),
            ("AW Addon-MinWUJang72.pack", "Vanilla", ["", ""]),
        ] {
            let file = workshop
                .iter()
                .find(|p| p.file_name().unwrap().to_string_lossy() == name)
                .context(name)?;
            let source = Arc::new(game::open_pack(file)?);
            let mut packs = vec![(0, game.pack.clone())];
            let paths = match campaign {
                "TROM" => Some(trom::packs(&workshop)?),
                "190 Expanded" => Some(expanded::packs(&workshop)?),
                _ => None,
            };
            for path in paths.into_iter().flatten() {
                packs.push((packs.len(), Arc::new(game::open_pack(&path)?)));
            }
            let base: Vec<_> = packs[1..].iter().map(|(_, p)| p.as_ref()).collect();
            let rows = portraits::campaign_catalog(&game.pack, &base, Some(&source))?;
            let id = packs.len();
            packs.push((id, source.clone()));
            let gallery = Gallery::new(rows, &packs, Some(id));
            if name.contains("MinWU") {
                let group = gallery
                    .groups
                    .iter()
                    .find(|g| {
                        g.iter()
                            .filter(|&&i| gallery.rows[i].label == "Lady Xiahou Water")
                            .count()
                            == 2
                    })
                    .context("Lady Xiahou pixel-identical aliases")?;
                let keys: Vec<_> = group.iter().map(|&i| &gallery.rows[i].key).collect();
                assert_ne!(keys[0], keys[1]);
                assert!(group.iter().all(|&i| gallery.rows[i].can_export));
                continue;
            }
            if name.contains("RGGR") {
                let fan = gallery
                    .rows
                    .iter()
                    .find(|p| p.label == "Earth Fan Liyan")
                    .unwrap();
                assert!(!fan.can_export);
                assert!(
                    gallery.previews[&fan.key]
                        .uri
                        .contains("/unitcards/faces/large/")
                );
            }
            let vanilla = portraits::catalog(&game.pack, Some(&source))?;
            if campaign != "Vanilla" {
                let recovered = vanilla
                    .iter()
                    .filter(|old| {
                        !old.can_export
                            && gallery.find(&old.key).is_some_and(|p| {
                                p.can_export && gallery.previews.contains_key(&p.key)
                            })
                    })
                    .count();
                eprintln!(
                    "{campaign} + {name}: {recovered} formerly preview-only entries now have selectable artwork"
                );
            }
            let mut config = Config::default();
            config.trom_compat = campaign == "TROM";
            config.expanded_compat = campaign == "190 Expanded";
            if config.expanded_compat {
                config.start_region = expanded::starting_sites(&packs[1].1)?[0].key.clone();
            }
            for (i, identity) in people.iter().enumerate() {
                let row = gallery
                    .rows
                    .iter()
                    .find(|p| p.search.eq_ignore_ascii_case(identity) && p.can_export)
                    .with_context(|| format!("{campaign} {identity}"))?;
                let preview = &gallery.previews[&row.key];
                assert!(
                    preview.uri.contains("/large_panel/"),
                    "{campaign} {} {}",
                    row.label,
                    preview.uri
                );
                let old = vanilla
                    .iter()
                    .find(|p| p.search.eq_ignore_ascii_case(identity))
                    .unwrap();
                if campaign != "Vanilla" {
                    assert!(!old.can_export);
                    assert!(row.matches_key(&old.key));
                }
                if i == 0 {
                    config.art_set = row.key.clone();
                    config.portrait_pack = Some(file.clone());
                } else {
                    // Also exercise projects which saved the Workshop asset key before enabling compatibility.
                    let mut o: Officer = serde_json::from_value(
                        serde_json::json!({"forename":"An","surname":"Li","female":row.gender=="Female"}),
                    )?;
                    o.art_set = old.key.clone();
                    o.portrait_pack = Some(file.clone());
                    config.officers.push(o);
                }
            }
            let key = config.key();
            let officer = Officer::key(&key, 0);
            let pack = game::open_pack(&export::build(&game, config, output.path(), |_| {})?)?;
            for who in [key, officer] {
                let table = game::rows_at(&pack, &game::db_path("campaign_character_arts", &who))?;
                let art = game::field(&table[0], "card");
                assert_eq!(art, format!("{who}_portrait"));
                for role in [
                    format!("stills/unitcards/{art}.png"),
                    format!("stills/halfbody_large/{art}.png"),
                    "composites/large_panel/norm/noanim.png".into(),
                    "composites/small_panel/norm/noanim.png".into(),
                ] {
                    let path = format!("ui/characters/{art}/{role}");
                    let pic = read_preview(&pack, 0, &path).or_else(|| {
                        path.strip_suffix("/noanim.png")
                            .and_then(|base| read_preview(&pack, 0, &format!("{base}/norm.png")))
                    });
                    assert!(
                        pic.is_some(),
                        "{campaign} {path} should contain visible pixels"
                    );
                }
            }
            eprintln!("{campaign}: verified founder and officer exports");
        }
        Ok(())
    }
}
