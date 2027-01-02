/// Embedded HLSL SM 5.1 shaders compiled by native DirectX 12 (`studio-rhi-dx12`).
pub const PROBE_COMPUTE_HLSL: &str = include_str!("../shaders/hlsl/probe_compute.hlsl");
pub const MUSCLE_COMPUTE_HLSL: &str = include_str!("../shaders/hlsl/muscle_compute.hlsl");
pub const XPBD_COMPUTE_HLSL: &str = include_str!("../shaders/hlsl/xpbd_compute.hlsl");
pub const SKIN_FASCIA_COMPUTE_HLSL: &str = include_str!("../shaders/hlsl/skin_fascia_compute.hlsl");
pub const SHADOW_DEPTH_HLSL: &str = include_str!("../shaders/hlsl/shadow_depth.hlsl");
pub const SPATIAL_GRID_HLSL: &str = include_str!("../shaders/hlsl/spatial_grid.hlsl");
pub const CHARACTER_PBR_NPR_HLSL: &str = include_str!("../shaders/hlsl/character_pbr_npr.hlsl");
pub const OUTLINE_NPR_HLSL: &str = include_str!("../shaders/hlsl/outline_npr.hlsl");
pub const DIEGETIC_UI_3D_HLSL: &str = include_str!("../shaders/hlsl/diegetic_ui_3d.hlsl");
pub const SSAO_HLSL: &str = include_str!("../shaders/hlsl/ssao.hlsl");
pub const SSR_COMPOSE_HLSL: &str = include_str!("../shaders/hlsl/ssr_compose.hlsl");
pub const OIDN_DENOISE_HLSL: &str = include_str!("../shaders/hlsl/oidn_denoise.hlsl");
pub const TAA_HLSL: &str = include_str!("../shaders/hlsl/taa.hlsl");
pub const DOF_HLSL: &str = include_str!("../shaders/hlsl/dof.hlsl");
pub const BLOOM_STREAK_HLSL: &str = include_str!("../shaders/hlsl/bloom_streak.hlsl");
pub const AA_POST_HLSL: &str = include_str!("../shaders/hlsl/aa_post.hlsl");
pub const STUDIO_DUST_HLSL: &str = include_str!("../shaders/hlsl/studio_dust.hlsl");
pub const POST_PROCESS_HLSL: &str = include_str!("../shaders/hlsl/post_process.hlsl");
pub const PICKING_HLSL: &str = include_str!("../shaders/hlsl/picking.hlsl");
pub const PENCIL_DRAFT_HLSL: &str = include_str!("../shaders/hlsl/pencil_draft.hlsl");
pub const OVERLAY_2D_HLSL: &str = include_str!("../shaders/hlsl/overlay_2d.hlsl");

#[derive(Clone, Copy, Debug)]
pub struct StudioShaderSources {
    pub shadow_depth: &'static str,
    pub grid: &'static str,
    pub pencil: &'static str,
    pub character_pbr_npr: &'static str,
    pub outline_npr: &'static str,
    pub diegetic_ui_3d: &'static str,
    pub ssao: &'static str,
    pub ssr_compose: &'static str,
    pub oidn_denoise: &'static str,
    pub taa: &'static str,
    pub dof: &'static str,
    pub bloom_streak: &'static str,
    pub aa_post: &'static str,
    pub studio_dust: &'static str,
    pub picking: &'static str,
    pub post_process: &'static str,
    pub overlay_2d: &'static str,
}

