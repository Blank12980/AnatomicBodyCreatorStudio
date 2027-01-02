//! Ready characters and presets: one press puts a complete figure on stage.
use super::atelier::{buttons, heading, scheme_name};
use super::{styling, tr, CanvasFont, DiegeticSnapshot, PanelBuilder, UiAction};
use studio_anatomy::blender_asset::couture::closet::Outfit;
use studio_anatomy::blender_asset::couture::Scheme;
use studio_schema::AppScreen;

const LEFT: f32 = 24.0;
const WIDTH: f32 = 558.0;

pub(super) fn draw(p: &mut PanelBuilder<'_>, s: &DiegeticSnapshot) {
    let lang = s.language;
    if s.show_lore {
        lore(p, lang);
        return;
    }
    p.button(
        [LEFT, 24.0, 130.0, 44.0],
        tr(lang, "← Меню", "← Menu"),
        false,
        UiAction::Navigate(AppScreen::StartMenu),
    );
    let title = tr(lang, "Готовые персонажи", "Ready characters");
    p.text([174.0, 26.0], 30.0, CanvasFont::Bold, title, p.pal.text);

    heading(p, 88.0, tr(lang, "Рисованные герои", "Illustrated heroes"));
    let heroes = Scheme::ALL.map(|s| (scheme_name(lang, s), false, UiAction::Illustrate(s)));
    buttons(p, [LEFT, 110.0, WIDTH, 46.0], heroes.into_iter());

    heading(p, 172.0, tr(lang, "На каждый день", "Everyday looks"));
    for (row, y) in Outfit::ALL.chunks(3).zip([194.0, 242.0]) {
        let items = row
            .iter()
            .map(|&kind| (styling::outfit(lang, kind), false, UiAction::Meet(kind)));
        buttons(p, [LEFT, y, WIDTH, 42.0], items);
    }

    heading(p, 300.0, tr(lang, "Модели студии", "Studio models"));
    let models = [
        (tr(lang, "Мира", "Mira"), "female_mira"),
        (tr(lang, "Астра", "Astra"), "female_astra"),
        (tr(lang, "Камелия", "Camellia"), "female_camellia"),
    ];
    let items = models.map(|(name, id)| (name, false, UiAction::ApplyPreset(id)));
    buttons(p, [LEFT, 322.0, WIDTH, 46.0], items.into_iter());

    let title = tr(lang, "Пресеты каузальности", "Causal presets");
    heading(p, 384.0, title);
    let presets = [
        (
            tr(lang, "Песочные часы", "Hourglass"),
            tr(
                lang,
                "Женский силуэт, мягкая физика",
                "Curves and soft physics",
            ),
            "female_hourglass",
        ),
        (
            tr(lang, "Рост и культи", "Tall with stumps"),
            tr(
                lang,
                "L1: рост +16%, рука и нога",
                "L1: +16% height, arm and leg",
            ),
            "l1_tall_amp",
        ),
        (
            tr(lang, "Мягкие ткани", "Soft tissue"),
            tr(
                lang,
                "L2: живот и грудь, скелет тот же",
                "L2: belly and bust, same bones",
            ),
            "l2_belly_bust",
        ),
        (
            tr(lang, "Атлет", "Athlete"),
            tr(
                lang,
                "L2: мышцы и рельеф фасций",
                "L2: muscles and fascia relief",
            ),
            "l2_athlete",
        ),
        (
            tr(lang, "Подмигивание", "Wink"),
            tr(lang, "L3: улыбка и румянец", "L3: a grin and a blush"),
            "l3_expr_wink",
        ),
        (
            tr(lang, "Своя причёска", "Own hair"),
            tr(
                lang,
                "L3: цветные пряди и вещи",
                "L3: dyed streaks and clothes",
            ),
            "l3_look",
        ),
    ];
    for (i, (title, note, id)) in presets.into_iter().enumerate() {
        let x = LEFT + 279.0 * (i % 2) as f32;
        let y = 406.0 + 70.0 * (i / 2) as f32;
        let action = UiAction::ApplyPreset(id);
        p.menu_item([x, y, 273.0, 64.0], title, note, false, action);
    }
    let actions = [
        (
            tr(lang, "Загрузить .json", "Import .json"),
            false,
            UiAction::ImportModelConfig,
        ),
        (
            tr(lang, "Сброс в базу", "Reset to canon"),
            false,
            UiAction::ResetCharacter,
        ),
        (
            tr(lang, "Лор персонажей", "Character lore"),
            false,
            UiAction::ShowLore(true),
        ),
    ];
    buttons(p, [LEFT, 622.0, WIDTH, 44.0], actions.into_iter());
    let hashes = format!(
        "L1:{:08X}  L2:{:08X}  L3:{:08X}",
        s.hash_l1, s.hash_l2, s.hash_l3
    );
    p.text([28.0, 682.0], 13.5, CanvasFont::Mono, &hashes, p.pal.muted);
    if !s.status_line.is_empty() && s.status_line != "Готово · DX12" {
        let mut status: String = s.status_line.chars().take(30).collect();
        if s.status_line.chars().count() > 30 {
            status.push('…');
        }
        let color = if s.status_line.starts_with("Ошибка")
            || s.status_line.starts_with("Error")
            || s.status_line.starts_with("Import error")
        {
            p.pal.accent
        } else {
            p.pal.muted
        };
        p.text_r([576.0, 682.0], 12.5, CanvasFont::Regular, &status, color);
    }
}

