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
    p.button(
        [LEFT, 622.0, 552.0, 44.0],
        tr(lang, "Сброс в базу", "Reset to canon"),
        false,
        UiAction::ResetCharacter,
    );
    let hashes = format!(
        "L1:{:08X}  L2:{:08X}  L3:{:08X}",
        s.hash_l1, s.hash_l2, s.hash_l3
    );
    p.text([28.0, 682.0], 13.5, CanvasFont::Mono, &hashes, p.pal.muted);
}
