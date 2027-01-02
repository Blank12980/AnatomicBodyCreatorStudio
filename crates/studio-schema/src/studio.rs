use serde::{Deserialize, Serialize};

use crate::SchemaError;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum StyleProfile {
    #[default]
    Anime,
    Real,
}

impl StyleProfile {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Anime => "Anime",
            Self::Real => "Real",
        }
    }
}

/// Four built-in studio themes controlling UI chrome, backdrop, and spatial floor grid colors.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum StudioThemeMode {
    #[default]
    Dark,
    Light,
    DarkHighContrast,
    LightHighContrast,
}

impl StudioThemeMode {
    pub const ALL: [Self; 4] = [
        Self::Dark,
        Self::Light,
        Self::DarkHighContrast,
        Self::LightHighContrast,
    ];

    #[must_use]
    pub const fn label_ru(self) -> &'static str {
        match self {
            Self::Dark => "Тёмная",
            Self::Light => "Светлая",
            Self::DarkHighContrast => "Тёмн. контр.",
            Self::LightHighContrast => "Светл. контр.",
        }
    }

    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::DarkHighContrast,
            Self::DarkHighContrast => Self::LightHighContrast,
            Self::LightHighContrast => Self::Dark,
        }
    }
}

/// Restrained studio accent presets (no neon/purple glow).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum AccentPreset {
    #[default]
    Verdigris,
    Cobalt,
    Terracotta,
    Ochre,
    Indigo,
}

impl AccentPreset {
    pub const ALL: [Self; 5] = [
        Self::Verdigris,
        Self::Cobalt,
        Self::Terracotta,
        Self::Ochre,
        Self::Indigo,
    ];

    #[must_use]
    pub const fn label_ru(self) -> &'static str {
        match self {
            Self::Verdigris => "Вердигри",
            Self::Cobalt => "Кобальт",
            Self::Terracotta => "Терракота",
            Self::Ochre => "Охра",
            Self::Indigo => "Индиго",
        }
    }

    #[must_use]
    pub const fn hex_for_theme(self, mode: StudioThemeMode) -> &'static str {
        match (self, mode) {
            (Self::Verdigris, StudioThemeMode::Dark) => "#74BCA4",
            (Self::Verdigris, StudioThemeMode::Light) => "#1F6B56",
            (Self::Verdigris, StudioThemeMode::DarkHighContrast) => "#88E0C2",
            (Self::Verdigris, StudioThemeMode::LightHighContrast) => "#0E4D3C",

            (Self::Cobalt, StudioThemeMode::Dark) => "#78A9D6",
            (Self::Cobalt, StudioThemeMode::Light) => "#245C90",
            (Self::Cobalt, StudioThemeMode::DarkHighContrast) => "#95C9FF",
            (Self::Cobalt, StudioThemeMode::LightHighContrast) => "#0F3D6B",

            (Self::Terracotta, StudioThemeMode::Dark) => "#DF8472",
            (Self::Terracotta, StudioThemeMode::Light) => "#A34132",
            (Self::Terracotta, StudioThemeMode::DarkHighContrast) => "#FF9F8C",
            (Self::Terracotta, StudioThemeMode::LightHighContrast) => "#7D2316",

            (Self::Ochre, StudioThemeMode::Dark) => "#D6AE5A",
            (Self::Ochre, StudioThemeMode::Light) => "#8B6016",
            (Self::Ochre, StudioThemeMode::DarkHighContrast) => "#FFD670",
            (Self::Ochre, StudioThemeMode::LightHighContrast) => "#684200",

            (Self::Indigo, StudioThemeMode::Dark) => "#8698CE",
            (Self::Indigo, StudioThemeMode::Light) => "#3A4E85",
            (Self::Indigo, StudioThemeMode::DarkHighContrast) => "#A6B8F2",
            (Self::Indigo, StudioThemeMode::LightHighContrast) => "#233463",
        }
    }
}

/// Customizable accent color configuration supporting curated presets or arbitrary `#RRGGBB`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccentConfig {
    pub preset: AccentPreset,
    pub custom_hex: Option<String>,
}

impl AccentConfig {
    #[must_use]
    pub fn resolve_hex(&self, mode: StudioThemeMode) -> &str {
        if let Some(hex) = self.custom_hex.as_deref() {
            if hex_to_srgb_rgb(hex).is_ok() {
                return hex;
            }
        }
        self.preset.hex_for_theme(mode)
    }
}

/// Studio background source composited behind the transparent 3D viewport.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum BackgroundSource {
    #[default]
    None,
    Image,
    Video,
}

impl BackgroundSource {
    #[must_use]
    pub const fn label_ru(self) -> &'static str {
        match self {
            Self::None => "Нет",
            Self::Image => "Изображение",
            Self::Video => "Видео",
        }
    }

    #[must_use]
    pub const fn gpu_code(self) -> f32 {
        match self {
            Self::None => 0.0,
            Self::Image => 1.0,
            Self::Video => 2.0,
        }
    }
}

/// Customizable 3D viewport background settings (base color always inherits active theme).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ViewportBackgroundConfig {
    pub source: BackgroundSource,
    pub image_preset: String,
    pub media_path: Option<String>,
    pub opacity: f32,
    pub blur_px: f32,
    pub dim: f32,
}

impl Default for ViewportBackgroundConfig {
    fn default() -> Self {
        Self {
            source: BackgroundSource::None,
            image_preset: "atelier".to_owned(),
            media_path: None,
            opacity: 0.65,
            blur_px: 8.0,
            dim: 0.28,
        }
    }
}

/// Non-destructive 5-stage UX workflow (`1 Чертёж → 2 Скелет → 3 Мышцы → 4 Кожа → 5 Образ`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum UxStage {
    #[default]
    Drafting1,
    Skeleton2,
    Muscles3,
    Skin4,
    Look5,
}

