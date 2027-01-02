use studio_rhi::{CompiledRenderGraph, PassKind, RenderGraphBuilder, ResourceRef, RhiError};
use studio_schema::StageId;

/// Builds the declarative Render Graph corresponding to the selected MVP stage.
/// All MVP passes (`M0..M7`) are implemented in `studio-render` / `studio-rhi-wgpu`.
pub fn build_stage_render_graph(stage: StageId) -> Result<CompiledRenderGraph, RhiError> {
    let mut g = RenderGraphBuilder::new();
    match stage {
        StageId::M0 | StageId::M1 => {
            g.add_pass(
                "ViewportGridPass",
                PassKind::Render,
                vec![],
                vec![ResourceRef::SwapchainColor],
                true,
            )?;
            g.add_pass(
                "UiOverlayPass",
                PassKind::Overlay,
                vec![ResourceRef::SwapchainColor],
                vec![ResourceRef::SwapchainColor],
                true,
            )?;
        }
        StageId::M2 => {
            g.add_pass(
                "PencilDrafting4ViewPass",
                PassKind::Render,
                vec![],
                vec![ResourceRef::SwapchainColor],
                true,
            )?;
            g.add_pass(
                "UiOverlayPass",
                PassKind::Overlay,
                vec![ResourceRef::SwapchainColor],
                vec![ResourceRef::SwapchainColor],
                true,
            )?;
        }
        StageId::M3 | StageId::M4 | StageId::M5 | StageId::M6 | StageId::M7 => {
            let bones = g.add_buffer_resource("skeleton_matrices");
            let muscles = g.add_buffer_resource("muscle_primitives");
            let xpbd = g.add_buffer_resource("xpbd_particles");
            let skin = g.add_buffer_resource("canonical_skin_vertices");
            let hdr = g.add_texture_resource("hdr_color");
            let pick = g.add_texture_resource("picking_r32uint");
            g.add_pass(
                "MuscleComputePass",
                PassKind::Compute,
                vec![ResourceRef::Buffer(bones)],
                vec![ResourceRef::Buffer(muscles)],
                true,
            )?;
            g.add_pass(
                "XpbdComputePass",
                PassKind::Compute,
                vec![ResourceRef::Buffer(muscles)],
                vec![ResourceRef::Buffer(xpbd)],
                true,
            )?;
            g.add_pass(
                "SkinFasciaComputePass",
                PassKind::Compute,
                vec![ResourceRef::Buffer(muscles), ResourceRef::Buffer(xpbd)],
                vec![ResourceRef::Buffer(skin)],
                true,
            )?;
            g.add_pass(
                "ViewportMainPass",
                PassKind::Render,
                vec![ResourceRef::Buffer(skin)],
                vec![ResourceRef::Texture(hdr)],
                true,
            )?;
            g.add_pass(
                "OutlineNprPass",
                PassKind::Render,
                vec![ResourceRef::Buffer(skin)],
                vec![ResourceRef::Texture(hdr)],
                true,
            )?;
            g.add_pass(
                "GpuPickingPass",
                PassKind::Render,
                vec![ResourceRef::Buffer(skin)],
                vec![ResourceRef::Texture(pick)],
                true,
            )?;
            g.add_pass(
                "PostProcessPass",
                PassKind::Render,
                vec![ResourceRef::Texture(hdr)],
                vec![ResourceRef::SwapchainColor],
                true,
            )?;
            g.add_pass(
                "UiOverlayPass",
                PassKind::Overlay,
                vec![ResourceRef::SwapchainColor],
                vec![ResourceRef::SwapchainColor],
                true,
            )?;
        }
    }
    g.compile()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_valid_implemented_graph_for_every_stage() {
        for stage in StageId::ALL {
            let graph = build_stage_render_graph(stage).unwrap();
            assert!(graph.execution_order.len() >= 2);
            assert!(graph.execution_order.iter().all(|p| p.implemented));
            assert_eq!(graph.execution_order.last().unwrap().name, "UiOverlayPass");
        }
    }
}
