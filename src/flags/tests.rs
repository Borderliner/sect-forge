use super::*;
use crate::config::TRIBES;
use image::{Rgba, RgbaImage};

fn sample() -> Config {
    serde_json::from_str(include_str!("../../configs/white_lotus.json")).unwrap()
}

#[test]
fn old_projects_and_automatic_tribal_flags() -> Result<()> {
    let mut config = sample();
    assert_eq!(Flag::selected(&config), None);
    assert!(serde_json::to_value(&config)?.get("flag").is_none());
    config.variant = Variant::Tribe;
    config.warlord = Some(TRIBES[0].faction.clone());
    assert!(config.clone().validated().is_err());
    config.expanded_compat = true;
    config.warlord = Some("3k_main_faction_cao_cao".into());
    assert!(config.clone().validated().is_err());
    for tribe in TRIBES.iter() {
        config.warlord = Some(tribe.faction.clone());
        let project =
            serde_json::from_slice::<Config>(&serde_json::to_vec(&config)?)?.validated()?;
        assert_eq!(
            Flag::selected(&project),
            Some(Flag::Expanded(tribe.portrait.clone()))
        );
    }
    config.flag = Some(Flag::Design(Design::Lotus));
    assert_eq!(Flag::selected(&config), config.flag);
    assert!(
        Flag::Expanded("mod_faction_di".into())
            .validate(false)
            .is_err()
    );
    assert!(Flag::Vanilla("../other".into()).validate(true).is_err());
    Ok(())
}

#[test]
fn imported_png_is_portable_and_matches_export_preview() -> Result<()> {
    let mut config = sample();
    let mut image = RgbaImage::new(512, 512);
    assert!(artwork::custom_png(&image).is_err());
    assert!(artwork::decode_png(b"invalid").is_err());
    assert!(Flag::Custom("abc".into()).validate(false).is_err());
    image.put_pixel(70, 50, Rgba([255, 0, 180, 255]));
    config.flag = Some(artwork::custom_png(&image)?);
    let loaded = serde_json::from_slice::<Config>(&serde_json::to_vec(&config)?)?.validated()?;
    let flag = loaded.flag.as_ref().unwrap();
    let emblem = artwork::emblem(flag, &loaded)?;
    assert_eq!(emblem, image);
    let mut output = game::new_pack("custom.pack");
    artwork::write_campaign(&mut output, "ui/flags/test", &emblem, &loaded)?;
    for size in [24, 64, 256] {
        let icon = artwork::decode_png(&raw(&output, &format!("ui/flags/test/mon_{size}.png"))?)?;
        assert_eq!(icon.dimensions(), (size, size));
        if size == 256 {
            assert_eq!(icon, artwork::preview(flag, &loaded)?);
        }
    }
    for file in ["ui_flag", "ui_flag_tassle"] {
        let bytes = raw(&output, &format!("ui/flags/test/{file}.dds"))?;
        let mut decoder = dds::Decoder::new(bytes.as_slice())?;
        let size = decoder.main_size();
        assert_eq!(size, dds::Size::new(512, 512));
        let mut layer = RgbaImage::new(512, 512);
        decoder.read_surface(
            dds::ImageViewMut::new(layer.as_mut(), size, dds::ColorFormat::RGBA_U8).unwrap(),
        )?;
        if file == "ui_flag_tassle" {
            assert!(layer.pixels().all(|pixel| pixel[3] == 0));
        } else {
            assert_eq!(layer.get_pixel(160, 210)[3], 255);
            assert_eq!(layer.get_pixel(0, 0)[3], 0);
        }
    }
    Ok(())
}

#[test]
fn presets_have_distinct_ink_and_use_project_colours() -> Result<()> {
    let mut config = sample();
    let mut designs = Vec::new();
    for d in Design::ALL {
        let emblem = artwork::emblem(&Flag::Design(d), &config)?;
        assert!(emblem.pixels().any(|pixel| pixel[3] > 0));
        assert!(!designs.contains(&emblem));
        designs.push(emblem);
    }
    let flag = Flag::Design(Design::Lotus);
    let original = artwork::preview(&flag, &config)?;
    config.secondary_colour = "102030".into();
    assert_ne!(original, artwork::preview(&flag, &config)?);
    Ok(())
}