impl UxStage {
    pub const ALL: [Self; 5] = [
        Self::Drafting1,
        Self::Skeleton2,
        Self::Muscles3,
        Self::Skin4,
        Self::Look5,
    ];

    #[must_use]
    pub const fn label_ru(self) -> &'static str {
        match self {
            Self::Drafting1 => "1 Чертёж",
            Self::Skeleton2 => "2 Скелет",
            Self::Muscles3 => "3 Мышцы",
            Self::Skin4 => "4 Кожа",
            Self::Look5 => "5 Образ",
        }
    }

    #[must_use]
    pub const fn default_peeler(self) -> f32 {
        match self {
            Self::Drafting1 => 0.0,
            Self::Skeleton2 => 0.14,
            Self::Muscles3 => 0.48,
            Self::Skin4 => 0.78,
            Self::Look5 => 1.0,
        }
    }
}

/// Horizontal cross-section slice highlighted in Stage 1 Smart Top View.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum DraftingSliceLevel {
    #[default]
    Shoulders,
    Chest,
    Waist,
    Hips,
}

impl DraftingSliceLevel {
    pub const ALL: [Self; 4] = [Self::Shoulders, Self::Chest, Self::Waist, Self::Hips];

    #[must_use]
    pub const fn label_ru(self) -> &'static str {
        match self {
            Self::Shoulders => "Плечи",
            Self::Chest => "Грудь",
            Self::Waist => "Талия",
            Self::Hips => "Таз",
        }
    }
}

/// Built-in Anime MVP hairstyles with chain spring-bone physics.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum HairstylePreset {
    #[default]
    LongStraight,
    TwinTailBob,
}

impl HairstylePreset {
    pub const ALL: [Self; 2] = [Self::LongStraight, Self::TwinTailBob];

    #[must_use]
    pub const fn label_ru(self) -> &'static str {
        match self {
            Self::LongStraight => "Длинные прямые",
            Self::TwinTailBob => "Каре / хвостики",
        }
    }
}

/// Built-in starter outfits auto-fitted to canonical skin rings.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum OutfitPreset {
    None,
    #[default]
    StudioTunicShorts,
}

impl OutfitPreset {
    pub const ALL: [Self; 2] = [Self::None, Self::StudioTunicShorts];

    #[must_use]
    pub const fn label_ru(self) -> &'static str {
        match self {
            Self::None => "Без одежды",
            Self::StudioTunicShorts => "Студийный комплект",
        }
    }
}

/// Full 4-theme studio color palette tokens (UI, spatial backdrop, and floor grid).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioThemePalette {
    // Legacy compatibility fields used by existing shaders & UI widgets:
    pub bg: &'static str,
    pub floor_back: &'static str,
    pub floor_grid: &'static str,
    pub verify_grid: &'static str,
    pub badge_bg: &'static str,
    pub badge_border: &'static str,
    pub badge_ink: &'static str,
    pub badge_muted: &'static str,
    pub badge_bar: &'static str,
    // Extended Atelier Drafting Instrument tokens:
    pub frame: &'static str,
    pub canvas: &'static str,
    pub surface: &'static str,
    pub elevated: &'static str,
    pub inset: &'static str,
    pub ink_primary: &'static str,
    pub ink_secondary: &'static str,
    pub ink_tertiary: &'static str,
    pub ink_muted: &'static str,
    pub border_subtle: &'static str,
    pub border_default: &'static str,
    pub border_emphasis: &'static str,
    pub accent: &'static str,
    pub tension: &'static str,
    pub axis_cobalt: &'static str,
    pub caution: &'static str,
    pub pass: &'static str,
    pub is_light: bool,
    pub is_high_contrast: bool,
}

impl StudioThemePalette {
    pub const DARK: Self = Self {
        bg: "#121615",
        floor_back: "#171D1B",
        floor_grid: "#313E39",
        verify_grid: "#74BCA4",
        badge_bg: "#171D1B",
        badge_border: "#313E39",
        badge_ink: "#E5ECE9",
        badge_muted: "#75857E",
        badge_bar: "#74BCA4",
        frame: "#0E1211",
        canvas: "#121615",
        surface: "#171D1B",
        elevated: "#1E2623",
        inset: "#0E1211",
        ink_primary: "#E5ECE9",
        ink_secondary: "#A6B4AE",
        ink_tertiary: "#75857E",
        ink_muted: "#505E58",
        border_subtle: "#242E2A",
        border_default: "#313E39",
        border_emphasis: "#495B54",
        accent: "#74BCA4",
        tension: "#D96E5E",
        axis_cobalt: "#6FA0C9",
        caution: "#D4A54B",
        pass: "#5EBA8C",
        is_light: false,
        is_high_contrast: false,
    };

    pub const LIGHT: Self = Self {
        bg: "#F2F0E9",
        floor_back: "#EAE7DE",
        floor_grid: "#9DA6A0",
        verify_grid: "#1F6B56",
        badge_bg: "#EAE7DE",
        badge_border: "#CBC6B8",
        badge_ink: "#171D1B",
        badge_muted: "#5C6B65",
        badge_bar: "#1F6B56",
        frame: "#161B1A",
        canvas: "#F2F0E9",
        surface: "#EAE7DE",
        elevated: "#F7F5EF",
        inset: "#E2DED3",
        ink_primary: "#171D1B",
        ink_secondary: "#43504B",
        ink_tertiary: "#5C6B65",
        ink_muted: "#8B9792",
        border_subtle: "#D6D1C4",
        border_default: "#CBC6B8",
        border_emphasis: "#9DA6A0",
        accent: "#1F6B56",
        tension: "#B24435",
        axis_cobalt: "#3B6C94",
        caution: "#8F6418",
        pass: "#24684B",
        is_light: true,
        is_high_contrast: false,
    };

