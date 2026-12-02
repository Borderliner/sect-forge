use super::*;
use crate::{config::PortraitModel, expanded, portraits, trom};
use anyhow::{Context, Result};
use gpui::AssetSource;
use std::{
    fs::{self, File},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
};

fn aw_pack(path: &Path) -> bool {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    name.strip_prefix("aw")
        .is_some_and(|tail| tail.starts_with([' ', '_', '-', '.']))
}

#[test]
#[ignore = "audits the installed game, both overhauls and every installed AW Workshop pack"]
fn audit_installed_portraits() -> Result<()> {
    let game = game::Game::open(&game::discover_game().context("Three Kingdoms installation")?)?;
    let workshop = game::workshop_packs();
    let reports = std::env::var_os("SECT_FORGE_PORTRAIT_AUDIT_DIR").map(PathBuf::from);
    let export_every_tile = std::env::var_os("SECT_FORGE_VERIFY_PORTRAIT_EXPORTS").is_some();
    let campaign_filter = std::env::var("SECT_FORGE_PORTRAIT_CAMPAIGN").ok();
    let mut failures = Vec::new();
    let mut verified_images = std::collections::BTreeSet::new();
    if let Some(reports) = &reports {
        fs::create_dir_all(reports.join("thumbnails"))?;
    }
    let mut report = reports
        .as_ref()
        .map(|directory| File::create(directory.join("catalog.tsv")).map(BufWriter::new))
        .transpose()?;
    if let Some(out) = report.as_mut() {
        writeln!(
            out,
            "campaign\tsource\tkey\tlabel\tgender\tplayable\tvisible\tkind\tface\toutfit\tdigest\tidentity\tneeds_model"
        )?;
    }
    let sources = workshop
        .iter()
        .filter(|path| aw_pack(path))
        .collect::<Vec<_>>();
    for (campaign, overlay) in [
        ("Vanilla", None),
        ("TROM", Some(trom::packs(&workshop)?)),
        ("190 Expanded", Some(expanded::packs(&workshop)?)),
    ] {
        if campaign_filter
            .as_deref()
            .is_some_and(|filter| filter != campaign)
        {
            continue;
        }
        let artwork = Artwork::default();
        let mut providers = vec![(artwork.register(game.pack.clone()), game.pack.clone())];
        for path in overlay.into_iter().flatten() {
            let pack = Arc::new(game::open_pack(&path)?);
            providers.push((artwork.register(pack.clone()), pack));
        }
        for source in std::iter::once(None).chain(sources.iter().map(|p| Some(p.as_path()))) {
            let name = source
                .and_then(Path::file_name)
                .map(|name| name.to_string_lossy())
                .unwrap_or("Campaign".into());
            let workshop = source.map(game::open_pack).transpose()?.map(Arc::new);
            let campaign_packs = providers[1..]
                .iter()
                .map(|(_, pack)| pack.as_ref())
                .collect::<Vec<_>>();
            let rows =
                portraits::campaign_catalog(&game.pack, &campaign_packs, workshop.as_deref())
                    .with_context(|| format!("{campaign} / {name}"))?;
            let workshop_id = workshop.as_ref().map(|p| {
                let id = artwork.register(p.clone());
                providers.push((id, p.clone()));
                id
            });
            let gallery = Gallery::new(rows, &providers, workshop_id, &artwork);
            let tiles = gallery.tiles(&super::PortraitFilters::default(), "", None);
            if let Some(out) = report.as_mut() {
                let shown = tiles
                    .iter()
                    .map(|item| item.key.as_str())
                    .collect::<std::collections::HashSet<_>>();
                for row in &gallery.rows {
                    let preview = gallery.previews.get(&row.key);
                    let kind = preview.map(|p| format!("{:?}", p.kind)).unwrap_or_default();
                    let digest = preview.map(|p| hex::encode(p.digest)).unwrap_or_default();
                    let face = preview
                        .map(|p| asset(p.source.id, &p.source.path))
                        .unwrap_or_default();
                    let outfit = preview
                        .and_then(|p| p.layers.as_ref())
                        .map(|p| p.outfit.path.as_str())
                        .unwrap_or_default();
                    writeln!(
                        out,
                        "{campaign}\t{name}\t{}\t{}\t{}\t{}\t{}\t{kind}\t{face}\t{outfit}\t{digest}\t{}\t{}",
                        row.key,
                        row.label,
                        row.gender,
                        row.can_export,
                        shown.contains(row.key.as_str()),
                        row.search,
                        row.needs_model()
                    )?;
                }
                out.flush()?;
            }
            for (index, item) in tiles.iter().enumerate() {
                let preview = &gallery.previews[&item.key];
                if verified_images.insert(preview.digest) {
                    let uri = gallery.image(item, None).context("Complete portrait URI")?;
                    let bytes = artwork.load(&uri)?.with_context(|| uri.clone())?;
                    let pixels = raster::decode(&bytes).context("Rendered portrait PNG")?;
                    let sample = raster::sample(pixels);
                    if !raster::has_outfit(&sample) {
                        failures.push(format!(
                            "{campaign} / {name} / {}: rendered artwork has no outfit",
                            item.key
                        ));
                    }
                    if let Some(reports) = &reports {
                        let filename = format!("{}.png", hex::encode(preview.digest));
                        sample.save(reports.join("thumbnails").join(filename))?;
                    }
                }
                if export_every_tile {
                    let campaign_packs = providers
                        [1..providers.len() - usize::from(workshop_id.is_some())]
                        .iter()
                        .map(|(_, p)| p.as_ref())
                        .collect::<Vec<_>>();
                    if let Err(error) =
                        verify_export(&game, &campaign_packs, workshop.as_deref(), item, index)
                    {
                        failures.push(format!("{campaign} / {name} / {}: {error:#}", item.key));
                    }
                }
            }
            eprintln!(
                "{campaign} / {name} | {} rows, {} selectable, {} tiles, {} with artwork",
                gallery.rows.len(),
                gallery.rows.iter().filter(|p| p.can_export).count(),
                tiles.len(),
                gallery.previews.len()
            );
            gallery.discard(&artwork);
            if workshop_id.is_some() {
                providers.pop();
            }
        }
    }
    if let Some(reports) = &reports {
        fs::write(reports.join("failures.txt"), failures.join("\n"))?;
    }
    for failure in failures.iter().take(20) {
        eprintln!("{failure}");
    }
    anyhow::ensure!(
        failures.is_empty(),
        "{} portrait verification failures",
        failures.len()
    );
    Ok(())
}

