//! Hair designer and closet. Every part is chosen on its own, shaped by a few
//! sliders and dyed in any colour, on every figure.
use super::atelier::{buttons, heading};
use super::{tr, DiegeticSnapshot, PanelBuilder, SliderId, UiAction};
pub use studio_anatomy::blender_asset::couture::closet::ClosetMeasure;
use studio_anatomy::blender_asset::couture::closet::{
    Bottom, Closet, Dye, Headwear, Outfit, Print, Shoes, Socks, Top, Wrist,
};
pub use studio_anatomy::blender_asset::hair::HairMeasure;
use studio_anatomy::blender_asset::hair::{Back, Bangs, HairDesign, Haircut, Sides};
use studio_anatomy::CausalDeformParams;
use studio_math::color;
use studio_schema::{CameraPresetId, UiLanguage};

/// Number of the page with the hair designer.
pub const HAIR_PAGE: u8 = 6;
/// Number of the page with the closet.
pub const CLOSET_PAGE: u8 = 7;

/// A part of the closet that goes on the figure.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Item {
    Top(Top),
    Bottom(Bottom),
    Shoes(Shoes),
    Socks(Socks),
    Hat(Headwear),
    /// For the wrist that is being edited.
    Wrist(Wrist),
    TopPrint(Print),
    BottomPrint(Print),
}

/// A colour that can be mixed freely.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Tint {
    Hair,
    /// Ends and streaks of the hair.
    Tips,
    Cloth(Dye),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Channel {
    Hue,
    Saturation,
    Value,
}

const SHARE: [f32; 2] = [0.0, 1.0];
const SIGNED: [f32; 2] = [-1.0, 1.0];

/// Buttons for all values of one choice.
fn choose<T: Copy + PartialEq>(
    p: &mut PanelBuilder<'_>,
    [y, h]: [f32; 2],
    all: &[T],
    chosen: Option<T>,
    name: impl Fn(T) -> &'static str,
    action: impl Fn(T) -> UiAction,
) {
    let items = all
        .iter()
        .map(|&one| (name(one), chosen == Some(one), action(one)));
    buttons(p, [18.0, y, 464.0, h], items);
}

/// Left end and width of a slider in one of two columns.
const COLUMNS: [[f32; 2]; 2] = [[22.0, 215.0], [257.0, 215.0]];

/// A slider in one of two columns.
fn half(
    p: &mut PanelBuilder<'_>,
    (column, y): (usize, f32),
    label: &str,
    value: f32,
    range: [f32; 2],
    id: SliderId,
) {
    let percent = (100.0 * value).round();
    let text = if range == SIGNED && percent != 0.0 {
        format!("{percent:+}%")
    } else {
        format!("{}%", percent.abs())
    };
    let [x, w] = COLUMNS[column];
    p.slider_compact([x, y, w], label, value, range, text, id);
}

/// What the cut lacks for a setting that does nothing to it.
const fn no_hair(lang: UiLanguage, what: HairMeasure) -> &'static str {
    match what {
        HairMeasure::Fringe => tr(lang, "нет чёлки", "no fringe"),
        HairMeasure::Temples => tr(lang, "нет прядей", "no locks"),
        HairMeasure::Length => tr(lang, "это пучки", "in buns"),
        _ => tr(lang, "собраны", "tied up"),
    }
}

/// What the clothes lack for a measure that does nothing to them.
fn no_cloth(lang: UiLanguage, what: ClosetMeasure, c: &Closet) -> &'static str {
    match what {
        ClosetMeasure::Fit => tr(lang, "нет верха", "no top"),
        ClosetMeasure::Length if c.top == Top::None => tr(lang, "нет верха", "no top"),
        ClosetMeasure::Length => tr(lang, "заправлен", "tucked in"),
        ClosetMeasure::Sleeves if c.top == Top::None => tr(lang, "нет верха", "no top"),
        ClosetMeasure::Sleeves => tr(lang, "без рукавов", "sleeveless"),
        ClosetMeasure::Ease if c.bottom == Bottom::Leggings => tr(lang, "по фигуре", "skin-tight"),
        ClosetMeasure::Ease | ClosetMeasure::Drop => tr(lang, "нет низа", "no bottom"),
    }
}

