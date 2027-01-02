//! Edits of the hair designer and the closet. Touching a control puts on what
//! it belongs to, so nothing has to be switched on first.
use super::{tr, CausalDeformParams, CharacterGender, StudioApp};
use studio_anatomy::blender_asset::atelier::Motif;
use studio_anatomy::blender_asset::couture::closet::Closet;
use studio_anatomy::blender_asset::couture::{Scheme, Teeth};
use studio_anatomy::blender_asset::hair::HairDesign;
use studio_math::color;
use studio_ui::diegetic::{Channel, ClosetMeasure, HairMeasure, Item, Tint};

/// The least saturation and brightness of a mixed colour. Greys and blacks
/// keep a trace of their hue, and the sliders can bring it back.
const TRACE: [f32; 2] = [0.01, 0.02];

/// What the next edit of the hair starts from: the worn cut, or the last own
/// one under a bare head and sculpted locks.
pub(super) fn hair_in_hand(p: &CausalDeformParams) -> HairDesign {
    match p.hair_style {
        0 | CausalDeformParams::SCULPTED_HAIR => p.hair,
        _ => p.hair_design(),
    }
}

impl StudioApp {
    pub(super) fn design_hair(&mut self, edit: impl FnOnce(&mut HairDesign)) {
        let mut hair = hair_in_hand(&self.deform);
        edit(&mut hair);
        self.deform.hair = hair;
        self.choose_hair(CausalDeformParams::DESIGNED_HAIR);
        self.dirty_character = true;
    }

    /// Sets one measure of the hair.
    pub(super) fn shape_hair(&mut self, measure: HairMeasure, v: f32) {
        self.design_hair(|d| *d.measure(measure) = v);
    }

    pub(super) fn dress(&mut self, edit: impl FnOnce(&mut Closet)) {
        if self.deform.closet().is_none() {
            self.deform.choose_outfit(CausalDeformParams::CLOSET);
        }
        edit(&mut self.deform.closet);
        self.dirty_character = true;
    }

    pub(super) fn wear(&mut self, item: Item) {
        let hand = usize::from(self.right_hand);
        self.dress(|c| match item {
            Item::Top(top) => c.top = top,
            Item::Bottom(bottom) => c.bottom = bottom,
            Item::Shoes(shoes) => c.shoes = shoes,
            Item::Socks(socks) => c.socks = socks,
            Item::Hat(hat) => c.hat = hat,
            Item::Wrist(wrist) => c.wrists[hand] = wrist,
            Item::TopPrint(print) => c.prints[0] = print,
            Item::BottomPrint(print) => c.prints[1] = print,
        });
    }

    pub(super) fn tailor(&mut self, measure: ClosetMeasure, v: f32) {
        self.dress(|c| *c.measure(measure) = v);
    }

    pub(super) fn edit_tint(&mut self, tint: Tint) {
        match tint {
            Tint::Hair => self.edit_tips = false,
            Tint::Tips => self.edit_tips = true,
            Tint::Cloth(part) => self.edit_dye = part,
        }
    }

    pub(super) fn dye(&mut self, tint: Tint, [r, g, b]: [f32; 3]) {
        match tint {
            Tint::Hair => {
                self.deform.hair_color_linear = [r, g, b, 1.0];
                self.dirty_character = true;
                // Sculpted locks have palettes of their own.
                if matches!(
                    self.deform.hair_style,
                    0 | CausalDeformParams::SCULPTED_HAIR
                ) {
                    self.choose_hair(CausalDeformParams::DESIGNED_HAIR);
                }
            }
            Tint::Tips => self.design_hair(|d| {
                d.tip_color = [r, g, b];
                // A colour that is nowhere to be seen helps nobody.
                if d.fade == 0.0 && d.streaks == 0.0 {
                    d.fade = 0.5;
                }
            }),
            Tint::Cloth(part) => self.dress(|c| c.dyes[part as usize] = [r, g, b]),
        }
    }

    /// Takes one of the ready colours.
    pub(super) fn set_tint(&mut self, tint: Tint, index: u8) {
        let ready = match tint {
            Tint::Hair | Tint::Tips => &HairDesign::DYES,
            Tint::Cloth(_) => &Closet::FABRICS,
        };
        if let Some(&color) = ready.get(usize::from(index)) {
            self.dye(tint, color);
        }
    }