fn lore(p: &mut PanelBuilder<'_>, lang: studio_schema::UiLanguage) {
    use studio_schema::lore::{AgeGroup, PROJECT};
    p.button(
        [LEFT, 24., 154., 44.],
        tr(lang, "← Пресеты", "← Presets"),
        false,
        UiAction::ShowLore(false),
    );
    p.text(
        [198., 26.],
        30.,
        CanvasFont::Bold,
        tr(lang, "Лор персонажей", "Character lore"),
        p.pal.text,
    );
    let age = match PROJECT.age_group {
        AgeGroup::Adult => tr(lang, "18 лет и старше", "18 or older"),
    };
    for (x, label) in [
        (36., tr(lang, "Модель", "Model")),
        (216., tr(lang, "Образ", "Look")),
        (410., tr(lang, "Возраст по лору", "Age in lore")),
    ] {
        p.text([x, 92.], 16., CanvasFont::Bold, label, p.pal.accent);
    }
    let mut i = 0;
    let mut row = |name: &str, look: &str, classic: bool| {
        let y = 118. + 34. * i as f32;
        if i % 2 == 0 {
            p.fill_rounded_rect(LEFT, y, WIDTH - 6., 34., 6., p.pal.btn_bg);
        }
        p.text([36., y + 6.], 17., CanvasFont::Bold, name, p.pal.text);
        p.text(
            [216., y + 6.],
            17.,
            CanvasFont::Regular,
            look,
            if classic { p.pal.accent } else { p.pal.muted },
        );
        p.text([410., y + 6.], 17., CanvasFont::Regular, age, p.pal.text);
        i += 1;
    };
    for body in &PROJECT.body_models {
        row(
            tr(lang, &body.ru, &body.en),
            tr(lang, "Базовая модель", "Base model"),
            false,
        );
    }
    for character in &PROJECT.characters {
        let name = tr(lang, &character.ru, &character.en);
        if character.outfits.is_empty() {
            row(name, tr(lang, "Основной", "Default"), false);
        }
        for (j, outfit) in character.outfits.iter().enumerate() {
            let label = tr(lang, &outfit.ru, &outfit.en);
            let classic = outfit.id == character.classic;
            let first = if j == 0 { name } else { "" };
            if classic {
                row(
                    first,
                    &format!("{label} · {}", tr(lang, "классика", "classic")),
                    true,
                );
            } else {
                row(first, label, false);
            }
        }
    }
    for look in &PROJECT.everyday_looks {
        row(
            tr(lang, "На каждый день", "Everyday"),
            tr(lang, &look.ru, &look.en),
            false,
        );
    }
    p.text(
        [LEFT, 649.],
        16.,
        CanvasFont::Regular,
        tr(
            lang,
            "Эти сведения хранятся только в таблице проекта.",
            "This information is kept only in the project catalog.",
        ),
        p.pal.muted,
    );
    p.text(
        [LEFT, 676.],
        16.,
        CanvasFont::Regular,
        tr(
            lang,
            "Возраст по лору не влияет на настройки и экспорт.",
            "Age in lore does not affect settings or exports.",
        ),
        p.pal.muted,
    );
}