/// Two or more small buttons at the end of a caption.
fn switch<const N: usize>(p: &mut PanelBuilder<'_>, y: f32, items: [(&str, bool, UiAction); N]) {
    let width = 92.0 * N as f32;
    buttons(p, [482.0 - width, y - 4.0, width, 22.0], items.into_iter());
}

/// Ready colours, and sliders for every other one.
fn dyes(
    p: &mut PanelBuilder<'_>,
    y: f32,
    lang: UiLanguage,
    (tint, now): (Tint, [f32; 3]),
    ready: &[[f32; 3]; 12],
) {
    let shown = |c: [f32; 3]| {
        let [r, g, b] = c.map(|v| (v * 255.0).round() as u8);
        [r, g, b, 255]
    };
    for (i, &c) in ready.iter().enumerate() {
        let x = 22.0 + 38.4 * i as f32;
        let action = UiAction::SetTint(tint, i as u8);
        p.swatch(x, y, 27.0, shown(color::to_display(c)), c == now, action);
    }
    let [hue, saturation, value] = color::to_hsv(color::to_display(now));
    // The track of a slider shows the colours that it leads to.
    type Ramp = fn([f32; 3], f32) -> [f32; 3];
    let sliders: [(&str, f32, f32, String, Channel, Ramp); 3] = [
        (
            tr(lang, "Оттенок", "Hue"),
            hue,
            360.0,
            format!("{hue:.0}°"),
            Channel::Hue,
            |_, t| [360.0 * t, 0.75, 0.9],
        ),
        (
            tr(lang, "Насыщенность", "Saturation"),
            saturation,
            1.0,
            format!("{:.0}%", 100.0 * saturation),
            Channel::Saturation,
            |[h, _, v], t| [h, t, v.max(0.35)],
        ),
        (
            tr(lang, "Яркость", "Brightness"),
            value,
            1.0,
            format!("{:.0}%", 100.0 * value),
            Channel::Value,
            |[h, s, _], t| [h, s, t],
        ),
    ];
    for (i, (label, v, most, text, channel, ramp)) in sliders.into_iter().enumerate() {
        let track = [22.0 + 155.0 * i as f32, y + 32.0, 140.0];
        let id = SliderId::Tint(tint, channel);
        p.slider_compact(track, label, v, [0.0, most], text, id);
        p.ramp(track, |t| {
            shown(color::from_hsv(ramp([hue, saturation, value], t)))
        });
    }
}

const fn haircut(lang: UiLanguage, cut: Haircut) -> &'static str {
    match cut {
        Haircut::Pixie => tr(lang, "Пикси", "Pixie"),
        Haircut::SleekBob => tr(lang, "Гладкое каре", "Sleek bob"),
        Haircut::Wolf => tr(lang, "Вулфкат", "Wolf cut"),
        Haircut::Hime => tr(lang, "Химэ", "Hime"),
        Haircut::Waves => tr(lang, "Волны", "Waves"),
        Haircut::HighTail => tr(lang, "Высокий хвост", "High tail"),
        Haircut::Braid => tr(lang, "Коса", "Braid"),
        Haircut::TwinTails => tr(lang, "Два хвоста", "Twin tails"),
    }
}

const fn bangs(lang: UiLanguage, bangs: Bangs) -> &'static str {
    match bangs {
        Bangs::Open => tr(lang, "Без чёлки", "None"),
        Bangs::Blunt => tr(lang, "Прямая", "Blunt"),
        Bangs::Curtain => tr(lang, "Шторка", "Curtain"),
        Bangs::Swept => tr(lang, "Набок", "Swept"),
        Bangs::Pointed => tr(lang, "Рваная", "Pointed"),
        Bangs::Airy => tr(lang, "Лёгкая", "Airy"),
    }
}