    /// Changes one side of a colour and leaves the other two.
    pub(super) fn mix_tint(&mut self, tint: Tint, channel: Channel, v: f32) {
        let now = match tint {
            Tint::Hair => {
                let [r, g, b, _] = self.deform.hair_color_linear;
                [r, g, b]
            }
            Tint::Tips => hair_in_hand(&self.deform).tip_color,
            Tint::Cloth(part) => self.deform.closet.dye(part),
        };
        let [mut hue, mut saturation, mut value] = color::to_hsv(color::to_display(now));
        match channel {
            // A full turn would jump back to the start of the slider.
            Channel::Hue => hue = v.clamp(0.0, 359.0),
            Channel::Saturation => saturation = v,
            Channel::Value => value = v,
        }
        let hsv = [
            hue,
            saturation.clamp(TRACE[0], 1.0),
            value.clamp(TRACE[1], 1.0),
        ];
        self.dye(tint, color::to_linear(color::from_hsv(hsv)));
    }

    /// Takes a named palette for the costume or for the hair.
    pub(super) fn choose_scheme(&mut self, hair: bool, scheme: Scheme) {
        self.dirty_character = true;
        if !hair {
            self.deform.design.cloth = scheme;
            return;
        }
        self.deform.design.hair = scheme;
        // Only the sculpted locks are painted with it. Any other hair takes
        // its colour.
        if self.deform.hair_style != CausalDeformParams::SCULPTED_HAIR {
            let [_, shade] = scheme.swatches();
            self.dye(Tint::Hair, color::to_linear(shade));
        }
    }

    /// The drawn iris shows every motif. The modelled one needs `petals` for it.
    pub(super) fn choose_motif(&mut self, motif: Motif) {
        self.deform.motif = motif;
        let petals = &mut self.deform.portrait.petals;
        if self.deform.design.adult {
            *petals = f32::from(motif == Motif::Blossom);
        } else if *petals == 0.0 {
            *petals = 1.0;
        }
        self.dirty_character = true;
    }

    pub(super) fn toggle_drawn_face(&mut self) {
        let female = self.overrides.rig.gender == CharacterGender::Female;
        self.deform.toggle_drawing(female);
        self.dirty_character = true;
        self.reset_temporal_next = true;
    }

