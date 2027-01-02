use super::{
    developer, tr, CanvasFont, CharacterGender, DiegeticSnapshot, PanelBuilder, RegionPreset,
    SliderId, UiAction, WorkspaceLayerTab,
};
use studio_anatomy::CausalDeformParams;

pub(super) fn region_buttons(p: &mut PanelBuilder<'_>, s: &DiegeticSnapshot) {
    let lang = s.language;
    let label = match (s.workspace_tab, s.workspace_sub_tab) {
        (WorkspaceLayerTab::L2Muscles, 2) => tr(lang, "Ягодицы Миры", "Mira glutes"),
        (WorkspaceLayerTab::L2Muscles, _) => tr(lang, "Грудь Миры", "Mira bust"),
        (_, 0) => tr(lang, "Овал Миры", "Mira contours"),
        (_, 1) => tr(lang, "Нос Миры", "Mira nose"),
        (_, 2) => tr(lang, "Глаза Миры", "Mira eyes"),
        (_, 3) => tr(lang, "Губы и уши Миры", "Mira lips & ears"),
        (_, 4) => tr(lang, "Кожа Миры", "Mira skin"),
        _ => tr(lang, "Брови и тона Миры", "Mira brows & tints"),
    };
    let reset = tr(lang, "Сброс раздела", "Reset section");
    let action = UiAction::SetRegion(RegionPreset::Canon);
    // Her figure is no measure for a man.
    if s.workspace_tab == WorkspaceLayerTab::L2Muscles && s.gender == CharacterGender::Male {
        return p.button([18.0, 722.0, 460.0, 40.0], reset, false, action);
    }
    p.button(
        [18.0, 722.0, 226.0, 40.0],
        label,
        false,
        UiAction::SetRegion(RegionPreset::Mira),
    );
    p.button([254.0, 722.0, 224.0, 40.0], reset, false, action);
}