const fn sides(lang: UiLanguage, sides: Sides) -> &'static str {
    match sides {
        Sides::None => tr(lang, "Без прядей", "None"),
        Sides::Locks => tr(lang, "Острые локоны", "Locks"),
        Sides::Hime => tr(lang, "Прямой срез", "Hime cut"),
    }
}

const fn back(lang: UiLanguage, back: Back) -> &'static str {
    match back {
        Back::Crop => tr(lang, "Коротко", "Crop"),
        Back::Bob => tr(lang, "Каре", "Bob"),
        Back::Layers => tr(lang, "Каскад", "Layers"),
        Back::Long => tr(lang, "Длинные", "Long"),
        Back::Ponytail => tr(lang, "Хвост", "Ponytail"),
        Back::LowTail => tr(lang, "Низкий хвост", "Low tail"),
        Back::Braid => tr(lang, "Коса", "Braid"),
        Back::TwinTails => tr(lang, "Два хвоста", "Twin tails"),
        Back::Buns => tr(lang, "Пучки", "Buns"),
    }
}

pub(super) fn hair(p: &mut PanelBuilder<'_>, s: &DiegeticSnapshot) {
    let lang = s.language;
    let d = s.hair;
    // Without these cuts on the head no choice is the current one.
    let worn = !matches!(s.hair_style, 0 | CausalDeformParams::SCULPTED_HAIR);
    heading(p, 122.0, tr(lang, "Готовые причёски", "Ready hairstyles"));
    let cut = Haircut::ALL
        .into_iter()
        .find(|&cut| worn && d.cut_like(&HairDesign::haircut(cut)));
    let name = |c| haircut(lang, c);
    for (cuts, y) in Haircut::ALL.chunks(4).zip([141.0, 173.0]) {
        choose(p, [y, 28.0], cuts, cut, name, UiAction::SetHaircut);
    }

    heading(p, 209.0, tr(lang, "Чёлка", "Fringe"));
    let chosen = worn.then_some(d.bangs);
    let name = |b| bangs(lang, b);
    let action = UiAction::SetBangs;
    choose(p, [228.0, 28.0], &Bangs::ALL, chosen, name, action);
    heading(p, 264.0, tr(lang, "Пряди у лица", "Beside the face"));
    let chosen = worn.then_some(d.sides);
    let name = |b| sides(lang, b);
    let action = UiAction::SetSides;
    choose(p, [283.0, 28.0], &Sides::ALL, chosen, name, action);
    heading(p, 319.0, tr(lang, "Сзади", "Back"));
    let chosen = worn.then_some(d.back);
    let name = |b| back(lang, b);
    let (loose, tied) = Back::ALL.split_at(4);
    for (backs, y) in [(loose, 338.0), (tied, 370.0)] {
        choose(p, [y, 28.0], backs, chosen, name, UiAction::SetBack);
    }

    use HairMeasure::*;
    let measures = [
        (
            tr(lang, "Длина чёлки", "Fringe length"),
            d.fringe,
            SIGNED,
            Fringe,
        ),
        (
            tr(lang, "Длина у лица", "Front length"),
            d.temples,
            SHARE,
            Temples,
        ),
        (
            tr(lang, "Длина сзади", "Back length"),
            d.length,
            SHARE,
            Length,
        ),
        (tr(lang, "Объём", "Volume"), d.volume, SHARE, Volume),
        (tr(lang, "Волны", "Waves"), d.wave, SHARE, Wave),
        (
            tr(lang, "Завиток концов", "Curled ends"),
            d.curl,
            SIGNED,
            Curl,
        ),
        (tr(lang, "Пробор", "Parting"), d.parting, SIGNED, Parting),
        (
            tr(lang, "Ширина прядей", "Lock width"),
            d.chunk,
            SHARE,
            Chunk,
        ),
        (
            tr(lang, "Острота концов", "Pointed ends"),
            d.point,
            SHARE,
            Point,
        ),
        (
            tr(lang, "Вихор на макушке", "Crown lock"),
            d.ahoge,
            SHARE,
            Ahoge,
        ),
    ];
    for (i, (label, value, range, id)) in measures.into_iter().enumerate() {
        let at = (i % 2, 406.0 + 35.0 * (i / 2) as f32);
        if d.answers_to(id) {
            half(p, at, label, value, range, SliderId::Hair(id));
        } else {
            let [x, w] = COLUMNS[at.0];
            p.slider_off([x, at.1, w], label, no_hair(lang, id));
        }
    }

    heading(p, 587.0, tr(lang, "Цвет", "Colour"));
    let (tint, now) = if s.edit_tips {
        (Tint::Tips, d.tip_color)
    } else {
        (Tint::Hair, s.hair_color)
    };
    switch(
        p,
        587.0,
        [
            (
                tr(lang, "Основной", "Main"),
                tint == Tint::Hair,
                UiAction::EditTint(Tint::Hair),
            ),
            (
                tr(lang, "Концы", "Ends"),
                tint == Tint::Tips,
                UiAction::EditTint(Tint::Tips),
            ),
        ],
    );
    dyes(p, 612.0, lang, (tint, now), &HairDesign::DYES);
    for (i, (label, value, id)) in [
        (tr(lang, "Переход к концам", "Fade to ends"), d.fade, Fade),
        (tr(lang, "Цветные пряди", "Streaks"), d.streaks, Streaks),
    ]
    .into_iter()
    .enumerate()
    {
        half(p, (i, 684.0), label, value, SHARE, SliderId::Hair(id));
    }
}

