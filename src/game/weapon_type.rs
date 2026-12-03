use super::{Row, field};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum WeaponType {
    Sword,
    DualSwords,
    TwoHandedSword,
    SwordAndShield,
    Axe,
    DualAxes,
    TwoHandedAxe,
    Spear,
    Halberd,
    Glaive,
    ShortJi,
    DualJi,
    Staff,
    Mace,
    DualMaces,
    Bow,
    Crossbow,
    Other,
}

impl WeaponType {
    pub fn label(self) -> &'static str {
        match self {
            Self::Sword => "One-handed sword",
            Self::DualSwords => "Dual swords",
            Self::TwoHandedSword => "Two-handed sword",
            Self::SwordAndShield => "Sword and shield",
            Self::Axe => "One-handed axe",
            Self::DualAxes => "Dual axes",
            Self::TwoHandedAxe => "Two-handed axe",
            Self::Spear => "Spear",
            Self::Halberd => "Halberd",
            Self::Glaive => "Glaive",
            Self::ShortJi => "Short ji",
            Self::DualJi => "Dual ji",
            Self::Staff => "Staff",
            Self::Mace => "Two-handed mace",
            Self::DualMaces => "Dual maces",
            Self::Bow => "Bow",
            Self::Crossbow => "Crossbow",
            Self::Other => "Unspecified",
        }
    }

    pub(super) fn from_campaign(
        variant: Option<&Row>,
        melee: Option<&Row>,
        permissions: &[&str],
    ) -> Self {
        let permission = Self::from_permissions(permissions);
        let Some(variant) = variant else {
            return permission.unwrap_or(Self::Other);
        };
        let weapon = field(variant, "primary_melee_weapon");
        let missile = field(variant, "primary_missile_weapon");
        if weapon.is_empty() && !missile.is_empty() {
            return if missile.contains("crossbow") {
                Self::Crossbow
            } else if missile.contains("bow") {
                Self::Bow
            } else {
                Self::Other
            };
        }
        let model = field(variant, "male_vmd");
        let animation = field(variant, "man_animation");
        let dual = [model, weapon, animation]
            .iter()
            .any(|s| s.contains("_dw") || s.contains("_dual_") || s.contains("_twin_"));
        let two_handed = [weapon, animation].iter().any(|s| s.contains("_2h"));
        // Battle damage tables group staves and glaives with spears, and maces with axes.
        // The equipment model identifies the displayed weapon even when it reuses battle stats.
        for asset in [model, field(variant, "female_vmd"), weapon] {
            let kind = if asset.contains("glaive") || asset.contains("glavie") {
                Self::Glaive
            } else if asset.contains("staff") {
                Self::Staff
            } else if asset.contains("mace") || asset.contains("dachui") {
                if dual { Self::DualMaces } else { Self::Mace }
            } else if asset.contains("short_ji")
                || asset.contains("mini_ji")
                || asset.contains("twin_jis")
            {
                if dual { Self::DualJi } else { Self::ShortJi }
            } else if asset.contains("halberd") {
                Self::Halberd
            } else if asset.contains("_spear") || asset.contains("_trident") {
                Self::Spear
            } else {
                continue;
            };
            return kind;
        }
        let family = melee.map(|r| field(r, "melee_weapon_type"));
        if family == Some("sword")
            && (!field(variant, "shield").is_empty() || model.contains("sword_and_shield"))
        {
            return Self::SwordAndShield;
        }
        permission.unwrap_or(match family {
            Some("sword") if dual => Self::DualSwords,
            Some("sword") if two_handed => Self::TwoHandedSword,
            Some("sword") => Self::Sword,
            Some("axe") if dual => Self::DualAxes,
            Some("axe") if two_handed => Self::TwoHandedAxe,
            Some("axe") => Self::Axe,
            Some("spear") => Self::Spear,
            _ => Self::Other,
        })
    }

    /// Weapon type and eligible classes named by an ancillary icon such as
    /// `3k_mtu_ancillary_two_handed_spear_young_dragon.png`. Some overhauls add weapons
    /// without a battle record, so the icon is the only description of the weapon.
    pub(super) fn from_icon(icon: &str) -> Option<(Self, &'static str)> {
        let name = icon.rsplit('/').next().unwrap_or(icon);
        if name.contains("_spear") {
            Some((Self::Spear, "wood fire"))
        } else if name.contains("dachui") || name.contains("mace") {
            Some((Self::Mace, "wood"))
        } else if name.contains("_blade_") {
            Some((Self::Sword, "earth metal water"))
        } else if name.contains("sharp_light") {
            // The icon names no weapon family; Sharp Light belongs to Champions and Vanguards.
            Some((Self::Other, "wood fire"))
        } else {
            None
        }
    }

    fn from_permissions(permissions: &[&str]) -> Option<Self> {
        permissions.iter().find_map(|key| {
            let (_, group) = key.split_once("_weapon_character_")?;
            Some(match group.strip_suffix("_enable")? {
                "sword_one_handed" => Self::Sword,
                "sword_dual" => Self::DualSwords,
                "axe_one_handed" => Self::Axe,
                "axe_dual" => Self::DualAxes,
                "axe_two_handed" => Self::TwoHandedAxe,
                "spear_two_handed" => Self::Spear,
                "spear_two_handed_long" => Self::Halberd,
                "staff_two_handed" => Self::Staff,
                "mace_two_handed" => Self::Mace,
                "mace_dual" => Self::DualMaces,
                _ => return None,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_names_weapon_without_battle_data() {
        let icon = |name| WeaponType::from_icon(&format!("ui/ancillaries/weapons/{name}.png"));
        assert_eq!(
            icon("3k_mtu_ancillary_two_handed_spear_young_dragon"),
            Some((WeaponType::Spear, "wood fire"))
        );
        assert_eq!(
            icon("3k_mtu_ancillary_dachui").map(|w| w.0),
            Some(WeaponType::Mace)
        );
        assert_eq!(
            icon("3k_mtu_ancillary_blade_juque"),
            Some((WeaponType::Sword, "earth metal water"))
        );
        assert_eq!(
            icon("3k_mtu_ancillary_two_handed_sharp_light"),
            Some((WeaponType::Other, "wood fire"))
        );
        assert_eq!(icon("3k_mtu_ancillary_two_handed_unknown"), None);
        assert_eq!(icon("3k_mtu_ancillary_bow_goshawk"), None);
    }

    #[test]
    fn weapon_without_battle_data_uses_only_specific_permissions() {
        let generic = "3k_main_ceo_permissions_ancillary_weapon_character_enable";
        let dual = "3k_main_ceo_permissions_ancillary_weapon_character_sword_dual_enable";
        assert_eq!(
            WeaponType::from_campaign(None, None, &[generic, dual]),
            WeaponType::DualSwords
        );
        assert_eq!(
            WeaponType::from_campaign(None, None, &[generic]),
            WeaponType::Other
        );
    }
}
