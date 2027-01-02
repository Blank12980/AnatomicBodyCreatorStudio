use super::{tr, AppScreen, CausalDeformParams, StudioApp, WorkspaceLayerTab};
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, TryRecvError},
};
use studio_anatomy::blender_asset::atelier::Wardrobe;
use studio_anatomy::blender_asset::linea::{Dynamics, Look, Print, Slot};
use studio_ui::diegetic::fitting::{Choice, Measure, State, ATLAS_PAGE, COLORS, LINEA_PAGE};

type Job = Receiver<Result<Print, String>>;
pub(super) struct Desk {
    pub slot: Slot,
    previous: Option<(u8, Wardrobe)>,
    loading: Option<(Slot, u8, Job)>,
}
impl Default for Desk {
    fn default() -> Self {
        Self {
            slot: Slot::Top,
            previous: None,
            loading: None,
        }
    }
}

impl Desk {
    pub(super) fn end_preview(&mut self, p: &mut CausalDeformParams) {
        if p.linea.anatomy.enabled && p.outfit_style == 0 {
            if let Some((style, wardrobe)) = self.previous {
                p.outfit_style = style;
                p.wardrobe.pieces = wardrobe.pieces;
                p.wardrobe.painted = wardrobe.painted;
            }
        }
        self.previous = None;
        p.linea.anatomy.enabled = false;
        p.linea.offsets = Default::default();
    }
}

fn tint(i: usize) -> [f32; 3] {
    let [r, g, b, _] = COLORS[i];
    studio_math::color::to_linear([r, g, b].map(|c| f32::from(c) / 255.))
}

fn decode(path: PathBuf) -> Result<Print, String> {
    use std::io::Read;
    let mut bytes = Vec::new();
    let file = std::fs::File::open(&path).map_err(|e| e.to_string())?;
    const MAX: u64 = 16 * 1024 * 1024;
    file.take(MAX + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX {
        return Err("Image exceeds 16 MiB".into());
    }
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(96 << 20);
    reader.limits(limits);
    let image = reader.decode().map_err(|e| e.to_string())?;
    let size = Print::SIDE as u32;
    let pixels = image
        .resize_exact(size, size, image::imageops::FilterType::Triangle)
        .into_rgba8();
    Print::from_rgba(pixels.pixels().map(|px| px.0).collect())
        .ok_or_else(|| "Invalid print dimensions".into())
}

#[test]
fn linea_print_decodes_catalog_webp_and_rejects_invalid_inputs() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let photo = dir.join("../../assets/wardrobe/catalog/F22.webp");
    let first = decode(photo.clone()).unwrap();
    assert_eq!(first, decode(photo).unwrap());
    assert!(decode(dir.join("Cargo.toml")).is_err());
    assert!(decode(dir.join("missing-image.webp")).is_err());
}

impl StudioApp {
    fn fitting_page(&self, page: u8) -> bool {
        self.screen == AppScreen::Workspace
            && self.workspace_tab == WorkspaceLayerTab::L3Appearance
            && self.sub_tabs[self.workspace_tab as usize] == page
    }
    pub(super) fn fitting_state(&self) -> State {
        let slot = self.fitting.slot;
        let f = &self.deform.linea;
        State {
            slot,
            look: f.look,
            anatomy: f.anatomy,
            visible: self.deform.atlas_visible(),
            printed: f.prints[slot as usize].is_some(),
            tint: (0..COLORS.len()).find(|&i| Some(tint(i)) == f.look.tint[slot as usize]),
        }
    }

    pub(super) fn guard_fitting(&mut self) {
        if !self.deform.linea.anatomy.enabled {
            self.fitting.previous = None;
        }
        if !self.deform.atlas_visible() {
            self.deform.linea.offsets = Default::default();
        }
    }