    pub const DARK_HIGH_CONTRAST: Self = Self {
        bg: "#050706",
        floor_back: "#0B0F0D",
        floor_grid: "#6C7E77",
        verify_grid: "#88E0C2",
        badge_bg: "#0B0F0D",
        badge_border: "#6C7E77",
        badge_ink: "#FFFFFF",
        badge_muted: "#C4D2CD",
        badge_bar: "#88E0C2",
        frame: "#000000",
        canvas: "#050706",
        surface: "#0B0F0D",
        elevated: "#131A17",
        inset: "#020303",
        ink_primary: "#FFFFFF",
        ink_secondary: "#E2ECE8",
        ink_tertiary: "#C4D2CD",
        ink_muted: "#8CA099",
        border_subtle: "#394742",
        border_default: "#6C7E77",
        border_emphasis: "#97ABA3",
        accent: "#88E0C2",
        tension: "#FF8C7A",
        axis_cobalt: "#8AC4FF",
        caution: "#FFD166",
        pass: "#7CE8AE",
        is_light: false,
        is_high_contrast: true,
    };

    pub const LIGHT_HIGH_CONTRAST: Self = Self {
        bg: "#FAF9F5",
        floor_back: "#F2F0E8",
        floor_grid: "#54615C",
        verify_grid: "#0E4D3C",
        badge_bg: "#F2F0E8",
        badge_border: "#54615C",
        badge_ink: "#090B0A",
        badge_muted: "#2F3A35",
        badge_bar: "#0E4D3C",
        frame: "#090B0A",
        canvas: "#FAF9F5",
        surface: "#F2F0E8",
        elevated: "#FFFFFF",
        inset: "#E6E3D8",
        ink_primary: "#090B0A",
        ink_secondary: "#1A211E",
        ink_tertiary: "#2F3A35",
        ink_muted: "#54615C",
        border_subtle: "#8E9994",
        border_default: "#54615C",
        border_emphasis: "#242E2A",
        accent: "#0E4D3C",
        tension: "#8F1D14",
        axis_cobalt: "#124878",
        caution: "#704800",
        pass: "#0E5A35",
        is_light: true,
        is_high_contrast: true,
    };

    #[must_use]
    pub const fn for_mode(mode: StudioThemeMode) -> Self {
        match mode {
            StudioThemeMode::Dark => Self::DARK,
            StudioThemeMode::Light => Self::LIGHT,
            StudioThemeMode::DarkHighContrast => Self::DARK_HIGH_CONTRAST,
            StudioThemeMode::LightHighContrast => Self::LIGHT_HIGH_CONTRAST,
        }
    }
}

/// Parses `#RRGGBB` into sRGB `[u8; 3]`.
pub fn hex_to_srgb_rgb(hex: &str) -> Result<[u8; 3], SchemaError> {
    let trimmed = hex.strip_prefix('#').unwrap_or(hex);
    if trimmed.len() != 6 || !trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(SchemaError::InvalidHexColor(hex.to_owned()));
    }
    let r = u8::from_str_radix(&trimmed[0..2], 16)
        .map_err(|_| SchemaError::InvalidHexColor(hex.to_owned()))?;
    let g = u8::from_str_radix(&trimmed[2..4], 16)
        .map_err(|_| SchemaError::InvalidHexColor(hex.to_owned()))?;
    let b = u8::from_str_radix(&trimmed[4..6], 16)
        .map_err(|_| SchemaError::InvalidHexColor(hex.to_owned()))?;
    Ok([r, g, b])
}

/// Converts `#RRGGBB` into linear RGBA `[f32; 4]` suitable for GPU shader uniforms.
pub fn hex_to_linear_rgba(hex: &str, alpha: f32) -> Result<[f32; 4], SchemaError> {
    let [r, g, b] = hex_to_srgb_rgb(hex)?;
    Ok([
        srgb_channel_to_linear(r),
        srgb_channel_to_linear(g),
        srgb_channel_to_linear(b),
        alpha,
    ])
}