/// Hair and clothes are judged from all sides.
pub(super) fn cameras(p: &mut PanelBuilder<'_>, lang: UiLanguage) {
    let views = [
        (tr(lang, "Портрет", "Portrait"), CameraPresetId::Face),
        (
            tr(lang, "В полный рост", "Full body"),
            CameraPresetId::Front,
        ),
        (tr(lang, "Сзади", "From behind"), CameraPresetId::Back),
    ];
    let items = views.map(|(name, view)| (name, false, UiAction::SelectCameraPreset(view)));
    buttons(p, [18.0, 732.0, 464.0, 37.0], items.into_iter());
}

pub(super) const fn outfit(lang: UiLanguage, outfit: Outfit) -> &'static str {
    match outfit {
        Outfit::Casual => tr(lang, "Прогулка", "Casual"),
        Outfit::Street => tr(lang, "Улица", "Street"),
        Outfit::Cozy => tr(lang, "Уют", "Cozy"),
        Outfit::Smart => tr(lang, "Классика", "Smart"),
        Outfit::Active => tr(lang, "Спорт", "Active"),
        Outfit::Evening => tr(lang, "Вечер", "Evening"),
    }
}

/// Name of a part, as short as a button is.
const fn item(lang: UiLanguage, item: Item) -> &'static str {
    match item {
        Item::Top(Top::None)
        | Item::Bottom(Bottom::None)
        | Item::Shoes(Shoes::None)
        | Item::Socks(Socks::None)
        | Item::Hat(Headwear::None)
        | Item::Wrist(Wrist::None) => tr(lang, "Нет", "None"),
        Item::Top(Top::Tank) => tr(lang, "Майка", "Tank"),
        Item::Top(Top::Tee) => tr(lang, "Футболка", "Tee"),
        Item::Top(Top::Sweater) => tr(lang, "Свитер", "Sweater"),
        Item::Top(Top::Cardigan) => tr(lang, "Кардиган", "Cardigan"),
        Item::Top(Top::Hoodie) => tr(lang, "Худи", "Hoodie"),
        Item::Bottom(Bottom::Shorts) => tr(lang, "Шорты", "Shorts"),
        Item::Bottom(Bottom::PleatedSkirt) => tr(lang, "Плиссе", "Pleated"),
        Item::Bottom(Bottom::LongSkirt) => tr(lang, "Юбка", "Skirt"),
        Item::Bottom(Bottom::Jeans) => tr(lang, "Джинсы", "Jeans"),
        Item::Bottom(Bottom::WidePants) => tr(lang, "Палаццо", "Wide"),
        Item::Bottom(Bottom::Leggings) => tr(lang, "Леггинсы", "Leggings"),
        Item::Shoes(Shoes::Sneakers) => tr(lang, "Кроссовки", "Sneakers"),
        Item::Shoes(Shoes::HighTops) => tr(lang, "Кеды", "High tops"),
        Item::Shoes(Shoes::Loafers) => tr(lang, "Лоферы", "Loafers"),
        Item::Shoes(Shoes::Boots) => tr(lang, "Ботинки", "Boots"),
        Item::Socks(Socks::Crew) => tr(lang, "Носки", "Crew"),
        Item::Socks(Socks::Knee) => tr(lang, "Гольфы", "Knee"),
        Item::Socks(Socks::Thigh) => tr(lang, "Чулки", "Thigh"),
        Item::Hat(Headwear::Cap) => tr(lang, "Кепка", "Cap"),
        Item::Hat(Headwear::Beanie) => tr(lang, "Шапка", "Beanie"),
        Item::Hat(Headwear::Beret) => tr(lang, "Берет", "Beret"),
        Item::Hat(Headwear::Bucket) => tr(lang, "Панама", "Bucket"),
        Item::Wrist(Wrist::Beads) => tr(lang, "Бусины", "Beads"),
        Item::Wrist(Wrist::Bangles) => tr(lang, "Браслеты", "Bangles"),
        Item::Wrist(Wrist::Watch) => tr(lang, "Часы", "Watch"),
        Item::Wrist(Wrist::Band) => tr(lang, "Напульсник", "Band"),
        Item::TopPrint(print) | Item::BottomPrint(print) => match print {
            Print::Plain => tr(lang, "Без рисунка", "Plain"),
            Print::Stripes => tr(lang, "Полоски", "Stripes"),
            Print::Plaid => tr(lang, "Клетка", "Plaid"),
            Print::Emblem => tr(lang, "Эмблема", "Emblem"),
        },
    }
}