    pub(super) fn set_teeth(&mut self, teeth: Teeth) {
        self.deform.design.teeth = teeth;
        self.dirty_character = true;
        if !self.deform.design.is_drawn() {
            self.toggle_drawn_face();
        }
        self.status_line = tr(
            self.language,
            "Зубы видны, когда рот открыт: улыбка или речь",
            "Teeth show when the mouth is open: a smile or speech",
        )
        .to_owned();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::WindowHint;
    use studio_anatomy::blender_asset::couture::closet::*;
    use studio_anatomy::blender_asset::hair::{Bangs, Haircut};
    use studio_schema::{AppScreen, BustPreset, StudioOverrideBundle, WorkspaceLayerTab};
    use studio_ui::diegetic::CLOSET_PAGE;
    use studio_ui::{SliderId, UiAction};

    const OWN: u8 = CausalDeformParams::DESIGNED_HAIR;

    #[test]
    fn linea_edit_and_atlas_toggle_are_independent_and_reversible() {
        use studio_anatomy::blender_asset::linea::Slot;
        use studio_ui::diegetic::fitting::{Choice, ATLAS_PAGE, LINEA_PAGE};
        let mut desk = Desk::new();
        desk.0.deform = super::super::studio_model(CharacterGender::Female);
        desk.press(UiAction::SelectWorkspaceTab(
            WorkspaceLayerTab::L3Appearance,
        ));
        desk.press(UiAction::SelectSubTab(LINEA_PAGE));
        let fit = UiAction::Fitting;
        let p = desk.press(fit(Choice::Casual));
        assert_eq!(p.linea.look.item(Slot::Top), 22);
        let p = desk.press(fit(Choice::Next(Slot::Top, true)));
        assert_eq!(p.linea.look.item(Slot::Top), 23);
        assert_eq!(p.linea.look.item(Slot::Shorts), 9);
        assert!(!desk.press(fit(Choice::Enable)).atlas_visible());
        desk.press(UiAction::SelectSubTab(ATLAS_PAGE));
        assert!(desk.press(fit(Choice::Enable)).atlas_visible());
        let p = desk.press(fit(Choice::Disable));
        assert!(!p.atlas_visible());
        assert_eq!(p.outfit_style, CausalDeformParams::LINEA);
        assert_eq!(p.linea.look.item(Slot::Top), 23);
        desk.0.deform.head_size = 0.20;
        assert!(desk.press(fit(Choice::Enable)).atlas_visible());
    }

    #[test]
    fn atlas_preview_accepts_every_look_and_restores_previous_outfit() {
        use studio_anatomy::blender_asset::atelier::Garment;
        use studio_ui::diegetic::fitting::{Choice, ATLAS_PAGE};
        let mut desk = Desk::new();
        desk.0.deform = super::super::studio_model(CharacterGender::Female);
        desk.press(UiAction::SelectWorkspaceTab(
            WorkspaceLayerTab::L3Appearance,
        ));
        desk.press(UiAction::ToggleGarment(Garment::Hat));
        let costume = desk.0.deform.wardrobe;
        let style = desk.0.deform.outfit_style;
        assert!(costume.pieces.contains(&true));
        desk.press(UiAction::SelectSubTab(ATLAS_PAGE));
        let p = desk.press(UiAction::Fitting(Choice::Enable));
        assert!(p.atlas_visible());
        assert_eq!(p.wardrobe.pieces, [false; 7]);
        desk.0.deform.design.drawn = true;
        desk.0.deform.head_size = 0.20;
        desk.0.guard_fitting();
        assert!(desk.0.deform.atlas_visible());
        let restored = desk.press(UiAction::Fitting(Choice::Disable));
        assert_eq!(restored.outfit_style, style);
        assert_eq!(restored.wardrobe, costume);

        desk.press(UiAction::SelectSubTab(
            studio_ui::diegetic::fitting::LINEA_PAGE,
        ));
        let original = desk.press(UiAction::Fitting(Choice::Casual)).clone();
        desk.press(UiAction::SelectSubTab(ATLAS_PAGE));
        assert!(desk
            .press(UiAction::Fitting(Choice::Enable))
            .atlas_visible());
        desk.press(UiAction::Fitting(Choice::Disable));
        assert_eq!(desk.0.deform.outfit_style, original.outfit_style);
        assert_eq!(desk.0.deform.linea.look, original.linea.look);
        desk.press(UiAction::Fitting(Choice::Enable));
        let other = desk.press(UiAction::SelectGender(CharacterGender::Male));
        assert!(!other.linea.anatomy.enabled);
        assert_eq!(other.outfit_style, original.outfit_style);
        assert_eq!(other.linea.look, original.linea.look);
    }

    #[test]
    fn atlas_show_action_accepts_all_illustrated_presets() {
        use studio_ui::diegetic::fitting::{Choice, ATLAS_PAGE};
        let mut desk = Desk::new();
        for scheme in Scheme::ALL {
            desk.press(UiAction::Illustrate(scheme));
            desk.press(UiAction::SelectWorkspaceTab(
                WorkspaceLayerTab::L3Appearance,
            ));
            desk.press(UiAction::SelectSubTab(ATLAS_PAGE));
            assert!(desk
                .press(UiAction::Fitting(Choice::Enable))
                .atlas_visible());
            assert!(!desk
                .press(UiAction::Fitting(Choice::Disable))
                .atlas_visible());
        }
    }

    /// The editor and a way to press its controls.
    struct Desk(StudioApp);

    impl Desk {
        fn new() -> Self {
            let window = WindowHint {
                x: None,
                y: None,
                width: 1024,
                height: 640,
            };
            let bundle = StudioOverrideBundle::default();
            let app = StudioApp::new(bundle, false, false, Some(1), None, window);
            let mut desk = Self(app);
            // The menu lends its own figure to the stage until it is left.
            desk.press(UiAction::Navigate(AppScreen::Workspace));
            desk
        }

        fn press(&mut self, action: UiAction) -> &CausalDeformParams {
            self.0.apply_action(action, 0.0);
            &self.0.deform
        }

        fn drag(&mut self, id: SliderId, to: f32) -> &CausalDeformParams {
            self.0
                .apply_action(UiAction::SetSlider(id, -1.0, 1.0), (to + 1.0) * 0.5);
            &self.0.deform
        }
    }

    fn near(a: [f32; 3], b: [f32; 3], far: f32) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < far)
    }

    #[test]
    fn the_designer_continues_the_worn_haircut() {
        let mut desk = Desk::new();
        for style in 1..=3 {
            let worn = desk.press(UiAction::SetHairStyle(style)).hair_design();
            let p = desk.drag(SliderId::Hair(HairMeasure::Wave), 0.75);
            assert_eq!(p.hair_style, OWN);
            assert_eq!(p.hair, HairDesign { wave: 0.75, ..worn });
        }
        // A bare head and sculpted locks have no measures to continue. The
        // last own cut returns.
        for style in [0, CausalDeformParams::SCULPTED_HAIR] {
            let own = desk.press(UiAction::SetHairStyle(style)).hair;
            for bangs in [Bangs::Swept, Bangs::Blunt] {
                let p = desk.press(UiAction::SetBangs(bangs));
                assert_eq!(p.hair_style, OWN);
                assert_eq!(p.hair, HairDesign { bangs, ..own });
            }
        }
    }

    #[test]
    fn haircuts_keep_the_dyes_and_the_ends_show_their_first_colour() {
        let mut desk = Desk::new();
        let dyes = HairDesign::DYES;
        desk.press(UiAction::SetHaircut(Haircut::SleekBob));
        desk.press(UiAction::SetTint(Tint::Hair, 6));
        desk.press(UiAction::EditTint(Tint::Tips));
        assert!(desk.0.edit_tips);
        assert_eq!(desk.0.deform.hair.fade, 0.0);
        let hair = desk.press(UiAction::SetTint(Tint::Tips, 8)).hair;
        assert!(hair.tip_color == dyes[8] && hair.fade > 0.3);
        // From here on the reach of the colour is in the hands of the user.
        desk.drag(SliderId::Hair(HairMeasure::Fade), 0.0);
        desk.drag(SliderId::Hair(HairMeasure::Streaks), 0.25);
        desk.press(UiAction::SetTint(Tint::Tips, 9));
        for cut in Haircut::ALL {
            let p = desk.press(UiAction::SetHaircut(cut));
            assert!(p.hair.cut_like(&HairDesign::haircut(cut)));
            assert_eq!(p.hair.tip_color, dyes[9]);
            assert_eq!((p.hair.fade, p.hair.streaks), (0.0, 0.25));
            assert_eq!(p.hair_color_linear[..3], dyes[6]);
        }
        // There are only so many ready colours.
        let before = desk.0.deform.clone();
        assert_eq!(*desk.press(UiAction::SetTint(Tint::Hair, 200)), before);
    }

    #[test]
    fn a_mixed_colour_keeps_its_hue_through_grey_and_black() {
        let mut desk = Desk::new();
        for tint in [Tint::Hair, Tint::Tips, Tint::Cloth(Dye::Shoes)] {
            let slider = |channel| SliderId::Tint(tint, channel);
            let shown = |p: &CausalDeformParams| {
                let [r, g, b, _] = p.hair_color_linear;
                color::to_display(match tint {
                    Tint::Hair => [r, g, b],
                    Tint::Tips => p.hair.tip_color,
                    Tint::Cloth(part) => p.closet.dye(part),
                })
            };
            let hue = UiAction::SetSlider(slider(Channel::Hue), 0.0, 360.0);
            desk.0.apply_action(hue, 210.0 / 360.0);
            desk.drag(slider(Channel::Saturation), 0.8);
            let blue = shown(desk.drag(slider(Channel::Value), 0.6));
            assert!(near(color::to_hsv(blue), [210.0, 0.8, 0.6], 0.1));

            let grey = shown(desk.drag(slider(Channel::Saturation), 0.0));
            assert!(near(grey, [0.6; 3], 0.01), "{grey:?}");
            let again = shown(desk.drag(slider(Channel::Saturation), 0.8));
            assert!(near(again, blue, 0.01), "{again:?}");
            let black = shown(desk.drag(slider(Channel::Value), 0.0));
            assert!(near(black, [0.0; 3], 0.03), "{black:?}");
            let again = shown(desk.drag(slider(Channel::Value), 0.6));
            assert!(near(again, blue, 0.01), "{again:?}");
            // The end of the slider is still a colour next to red, and the
            // knob does not jump to the other end.
            desk.0.apply_action(hue, 1.0);
            let end = color::to_hsv(shown(&desk.0.deform))[0];
            assert!(end > 355.0, "{end}");
        }
    }

    #[test]
    fn touching_the_closet_dresses_either_figure_in_it() {
        for gender in [CharacterGender::Female, CharacterGender::Male] {
            let mut desk = Desk::new();
            assert!(desk
                .press(UiAction::SelectGender(gender))
                .closet()
                .is_none());
            let mut c = desk.0.deform.closet;
            let mut check = |action, edit: fn(&mut Closet)| {
                edit(&mut c);
                assert_eq!(desk.press(action).closet(), Some(&c), "{action:?}");
            };
            check(UiAction::Wear(Item::Shoes(Shoes::Boots)), |c| {
                c.shoes = Shoes::Boots;
            });
            check(UiAction::Wear(Item::Top(Top::Hoodie)), |c| {
                c.top = Top::Hoodie;
            });
            check(UiAction::Wear(Item::Bottom(Bottom::Jeans)), |c| {
                c.bottom = Bottom::Jeans;
            });
            check(UiAction::Wear(Item::Socks(Socks::Knee)), |c| {
                c.socks = Socks::Knee;
            });
            check(UiAction::Wear(Item::Hat(Headwear::Beret)), |c| {
                c.hat = Headwear::Beret;
            });
            check(UiAction::Wear(Item::TopPrint(Print::Plaid)), |c| {
                c.prints[0] = Print::Plaid;
            });
            check(UiAction::Wear(Item::BottomPrint(Print::Stripes)), |c| {
                c.prints[1] = Print::Stripes;
            });
            for _ in 0..2 {
                check(UiAction::ToggleTucked, |c| c.tucked = !c.tucked);
            }
        }
    }

    #[test]
    fn wrists_measures_and_dyes_change_one_thing_each() {
        let mut desk = Desk::new();
        // A costume and separate garments make room.
        desk.press(UiAction::ApplyPreset("female_camellia"));
        let mut c = Closet::outfit(Outfit::Street);
        let p = desk.press(UiAction::ChooseOutfit(Outfit::Street));
        assert_eq!(p.closet(), Some(&c));
        assert!(!p.wardrobe.pieces.contains(&true));

        c.wrists = [Wrist::Beads, Wrist::Watch];
        for (right, wrist) in [(false, Wrist::Beads), (true, Wrist::Watch)] {
            desk.press(UiAction::EditHand(right));
            desk.press(UiAction::Wear(Item::Wrist(wrist)));
        }
        assert_eq!(desk.0.deform.closet, c);
        desk.drag(SliderId::Closet(ClosetMeasure::Fit), 0.9);
        desk.drag(SliderId::Closet(ClosetMeasure::Length), -0.5);
        desk.drag(SliderId::Closet(ClosetMeasure::Sleeves), 0.3);
        desk.drag(SliderId::Closet(ClosetMeasure::Ease), -0.2);
        desk.drag(SliderId::Closet(ClosetMeasure::Drop), 0.6);
        let now = desk.0.deform.closet;
        let measures = [now.fit, now.length, now.sleeves, now.ease, now.drop];
        for (is, set) in measures.into_iter().zip([0.9, -0.5, 0.3, -0.2, 0.6]) {
            assert!((is - set).abs() < 1e-5, "{is} for {set}");
        }
        for (i, &part) in Dye::ALL.iter().enumerate() {
            desk.press(UiAction::EditTint(Tint::Cloth(part)));
            assert_eq!(desk.0.edit_dye, part);
            let before = desk.0.deform.closet.dyes;
            let fresh = Closet::FABRICS
                .iter()
                .position(|f| !before.contains(f))
                .unwrap();
            let after = desk
                .press(UiAction::SetTint(Tint::Cloth(part), fresh as u8))
                .closet
                .dyes;
            for k in 0..before.len() {
                assert_eq!(before[k] != after[k], k == i, "{part:?} {k}");
            }
        }
    }

    #[test]
    fn own_hair_and_clothes_come_along_to_the_other_figure() {
        let mut desk = Desk::new();
        desk.press(UiAction::SetHaircut(Haircut::Wolf));
        desk.press(UiAction::SetTint(Tint::Hair, 6));
        let own = desk.press(UiAction::ChooseOutfit(Outfit::Street)).clone();
        for gender in [CharacterGender::Male, CharacterGender::Female] {
            let p = desk.press(UiAction::SelectGender(gender));
            assert_eq!((p.hair_style, p.hair), (OWN, own.hair));
            assert_eq!(p.hair_color_linear, own.hair_color_linear);
            assert_eq!(p.closet(), own.closet());
            assert!(p.design.adult && !p.design.drawn);
        }
        // Ready hair stays with the figure it was cut for.
        desk.press(UiAction::SetHairStyle(3));
        assert_eq!(
            desk.press(UiAction::SelectGender(CharacterGender::Male))
                .hair_style,
            HairDesign::CROP
        );
    }

    #[test]
    fn a_ready_character_walks_on_as_an_adult_and_stays_editable() {
        let mut desk = Desk::new();
        desk.press(UiAction::SelectGender(CharacterGender::Male));
        desk.press(UiAction::ApplyPreset("female_camellia"));
        for &kind in Outfit::ALL {
            desk.press(UiAction::Navigate(AppScreen::Presets));
            let p = desk.press(UiAction::Meet(kind)).clone();
            assert_eq!(p, CausalDeformParams::everyday(kind));
            assert_eq!(desk.0.overrides.rig.gender, CharacterGender::Female);
            assert_eq!(desk.0.screen, AppScreen::Workspace);
            assert_eq!(desk.0.workspace_tab, WorkspaceLayerTab::L3Appearance);
            assert_eq!(desk.0.sub_tabs[desk.0.workspace_tab as usize], CLOSET_PAGE);
            desk.press(UiAction::SetBust(BustPreset::Small));
            let p = desk.press(UiAction::Wear(Item::Hat(Headwear::Beanie)));
            assert_eq!(p.bust_preset(), Some(BustPreset::Small));
            assert_eq!(p.closet.hat, Headwear::Beanie);
        }
    }

    #[test]
    fn pupil_decoration_does_not_change_body_sculpt() {
        let mut desk = Desk::new();
        for gender in [CharacterGender::Male, CharacterGender::Female] {
            desk.press(UiAction::Navigate(AppScreen::NewCharacter));
            desk.press(UiAction::SelectGender(gender));
            for motif in Motif::ALL {
                let p = desk.press(UiAction::SetMotif(motif));
                assert_eq!(p.motif, motif);
                assert_eq!(p.resolved().bust_size, p.bust_size, "{motif:?}");
            }
        }
        desk.press(UiAction::Illustrate(Scheme::Peony));
        for motif in Motif::ALL {
            let p = desk.press(UiAction::SetMotif(motif));
            assert_eq!(p.resolved().bust_size, p.bust_size);
        }
    }

    #[test]
    fn a_hair_palette_colours_whatever_hair_is_worn() {
        let mut desk = Desk::new();
        desk.press(UiAction::SelectGender(CharacterGender::Female));
        for (style, scheme) in [1, 2, 3, OWN].into_iter().zip(Scheme::ALL) {
            desk.press(UiAction::SetHairStyle(style));
            let action = UiAction::SetScheme { hair: true, scheme };
            let p = desk.press(action);
            let [r, g, b, _] = p.hair_color_linear;
            let wanted = color::to_linear(scheme.swatches()[1]);
            assert_eq!(([r, g, b], p.hair_style), (wanted, style));
        }
        // A bare head gets hair to dye, sculpted locks keep their palette.
        desk.press(UiAction::SetHairStyle(0));
        for action in [UiAction::SetHairColorPreset(3), UiAction::SetHairStyle(4)] {
            assert_ne!(desk.press(action).hair_style, 0);
        }
        let worn = desk.0.deform.hair_color_linear;
        let scheme = Scheme::Iris;
        let p = desk.press(UiAction::SetScheme { hair: true, scheme });
        assert_eq!((p.design.hair, p.hair_color_linear), (scheme, worn));
        assert_eq!(p.hair_style, CausalDeformParams::SCULPTED_HAIR);
    }

    #[test]
    fn choosing_teeth_brings_back_the_drawn_mouth() {
        let mut desk = Desk::new();
        for gender in [CharacterGender::Female, CharacterGender::Male] {
            desk.press(UiAction::SelectGender(gender));
            for drawn in [true, false] {
                if !drawn {
                    desk.press(UiAction::ToggleDrawnFace);
                }
                assert_eq!(desk.0.deform.design.is_drawn(), drawn);
                for teeth in Teeth::ALL {
                    let design = desk.press(UiAction::SetTeeth(teeth)).design;
                    assert!(design.teeth == teeth && design.adult && !design.drawn);
                }
            }
        }
    }
}