fn srgb_channel_to_linear(c: u8) -> f32 {
    let s = f32::from(c) / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

/// Computes WCAG 2.1 relative luminance for `#RRGGBB`.
pub fn relative_luminance_hex(hex: &str) -> Result<f32, SchemaError> {
    let lin = hex_to_linear_rgba(hex, 1.0)?;
    Ok(0.2126 * lin[0] + 0.7152 * lin[1] + 0.0722 * lin[2])
}

/// Computes WCAG contrast ratio (`1.0..21.0`) between two `#RRGGBB` colors.
pub fn contrast_ratio_hex(a: &str, b: &str) -> Result<f32, SchemaError> {
    let la = relative_luminance_hex(a)?;
    let lb = relative_luminance_hex(b)?;
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    Ok((hi + 0.05) / (lo + 0.05))
}

/// Picks highest-contrast foreground ink (`#090B0A` vs `#FAF9F5`) for an arbitrary accent color.
#[must_use]
pub fn pick_accent_ink_hex(accent_hex: &str) -> &'static str {
    const DARK: &str = "#090B0A";
    const LIGHT: &str = "#FAF9F5";
    let c_dark = contrast_ratio_hex(accent_hex, DARK).unwrap_or(1.0);
    let c_light = contrast_ratio_hex(accent_hex, LIGHT).unwrap_or(1.0);
    if c_dark >= c_light {
        DARK
    } else {
        LIGHT
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum QualityPreset {
    Low,
    Medium,
    #[default]
    High,
    Ultra,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct QualitySettings {
    pub preset: QualityPreset,
    pub xpbd_substeps: u32,
    pub rcas_strength: f32,
    pub outline_scale: f32,
    pub shadow_resolution: u32,
    pub render_scale: f32,
}

/// Full native DX12 render pipeline parameters derived from a `QualityPreset`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QualityPipelineProfile {
    pub render_scale: f32,
    pub shadow_resolution: u32,
    pub gtao_scale: f32,
    pub gtao_slices: u32,
    pub gtao_steps: u32,
    pub gtao_intensity: f32,
    pub contact_steps: u32,
    pub contact_strength: f32,
    pub ssr_scale: f32,
    pub ssr_steps: u32,
    pub ssr_binary_steps: u32,
    pub ssr_max_roughness: f32,
    pub ssr_strength: f32,
    pub bloom_levels: u32,
    pub bloom_strength: f32,
    pub bloom_warm_core: f32,
    pub streak_taps: u32,
    pub streak_strength: f32,
    pub oidn_passes: u32,
    pub oidn_strength: f32,
    pub dof_enabled: bool,
    pub dof_aperture: f32,
    pub dof_max_radius: f32,
    pub catmull_rom_final: bool,
    pub split_tone: bool,
    pub auto_exposure: bool,
    pub rcas_sharpness: f32,
    pub vignette: f32,
    pub ca_strength: f32,
    pub normal_maps: bool,
    pub dust_count: u32,
    pub rim_haze_strength: f32,
}

impl QualityPreset {
    pub const ALL: [Self; 4] = [Self::Low, Self::Medium, Self::High, Self::Ultra];

    #[must_use]
    pub const fn pipeline_profile(self) -> QualityPipelineProfile {
        match self {
            Self::Low => QualityPipelineProfile {
                render_scale: 0.75,
                shadow_resolution: 512,
                gtao_scale: 0.5,
                gtao_slices: 0,
                gtao_steps: 0,
                gtao_intensity: 0.0,
                contact_steps: 0,
                contact_strength: 0.0,
                ssr_scale: 0.5,
                ssr_steps: 0,
                ssr_binary_steps: 0,
                ssr_max_roughness: 0.0,
                ssr_strength: 0.0,
                bloom_levels: 0,
                bloom_strength: 0.0,
                bloom_warm_core: 0.0,
                streak_taps: 0,
                streak_strength: 0.0,
                oidn_passes: 0,
                oidn_strength: 0.0,
                dof_enabled: false,
                dof_aperture: 0.0,
                dof_max_radius: 0.0,
                catmull_rom_final: false,
                split_tone: false,
                auto_exposure: false,
                rcas_sharpness: 0.15,
                vignette: 0.08,
                ca_strength: 0.0,
                normal_maps: false,
                dust_count: 0,
                rim_haze_strength: 0.0,
            },
            Self::Medium => QualityPipelineProfile {
                render_scale: 1.0,
                shadow_resolution: 1024,
                gtao_scale: 0.5,
                gtao_slices: 2,
                gtao_steps: 4,
                gtao_intensity: 0.72,
                contact_steps: 6,
                contact_strength: 0.45,
                ssr_scale: 0.5,
                ssr_steps: 0,
                ssr_binary_steps: 0,
                ssr_max_roughness: 0.0,
                ssr_strength: 0.0,
                bloom_levels: 4,
                bloom_strength: 0.06,
                bloom_warm_core: 0.0,
                streak_taps: 0,
                streak_strength: 0.0,
                oidn_passes: 1,
                oidn_strength: 0.30,
                dof_enabled: false,
                dof_aperture: 0.0,
                dof_max_radius: 0.0,
                catmull_rom_final: false,
                split_tone: false,
                auto_exposure: true,
                rcas_sharpness: 0.30,
                vignette: 0.12,
                ca_strength: 0.0,
                normal_maps: true,
                dust_count: 0,
                rim_haze_strength: 0.0,
            },
            Self::High => QualityPipelineProfile {
                render_scale: 1.0,
                shadow_resolution: 2048,
                gtao_scale: 0.5,
                gtao_slices: 3,
                gtao_steps: 6,
                gtao_intensity: 0.88,
                contact_steps: 10,
                contact_strength: 0.65,
                ssr_scale: 0.5,
                ssr_steps: 20,
                ssr_binary_steps: 4,
                ssr_max_roughness: 0.52,
                ssr_strength: 0.52,
                bloom_levels: 5,
                bloom_strength: 0.08,
                bloom_warm_core: 0.010,
                streak_taps: 8,
                streak_strength: 0.022,
                oidn_passes: 1,
                oidn_strength: 0.44,
                dof_enabled: false,
                dof_aperture: 0.012,
                dof_max_radius: 8.0,
                catmull_rom_final: false,
                split_tone: true,
                auto_exposure: true,
                rcas_sharpness: 0.52,
                vignette: 0.16,
                ca_strength: 0.00035,
                normal_maps: true,
                dust_count: 256,
                rim_haze_strength: 0.10,
            },
            Self::Ultra => QualityPipelineProfile {
                render_scale: 1.25,
                shadow_resolution: 4096,
                gtao_scale: 1.0,
                gtao_slices: 4,
                gtao_steps: 7,
                gtao_intensity: 0.96,
                contact_steps: 14,
                contact_strength: 0.78,
                ssr_scale: 0.5,
                ssr_steps: 28,
                ssr_binary_steps: 6,
                ssr_max_roughness: 0.62,
                ssr_strength: 0.65,
                bloom_levels: 6,
                bloom_strength: 0.095,
                bloom_warm_core: 0.018,
                streak_taps: 12,
                streak_strength: 0.032,
                oidn_passes: 2,
                oidn_strength: 0.56,
                dof_enabled: true,
                dof_aperture: 0.016,
                dof_max_radius: 10.5,
                catmull_rom_final: true,
                split_tone: true,
                auto_exposure: true,
                rcas_sharpness: 0.68,
                vignette: 0.20,
                ca_strength: 0.00055,
                normal_maps: true,
                dust_count: 512,
                rim_haze_strength: 0.16,
            },
        }
    }

    #[must_use]
    pub const fn default_aa(self, style: StyleProfile) -> AaMode {
        match (self, style) {
            (Self::Low, _) => AaMode::Fxaa,
            (_, StyleProfile::Anime) => AaMode::Smaa1x,
            (_, StyleProfile::Real) => AaMode::Taa,
        }
    }

    #[must_use]
    pub const fn settings(self) -> QualitySettings {
        match self {
            Self::Low => QualitySettings {
                preset: self,
                xpbd_substeps: 2,
                rcas_strength: 0.15,
                outline_scale: 0.85,
                shadow_resolution: 512,
                render_scale: 0.75,
            },
            Self::Medium => QualitySettings {
                preset: self,
                xpbd_substeps: 3,
                rcas_strength: 0.25,
                outline_scale: 1.0,
                shadow_resolution: 1024,
                render_scale: 1.0,
            },
            Self::High => QualitySettings {
                preset: self,
                xpbd_substeps: 4,
                rcas_strength: 0.35,
                outline_scale: 1.0,
                shadow_resolution: 2048,
                render_scale: 1.0,
            },
            Self::Ultra => QualitySettings {
                preset: self,
                xpbd_substeps: 6,
                rcas_strength: 0.42,
                outline_scale: 1.1,
                shadow_resolution: 4096,
                render_scale: 1.25,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum AaMode {
    #[default]
    Smaa1x,
    Taa,
    Fxaa,
    Off,
}

impl AaMode {
    pub const ALL: [Self; 4] = [Self::Smaa1x, Self::Taa, Self::Fxaa, Self::Off];

    #[must_use]
    pub const fn gpu_code(self) -> f32 {
        match self {
            Self::Smaa1x => 0.0,
            Self::Taa => 1.0,
            Self::Fxaa => 2.0,
            Self::Off => 3.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum AspectMode {
    #[default]
    Free,
    Portrait3x4,
    Square1x1,
    Widescreen16x9,
}

/// Top-level studio navigation screen (`StartMenu` launches over the live 3D grid stage).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum AppScreen {
    #[default]
    StartMenu,
    Settings,
    NewCharacter,
    Presets,
    Workspace,
    About,
    Developer,
}

/// Active tab inside the 5-tab Settings screen.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum SettingsTab {
    #[default]
    Graphics,
    Theme,
    CameraUx,
    ExportScripts,
    LanguageSystem,
}

impl SettingsTab {
    pub const ALL: [Self; 5] = [
        Self::Graphics,
        Self::Theme,
        Self::CameraUx,
        Self::ExportScripts,
        Self::LanguageSystem,
    ];

    #[must_use]
    pub const fn label(self, lang: UiLanguage) -> &'static str {
        match (self, lang) {
            (Self::Graphics, UiLanguage::Ru) => "Графика",
            (Self::Graphics, UiLanguage::En) => "Graphics",
            (Self::Theme, UiLanguage::Ru) => "Тема и сетка",
            (Self::Theme, UiLanguage::En) => "Theme & Grid",
            (Self::CameraUx, UiLanguage::Ru) => "Камера и UX",
            (Self::CameraUx, UiLanguage::En) => "Camera & UX",
            (Self::ExportScripts, UiLanguage::Ru) => "Экспорт / Скрипты",
            (Self::ExportScripts, UiLanguage::En) => "Export / Scripts",
            (Self::LanguageSystem, UiLanguage::Ru) => "Язык и система",
            (Self::LanguageSystem, UiLanguage::En) => "Language & System",
        }
    }
}

/// Interface language.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum UiLanguage {
    #[default]
    Ru,
    En,
}

impl UiLanguage {
    pub const ALL: [Self; 2] = [Self::Ru, Self::En];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Ru => "Русский",
            Self::En => "English",
        }
    }
}

/// Base character body archetype.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum CharacterGender {
    #[default]
    Female,
    Male,
}

impl CharacterGender {
    pub const ALL: [Self; 2] = [Self::Female, Self::Male];

    #[must_use]
    pub const fn label(self, lang: UiLanguage) -> &'static str {
        match (self, lang) {
            (Self::Female, UiLanguage::Ru) => "Female (F)",
            (Self::Female, UiLanguage::En) => "Female (F)",
            (Self::Male, UiLanguage::Ru) => "Male (M)",
            (Self::Male, UiLanguage::En) => "Male (M)",
        }
    }

    #[must_use]
    pub const fn default_height_cm(self) -> u32 {
        match self {
            Self::Female => 168,
            Self::Male => 182,
        }
    }
}

/// L1 skeletal limb presence state propagated strictly to L2 muscles and L3 skin/clothing.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum LimbState {
    Absent = 0,
    Stump = 1,
    #[default]
    Full = 2,
}