const fn dye(lang: UiLanguage, dye: Dye) -> &'static str {
    match dye {
        Dye::Top => tr(lang, "Верх", "Top"),
        Dye::Trim => tr(lang, "Отделка", "Trim"),
        Dye::Bottom => tr(lang, "Низ", "Bottom"),
        Dye::Shoes => tr(lang, "Обувь", "Shoes"),
        Dye::Hat => tr(lang, "Шапка", "Hat"),
        Dye::Base => tr(lang, "Бельё", "Base"),
    }
}

pub(super) fn closet(p: &mut PanelBuilder<'_>, s: &DiegeticSnapshot) {
    let lang = s.language;
    let c = s.closet;
    let worn = s.outfit_style == CausalDeformParams::CLOSET;
    heading(p, 120.0, tr(lang, "Готовые комплекты", "Ready outfits"));
    let set = Outfit::ALL
        .iter()
        .copied()
        .find(|&kind| worn && c == Closet::outfit(kind));
    let name = |o| outfit(lang, o);
    let action = UiAction::ChooseOutfit;
    choose(p, [138.0, 28.0], Outfit::ALL, set, name, action);

    let mut rack = |y: f32, title: &str, all: &[Item], chosen: Item| {
        heading(p, y, title);
        let name = |i| item(lang, i);
        let chosen = worn.then_some(chosen);
        choose(p, [y + 18.0, 27.0], all, chosen, name, UiAction::Wear);
    };
    fn items<T: Copy>(all: &[T], item: fn(T) -> Item) -> Vec<Item> {
        all.iter().copied().map(item).collect()
    }
    rack(
        170.0,
        tr(lang, "Верх", "Top"),
        &items(Top::ALL, Item::Top),
        Item::Top(c.top),
    );
    rack(
        219.0,
        tr(lang, "Низ", "Bottom"),
        &items(Bottom::ALL, Item::Bottom),
        Item::Bottom(c.bottom),
    );
    rack(
        268.0,
        tr(lang, "Обувь", "Shoes"),
        &items(Shoes::ALL, Item::Shoes),
        Item::Shoes(c.shoes),
    );
    rack(
        317.0,
        tr(lang, "Носки и чулки", "Socks"),
        &items(Socks::ALL, Item::Socks),
        Item::Socks(c.socks),
    );
    rack(
        366.0,
        tr(lang, "Головной убор", "Headwear"),
        &items(Headwear::ALL, Item::Hat),
        Item::Hat(c.hat),
    );
    rack(
        415.0,
        tr(lang, "Украшение на руку", "Wrist"),
        &items(Wrist::ALL, Item::Wrist),
        Item::Wrist(c.wrists[usize::from(s.right_hand)]),
    );
    let hands = [false, true].map(|right| {
        let name = if right {
            tr(lang, "Правая", "Right")
        } else {
            tr(lang, "Левая", "Left")
        };
        (name, s.right_hand == right, UiAction::EditHand(right))
    });
    switch(p, 415.0, hands);

    use ClosetMeasure::*;
    for (i, (label, value, id)) in [
        (tr(lang, "Свобода верха", "Top width"), c.fit, Fit),
        (tr(lang, "Длина верха", "Top length"), c.length, Length),
        (
            tr(lang, "Длина рукавов", "Sleeve length"),
            c.sleeves,
            Sleeves,
        ),
        (tr(lang, "Свобода низа", "Bottom width"), c.ease, Ease),
        (tr(lang, "Длина низа", "Bottom length"), c.drop, Drop),
    ]
    .into_iter()
    .enumerate()
    {
        let at = (i % 2, 465.0 + 35.0 * (i / 2) as f32);
        if c.answers_to(id) {
            half(p, at, label, value, SIGNED, SliderId::Closet(id));
        } else {
            let [x, w] = COLUMNS[at.0];
            p.slider_off([x, at.1, w], label, no_cloth(lang, id, &c));
        }
    }
    let tuck = tr(lang, "Заправить верх", "Tuck the top in");
    let place = [257.0, 544.0, 215.0, 26.0];
    if c.can_tuck() {
        p.button(place, tuck, worn && c.tucked, UiAction::ToggleTucked);
    } else {
        p.button_off(place, tuck);
    }

    let title = if c.shows(s.edit_dye) {
        tr(lang, "Цвет и рисунок", "Colour and print")
    } else {
        tr(
            lang,
            "Цвет и рисунок  /  эта вещь сейчас не надета",
            "Colour and print  /  not worn at the moment",
        )
    };
    heading(p, 579.0, title);
    let name = |d| dye(lang, d);
    let action = |d| UiAction::EditTint(Tint::Cloth(d));
    choose(p, [597.0, 26.0], Dye::ALL, Some(s.edit_dye), name, action);
    let tint = (Tint::Cloth(s.edit_dye), c.dye(s.edit_dye));
    dyes(p, 629.0, lang, tint, &Closet::FABRICS);
    // Only cloth of the top and the bottom is printed.
    let (print, chosen): (fn(Print) -> Item, _) = match s.edit_dye {
        Dye::Top | Dye::Trim => (Item::TopPrint, c.prints[0]),
        Dye::Bottom => (Item::BottomPrint, c.prints[1]),
        Dye::Shoes | Dye::Hat | Dye::Base => return,
    };
    let chosen = worn.then_some(print(chosen));
    let name = |i| item(lang, i);
    let prints = items(Print::ALL, print);
    choose(p, [703.0, 24.0], &prints, chosen, name, UiAction::Wear);
}
