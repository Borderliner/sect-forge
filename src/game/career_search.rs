use super::{Career, ceo::effect_text};
use std::{cmp::Ordering, collections::BTreeSet};

pub(crate) const ARMY_UPKEEP: &str = "Army upkeep";
const ALL_UNIT_UPKEEP: &str = "Army upkeep (all units)";

#[derive(Clone, Debug, PartialEq)]
pub struct CareerEffect {
    pub label: String,
    topic: String,
    search: String,
    scope: String,
    value: Option<f32>,
    percent: bool,
    army_upkeep: bool,
}

fn words(text: &str) -> String {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .replace("faction wide", "factionwide")
}

impl CareerEffect {
    pub(super) fn new(key: &str, value: f32, scope: &str, template: &str, label: String) -> Self {
        let mut topic = effect_text(template);
        let percent = topic.contains("%+n%") || topic.contains("%n%");
        let numeric = topic.contains("%+n") || topic.contains("%n");
        for slot in ["%+n%", "%n%", "%+n", "%n"] {
            topic = topic.replace(slot, "");
        }
        let topic =
            topic.trim_matches(|c: char| c.is_whitespace() || matches!(c, ':' | '+' | '−' | '-'));
        let mut chars = topic.chars();
        let topic = match chars.next() {
            Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
            None => key.replace('_', " "),
        };
        let target = words(&format!("{topic} {key}"));
        let army_upkeep = target.contains("upkeep")
            && target.split_whitespace().any(|word| {
                matches!(
                    word,
                    "army"
                        | "armies"
                        | "retinue"
                        | "retinues"
                        | "unit"
                        | "units"
                        | "troop"
                        | "troops"
                )
            });
        let mut search = words(&format!("{label} {key} {scope}"));
        if army_upkeep {
            search.push_str(" army upkeep");
        }
        if Self::covers_all_units(&topic) {
            search.push_str(" all units");
        }
        Self {
            label,
            topic,
            search,
            scope: scope.into(),
            value: numeric.then_some(value).filter(|v| v.is_finite()),
            percent,
            army_upkeep,
        }
    }

    fn covers_all_units(topic: &str) -> bool {
        matches!(
            topic,
            "Retinue upkeep" | "Upkeep for all units" | "Army upkeep" | "Unit upkeep"
        )
    }

    fn matches_topic(&self, topic: &str) -> bool {
        self.topic == topic
            || (topic == ARMY_UPKEEP && self.army_upkeep)
            || (topic == ALL_UNIT_UPKEEP && Self::covers_all_units(&self.topic))
    }
}