fn verify_export(
    game: &game::Game,
    campaign: &[&Pack],
    workshop: Option<&Pack>,
    portrait: &Portrait,
    index: usize,
) -> Result<()> {
    let known = PortraitModel::from_label(portrait.gender);
    let model = if portrait.needs_model() {
        [PortraitModel::Male, PortraitModel::Female]
            .into_iter()
            .cycle()
            .skip(index % 2)
            .take(2)
            .find(|&model| portrait.supports_model(model))
    } else {
        known
    }
    .context("Campaign model")?;
    let mut pack = game::new_pack("sectforge_portrait_audit.pack");
    let result = portraits::export_campaign(
        &game.pack,
        campaign,
        workshop,
        &mut pack,
        "sectforge_audit",
        1_900_001_400,
        portrait,
        "water",
        None,
        Some(model),
    )?;
    anyhow::ensure!(
        result.is_male == (model == PortraitModel::Male),
        "Exported model has different gender"
    );
    if result.key != portrait.key {
        let rows = game::rows_at(
            &pack,
            &game::db_path("campaign_character_arts", "sectforge_audit"),
        )?;
        anyhow::ensure!(
            !game::field(&rows[0], "card").is_empty(),
            "Missing portrait card"
        );
        anyhow::ensure!(
            !game::field(&rows[0], "portrait").is_empty(),
            "Missing portrait folder"
        );
        if portrait.standalone_path().is_some() {
            for (role, dimensions) in [
                ("unitcards", (82, 272)),
                ("bobbleheads", (84, 138)),
                ("mini", (30, 30)),
            ] {
                let path = format!(
                    "ui/characters/{}/stills/{role}/{}.png",
                    result.key, result.key
                );
                let card =
                    raster::decode(&game::raw(&pack, &path)?).with_context(|| path.clone())?;
                anyhow::ensure!(card.dimensions() == dimensions, "Invalid {role} canvas");
                anyhow::ensure!(
                    card.enumerate_pixels()
                        .any(|(_, y, p)| y < dimensions.1 / 2 && p[3] > 96),
                    "{role} is blank in the upper half"
                );
            }
        }
    }
    Ok(())
}
