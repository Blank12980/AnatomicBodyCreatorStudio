//! L3 assembly tools. All pages edit the live character, including the
//! same L1 parameters as the skeleton panel and the L3 face inspector.
use super::fitting::{self, ATLAS_PAGE, LINEA_PAGE};
use super::styling::{self, HairMeasure, CLOSET_PAGE, HAIR_PAGE};
use super::{tr, CanvasFont, CharacterGender, DiegeticSnapshot, PanelBuilder, SliderId, UiAction};
use studio_anatomy::blender_asset::atelier::{Digit, Garment, Inlay, Motif};
use studio_anatomy::blender_asset::couture::{Pattern, Scheme, Teeth};
use studio_anatomy::CausalDeformParams;
use studio_math::color;
use studio_schema::{CameraPresetId, UiLanguage};

/// Buttons of one width side by side.
pub(super) fn buttons<'l>(
    p: &mut PanelBuilder<'_>,
    [x, y, width, height]: [f32; 4],
    items: impl ExactSizeIterator<Item = (&'l str, bool, UiAction)>,
) {
    let step = width / items.len() as f32;
    for (i, (label, active, action)) in items.enumerate() {
        let place = [x + i as f32 * step, y, step - 6., height];
        p.button(place, label, active, action);
    }
}
fn row<const N: usize>(p: &mut PanelBuilder<'_>, y: f32, items: [(&str, bool, UiAction); N]) {
    buttons(p, [18., y, 464., 37.], items.into_iter());
}
pub(super) fn heading(p: &mut PanelBuilder<'_>, y: f32, label: &str) {
    p.text([22., y], 15., CanvasFont::Bold, label, p.pal.accent);
}
fn sliders(
    p: &mut PanelBuilder<'_>,
    [top, stride]: [f32; 2],
    values: &[(&str, f32, [f32; 2], SliderId)],
) {
    for (i, &(label, value, limits, id)) in values.iter().enumerate() {
        let display = if id == SliderId::EyeHue {
            format!("{value:.0}°")
        } else {
            format!("{:.0}%", 100. * value)
        };
        p.slider_compact(
            [22., top + i as f32 * stride, 450.],
            label,
            value,
            limits,
            display,
            id,
        );
    }
}
pub(super) fn navigation(p: &mut PanelBuilder<'_>, s: &DiegeticSnapshot, sub: u8) {
    let lang = s.language;
    // What a character is made of comes first, ready costumes and details after.
    let pages = [
        [
            (1, tr(lang, "Облик", "Look")),
            (HAIR_PAGE, tr(lang, "Причёска", "Hair")),
            (CLOSET_PAGE, tr(lang, "Гардероб", "Closet")),
            (LINEA_PAGE, "LINEA"),
            (0, tr(lang, "Мимика", "Emote")),
        ],
        [
            (5, tr(lang, "Рисунок", "Drawn")),
            (3, tr(lang, "Костюм", "Costume")),
            (4, tr(lang, "Кисти", "Hands")),
            (2, tr(lang, "Стиль", "Style")),
            (ATLAS_PAGE, "ATLAS"),
        ],
    ];
    for (line, y) in pages.into_iter().zip([57., 86.]) {
        let items = line.map(|(i, name)| (name, i == sub, UiAction::SelectSubTab(i)));
        buttons(p, [18., y, 464., 26.], items.into_iter());
    }
}
pub(super) fn draw(p: &mut PanelBuilder<'_>, s: &DiegeticSnapshot, sub: u8) {
    let lang = s.language;
    match sub {
        2 => style(p, s),
        3 => clothing(p, s),
        4 => hands(p, s),
        HAIR_PAGE => styling::hair(p, s),
        CLOSET_PAGE => styling::closet(p, s),
        LINEA_PAGE => fitting::wardrobe(p, s),
        ATLAS_PAGE => fitting::atlas(p, s),
        _ => illustrated(p, s),
    }
    if matches!(sub, HAIR_PAGE | CLOSET_PAGE | LINEA_PAGE | ATLAS_PAGE) {
        styling::cameras(p, lang);
        return;
    }
    row(
        p,
        732.,
        [
            (
                tr(lang, "В полный рост", "Full body"),
                false,
                UiAction::SelectCameraPreset(CameraPresetId::Front),
            ),
            if sub < 5 {
                (
                    tr(lang, "GLB с разметкой", "Labelled GLB"),
                    false,
                    UiAction::ExportAssembly,
                )
            } else {
                (
                    tr(lang, "GLB со скелетом", "Rigged GLB"),
                    false,
                    UiAction::ExportGlb,
                )
            },
        ],
    );
}