impl LimbState {
    pub const ALL: [Self; 3] = [Self::Absent, Self::Stump, Self::Full];

    #[must_use]
    pub const fn label(self, lang: UiLanguage) -> &'static str {
        match (self, lang) {
            (Self::Absent, UiLanguage::Ru) => "Нет",
            (Self::Absent, UiLanguage::En) => "Absent",
            (Self::Stump, UiLanguage::Ru) => "Культя",
            (Self::Stump, UiLanguage::En) => "Stump",
            (Self::Full, UiLanguage::Ru) => "Полная",
            (Self::Full, UiLanguage::En) => "Full",
        }
    }
}

/// Viewport stage display mode inside `Workspace`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum ViewStageMode {
    #[default]
    Single,
    Triad,
    Drafting2D,
}

/// Active causal inspector tab inside `Workspace`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum WorkspaceLayerTab {
    #[default]
    L1Skeleton,
    L2Muscles,
    Face,
    L3Appearance,
    PosePhysics,
}

/// Distribution pattern for procedural facial freckles.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum FrecklePattern {
    NoseBridge = 0,
    #[default]
    CheeksAndNose = 1,
    FullFace = 2,
    SunKissed = 3,
}

impl FrecklePattern {
    pub const ALL: [Self; 4] = [
        Self::NoseBridge,
        Self::CheeksAndNose,
        Self::FullFace,
        Self::SunKissed,
    ];