pub(crate) fn topics(careers: &[Career]) -> Vec<String> {
    let mut options = BTreeSet::new();
    for effect in careers.iter().flat_map(|career| &career.effects) {
        options.insert(effect.topic.as_str());
        if effect.army_upkeep {
            options.insert(ARMY_UPKEEP);
        }
        if CareerEffect::covers_all_units(&effect.topic) {
            options.insert(ALL_UNIT_UPKEEP);
        }
    }
    options.into_iter().map(str::to_owned).collect()
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scope {
    #[default]
    Any,
    Faction,
    Minister,
    Personal,
    Army,
    Commandery,
}

impl Scope {
    fn matches(self, scope: &str) -> bool {
        match self {
            Self::Any => true,
            Self::Faction => {
                scope.contains("factionwide")
                    || scope.ends_with("_to_faction")
                    || scope == "character_to_faction_unseen"
            }
            Self::Minister => scope.starts_with("character_minister_to_"),
            Self::Personal => scope == "character_to_character_own",
            Self::Army => matches!(
                scope,
                "character_to_force_own"
                    | "character_to_force_own_when_commanding"
                    | "character_to_character_own_forcewide"
                    | "character_to_character_own_retinue"
                    | "character_to_military_force_retinue_own"
            ),
            Self::Commandery => scope.contains("when_governor"),
        }
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Direction {
    #[default]
    Any,
    Increase,
    Decrease,
}

impl Direction {
    fn matches(self, value: Option<f32>) -> bool {
        match self {
            Self::Any => true,
            Self::Increase => value.is_some_and(|v| v > 0.),
            Self::Decrease => value.is_some_and(|v| v < 0.),
        }
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sort {
    #[default]
    Name,
    Lowest,
    Highest,
}

impl Sort {
    // Qualitative effects have no magnitude and follow numeric effects in either order.
    fn compare(self, a: Option<f32>, b: Option<f32>) -> Ordering {
        match (self, a, b) {
            (Self::Name, ..) | (_, None, None) => Ordering::Equal,
            (_, None, Some(_)) => Ordering::Greater,
            (_, Some(_), None) => Ordering::Less,
            (Self::Lowest, Some(a), Some(b)) => a.total_cmp(&b),
            (Self::Highest, Some(a), Some(b)) => b.total_cmp(&a),
        }
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CareerFilters {
    pub scope: Scope,
    pub direction: Direction,
    pub sort: Sort,
}

enum Term {
    Text(String),
    ArmyUpkeep,
    Direction(Direction),
    Amount {
        value: f32,
        signed: bool,
        percent: bool,
    },
}

fn query_terms(query: &str) -> Vec<Term> {
    let query = query
        .to_lowercase()
        .replace('−', "-")
        .replace("faction wide", "factionwide")
        .replace("entire faction", "factionwide")
        .replace("’s", "")
        .replace("'s", "");
    let mut terms = Vec::new();
    for token in query.split_whitespace() {
        let token = token
            .trim_matches(|c: char| !c.is_alphanumeric() && !matches!(c, '+' | '-' | '%' | '.'));
        if let Ok(value) = token.trim_end_matches('%').parse::<f32>() {
            terms.push(Term::Amount {
                value,
                signed: token.starts_with(['+', '-']),
                percent: token.ends_with('%'),
            });
            continue;
        }
        for word in words(token).split_whitespace() {
            let term = match word {
                "the" | "by" | "of" | "for" | "a" | "an" => continue,
                "reduced" | "reduce" | "reduces" | "lower" | "decrease" | "decreased"
                | "reduction" | "reductions" => Term::Direction(Direction::Decrease),
                "increased" | "increase" | "increases" | "higher" | "raises" => {
                    Term::Direction(Direction::Increase)
                }
                "armies" => Term::Text("army".into()),
                other => Term::Text(other.into()),
            };
            terms.push(term);
        }
    }
    let contains = |s| terms.iter().any(|t| matches!(t, Term::Text(w) if w == s));
    if contains("army") && contains("upkeep") {
        terms.retain(|t| !matches!(t, Term::Text(w) if w == "army" || w == "upkeep"));
        terms.push(Term::ArmyUpkeep);
    }
    terms
}

impl Term {
    fn matches(&self, effect: &CareerEffect) -> bool {
        match self {
            Self::ArmyUpkeep => effect.army_upkeep,
            Self::Text(word) => effect.search.contains(word),
            Self::Direction(direction) => direction.matches(effect.value),
            Self::Amount {
                value,
                signed,
                percent,
            } => {
                (!percent || effect.percent)
                    && effect.value.is_some_and(|v| {
                        if *signed {
                            v == *value
                        } else {
                            v.abs() == *value
                        }
                    })
            }
        }
    }
}

pub(crate) struct CareerMatch<'a> {
    pub career: &'a Career,
    pub effects: Vec<&'a CareerEffect>,
}

impl CareerFilters {
    pub fn results<'a>(
        &self,
        careers: &'a [Career],
        query: &str,
        topic: Option<&str>,
    ) -> Vec<CareerMatch<'a>> {
        let terms = query_terms(query);
        let phrase = words(query);
        let mut results = Vec::new();
        for career in careers {
            let name = words(&format!("{} {}", career.title, career.key));
            let named = name.contains(&phrase);
            let effect_terms: Vec<_> = terms
                .iter()
                .filter(|t| !named && !matches!(t, Term::Text(w) if name.contains(w)))
                .collect();
            let mut effects: Vec<_> = career
                .effects
                .iter()
                .filter(|e| {
                    topic.is_none_or(|topic| e.matches_topic(topic))
                        && self.scope.matches(&e.scope)
                        && self.direction.matches(e.value)
                        && effect_terms.iter().all(|t| t.matches(e))
                })
                .collect();
            if effects.is_empty()
                && (topic.is_some()
                    || self.scope != Scope::Any
                    || self.direction != Direction::Any
                    || !effect_terms.is_empty())
            {
                continue;
            }
            if self.sort != Sort::Name {
                effects.sort_by(|a, b| self.sort.compare(a.value, b.value));
            }
            results.push(CareerMatch { career, effects });
        }
        // The campaign catalog is already in title/key order. Stable sorts preserve that order for ties.
        if self.sort != Sort::Name {
            results.sort_by(|a, b| {
                self.sort.compare(
                    a.effects.first().and_then(|e| e.value),
                    b.effects.first().and_then(|e| e.value),
                )
            });
        }
        results
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn career(title: &str, effects: Vec<CareerEffect>) -> Career {
        Career {
            key: title.into(),
            title: title.into(),
            description: String::new(),
            effects,
            lines: Vec::new(),
        }
    }

    fn modifier(topic: &str, value: f32, scope: &str) -> CareerEffect {
        let template = format!("%+n% {topic}");
        CareerEffect::new(
            topic,
            value,
            scope,
            &template,
            format!("{value:+}% {topic}"),
        )
    }

    #[test]
    fn scoped_search_and_sort_use_the_same_effect() {
        let faction = "character_minister_to_force_factionwide";
        let own = "character_to_character_own_retinue";
        let data = [
            career(
                "A",
                vec![
                    modifier("retinue upkeep", -30., own),
                    modifier("building upkeep", -8., faction),
                ],
            ),
            career(
                "B",
                vec![
                    modifier("income", 50., faction),
                    modifier("retinue upkeep", -2., faction),
                ],
            ),
            career(
                "C",
                vec![
                    modifier("upkeep for all units", -10., faction),
                    modifier("retinue upkeep", -90., own),
                ],
            ),
            career("D", vec![modifier("retinue upkeep", 10., faction)]),
            career("Empty", vec![]),
        ];
        let filters = CareerFilters {
            sort: Sort::Lowest,
            ..Default::default()
        };
        let hits = filters.results(&data, "reduced faction-wide army upkeep", None);
        assert_eq!(
            hits.iter()
                .map(|r| r.career.title.as_str())
                .collect::<Vec<_>>(),
            ["C", "B"]
        );
        assert_eq!(hits[0].effects[0].value, Some(-10.));
        let filters = CareerFilters {
            scope: Scope::Faction,
            direction: Direction::Decrease,
            sort: Sort::Highest,
        };
        let hits = filters.results(&data, "", Some(ARMY_UPKEEP));
        assert_eq!(
            hits.iter()
                .map(|r| r.career.title.as_str())
                .collect::<Vec<_>>(),
            ["B", "C"]
        );
        assert_eq!(filters.results(&data, "-10%", Some(ARMY_UPKEEP)).len(), 1);
        assert!(filters.results(&data, "+10%", Some(ARMY_UPKEEP)).is_empty());
        assert_eq!(
            CareerFilters::default().results(&data, "Empty", None).len(),
            1
        );
    }

    #[test]
    fn qualitative_effects_are_searchable_but_have_no_numeric_rank() {
        let scope = "character_to_character_own";
        let effect = CareerEffect::new(
            "mod_pathfinder",
            1.,
            scope,
            "Enables pathfinding",
            "Enables pathfinding".into(),
        );
        let data = [career("Scout", vec![effect])];
        assert_eq!(topics(&data), ["Enables pathfinding"]);
        assert_eq!(
            CareerFilters::default()
                .results(&data, "scout pathfind", None)
                .len(),
            1
        );
        assert!(
            CareerFilters::default()
                .results(&data, "+1", None)
                .is_empty()
        );
    }

    #[test]
    #[ignore = "requires installed Three Kingdoms, TROM and 190 Expanded"]
    fn search_installed_campaign_careers() -> anyhow::Result<()> {
        use crate::{expanded, game, trom};
        use anyhow::Context;
        let game =
            game::Game::open(&game::discover_game().context("Three Kingdoms installation")?)?;
        let workshop = game::workshop_packs();
        for (campaign, paths) in [
            ("Vanilla", vec![]),
            ("TROM", trom::packs(&workshop)?.to_vec()),
            ("190 Expanded", expanded::packs(&workshop)?.to_vec()),
        ] {
            let packs = paths
                .iter()
                .map(|p| game::open_pack(p))
                .collect::<anyhow::Result<Vec<_>>>()?;
            let careers = if campaign == "190 Expanded" {
                game.expanded_careers(&packs[0], &packs[1])?
            } else {
                game.careers(&packs.iter().collect::<Vec<_>>())?
            };
            let filters = CareerFilters::default();
            let hits = filters.results(&careers, "reduced faction-wide army upkeep", None);
            let zhou = hits
                .iter()
                .find(|r| r.career.key.ends_with("_historical_zhou_yu"))
                .context("Zhou Yu upkeep")?;
            assert_eq!(zhou.career.title, "Melodic Strategist");
            assert!(
                zhou.effects
                    .iter()
                    .any(|e| e.label == "-10% retinue upkeep · faction-wide as minister")
            );
            let by_filter = CareerFilters {
                direction: Direction::Decrease,
                scope: Scope::Faction,
                ..Default::default()
            }
            .results(&careers, "", Some(ARMY_UPKEEP));
            assert_eq!(
                hits.iter().map(|r| &r.career.key).collect::<Vec<_>>(),
                by_filter.iter().map(|r| &r.career.key).collect::<Vec<_>>(),
                "{campaign}"
            );
            let signed = filters.results(
                &careers,
                "reduces the entire faction’s army upkeep by 10%",
                None,
            );
            assert!(signed.iter().any(|r| r.career.key == zhou.career.key));
            let all_units = filters.results(
                &careers,
                "reduced faction-wide army upkeep for all units",
                Some(ALL_UNIT_UPKEEP),
            );
            assert!(all_units.iter().any(|r| r.career.key == zhou.career.key));
            assert!(all_units.len() < hits.len());
            if campaign == "Vanilla" {
                let fervour = filters.results(&careers, "he jin fervour", None);
                assert!(
                    fervour
                        .iter()
                        .flat_map(|r| &r.effects)
                        .any(|e| e.label.contains("fervour") && !e.label.contains("{{tr:"))
                );
            }
            for stat in ["Authority", "Expertise", "Resolve", "Instinct", "Cunning"] {
                let hits = CareerFilters {
                    sort: Sort::Highest,
                    ..Default::default()
                }
                .results(&careers, "", Some(stat));
                assert!(!hits.is_empty(), "{campaign} missing {stat}");
                assert!(
                    hits.windows(2)
                        .all(|pair| pair[0].effects[0].value >= pair[1].effects[0].value)
                );
            }
            eprintln!(
                "{campaign}: {} careers, {} faction-wide army upkeep reductions",
                careers.len(),
                hits.len()
            );
        }
        Ok(())
    }
}