#[cfg(feature = "desktop")]
#[test]
#[ignore = "requires Three Kingdoms, 190 Expanded and both Alternative Flags packs"]
fn installed_flag_models_and_tribal_rules() -> Result<()> {
    let game = game::Game::open(&game::discover_game().context("Three Kingdoms installation")?)?;
    let workshop = game::workshop_packs();
    let [_, characters] = crate::expanded::packs(&workshop)?;
    let expanded = game::open_pack(&characters)?;
    let mut config = sample();
    config.expanded_compat = true;
    let key = "sects_flag_test";
    let mut choices = Vec::new();
    for source in [
        Source::Vanilla,
        Source::Expanded,
        Source::Alternative,
        Source::Reborn,
    ] {
        let cosmetic;
        let pack = match source {
            Source::Vanilla => game.pack.as_ref(),
            Source::Expanded => &expanded,
            _ => {
                cosmetic = game::open_pack(
                    source
                        .workshop(&workshop)
                        .context("Install both flag packs")?,
                )?;
                &cosmetic
            }
        };
        let flags = catalog(pack, source);
        eprintln!("{}: {} flags", source.label(), flags.len());
        let folders: Vec<_> = match source {
            Source::Vanilla => SHAPES.to_vec(),
            Source::Expanded => TRIBES.iter().map(|t| t.portrait.as_str()).collect(),
            _ => vec![SHAPES[0]],
        };
        for folder in folders {
            let flag = source.flag(folder.into());
            assert!(flags.contains(&flag), "{flag:?} missing");
            choices.push(flag);
        }
    }
    choices.push(Flag::Design(Design::Lotus));
    choices.push(artwork::custom_png(&RgbaImage::from_pixel(
        512,
        512,
        Rgba([128, 200, 30, 255]),
    ))?);
    let temp = tempfile::tempdir()?;
    for (i, flag) in choices.into_iter().enumerate() {
        let name = format!("flag_{i}.pack");
        let mut output = game::new_pack(&name);
        config.flag = Some(flag);
        let path = write(&game.pack, Some(&expanded), &mut output, &config, key)?;
        assert_eq!(path, Some(format!(r"data\ui\flags\{key}")));
        let file = temp.path().join(name);
        game::save(&mut output, &file)?;
        let saved = game::open_pack(&file)?;
        for icon in UI_FILES {
            assert!(!raw(&saved, &format!("ui/flags/{key}/{icon}"))?.is_empty());
        }
        let shape = if i < SHAPES.len() { i } else { 0 };
        let battle = raw(&saved, &texture_path(shape, key))?;
        assert!(dds::Decoder::new(battle.as_slice()).is_ok());
        let variant = game::rows_at(&saved, &format!("db/variants_tables/{key}"))?;
        assert_eq!(field(&variant[0], "variant_name"), format!("flag_{key}"));
        assert!(
            !saved
                .files()
                .keys()
                .any(|p| p.starts_with("db/") && !p.starts_with("db/variants_tables/"))
        );
    }
    let sources = crate::warlords::Sources::new(&game.pack, Some(&expanded));
    for tribe in TRIBES.iter() {
        let native = sources.playstyle(tribe)?;
        assert_eq!(native.group, "barbarian_factions");
        assert!(!field(&native.faction, "campaign_unit_permission_group").is_empty());
        let mut output = game::new_pack("tribe.pack");
        sources.write(&mut output, tribe, key)?;
        crate::expanded::write_horde(&expanded, &mut output, &tribe.faction, key)?;
        let script = String::from_utf8(raw(&output, "script/campaign/mod/horde_mechanic.lua")?)?;
        assert_eq!(
            script.matches(key).count(),
            if tribe.name == "Wuhuan" { 3 } else { 2 }
        );
        assert!(TRIBES.iter().all(|other| script.contains(&other.faction)));
        let buildings = game::rows_at(
            &output,
            &format!("db/building_chain_availabilities_tables/zz_{key}_warlord"),
        )?;
        assert!(buildings.iter().any(|row| field(row, "faction") == key));
    }
    Ok(())
}