    #[must_use]
    pub const fn label(self, lang: UiLanguage) -> &'static str {
        match (self, lang) {
            (Self::NoseBridge, UiLanguage::Ru) => "Переносица",
            (Self::NoseBridge, UiLanguage::En) => "Bridge",
            (Self::CheeksAndNose, UiLanguage::Ru) => "Щёки+Нос",
            (Self::CheeksAndNose, UiLanguage::En) => "Cheeks+Nose",
            (Self::FullFace, UiLanguage::Ru) => "Всё лицо",
            (Self::FullFace, UiLanguage::En) => "Full Face",
            (Self::SunKissed, UiLanguage::Ru) => "Солнечн.+",
            (Self::SunKissed, UiLanguage::En) => "Sun-Kissed",
        }
    }
}

/// Placement preset for facial beauty marks / moles.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum MolePreset {
    #[default]
    None = 0,
    UnderEye = 1,
    UpperLip = 2,
    Cheek = 3,
    Scatter = 4,
}

impl MolePreset {
    pub const ALL: [Self; 5] = [
        Self::None,
        Self::UnderEye,
        Self::UpperLip,
        Self::Cheek,
        Self::Scatter,
    ];

    #[must_use]
    pub const fn label(self, lang: UiLanguage) -> &'static str {
        match (self, lang) {
            (Self::None, UiLanguage::Ru) => "Нет",
            (Self::None, UiLanguage::En) => "None",
            (Self::UnderEye, UiLanguage::Ru) => "Под глазом",
            (Self::UnderEye, UiLanguage::En) => "Under Eye",
            (Self::UpperLip, UiLanguage::Ru) => "У губы",
            (Self::UpperLip, UiLanguage::En) => "Upper Lip",
            (Self::Cheek, UiLanguage::Ru) => "Щека",
            (Self::Cheek, UiLanguage::En) => "Cheek",
            (Self::Scatter, UiLanguage::Ru) => "Рассыпь",
            (Self::Scatter, UiLanguage::En) => "Scatter",
        }
    }
}

/// Curated facial anatomy & skin-detail archetype presets.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum FaceArchetypePreset {
    #[default]
    Canon = 0,
    SunKissedFreckles = 1,
    Aristocrat = 2,
    AnimeDoll = 3,
    SculptedReal = 4,
    HighElf = 5,
}

impl FaceArchetypePreset {
    pub const ALL: [Self; 6] = [
        Self::Canon,
        Self::SunKissedFreckles,
        Self::Aristocrat,
        Self::AnimeDoll,
        Self::SculptedReal,
        Self::HighElf,
    ];

    #[must_use]
    pub const fn label(self, lang: UiLanguage) -> &'static str {
        match (self, lang) {
            (Self::Canon, UiLanguage::Ru) => "Канон",
            (Self::Canon, UiLanguage::En) => "Canon",
            (Self::SunKissedFreckles, UiLanguage::Ru) => "Веснушки+",
            (Self::SunKissedFreckles, UiLanguage::En) => "Freckles+",
            (Self::Aristocrat, UiLanguage::Ru) => "Аристократ",
            (Self::Aristocrat, UiLanguage::En) => "Aristocrat",
            (Self::AnimeDoll, UiLanguage::Ru) => "Кукольный",
            (Self::AnimeDoll, UiLanguage::En) => "Anime Doll",
            (Self::SculptedReal, UiLanguage::Ru) => "Реализм",
            (Self::SculptedReal, UiLanguage::En) => "Sculpt Real",
            (Self::HighElf, UiLanguage::Ru) => "Эльф",
            (Self::HighElf, UiLanguage::En) => "High Elf",
        }
    }
}

/// Geometric facial anatomy sculpting parameters (all default `0.0` preserving base canon).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FaceAnatomyParams {
    // Structure / Cranium / Cheeks / Jaw / Chin
    pub forehead_height: f32,
    pub brow_ridge: f32,
    pub cheekbone_prominence: f32,
    pub cheekbone_height: f32,
    pub cheek_fullness: f32,
    pub jaw_angle: f32,
    pub chin_width: f32,
    pub chin_projection: f32,

    // Nose (11 geometric parameters)
    pub nose_length: f32,
    pub nose_projection: f32,
    pub nose_bridge_height: f32,
    pub nose_bridge_width: f32,
    pub nose_bridge_curve: f32,
    pub nose_tip_size: f32,
    pub nose_tip_upturn: f32,
    pub nose_width: f32,
    pub nostril_flare: f32,
    pub nostril_height: f32,
    pub nose_asymmetry: f32,

    // Eyes & Irises (9 geometric parameters)
    pub eye_size: f32,
    pub eye_spacing: f32,
    pub eye_height: f32,
    pub eye_depth: f32,
    pub eye_slant: f32,
    pub eye_openness: f32,
    pub eyelid_hood: f32,
    pub iris_size: f32,
    pub pupil_size: f32,

    // Eyebrows (6 geometric parameters)
    pub brow_height: f32,
    pub brow_arch: f32,
    pub brow_tilt: f32,
    pub brow_thickness: f32,
    pub brow_spacing: f32,
    pub brow_length: f32,

    // Lips & Mouth (7 geometric parameters)
    pub mouth_width: f32,
    pub mouth_height: f32,
    pub mouth_protrusion: f32,
    pub upper_lip_fullness: f32,
    pub lower_lip_fullness: f32,
    pub lip_cupids_bow: f32,
    pub mouth_corners: f32,

    // Ears (3 geometric parameters)
    pub ear_size: f32,
    pub ear_flare: f32,
    pub ear_pointed: f32,
}