pub(super) fn scheme_name(lang: UiLanguage, scheme: Scheme) -> &'static str {
    match scheme {
        Scheme::Peony => tr(lang, "Пион", "Peony"),
        Scheme::Lotus => tr(lang, "Лотос", "Lotus"),
        Scheme::Iris => tr(lang, "Ирис", "Iris"),
        Scheme::Maple => tr(lang, "Клён", "Maple"),
    }
}

/// Named colour schemes of the painted cloth or hair.
pub(super) fn palettes(p: &mut PanelBuilder<'_>, s: &DiegeticSnapshot, y: f32, hair: bool) {
    for (i, scheme) in Scheme::ALL.into_iter().enumerate() {
        let x = 24. + i as f32 * 113.;
        let paint = scheme.swatches()[usize::from(hair)];
        let chosen = if !hair {
            s.design.cloth == scheme
        } else if s.hair_style == CausalDeformParams::SCULPTED_HAIR {
            s.design.hair == scheme
        } else {
            // Only the sculpted locks have the palette itself.
            s.hair_color == color::to_linear(paint)
        };
        let [r, g, b] = paint.map(|c| (c * 255.).round() as u8);
        let action = UiAction::SetScheme { hair, scheme };
        p.swatch(x, y, 42., [r, g, b, 255], chosen, action);
        let ink = if chosen { p.pal.text } else { p.pal.muted };
        let name = scheme_name(s.language, scheme);
        p.text([x + 50., y + 12.], 14., CanvasFont::Regular, name, ink);
    }
}

/// Colour of what is worn, or the place where it is chosen.
pub(super) fn fabric(p: &mut PanelBuilder<'_>, s: &DiegeticSnapshot, y: f32) {
    let lang = s.language;
    if s.wardrobe.is_painted(s.outfit_style) {
        return palettes(p, s, y, false);
    }
    let note = match s.outfit_style {
        _ if s.wardrobe.is_worn(s.outfit_style) => None,
        0 => Some(tr(lang, "Одежда не надета.", "No clothes are worn.")),
        CausalDeformParams::BLACK_UNDERWEAR => Some(tr(
            lang,
            "Чёрный комплект · бюстгальтер и слипы",
            "Black set · bra and briefs",
        )),
        CausalDeformParams::CLOSET => Some(tr(
            lang,
            "Вещи и их цвета выбираются в гардеробе.",
            "Clothes and their colours are chosen in the closet.",
        )),
        _ => None,
    };
    if let Some(note) = note {
        p.text([22., y + 13.], 14.5, CanvasFont::Regular, note, p.pal.muted);
        return;
    }
    for (i, c) in super::OUTFIT_SWATCHES.iter().enumerate() {
        let x = 22. + i as f32 * 84.;
        let action = UiAction::SetOutfitColorPreset(i as u8);
        p.swatch(x, y, 42., *c, s.outfit_preset == i as u8, action);
    }
}

fn motifs(p: &mut PanelBuilder<'_>, s: &DiegeticSnapshot, y: f32) {
    let lang = s.language;
    let name = |motif| match motif {
        Motif::Blossom => tr(lang, "Цветок", "Blossom"),
        Motif::Star => tr(lang, "Звезда", "Star"),
        Motif::Diamond => tr(lang, "Ромб", "Diamond"),
        Motif::Crescent => tr(lang, "Месяц", "Crescent"),
        Motif::Round => tr(lang, "Круглый", "Round"),
        Motif::Slit => tr(lang, "Кошачий", "Slit"),
    };
    let shown = s.design.is_drawn() || s.portrait.petals > 0.;
    let items = Motif::ALL.map(|m| (name(m), s.motif == m && shown, UiAction::SetMotif(m)));
    row(p, y, items);
}