    pub(super) fn fit_choice(&mut self, choice: Choice) {
        use Choice::*;
        let studio = CausalDeformParams::LINEA;
        let linea_page = self.fitting_page(LINEA_PAGE);
        let atlas_page = self.fitting_page(ATLAS_PAGE);
        let f = &mut self.fitting;
        let p = &mut self.deform;
        match choice {
            Enable if atlas_page && !p.linea.anatomy.enabled => {
                f.previous = Some((p.outfit_style, p.wardrobe));
                p.linea.anatomy.enabled = true;
                p.choose_outfit(0);
            }
            Reveal if atlas_page && p.linea.anatomy.enabled => {
                if p.outfit_style != 0 {
                    f.previous = Some((p.outfit_style, p.wardrobe));
                }
                p.choose_outfit(0);
            }
            Disable => f.end_preview(p),
            Reset if atlas_page => {
                p.linea.anatomy = Dynamics {
                    enabled: p.linea.anatomy.enabled,
                    ..Default::default()
                }
            }
            Enable | Reveal | Reset => return,
            Pick(slot) => {
                f.slot = slot;
                return;
            }
            _ if !linea_page => return,
            _ => {
                if p.outfit_style != studio {
                    p.choose_outfit(studio);
                    p.linea.look = Look::default();
                    p.linea.prints = Default::default();
                }
                match choice {
                    UnderwearTop(forward) => p.linea.look.cycle_underwear_top(forward),
                    Next(slot, forward) => {
                        f.slot = slot;
                        p.linea.look.cycle(slot, forward);
                        p.linea.prints[slot as usize] = None;
                    }
                    Remove(slot) => {
                        f.slot = slot;
                        p.linea.look.set(slot, 0);
                        p.linea.prints[slot as usize] = None;
                    }
                    Casual | Clear => {
                        f.slot = Slot::Top;
                        p.linea.look = if choice == Casual {
                            Look::casual()
                        } else {
                            Look::default()
                        };
                        p.linea.prints = Default::default();
                    }
                    Mono => {
                        f.slot = Slot::Top;
                        p.linea.look.set(Slot::Top, 22);
                        p.linea.prints[0] = None;
                    }
                    Dye(index) => {
                        p.linea.look.tint[f.slot as usize] =
                            index.filter(|&i| i < COLORS.len()).map(tint)
                    }
                    RemovePrint => p.linea.prints[f.slot as usize] = None,
                    _ => unreachable!("handled above"),
                }
            }
        }
        self.dirty_character = true;
        self.reset_temporal_next = true;
    }

    pub(super) fn fit_measure(&mut self, m: Measure, v: f32) {
        if !v.is_finite() {
            return;
        }
        let fit = &mut self.deform.linea;
        let a = &mut fit.anatomy;
        match m {
            Measure::Pull if fit.look.can_pull() => fit.look.pull = v.clamp(0., 1.),
            Measure::Pull => (),
            Measure::Influence => a.influence = v.clamp(0., 1.),
            Measure::Stiffness => a.stiffness = v.clamp(0.55, 2.),
            Measure::Damping => a.damping = v.clamp(0.64, 1.35),
            Measure::Gravity => a.gravity = v.clamp(0., 1.),
        }
    }

    pub(super) fn import_print(&mut self, path: PathBuf) {
        let slot = self.fitting.slot;
        let item = self.deform.linea.look.item(slot);
        if !self.fitting_page(LINEA_PAGE)
            || self.deform.outfit_style != CausalDeformParams::LINEA
            || item == 0
        {
            self.status_line = tr(
                self.language,
                "Выберите вещь на странице LINEA",
                "Select a garment on the LINEA page",
            )
            .into();
            return;
        }
        if self.fitting.loading.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.fitting.loading = Some((slot, item, rx));
        self.status_line = tr(self.language, "Загрузка текстуры", "Loading print").into();
        std::thread::spawn(move || {
            if tx.send(decode(path)).is_err() {
                tracing::debug!("Print target was closed");
            }
        });
    }
    pub(super) fn poll_print(&mut self) {
        let Some((slot, item, rx)) = &self.fitting.loading else {
            return;
        };
        let result = match rx.try_recv() {
            Ok(value) => value,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("Image worker stopped".into()),
        };
        self.status_line = match result {
            Ok(image)
                if self.deform.outfit_style == CausalDeformParams::LINEA
                    && self.deform.linea.look.item(*slot) == *item =>
            {
                self.deform.linea.prints[*slot as usize] = Some(image);
                self.dirty_character = true;
                tr(self.language, "Текстура нанесена", "Print applied").into()
            }
            Ok(_) => tr(self.language, "Вещь уже изменена", "Garment changed").into(),
            Err(e) => format!(
                "{} · {e}",
                tr(self.language, "Ошибка текстуры", "Print error")
            ),
        };
        self.fitting.loading = None;
    }
}