impl FaceAnatomyParams {
    /// Returns `true` when all geometric face sculpting offsets are effectively zero.
    #[must_use]
    pub fn is_neutral(&self) -> bool {
        let vals = [
            self.forehead_height,
            self.brow_ridge,
            self.cheekbone_prominence,
            self.cheekbone_height,
            self.cheek_fullness,
            self.jaw_angle,
            self.chin_width,
            self.chin_projection,
            self.nose_length,
            self.nose_projection,
            self.nose_bridge_height,
            self.nose_bridge_width,
            self.nose_bridge_curve,
            self.nose_tip_size,
            self.nose_tip_upturn,
            self.nose_width,
            self.nostril_flare,
            self.nostril_height,
            self.nose_asymmetry,
            self.eye_size,
            self.eye_spacing,
            self.eye_height,
            self.eye_depth,
            self.eye_slant,
            self.eye_openness,
            self.eyelid_hood,
            self.iris_size,
            self.pupil_size,
            self.brow_height,
            self.brow_arch,
            self.brow_tilt,
            self.brow_thickness,
            self.brow_spacing,
            self.brow_length,
            self.mouth_width,
            self.mouth_height,
            self.mouth_protrusion,
            self.upper_lip_fullness,
            self.lower_lip_fullness,
            self.lip_cupids_bow,
            self.mouth_corners,
            self.ear_size,
            self.ear_flare,
            self.ear_pointed,
        ];
        vals.iter().all(|v| v.abs() <= 1e-4)
    }
}

/// Pixel-level facial skin, freckles, moles, blush, lip tint/gloss, iris & brow appearance parameters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FaceDetailParams {
    pub freckle_pattern: FrecklePattern,
    pub freckle_density: f32,
    pub freckle_intensity: f32,
    pub freckle_size: f32,
    pub freckle_spread: f32,
    pub freckle_warmth: f32,
    pub freckle_seed: f32,
    pub mole_preset: MolePreset,
    pub mole_intensity: f32,
    pub blush_intensity: f32,
    pub nose_blush: f32,
    pub under_eye_shade: f32,
    pub face_pore_detail: f32,
    pub lip_tint_strength: f32,
    pub lip_gloss: f32,
    pub lip_color_linear: [f32; 4],
    pub blush_color_linear: [f32; 4],
    pub nose_definition: f32,
    pub face_realism_shading: f32,
    pub eye_heterochromia_deg: f32,
    pub eye_saturation: f32,
    pub brow_color_linear: [f32; 4],
}

impl Default for FaceDetailParams {
    fn default() -> Self {
        Self {
            freckle_pattern: FrecklePattern::CheeksAndNose,
            freckle_density: 0.0,
            freckle_intensity: 0.62,
            freckle_size: 1.0,
            freckle_spread: 0.45,
            freckle_warmth: 0.45,
            freckle_seed: 7.0,
            mole_preset: MolePreset::None,
            mole_intensity: 0.78,
            blush_intensity: 0.16,
            nose_blush: 0.10,
            under_eye_shade: 0.0,
            face_pore_detail: 0.25,
            lip_tint_strength: 0.28,
            lip_gloss: 0.22,
            lip_color_linear: [0.66, 0.22, 0.24, 1.0],
            blush_color_linear: [0.88, 0.28, 0.30, 1.0],
            nose_definition: 0.35,
            face_realism_shading: 0.25,
            eye_heterochromia_deg: 0.0,
            eye_saturation: 1.0,
            brow_color_linear: [0.06, 0.04, 0.08, 1.0],
        }
    }
}

/// Basic facial emotion expression templates applied across skin, brows, lashes, lips, and jaw.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum FacialExpressionPreset {
    #[default]
    Neutral,
    Happy,
    Sad,
    Angry,
    Surprised,
    Shy,
    Wink,
    Smirk,
}

impl FacialExpressionPreset {
    pub const ALL: [Self; 8] = [
        Self::Neutral,
        Self::Happy,
        Self::Sad,
        Self::Angry,
        Self::Surprised,
        Self::Shy,
        Self::Wink,
        Self::Smirk,
    ];

    #[must_use]
    pub const fn label(self, lang: UiLanguage) -> &'static str {
        match (self, lang) {
            (Self::Neutral, UiLanguage::Ru) => "Нейтр.",
            (Self::Neutral, UiLanguage::En) => "Neutral",
            (Self::Happy, UiLanguage::Ru) => "Радость",
            (Self::Happy, UiLanguage::En) => "Happy",
            (Self::Sad, UiLanguage::Ru) => "Грусть",
            (Self::Sad, UiLanguage::En) => "Sad",
            (Self::Angry, UiLanguage::Ru) => "Злость",
            (Self::Angry, UiLanguage::En) => "Angry",
            (Self::Surprised, UiLanguage::Ru) => "Удивл.",
            (Self::Surprised, UiLanguage::En) => "Surprised",
            (Self::Shy, UiLanguage::Ru) => "Смущ.",
            (Self::Shy, UiLanguage::En) => "Shy",
            (Self::Wink, UiLanguage::Ru) => "Подмиг.",
            (Self::Wink, UiLanguage::En) => "Wink",
            (Self::Smirk, UiLanguage::Ru) => "Ухмылка",
            (Self::Smirk, UiLanguage::En) => "Smirk",
        }
    }
}

/// L2 reference silhouettes. Selecting a preset still leaves all sculpt controls editable.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum BustPreset {
    Minimal,
    #[default]
    Small,
    Large,
}

impl BustPreset {
    pub const ALL: [Self; 3] = [Self::Minimal, Self::Small, Self::Large];

    pub const fn label(self, lang: UiLanguage) -> &'static str {
        match (self, lang) {
            (Self::Minimal, UiLanguage::Ru) => "Минимальная",
            (Self::Small, UiLanguage::Ru) => "Небольшая",
            (Self::Large, UiLanguage::Ru) => "Большая",
            (Self::Minimal, UiLanguage::En) => "Minimal",
            (Self::Small, UiLanguage::En) => "Small",
            (Self::Large, UiLanguage::En) => "Large",
        }
    }
}

/// Kinematic motion modes driving real-time breast & glute soft-tissue physics.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum PhysicsMotionMode {
    #[default]
    IdleBreath,
    Bounce,
    WalkSway,
    SpinTurn,
    Run,
}

impl PhysicsMotionMode {
    pub const ALL: [Self; 5] = [
        Self::IdleBreath,
        Self::Bounce,
        Self::WalkSway,
        Self::SpinTurn,
        Self::Run,
    ];