/// Upper teeth of the drawn mouth.
fn teeth(p: &mut PanelBuilder<'_>, s: &DiegeticSnapshot, y: f32) {
    let lang = s.language;
    let name = |teeth| match teeth {
        Teeth::Even => tr(lang, "Ровные зубы", "Even teeth"),
        Teeth::Fangs => tr(lang, "Клыки", "Fangs"),
        Teeth::Sharp => tr(lang, "Острые зубы", "Sharp teeth"),
    };
    let shown = s.design.is_drawn();
    let items = Teeth::ALL.map(|t| {
        let chosen = shown && s.design.teeth == t;
        (name(t), chosen, UiAction::SetTeeth(t))
    });
    row(p, y, items);
}

fn patterns(p: &mut PanelBuilder<'_>, s: &DiegeticSnapshot, y: f32) {
    let lang = s.language;
    let labels = [
        tr(lang, "Завиток", "Scroll"),
        tr(lang, "Лотос", "Lotus"),
        tr(lang, "Облака", "Clouds"),
    ];
    row(
        p,
        y,
        std::array::from_fn::<_, 3, _>(|i| {
            let key = Pattern::ALL[i];
            (
                labels[i],
                s.design.pattern == key,
                UiAction::SetPattern(key),
            )
        }),
    );
}

