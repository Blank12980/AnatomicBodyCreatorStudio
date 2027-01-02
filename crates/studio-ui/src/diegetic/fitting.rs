//! Studio fitting pages.
use super::{
    atelier::{buttons, heading},
    tr, CanvasFont, DiegeticSnapshot, PanelBuilder, SliderId, UiAction,
};
use studio_anatomy::{
    blender_asset::linea::{Dynamics, Look, Slot, NAMES},
    CausalDeformParams,
};
use studio_schema::{PhysicsMotionMode as Mode, UiLanguage};

pub const LINEA_PAGE: u8 = 8;
pub const ATLAS_PAGE: u8 = 9;
pub const COLORS: [[u8; 4]; 8] = [
    [248, 247, 243, 255],
    [14, 15, 19, 255],
    [145, 147, 149, 255],
    [30, 49, 71, 255],
    [137, 47, 60, 255],
    [188, 142, 106, 255],
    [74, 115, 96, 255],
    [202, 175, 179, 255],
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Pick(Slot),
    Next(Slot, bool),
    Remove(Slot),
    UnderwearTop(bool),
    Casual,
    Mono,
    Clear,
    Dye(Option<usize>),
    RemovePrint,
    Enable,
    Disable,
    Reveal,
    Reset,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Measure {
    Pull,
    Influence,
    Stiffness,
    Damping,
    Gravity,
}

#[derive(Clone, Debug)]
pub struct State {
    pub slot: Slot,
    pub look: Look,
    pub anatomy: Dynamics,
    pub visible: bool,
    pub printed: bool,
    pub tint: Option<usize>,
}
impl Default for State {
    fn default() -> Self {
        Self {
            slot: Slot::Top,
            look: Look::default(),
            anatomy: Dynamics::default(),
            visible: false,
            printed: false,
            tint: None,
        }
    }
}
impl State {
    pub(super) fn mix(&self, h: &mut u64) {
        let mut put = |x: u64| super::fnv_mix(h, x);
        for slot in Slot::ALL {
            put(u64::from(self.look.item(slot)));
        }
        put(self.slot as u64);
        put(u64::from(self.look.underwear_top()));
        put(self.tint.unwrap_or(99) as u64);
        let a = self.anatomy;
        for flag in [a.enabled, self.printed, self.visible] {
            put(u64::from(flag));
        }
        for v in [
            self.look.pull,
            a.influence,
            a.stiffness,
            a.damping,
            a.gravity,
        ] {
            put(u64::from(v.to_bits()));
        }
    }
}
fn row<const N: usize>(p: &mut PanelBuilder<'_>, y: f32, items: [(&str, bool, Choice); N]) {
    buttons(
        p,
        [18., y, 464., 31.],
        items
            .map(|(label, on, c)| (label, on, UiAction::Fitting(c)))
            .into_iter(),
    );
}
fn note(p: &mut PanelBuilder<'_>, y: f32, label: &str) {
    p.text([22., y], 14., CanvasFont::Regular, label, p.pal.muted);
}
fn slider(p: &mut PanelBuilder<'_>, y: f32, label: &str, m: Measure, v: f32, range: [f32; 2]) {
    p.slider_compact(
        [22., y, 450.],
        label,
        v,
        range,
        format!("{:.0}%", v * 100.),
        SliderId::Fitting(m),
    );
}
fn movement(p: &mut PanelBuilder<'_>, s: &DiegeticSnapshot) {
    let l = s.language;
    let options = [
        (tr(l, "Покой", "Rest"), Mode::IdleBreath),
        (tr(l, "Шаг", "Walk"), Mode::WalkSway),
        (tr(l, "Бег", "Run"), Mode::Run),
        (tr(l, "Прыжок", "Jump"), Mode::Bounce),
        (tr(l, "Поворот", "Turn"), Mode::SpinTurn),
    ];
    buttons(
        p,
        [18., 683., 464., 32.],
        options
            .map(|(n, m)| (n, s.physics_motion == m, UiAction::SetPhysicsMotion(m)))
            .into_iter(),
    );
}
fn slot_name(l: UiLanguage, s: Slot) -> &'static str {
    match s {
        Slot::Top => tr(l, "Верх", "Top"),
        Slot::Shorts => tr(l, "Шорты", "Shorts"),
        Slot::Boots => tr(l, "Ботинки", "Boots"),
        Slot::Socks => tr(l, "Носки", "Socks"),
        Slot::Tights => tr(l, "Колготки", "Tights"),
        Slot::Underwear => tr(l, "Бельё", "Underwear"),
    }
}
pub(super) fn wardrobe(p: &mut PanelBuilder<'_>, s: &DiegeticSnapshot) {
    use Choice::*;
    let l = s.language;
    let f = &s.fitting;
    let active = s.outfit_style == CausalDeformParams::LINEA;
    let look = f.look;
    heading(
        p,
        122.,
        tr(l, "LINEA   /   Примерка", "LINEA   /   Fitting"),
    );
    row(
        p,
        145.,
        [
            (
                tr(l, "Надеть комплект", "Try outfit"),
                active && look == Look::casual(),
                Casual,
            ),
            ("Oversize", active && look.item(Slot::Top) == 22, Mono),
            (tr(l, "Снять всё", "Undress"), false, Clear),
        ],
    );
    for (i, slot) in Slot::ALL.into_iter().enumerate() {
        let y = 185. + i as f32 * 41.;
        let n = if active { look.item(slot) } else { 0 };
        let label = if n == 0 {
            tr(l, "Нет", "None").to_owned()
        } else {
            format!("{n:02}  {}", NAMES[usize::from(n)])
        };
        let selected = slot == f.slot;
        p.button(
            [18., y, 114., 33.],
            slot_name(l, slot),
            selected,
            UiAction::Fitting(Pick(slot)),
        );
        p.button(
            [138., y, 38., 33.],
            "<",
            false,
            UiAction::Fitting(Next(slot, false)),
        );
        p.button(
            [182., y, 161., 33.],
            &label,
            selected,
            UiAction::Fitting(Next(slot, true)),
        );
        p.button(
            [349., y, 38., 33.],
            ">",
            false,
            UiAction::Fitting(Next(slot, true)),
        );
        if n != 0 {
            p.button(
                [393., y, 83., 33.],
                tr(l, "Снять", "Off"),
                false,
                UiAction::Fitting(Remove(slot)),
            );
        }
    }
    if active && look.item(f.slot) != 0 {
        heading(
            p,
            439.,
            &format!(
                "{}   /   {}",
                slot_name(l, f.slot),
                tr(l, "Ткань", "Fabric")
            ),
        );
        for (i, &c) in COLORS.iter().enumerate() {
            p.swatch(
                21. + i as f32 * 43.,
                464.,
                34.,
                c,
                f.tint == Some(i),
                UiAction::Fitting(Dye(Some(i))),
            );
        }
        p.button(
            [368., 464., 107., 34.],
            tr(l, "Исходный", "Original"),
            f.tint.is_none(),
            UiAction::Fitting(Dye(None)),
        );
        if f.printed {
            p.button(
                [20., 508., 455., 30.],
                tr(l, "Убрать свою текстуру", "Remove custom texture"),
                false,
                UiAction::Fitting(RemovePrint),
            );
        } else {
            note(
                p,
                516.,
                tr(
                    l,
                    "Перетащите PNG, JPG или WebP в окно для печати.",
                    "Drop a PNG, JPG or WebP on the window for a print.",
                ),
            );
        }
    } else {
        note(
            p,
            451.,
            tr(
                l,
                "Выберите вещь стрелками, затем настройте ткань.",
                "Pick an item with the arrows to edit its fabric.",
            ),
        );
    }
    if active
        && f.slot == Slot::Underwear
        && look.item(f.slot) != 0
        && s.gender == studio_schema::CharacterGender::Female
        && look.item(Slot::Top) == 0
    {
        let top = look.underwear_top();
        let label = format!(
            "{}   {top:02}   {}",
            tr(l, "Верх белья", "Bra"),
            NAMES[usize::from(top)]
        );
        p.button(
            [18., 556., 42., 33.],
            "<",
            false,
            UiAction::Fitting(UnderwearTop(false)),
        );
        p.button(
            [66., 556., 358., 33.],
            &label,
            true,
            UiAction::Fitting(UnderwearTop(true)),
        );
        p.button(
            [430., 556., 42., 33.],
            ">",
            false,
            UiAction::Fitting(UnderwearTop(true)),
        );
    } else if active && look.can_pull() {
        slider(
            p,
            558.,
            tr(l, "Потянуть край рукой", "Pull hem by hand"),
            Measure::Pull,
            look.pull,
            [0., 1.],
        );
    } else {
        note(
            p,
            567.,
            tr(
                l,
                "Захват края доступен у футболок 01–03 и 22–24.",
                "Hem pull is available on tees 01–03 and 22–24.",
            ),
        );
    }
    note(
        p,
        620.,
        tr(
            l,
            "22–24 футболки   /   25–27 толстовки   /   28–30 худи",
            "22–24 tees    /    25–27 fleece    /    28–30 hoodies",
        ),
    );
    heading(p, 655., tr(l, "Проверка в движении", "Motion"));
    movement(p, s);
}
pub(super) fn atlas(p: &mut PanelBuilder<'_>, s: &DiegeticSnapshot) {
    use Choice::*;
    let l = s.language;
    let f = &s.fitting;
    let a = f.anatomy;
    heading(
        p,
        132.,
        tr(l, "ATLAS   /   Анатомия", "ATLAS   /   Anatomy"),
    );
    if !a.enabled {
        note(
            p,
            186.,
            tr(
                l,
                "Показывает детальную анатомию таза без одежды.",
                "Shows detailed pelvic anatomy without clothing.",
            ),
        );
        note(
            p,
            217.,
            tr(
                l,
                "Видимая геометрия входит в экспорт GLB и VRM.",
                "Visible geometry is included in GLB and VRM exports.",
            ),
        );
        note(
            p,
            248.,
            tr(
                l,
                "После перезапуска опция снова выключена.",
                "The option resets when the application closes.",
            ),
        );
        row(
            p,
            301.,
            [(tr(l, "Показать анатомию", "Show anatomy"), false, Enable)],
        );
        return;
    }
    row(
        p,
        172.,
        [
            (
                tr(l, "Показать без одежды", "Show unclothed"),
                f.visible,
                Reveal,
            ),
            (tr(l, "Скрыть анатомию", "Hide anatomy"), false, Disable),
        ],
    );
    note(
        p,
        221.,
        if f.visible {
            tr(
                l,
                "Детализация активна и войдёт в экспорт.",
                "Details are visible and will be exported.",
            )
        } else {
            tr(
                l,
                "Под одеждой используется гладкая поверхность.",
                "The covered surface uses the smooth base.",
            )
        },
    );
    heading(
        p,
        269.,
        tr(l, "Движение мягких тканей", "Soft tissue dynamics"),
    );
    for (i, (m, label, v, limits)) in [
        (
            Measure::Influence,
            tr(l, "Сила", "Influence"),
            a.influence,
            [0., 1.],
        ),
        (
            Measure::Stiffness,
            tr(l, "Жёсткость", "Stiffness"),
            a.stiffness,
            [0.55, 2.],
        ),
        (
            Measure::Damping,
            tr(l, "Затухание", "Damping"),
            a.damping,
            [0.64, 1.35],
        ),
        (
            Measure::Gravity,
            tr(l, "Сила тяжести", "Gravity"),
            a.gravity,
            [0., 1.],
        ),
    ]
    .into_iter()
    .enumerate()
    {
        slider(p, 311. + i as f32 * 65., label, m, v, limits);
    }
    p.button(
        [18., 586., 224., 35.],
        tr(l, "Физика тела", "Body physics"),
        s.soft_physics_enabled,
        UiAction::ToggleSoftPhysics,
    );
    p.button(
        [248., 586., 226., 35.],
        tr(l, "Сбросить параметры", "Reset settings"),
        false,
        UiAction::Fitting(Reset),
    );
    heading(p, 655., tr(l, "Проверка в движении", "Motion"));
    movement(p, s);
}