    #[must_use]
    pub const fn label(self, lang: UiLanguage) -> &'static str {
        match (self, lang) {
            (Self::IdleBreath, UiLanguage::Ru) => "Дыхание",
            (Self::IdleBreath, UiLanguage::En) => "Breath",
            (Self::Bounce, UiLanguage::Ru) => "Прыжки",
            (Self::Bounce, UiLanguage::En) => "Bounce",
            (Self::WalkSway, UiLanguage::Ru) => "Походка",
            (Self::WalkSway, UiLanguage::En) => "Walk",
            (Self::SpinTurn, UiLanguage::Ru) => "Поворот",
            (Self::SpinTurn, UiLanguage::En) => "Turn",
            (Self::Run, UiLanguage::Ru) => "Бег",
            (Self::Run, UiLanguage::En) => "Run",
        }
    }
}

/// Geometry subdivision & primitive tessellation detail level (triggers async hourglass loader on change).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum MeshDetailLevel {
    Draft,
    #[default]
    Standard,
    High,
    Ultra,
}

impl MeshDetailLevel {
    pub const ALL: [Self; 4] = [Self::Draft, Self::Standard, Self::High, Self::Ultra];

    #[must_use]
    pub const fn subdiv_levels(self) -> u32 {
        match self {
            Self::Draft => 0,
            Self::Standard => 1,
            Self::High => 2,
            Self::Ultra => 3,
        }
    }

    #[must_use]
    pub const fn ellipsoid_rings_segs(self) -> (usize, usize) {
        match self {
            Self::Draft => (4, 8),
            Self::Standard => (6, 10),
            Self::High => (8, 14),
            Self::Ultra => (10, 18),
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Draft => "Draft (540q)",
            Self::Standard => "Standard (2.1k)",
            Self::High => "High (8.6k)",
            Self::Ultra => "Ultra (34.5k)",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum CameraPresetId {
    Front,
    Side,
    Back,
    Top,
    #[default]
    ThreeQuarter,
    Face,
}

impl CameraPresetId {
    pub const ALL: [Self; 6] = [
        Self::Front,
        Self::Side,
        Self::Back,
        Self::Top,
        Self::ThreeQuarter,
        Self::Face,
    ];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Front => "1: Front",
            Self::Side => "2: Side",
            Self::Back => "3: Back",
            Self::Top => "4: Top",
            Self::ThreeQuarter => "5: 3/4",
            Self::Face => "6: Face",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_four_theme_palettes_and_meets_contrast() {
        for mode in StudioThemeMode::ALL {
            let p = StudioThemePalette::for_mode(mode);
            let ratio = contrast_ratio_hex(p.ink_primary, p.canvas).unwrap();
            let min_ratio = if p.is_high_contrast { 10.0 } else { 4.5 };
            assert!(
                ratio >= min_ratio,
                "Theme {mode:?} primary contrast {ratio:.2} < {min_ratio}"
            );
            let ink = pick_accent_ink_hex(p.accent);
            assert!(contrast_ratio_hex(p.accent, ink).unwrap() >= 4.5);
        }
        assert!(hex_to_srgb_rgb("#12345").is_err());
        assert!(hex_to_srgb_rgb("#ZZZZZZ").is_err());
    }

    #[test]
    fn quality_preset_maps_aa_and_settings() {
        assert_eq!(
            QualityPreset::High.default_aa(StyleProfile::Anime),
            AaMode::Smaa1x
        );
        assert_eq!(
            QualityPreset::High.default_aa(StyleProfile::Real),
            AaMode::Taa
        );
        assert_eq!(
            QualityPreset::Low.default_aa(StyleProfile::Anime),
            AaMode::Fxaa
        );
        assert!(
            QualityPreset::Ultra.settings().xpbd_substeps
                > QualityPreset::Low.settings().xpbd_substeps
        );
    }

    #[test]
    fn pipeline_profile_scales_monotonically_across_tiers() {
        let lo = QualityPreset::Low.pipeline_profile();
        let md = QualityPreset::Medium.pipeline_profile();
        let hi = QualityPreset::High.pipeline_profile();
        let ul = QualityPreset::Ultra.pipeline_profile();
        assert!(lo.render_scale < md.render_scale && md.render_scale <= hi.render_scale);
        assert!(hi.render_scale < ul.render_scale);
        assert!(lo.shadow_resolution < md.shadow_resolution);
        assert!(md.shadow_resolution < hi.shadow_resolution);
        assert!(hi.shadow_resolution < ul.shadow_resolution);
        assert!(lo.gtao_slices < md.gtao_slices && md.gtao_slices < hi.gtao_slices);
        assert!(hi.gtao_slices < ul.gtao_slices);
        assert!(hi.bloom_levels < ul.bloom_levels);
        assert!(ul.dof_enabled && ul.catmull_rom_final && ul.split_tone);
    }

    #[test]
    fn face_params_and_enums_roundtrip_serde() {
        let mut fa = FaceAnatomyParams::default();
        assert!(fa.is_neutral());
        fa.nose_bridge_curve = 0.65;
        fa.ear_pointed = 1.0;
        assert!(!fa.is_neutral());
        let fa_rt: FaceAnatomyParams = ron::from_str(&ron::to_string(&fa).unwrap()).unwrap();
        assert_eq!(fa_rt, fa);

        let fd = FaceDetailParams {
            freckle_pattern: FrecklePattern::SunKissed,
            freckle_density: 0.72,
            mole_preset: MolePreset::UnderEye,
            ..FaceDetailParams::default()
        };
        let fd_rt: FaceDetailParams = ron::from_str(&ron::to_string(&fd).unwrap()).unwrap();
        assert_eq!(fd_rt, fd);

        for p in FaceArchetypePreset::ALL {
            assert!(!p.label(UiLanguage::Ru).is_empty());
            assert!(!p.label(UiLanguage::En).is_empty());
        }
    }
}