/// Drawn face, sculpted locks and the embroidered costume.
fn illustrated(p: &mut PanelBuilder<'_>, s: &DiegeticSnapshot) {
    let lang = s.language;
    let locks = CausalDeformParams::SCULPTED_HAIR;
    let costume = CausalDeformParams::COUTURE;
    let whole = s.design.drawn && s.hair_style == locks && s.outfit_style == costume;
    let title = tr(
        lang,
        "Готовый образ  /  Лицо, волосы и костюм",
        "Complete look  /  Face, hair and costume",
    );
    heading(p, 122., title);
    row(
        p,
        143.,
        Scheme::ALL.map(|scheme| {
            let same = s.design.cloth == scheme && s.design.hair == scheme;
            (
                scheme_name(lang, scheme),
                whole && same,
                UiAction::Illustrate(scheme),
            )
        }),
    );
    heading(p, 190., tr(lang, "Части образа", "Parts of the look"));
    let face = (
        tr(lang, "Рисованное лицо", "Drawn face"),
        s.design.is_drawn(),
        UiAction::ToggleDrawnFace,
    );
    let hair = (
        tr(lang, "Крупные пряди", "Sculpted locks"),
        s.hair_style == locks,
        UiAction::SetHairStyle(locks),
    );
    let female = s.gender == CharacterGender::Female;
    if female {
        let cut = (
            tr(lang, "Костюм", "Costume"),
            s.outfit_style == costume,
            UiAction::SetOutfitStyle(costume),
        );
        row(p, 211., [face, hair, cut]);
        heading(p, 258., tr(lang, "Палитра костюма", "Costume palette"));
        if s.wardrobe.is_painted(s.outfit_style) {
            palettes(p, s, 281., false);
        } else {
            let note = tr(
                lang,
                "Появится вместе с костюмом: кнопка «Костюм» выше.",
                "Comes with the costume: press «Costume» above.",
            );
            p.text([22., 294.], 13., CanvasFont::Regular, note, p.pal.muted);
        }
    } else {
        // The costume is cut for the female model. A ready look switches to it.
        row(p, 211., [face, hair]);
        let note = tr(
            lang,
            "Готовый образ переключит студию на женскую модель.",
            "A complete look switches the studio to the female model.",
        );
        p.text([22., 268.], 13., CanvasFont::Regular, note, p.pal.muted);
    }
    heading(p, 333., tr(lang, "Палитра волос", "Hair palette"));
    palettes(p, s, 356., true);
    let mut y = 408.;
    if female && s.wardrobe.is_painted(s.outfit_style) {
        heading(p, y, tr(lang, "Узор вышивки", "Embroidery"));
        patterns(p, s, y + 21.);
        y += 68.;
    }
    heading(p, y, tr(lang, "Рисунок зрачка", "Pupil motif"));
    motifs(p, s, y + 21.);
    heading(p, y + 68., tr(lang, "Рот", "Mouth"));
    teeth(p, s, y + 89.);
    let (tips, tips_id) = if s.hair_style == locks {
        (s.design.tips, SliderId::HairTips)
    } else {
        (s.hair.fade, SliderId::Hair(HairMeasure::Fade))
    };
    sliders(
        p,
        [y + 134., 39.],
        &[
            (
                tr(lang, "Цвет кончиков волос", "Hair tip colour"),
                tips,
                [0., 1.],
                tips_id,
            ),
            (
                tr(lang, "Оттенок радужки", "Iris hue"),
                s.eye_hue_deg,
                [0., 360.],
                SliderId::EyeHue,
            ),
            (
                tr(lang, "Размер глаз", "Eye size"),
                s.face.iris_size,
                [-0.5, 0.6],
                SliderId::IrisSize,
            ),
        ],
    );
}
fn style(p: &mut PanelBuilder<'_>, s: &DiegeticSnapshot) {
    let lang = s.language;
    heading(
        p,
        122.,
        tr(
            lang,
            "Камелия  /  Применить образ или его часть",
            "Camellia  /  Apply the look or a part",
        ),
    );
    row(
        p,
        143.,
        [
            (
                tr(lang, "Весь образ", "Full look"),
                false,
                UiAction::ApplyPreset("female_camellia"),
            ),
            (tr(lang, "Лицо", "Face"), false, UiAction::CamelliaFace),
            (tr(lang, "Тело", "Body"), false, UiAction::CamelliaBody),
            (
                tr(lang, "Портрет", "Portrait"),
                false,
                UiAction::FocusFaceCamera(0),
            ),
        ],
    );
    heading(p, 191., tr(lang, "Рисунок зрачка", "Pupil motif"));
    motifs(p, s, 212.);
    sliders(
        p,
        [262., 38.],
        &[
            if s.design.is_drawn() {
                (
                    tr(lang, "Насыщенность радужки", "Iris saturation"),
                    s.face_detail.eye_saturation,
                    [0., 1.6],
                    SliderId::EyeSaturation,
                )
            } else {
                // The drawn iris always shows its motif.
                (
                    tr(lang, "Яркость рисунка", "Motif strength"),
                    s.portrait.petals,
                    [0., 1.],
                    SliderId::PortraitPetals,
                )
            },
            (
                tr(lang, "Оттенок радужки", "Iris hue"),
                s.eye_hue_deg,
                [0., 360.],
                SliderId::EyeHue,
            ),
            (
                tr(lang, "Размер радужки", "Iris size"),
                s.face.iris_size,
                [-0.5, 0.6],
                SliderId::IrisSize,
            ),
            (
                tr(lang, "Размер зрачка", "Pupil size"),
                s.face.pupil_size,
                [-0.5, 0.7],
                SliderId::PupilSize,
            ),
            (
                tr(lang, "Округлость глаз", "Eye roundness"),
                s.portrait.round_eyes,
                [0., 1.],
                SliderId::PortraitRoundEyes,
            ),
            (
                tr(lang, "Укорочение лица", "Shorten lower face"),
                s.portrait.compact,
                [0., 1.],
                SliderId::PortraitCompact,
            ),
            (
                tr(lang, "Размер головы", "Head size"),
                s.head_size,
                [-0.5, 1.],
                SliderId::HeadSize,
            ),
            (
                tr(lang, "Ширина плеч", "Shoulder width"),
                s.shoulder_width,
                [-0.5, 0.5],
                SliderId::ShoulderWidth,
            ),
            (
                tr(lang, "Длина торса", "Torso length"),
                s.torso_length,
                [-0.5, 0.5],
                SliderId::TorsoLength,
            ),
            (
                tr(lang, "Длина ног", "Leg length"),
                s.leg_length,
                [-0.5, 0.5],
                SliderId::LegLength,
            ),
            (
                tr(lang, "Сведение ног", "Narrow stance"),
                s.stance_in,
                [0., 1.],
                SliderId::StanceIn,
            ),
            (
                tr(lang, "Тонкость конечностей", "Slender limbs"),
                s.limb_taper,
                [0., 1.],
                SliderId::LimbTaper,
            ),
        ],
    );
}
fn material(p: &mut PanelBuilder<'_>, s: &DiegeticSnapshot, y: f32, hand: bool) {
    let lang = s.language;
    let w = s.wardrobe;
    let h = w.hands[s.right_hand as usize];
    let (silver, inlay) = if hand {
        (h.silver, h.inlay)
    } else {
        (w.silver, w.trim)
    };
    row(
        p,
        y,
        [
            (
                tr(lang, "Золото", "Gold"),
                !silver,
                UiAction::SetMetal {
                    hand,
                    silver: false,
                },
            ),
            (
                tr(lang, "Серебро", "Silver"),
                silver,
                UiAction::SetMetal { hand, silver: true },
            ),
        ],
    );
    let gems = [
        tr(lang, "Нефрит", "Jade"),
        tr(lang, "Гранат", "Garnet"),
        tr(lang, "Лунный", "Moonstone"),
        tr(lang, "Оникс", "Onyx"),
    ];
    row(
        p,
        y + 45.,
        std::array::from_fn::<_, 4, _>(|i| {
            (
                gems[i],
                inlay == Inlay::ALL[i],
                UiAction::SetInlay {
                    hand,
                    gem: Inlay::ALL[i],
                },
            )
        }),
    );
}
fn clothing(p: &mut PanelBuilder<'_>, s: &DiegeticSnapshot) {
    use Garment::*;
    let lang = s.language;
    let w = s.wardrobe;
    let female = s.gender == CharacterGender::Female;
    let painted = w.is_painted(s.outfit_style);
    heading(p, 122., tr(lang, "Базовый комплект", "Base outfit"));
    let base = |text, i| (text, s.outfit_style == i, UiAction::SetOutfitStyle(i));
    if female {
        row(
            p,
            144.,
            [
                base(tr(lang, "Бельё", "Base"), 3),
                base(tr(lang, "Спорт", "Sport"), 1),
                base(tr(lang, "Трико", "Unitard"), 2),
                base(tr(lang, "Астра", "Astra"), 4),
                base(tr(lang, "Кутюр", "Couture"), CausalDeformParams::COUTURE),
            ],
        );
        // The painted cut has embroidery in the place of the flowers.
        let flowers = tr(lang, "Цветочная отделка", "Floral trim");
        let place = [18., 186., 226., 37.];
        if w.painted {
            p.button_off(place, flowers);
        } else {
            p.button(place, flowers, w.ceremonial, UiAction::ToggleCeremonial);
        }
        p.button(
            [250., 186., 226., 37.],
            tr(lang, "Расписной крой", "Painted cut"),
            w.painted,
            UiAction::TogglePaintedCut,
        );
        let wears = |g| w.wearing(s.outfit_style, g);
        let part = |text, g| (text, wears(g), UiAction::ToggleGarment(g));
        row(
            p,
            228.,
            [
                part(tr(lang, "Жакет", "Jacket"), Jacket),
                part(tr(lang, "Юбка", "Skirt"), Skirt),
                part(tr(lang, "Шляпа", "Hat"), Hat),
            ],
        );
        row(
            p,
            270.,
            [
                part(tr(lang, "Левый рукав", "Left sleeve"), SleeveLeft),
                part(tr(lang, "Правый рукав", "Right sleeve"), SleeveRight),
            ],
        );
        row(
            p,
            312.,
            [
                part(tr(lang, "Левый ботинок", "Left boot"), BootLeft),
                part(tr(lang, "Правый ботинок", "Right boot"), BootRight),
            ],
        );
        let sleeves = wears(SleeveLeft) || wears(SleeveRight);
        for (i, (label, value, id, missing)) in [
            (
                tr(lang, "Подъём подола", "Hem lift"),
                w.hem,
                SliderId::Hem,
                (!wears(Skirt)).then(|| tr(lang, "юбка не надета", "no skirt is worn")),
            ),
            (
                tr(lang, "Удлинение фалд", "Coat tail length"),
                w.tails,
                SliderId::Tails,
                (!wears(Jacket)).then(|| tr(lang, "жакет не надет", "no jacket is worn")),
            ),
            (
                tr(lang, "Расклешение рукавов", "Sleeve flare"),
                w.flare,
                SliderId::Flare,
                (!sleeves).then(|| tr(lang, "рукава не надеты", "no sleeves are worn")),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 367. + 47. * i as f32;
            match missing {
                Some(why) => p.slider_off([22., y, 450.], label, why),
                None => sliders(p, [y, 0.], &[(label, value, [-1., 1.], id)]),
            }
        }
        if painted {
            heading(p, 525., tr(lang, "Узор вышивки", "Embroidery"));
            patterns(p, s, 551.);
        } else if w.is_worn(s.outfit_style) {
            heading(p, 525., tr(lang, "Фурнитура и камни", "Trim and stones"));
            material(p, s, 551., false);
        } else {
            heading(p, 525., tr(lang, "Отделка костюма", "Costume trim"));
            let note = tr(
                lang,
                "Наденьте любую часть костюма, чтобы выбрать её отделку.",
                "Put on any part of the costume to choose its trim.",
            );
            p.text([22., 556.], 14., CanvasFont::Regular, note, p.pal.muted);
        }
    } else {
        row(
            p,
            144.,
            [
                base(tr(lang, "Спорт", "Sport"), 1),
                base(tr(lang, "Трико", "Unitard"), 2),
            ],
        );
        row(
            p,
            201.,
            [(
                tr(lang, "Украшения рук", "Hand jewellery"),
                false,
                UiAction::SelectSubTab(4),
            )],
        );
    }
    let title = if painted {
        tr(lang, "Палитра костюма", "Costume palette")
    } else {
        tr(lang, "Цвет ткани", "Fabric dye")
    };
    heading(p, 649., title);
    fabric(p, s, 681.);
}
fn hands(p: &mut PanelBuilder<'_>, s: &DiegeticSnapshot) {
    let lang = s.language;
    let right = s.right_hand;
    let h = s.wardrobe.hands[right as usize];
    row(
        p,
        124.,
        [
            (tr(lang, "Левая", "Left"), !right, UiAction::EditHand(false)),
            (tr(lang, "Правая", "Right"), right, UiAction::EditHand(true)),
            (
                tr(lang, "Приблизить", "Close-up"),
                false,
                UiAction::FocusHand,
            ),
        ],
    );
    heading(p, 172., tr(lang, "Кольца на пальцах", "Finger rings"));
    let names = [
        tr(lang, "Большой", "Thumb"),
        tr(lang, "Указательный", "Index"),
        tr(lang, "Средний", "Middle"),
        tr(lang, "Безымянный", "Ring finger"),
        tr(lang, "Мизинец", "Little"),
    ];
    let ring = |i: usize| (names[i], h.rings[i], UiAction::ToggleRing(Digit::ALL[i]));
    row(p, 195., [ring(0), ring(1), ring(2)]);
    row(
        p,
        241.,
        [
            ring(3),
            ring(4),
            (
                tr(lang, "Браслет", "Bracelet"),
                h.bracelet,
                UiAction::ToggleBracelet,
            ),
        ],
    );
    row(
        p,
        287.,
        [
            (
                if h.second {
                    tr(lang, "Фаланга 2", "Phalanx 2")
                } else {
                    tr(lang, "Фаланга 1", "Phalanx 1")
                },
                h.second,
                UiAction::TogglePhalanx,
            ),
            (
                tr(lang, "Лак для ногтей", "Nail polish"),
                h.polish,
                UiAction::TogglePolish,
            ),
        ],
    );

    material(p, s, 333., true);
    let ringed = h.rings.contains(&true);
    let bare = (!ringed).then(|| tr(lang, "нет колец", "no rings"));
    // A bracelet has a band and a stone as well.
    let plain = bare.filter(|_| !h.bracelet);
    for (i, (label, value, id, missing)) in [
        (
            tr(lang, "Ширина оправы", "Band width"),
            h.band,
            SliderId::BandWidth,
            plain,
        ),
        (
            tr(lang, "Положение на пальце", "Position on finger"),
            h.position,
            SliderId::BandPosition,
            bare,
        ),
        (
            tr(lang, "Размер камня", "Stone size"),
            h.gem,
            SliderId::GemSize,
            plain,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 428. + 47. * i as f32;
        match missing {
            Some(why) => p.slider_off([22., y, 450.], label, why),
            None => sliders(p, [y, 0.], &[(label, value, [0., 1.], id)]),
        }
    }
    sliders(
        p,
        [569., 47.],
        &[
            (
                tr(lang, "Сгиб пальцев", "Finger curl"),
                s.finger_curl[right as usize],
                [0., 1.],
                SliderId::FingerCurl,
            ),
            (
                tr(lang, "Размер обеих кистей", "Both hand sizes"),
                s.hand_size,
                [-0.5, 0.5],
                SliderId::HandSize,
            ),
        ],
    );
    row(
        p,
        680.,
        [
            (tr(lang, "Дублировать", "Mirror"), false, UiAction::CopyHand),
            (tr(lang, "Очистить", "Clear"), false, UiAction::ClearHand),
            (
                tr(lang, "Камелия", "Camellia"),
                false,
                UiAction::CamelliaHands,
            ),
        ],
    );
}
