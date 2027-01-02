//! Fictional identities for the read-only gallery. No export or rendering settings.
use serde::Deserialize;
use std::sync::LazyLock;

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AgeGroup {
    Adult,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Look {
    pub id: String,
    pub ru: String,
    pub en: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Character {
    pub ru: String,
    pub en: String,
    /// Studio preset ID for the character's classic look.
    pub classic: String,
    #[serde(default)]
    pub outfits: Vec<Look>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ProjectLore {
    pub age_group: AgeGroup,
    pub body_models: Vec<Look>,
    pub characters: Vec<Character>,
    pub everyday_looks: Vec<Look>,
}

/// Bundled with the executable, independent of working directory and user files.
pub static PROJECT: LazyLock<ProjectLore> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../assets/characters/lore.json"))
        .expect("invalid embedded character lore")
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lore_groups_four_outfits_under_one_character_with_a_classic_preset() {
        assert_eq!(PROJECT.age_group, AgeGroup::Adult);
        let names: Vec<_> = PROJECT.characters.iter().map(|c| c.ru.as_str()).collect();
        assert_eq!(names, ["Ху Тао", "Камелия", "Астра", "Мира"]);
        let hu_tao = &PROJECT.characters[0];
        assert_eq!(hu_tao.classic, "peony");
        let outfits: Vec<_> = hu_tao
            .outfits
            .iter()
            .map(|o| (o.id.as_str(), o.ru.as_str()))
            .collect();
        assert_eq!(
            outfits,
            [
                ("peony", "Пион"),
                ("lotus", "Лотос"),
                ("iris", "Ирис"),
                ("maple", "Клён")
            ]
        );
        for c in &PROJECT.characters {
            assert!(!c.ru.is_empty() && !c.en.is_empty());
            assert!(c.outfits.is_empty() || c.outfits.iter().any(|o| o.id == c.classic));
        }
    }
}