/// Shown for looks whose chest is fixed.
fn locked_note(p: &mut PanelBuilder<'_>, s: &DiegeticSnapshot) {
    let lang = s.language;
    let title = tr(
        lang,
        "Форма груди у этого образа фиксирована",
        "This look has a fixed chest shape",
    );
    p.text([22.0, 130.0], 18.0, CanvasFont::Bold, title, p.pal.text);
    for (i, line) in [
        tr(
            lang,
            "Настройки и физика груди работают на взрослых моделях.",
            "Bust controls and motion work on adult models.",
        ),
        tr(
            lang,
            "Чтобы включить их, снимите с модели части юного образа:",
            "To enable them, remove the parts of the youthful look:",
        ),
        tr(
            lang,
            "лицо, цветок в зрачке, фигуру, причёску или костюм.",
            "face, blossom pupil, figure, hairstyle or costume.",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 170.0 + 26.0 * i as f32;
        p.text([22.0, y], 15.0, CanvasFont::Regular, line, p.pal.muted);
    }
}

pub(super) fn body(p: &mut PanelBuilder<'_>, s: &DiegeticSnapshot, glutes: bool) {
    let lang = s.language;
    if !glutes && s.bust_locked {
        locked_note(p, s);
        return;
    }
    let main = if glutes {
        tr(lang, "Сзади", "Back")
    } else {
        tr(lang, "Спереди", "Front")
    };
    for (i, name) in [main, "3/4", tr(lang, "Профиль", "Side")]
        .into_iter()
        .enumerate()
    {
        p.button(
            [18.0 + 156.0 * i as f32, 110.0, 148.0, 40.0],
            name,
            false,
            UiAction::FocusSculpt(i as u8),
        );
    }
    let female = s.gender == CharacterGender::Female;
    let mut rows = if glutes {
        // The youthful looks keep a slight seat. Their sliders end there.
        let [volume, width, finer] = if s.bust_locked {
            CausalDeformParams::SLIGHT_SEAT
        } else {
            [1.5, 1.0, 1.0]
        };
        vec![
            (
                tr(lang, "Объём ягодиц", "Glute volume"),
                s.glute_volume.min(volume),
                [-0.35, volume],
                SliderId::GluteVolume,
            ),
            (
                tr(lang, "Высота объёма", "Lift"),
                s.glute_lift.min(finer),
                [-0.5, finer],
                SliderId::GluteLift,
            ),
            (
                tr(lang, "Ширина ягодиц", "Glute width"),
                s.glute_width.min(width),
                [-0.4, width],
                SliderId::GluteWidth,
            ),
            (
                tr(lang, "Наполнение сверху", "Upper fullness"),
                s.glute_upper_fullness.min(finer),
                [-1.0, finer],
                SliderId::GluteUpperFullness,
            ),
            (
                tr(lang, "Глубина складки под ягодицей", "Gluteal fold depth"),
                s.glute_fold.min(finer),
                [-1.0, finer],
                SliderId::GluteFold,
            ),
            (
                tr(lang, "Округлость бёдер", "Hip roundness"),
                s.hip_roundness.min(finer),
                [-0.5, finer],
                SliderId::HipRoundness,
            ),
            (
                tr(lang, "Ягодичные мышцы", "Gluteal muscle"),
                s.glute_muscle,
                [-0.4, 1.0],
                SliderId::GluteMuscle,
            ),
        ]
    } else {
        let own = |her, his| if female { her } else { his };
        vec![
            (
                own(
                    tr(lang, "Размер груди", "Bust size"),
                    tr(lang, "Объём груди", "Chest volume"),
                ),
                s.bust_size,
                [-0.9, 1.5],
                SliderId::BustSize,
            ),
            (
                tr(lang, "Ширина основания", "Base width"),
                s.bust_base_width,
                [-1.0, 1.0],
                SliderId::BustBaseWidth,
            ),
            (
                tr(lang, "Наполнение сверху", "Upper fullness"),
                s.bust_fullness,
                [-0.5, 1.0],
                SliderId::BustFullness,
            ),
            (
                tr(lang, "Наполнение снизу", "Lower fullness"),
                s.bust_lower_fullness,
                [-1.0, 1.0],
                SliderId::BustLowerFullness,
            ),
            (
                tr(lang, "Естественное опущение", "Natural drape"),
                s.bust_ptosis,
                [-0.4, 1.0],
                SliderId::BustPtosis,
            ),
            (
                own(
                    tr(lang, "Расстояние между грудями", "Separation"),
                    tr(lang, "Расстояние между мышцами", "Separation"),
                ),
                s.bust_separation,
                [-0.6, 0.6],
                SliderId::BustSeparation,
            ),
            (
                own(
                    tr(lang, "Высота груди", "Bust height"),
                    tr(lang, "Высота груди", "Chest height"),
                ),
                s.bust_height,
                [-0.5, 0.5],
                SliderId::BustHeight,
            ),
            (
                tr(lang, "Переход к подмышке", "Fullness towards the armpit"),
                s.bust_tail,
                [0.0, 1.0],
                SliderId::BustTail,
            ),
            (
                tr(
                    lang,
                    "Разница сторон: правая / левая",
                    "Side difference: right / left",
                ),
                s.bust_asymmetry,
                [-1.0, 1.0],
                SliderId::BustAsymmetry,
            ),
            (
                tr(lang, "Плотность ткани", "Tissue firmness"),
                s.bust_firmness,
                [-1.0, 1.0],
                SliderId::BustFirmness,
            ),
        ]
    };
    // A male chest has no ridge towards the armpit.
    rows.retain(|&(.., id)| female || id != SliderId::BustTail);
    for (i, (label, v, range, id)) in rows.into_iter().enumerate() {
        let text = format!("{v:+.2}");
        if glutes {
            let at = [22.0, 172.0 + i as f32 * 60.0, 452.0];
            p.slider(at, label, v, range, text, id);
        } else {
            let at = [22.0, 166.0 + i as f32 * 43.0, 452.0];
            p.slider_compact(at, label, v, range, text, id);
        }
    }
    if glutes && s.bust_locked {
        let note = tr(
            lang,
            "У этого образа форма бёдер и ягодиц сдержанная.",
            "This look keeps slight hips and a slight seat.",
        );
        p.text([22.0, 612.0], 14.5, CanvasFont::Regular, note, p.pal.muted);
    } else if glutes || female {
        p.text(
            [22.0, 606.0],
            15.0,
            CanvasFont::Bold,
            tr(lang, "Варианты формы", "Shape presets"),
            p.pal.accent,
        );
        if glutes {
            for (i, (label, preset)) in [
                (tr(lang, "Мягкая", "Soft"), RegionPreset::SoftGlutes),
                (
                    tr(lang, "Спортивная", "Athletic"),
                    RegionPreset::AthleticGlutes,
                ),
            ]
            .into_iter()
            .enumerate()
            {
                p.button(
                    [18.0 + 236.0 * i as f32, 636.0, 224.0, 40.0],
                    label,
                    false,
                    UiAction::SetRegion(preset),
                );
            }
        } else {
            developer::bust_controls(p, s, 636.0);
        }
    }
    region_buttons(p, s);
}

pub(super) fn portrait(p: &mut PanelBuilder<'_>, s: &DiegeticSnapshot) {
    let lang = s.language;
    let settings = s.portrait;
    p.button(
        [18., 162., 226., 40.],
        tr(lang, "Лицо Астры", "Astra face"),
        false,
        UiAction::AstraFace,
    );
    p.button(
        [254., 162., 224., 40.],
        tr(lang, "Сброс стиля", "Reset style"),
        false,
        UiAction::SetRegion(RegionPreset::Canon),
    );
    let items = [
        (
            tr(lang, "Короче нижняя часть лица", "Shorter lower face"),
            settings.compact,
            SliderId::PortraitCompact,
        ),
        (
            tr(lang, "Глубина профиля", "Profile depth"),
            settings.profile,
            SliderId::PortraitProfile,
        ),
        (
            tr(lang, "Дуга от скул к подбородку", "Cheek to chin curve"),
            settings.oval,
            SliderId::PortraitOval,
        ),
        (
            tr(lang, "Сужение челюсти", "Jaw taper"),
            settings.taper,
            SliderId::PortraitTaper,
        ),
        (
            tr(lang, "Округлость глаз", "Eye roundness"),
            settings.round_eyes,
            SliderId::PortraitRoundEyes,
        ),
        (
            tr(lang, "Сглаживание носа и губ", "Nose and lip softness"),
            settings.relief,
            SliderId::PortraitRelief,
        ),
        if s.design.is_drawn() {
            // The drawn pupil is a choice of its own, here is its size.
            let label = tr(lang, "Размер рисунка в зрачке", "Pupil motif size");
            (label, s.face.pupil_size, SliderId::PupilSize)
        } else {
            let label = tr(lang, "Цветок в зрачке", "Pupil blossom");
            (label, settings.petals, SliderId::PortraitPetals)
        },
        (
            tr(lang, "Живой взгляд и мягкие ткани", "Gaze and cheek motion"),
            settings.motion,
            SliderId::PortraitMotion,
        ),
    ];
    for (i, (label, value, id)) in items.into_iter().enumerate() {
        let [low, high] = match id {
            SliderId::PupilSize => [-0.5, 0.7],
            _ => [0., 1.],
        };
        let share = 100. * (value - low) / (high - low);
        p.slider_compact(
            [22., 212. + 40. * i as f32, 456.],
            label,
            value,
            [low, high],
            format!("{share:.0}%"),
            id,
        );
    }
    let inputs = [
        (
            tr(lang, "Взгляд по горизонтали", "Look sideways"),
            s.eye_yaw_deg,
            22.,
            SliderId::EyeYaw,
        ),
        (
            tr(lang, "Взгляд по вертикали", "Look up or down"),
            s.eye_pitch_deg,
            15.,
            SliderId::EyePitch,
        ),
        (
            tr(lang, "Моргание", "Blink"),
            s.blink_weight,
            1.,
            SliderId::BlinkWeight,
        ),
        (
            tr(lang, "Открытие рта", "Jaw opening"),
            s.jaw_open,
            1.,
            SliderId::JawOpen,
        ),
    ];
    for (i, (label, value, limit, id)) in inputs.into_iter().enumerate() {
        let (min, text) = if limit == 1. {
            (0., format!("{:.0}%", 100. * value))
        } else {
            (-limit, format!("{value:+.0}°"))
        };
        p.slider_compact(
            [22., 538. + 41. * i as f32, 456.],
            label,
            value,
            [min, limit],
            text,
            id,
        );
    }
    p.button(
        [18., 704., 460., 40.],
        tr(lang, "Физика лица и тела", "Face and body physics"),
        s.soft_physics_enabled,
        UiAction::ToggleSoftPhysics,
    );
}