impl StudioShaderSources {
    #[must_use]
    pub const fn embedded() -> Self {
        Self {
            shadow_depth: SHADOW_DEPTH_HLSL,
            grid: SPATIAL_GRID_HLSL,
            pencil: PENCIL_DRAFT_HLSL,
            character_pbr_npr: CHARACTER_PBR_NPR_HLSL,
            outline_npr: OUTLINE_NPR_HLSL,
            diegetic_ui_3d: DIEGETIC_UI_3D_HLSL,
            ssao: SSAO_HLSL,
            ssr_compose: SSR_COMPOSE_HLSL,
            oidn_denoise: OIDN_DENOISE_HLSL,
            taa: TAA_HLSL,
            dof: DOF_HLSL,
            bloom_streak: BLOOM_STREAK_HLSL,
            aa_post: AA_POST_HLSL,
            studio_dust: STUDIO_DUST_HLSL,
            picking: PICKING_HLSL,
            post_process: POST_PROCESS_HLSL,
            overlay_2d: OVERLAY_2D_HLSL,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_embedded_hlsl_shaders_are_present() {
        for src in [
            PROBE_COMPUTE_HLSL,
            MUSCLE_COMPUTE_HLSL,
            XPBD_COMPUTE_HLSL,
            SKIN_FASCIA_COMPUTE_HLSL,
            SHADOW_DEPTH_HLSL,
            SPATIAL_GRID_HLSL,
            CHARACTER_PBR_NPR_HLSL,
            OUTLINE_NPR_HLSL,
            DIEGETIC_UI_3D_HLSL,
            SSAO_HLSL,
            SSR_COMPOSE_HLSL,
            OIDN_DENOISE_HLSL,
            TAA_HLSL,
            DOF_HLSL,
            BLOOM_STREAK_HLSL,
            AA_POST_HLSL,
            STUDIO_DUST_HLSL,
            POST_PROCESS_HLSL,
            PICKING_HLSL,
            PENCIL_DRAFT_HLSL,
            OVERLAY_2D_HLSL,
        ] {
            assert!(!src.trim().is_empty());
        }
    }

    /// Text of a function and of every function that it calls.
    fn with_callees(source: &str, entry: &str) -> String {
        let body = |name: &str| {
            let call = format!(" {name}(");
            // Only a definition begins at the edge of the page.
            let head = source
                .match_indices(&call)
                .map(|(at, _)| source[..at].rfind('\n').map_or(0, |end| end + 1))
                .find(|&line| !source[line..].starts_with([' ', '/']))?;
            let end = source[head..].find("\n}")?;
            Some(&source[head..head + end])
        };
        let mut text = String::new();
        let mut seen = vec![entry.to_owned()];
        let mut next = 0;
        while let Some(name) = seen.get(next).cloned() {
            next += 1;
            let Some(body) = body(&name) else {
                continue; // built into the language
            };
            let code = body.lines().map(|l| l.split("//").next().unwrap_or(l));
            let code = code.collect::<Vec<_>>().join("\n");
            let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
            for (at, _) in code.match_indices('(') {
                let start = code[..at].rfind(|c| !word(c)).map_or(0, |i| i + 1);
                let called = code[start..at].to_owned();
                if !called.is_empty() && !seen.contains(&called) {
                    seen.push(called);
                }
            }
            text += &code;
        }
        text
    }

    #[test]
    fn a_drawn_face_is_painted_with_every_setting_of_the_editor() {
        let paint = with_callees(CHARACTER_PBR_NPR_HLSL, "drawn_skin");
        for (field, parts) in [
            ("freckle_params", "xyzw"),
            ("freckle_style", "xyzw"),
            ("complexion_params", "xyzw"),
            ("feature_shade", "xyzw"),
            // The preset of the beauty marks arrives as `drawn_marks`.
            ("blush_color_mole_int", "w"),
            ("drawn_eye", "xyzw"),
            ("detail_params", "xy"),
        ] {
            for part in parts.chars() {
                let wanted = format!("{field}.{part}");
                assert!(paint.contains(&wanted), "{wanted} changes nothing");
            }
        }
        for wanted in [
            "lip_color_mole_preset.rgb",
            "blush_color_mole_int.rgb",
            "drawn_marks[",
        ] {
            assert!(paint.contains(wanted), "{wanted} changes nothing");
        }
    }

    /// The features of the modelled faces lie elsewhere. Lips of a drawn one
    /// would be smeared over its cheeks in the other style.
    #[test]
    fn both_styles_light_the_same_paint_of_a_drawn_face() {
        let source = CHARACTER_PBR_NPR_HLSL;
        let (_, shared) = source.split_once("PsOut ps_main(").unwrap();
        let (drawn, _) = shared.split_once("} else if (is_face_skin) {").unwrap();
        let (_, drawn) = drawn.rsplit_once("if (drawn_face) {").unwrap();
        for style in [drawn, with_callees(source, "drawn_skin").as_str()] {
            assert!(style.contains("paint_face(inp)"), "{style}");
        }
    }

    /// Turned away from the key light, a figure would be one flat patch.
    #[test]
    fn a_second_lamp_shapes_what_the_key_light_does_not_reach() {
        let source = CHARACTER_PBR_NPR_HLSL;
        let (_, shared) = source.split_once("PsOut ps_main(").unwrap();
        let (_, shared) = shared.split_once("float3 shaded;").unwrap();
        let (anime, real) = shared.split_once("} else {\n        // Real PBR").unwrap();
        for (what, code) in [
            ("drawn skin", with_callees(source, "drawn_skin").as_str()),
            (
                "drawn cloth",
                with_callees(source, "drawn_surface").as_str(),
            ),
            ("modelled parts in Anime", anime),
            ("everything in Real", real),
        ] {
            assert!(code.contains("far_light("), "{what} stays flat");
        }
    }
}
