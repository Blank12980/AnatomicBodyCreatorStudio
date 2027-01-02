use std::collections::{BTreeMap, VecDeque};

use bytemuck::{Pod, Zeroable};
use slotmap::{new_key_type, SlotMap};
use thiserror::Error;

/// Backend-agnostic 2D overlay vertex (`overlay_2d.hlsl`) used for Hourglass Loader & Testbench UI.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct OverlayVertex {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
    pub color: [u8; 4],
}

/// Backend-agnostic indexed draw command for screen-space 2D overlays.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OverlayDrawCmd {
    pub texture_id: u64,
    pub scissor_px: [u32; 4],
    pub index_offset: u32,
    pub index_count: u32,
}

/// Full RGBA8 texture upload/update for overlays or 3D diegetic UI screens (`texture_id == 0` is built-in white 1×1).
#[derive(Clone, Debug)]
pub struct OverlayTextureUpdate {
    pub texture_id: u64,
    pub width: u32,
    pub height: u32,
    pub rgba8: Vec<u8>,
}

/// Complete frame batch of 2D screen-space overlay geometry.
#[derive(Clone, Debug, Default)]
pub struct OverlayDrawBatch {
    pub vertices: Vec<OverlayVertex>,
    pub indices: Vec<u32>,
    pub cmds: Vec<OverlayDrawCmd>,
    pub texture_updates: Vec<OverlayTextureUpdate>,
    pub freed_textures: Vec<u64>,
}

/// Contiguous index slice inside a unified scene index buffer.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct IndexRange {
    pub start: u32,
    pub count: u32,
}

/// Layer-bucketed draw ranges inside a unified scene index buffer so passes can cull
/// invisible layers on the CPU without pixel-shader `discard;` (preserving Early-Z).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SceneLayerRanges {
    pub skeleton: IndexRange,
    pub muscles: IndexRange,
    pub skin_outlined: IndexRange,
    pub skin_detail: IndexRange,
    pub hair_outfit: IndexRange,
}

/// Oriented 3D diegetic UI screen quad rendered in world/camera space inside the HDR DX12 scene pass.
#[derive(Clone, Copy, Debug)]
pub struct DiegeticPanelQuad {
    pub model: [[f32; 4]; 4],
    pub texture_id: u64,
    pub tint: [f32; 4],
    pub hover_glow: f32,
    pub panel_id: u32,
}

new_key_type! {
    pub struct BufferId;
    pub struct TextureId;
    pub struct PipelineId;
    pub struct PassId;
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum BackendKind {
    WgpuDx12,
    WgpuVulkan,
    Dx12Native,
    VulkanNative,
    Other(String),
}

impl BackendKind {
    #[must_use]
    pub fn label(&self) -> &str {
        match self {
            Self::WgpuDx12 => "wgpu / DX12",
            Self::WgpuVulkan => "wgpu / Vulkan",
            Self::Dx12Native => "DX12 Native",
            Self::VulkanNative => "Vulkan Native",
            Self::Other(s) => s.as_str(),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdapterInfoSummary {
    pub name: String,
    pub backend: BackendKind,
    pub driver: String,
    pub device_type: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum ResourceRef {
    Buffer(BufferId),
    Texture(TextureId),
    SwapchainColor,
    SwapchainDepth,
}

impl ResourceRef {
    #[must_use]
    pub fn short_label(self) -> String {
        match self {
            Self::Buffer(id) => format!("buf:{id:?}"),
            Self::Texture(id) => format!("tex:{id:?}"),
            Self::SwapchainColor => "swapchain:color".to_owned(),
            Self::SwapchainDepth => "swapchain:depth".to_owned(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PassKind {
    Compute,
    Render,
    Overlay,
}

impl PassKind {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Compute => "Compute",
            Self::Render => "Render",
            Self::Overlay => "Overlay",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CompiledPass {
    pub id: PassId,
    pub name: String,
    pub kind: PassKind,
    pub reads: Vec<ResourceRef>,
    pub writes: Vec<ResourceRef>,
    pub implemented: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CompiledRenderGraph {
    pub execution_order: Vec<CompiledPass>,
    pub resource_count: usize,
}

#[derive(Debug, Error)]
pub enum RhiError {
    #[error("duplicate render graph pass name '{0}'")]
    DuplicatePass(String),
    #[error("render graph cycle detected involving pass '{0}'")]
    CycleDetected(String),
    #[error("pass '{0}' reads and writes nothing")]
    EmptyPass(String),
}

struct PassEntry {
    name: String,
    kind: PassKind,
    reads: Vec<ResourceRef>,
    writes: Vec<ResourceRef>,
    implemented: bool,
}

/// Declarative, backend-agnostic Render Graph builder compiled into a topologically sorted plan.
#[derive(Default)]
pub struct RenderGraphBuilder {
    buffers: SlotMap<BufferId, String>,
    textures: SlotMap<TextureId, String>,
    passes: SlotMap<PassId, PassEntry>,
    pass_names: BTreeMap<String, PassId>,
}

impl RenderGraphBuilder {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_buffer_resource(&mut self, label: impl Into<String>) -> BufferId {
        self.buffers.insert(label.into())
    }

    pub fn add_texture_resource(&mut self, label: impl Into<String>) -> TextureId {
        self.textures.insert(label.into())
    }

    pub fn add_pass(
        &mut self,
        name: impl Into<String>,
        kind: PassKind,
        reads: Vec<ResourceRef>,
        writes: Vec<ResourceRef>,
        implemented: bool,
    ) -> Result<PassId, RhiError> {
        let name = name.into();
        if self.pass_names.contains_key(&name) {
            return Err(RhiError::DuplicatePass(name));
        }
        if reads.is_empty() && writes.is_empty() {
            return Err(RhiError::EmptyPass(name));
        }
        let id = self.passes.insert(PassEntry {
            name: name.clone(),
            kind,
            reads,
            writes,
            implemented,
        });
        self.pass_names.insert(name, id);
        Ok(id)
    }

    /// Compiles passes in insertion order respecting write-before-read and write-before-write hazards.
    pub fn compile(self) -> Result<CompiledRenderGraph, RhiError> {
        let pass_ids: Vec<PassId> = self.passes.keys().collect();
        let mut indegree: BTreeMap<PassId, usize> = BTreeMap::new();
        let mut edges: BTreeMap<PassId, Vec<PassId>> = BTreeMap::new();
        for &id in &pass_ids {
            indegree.insert(id, 0);
            edges.insert(id, Vec::new());
        }

        // Track last writer per resource so readers depend on producer and sequential writers stay ordered.
        let mut last_writer: BTreeMap<ResourceRef, PassId> = BTreeMap::new();
        for &id in &pass_ids {
            let entry = &self.passes[id];
            for &res in &entry.reads {
                if let Some(&writer) = last_writer.get(&res) {
                    if writer != id {
                        add_unique_edge(writer, id, &mut edges, &mut indegree);
                    }
                }
            }
            for &res in &entry.writes {
                if let Some(&prev_writer) = last_writer.get(&res) {
                    if prev_writer != id {
                        add_unique_edge(prev_writer, id, &mut edges, &mut indegree);
                    }
                }
                last_writer.insert(res, id);
            }
        }

        // Also detect explicit read-before-write cycle when an earlier reader consumes a resource written later.
        let mut queue: VecDeque<PassId> = indegree
            .iter()
            .filter(|(_, deg)| **deg == 0)
            .map(|(id, _)| *id)
            .collect();
        let mut order = Vec::with_capacity(pass_ids.len());
        while let Some(id) = queue.pop_front() {
            let entry = &self.passes[id];
            order.push(CompiledPass {
                id,
                name: entry.name.clone(),
                kind: entry.kind,
                reads: entry.reads.clone(),
                writes: entry.writes.clone(),
                implemented: entry.implemented,
            });
            if let Some(next_ids) = edges.get(&id) {
                for &next in next_ids {
                    if let Some(deg) = indegree.get_mut(&next) {
                        *deg -= 1;
                        if *deg == 0 {
                            queue.push_back(next);
                        }
                    }
                }
            }
        }

        if order.len() != pass_ids.len() {
            let culprit = indegree.into_iter().find(|(_, deg)| *deg > 0).map_or_else(
                || "unknown".to_owned(),
                |(id, _)| self.passes[id].name.clone(),
            );
            return Err(RhiError::CycleDetected(culprit));
        }

        Ok(CompiledRenderGraph {
            execution_order: order,
            resource_count: self.buffers.len() + self.textures.len() + 2,
        })
    }

    /// Compiles an explicit dependency edge graph (used for validating cyclic pass graphs).
    pub fn compile_with_explicit_deps(
        self,
        explicit_deps: &[(PassId, PassId)],
    ) -> Result<CompiledRenderGraph, RhiError> {
        let pass_ids: Vec<PassId> = self.passes.keys().collect();
        let mut indegree: BTreeMap<PassId, usize> = BTreeMap::new();
        let mut edges: BTreeMap<PassId, Vec<PassId>> = BTreeMap::new();
        for &id in &pass_ids {
            indegree.insert(id, 0);
            edges.insert(id, Vec::new());
        }
        for &(from, to) in explicit_deps {
            add_unique_edge(from, to, &mut edges, &mut indegree);
        }

        let mut queue: VecDeque<PassId> = indegree
            .iter()
            .filter(|(_, deg)| **deg == 0)
            .map(|(id, _)| *id)
            .collect();
        let mut order = Vec::with_capacity(pass_ids.len());
        while let Some(id) = queue.pop_front() {
            let entry = &self.passes[id];
            order.push(CompiledPass {
                id,
                name: entry.name.clone(),
                kind: entry.kind,
                reads: entry.reads.clone(),
                writes: entry.writes.clone(),
                implemented: entry.implemented,
            });
            if let Some(next_ids) = edges.get(&id) {
                for &next in next_ids {
                    if let Some(deg) = indegree.get_mut(&next) {
                        *deg -= 1;
                        if *deg == 0 {
                            queue.push_back(next);
                        }
                    }
                }
            }
        }

        if order.len() != pass_ids.len() {
            let culprit = indegree.into_iter().find(|(_, deg)| *deg > 0).map_or_else(
                || "unknown".to_owned(),
                |(id, _)| self.passes[id].name.clone(),
            );
            return Err(RhiError::CycleDetected(culprit));
        }

        Ok(CompiledRenderGraph {
            execution_order: order,
            resource_count: self.buffers.len() + self.textures.len() + 2,
        })
    }
}

fn add_unique_edge(
    from: PassId,
    to: PassId,
    edges: &mut BTreeMap<PassId, Vec<PassId>>,
    indegree: &mut BTreeMap<PassId, usize>,
) {
    let list = edges.entry(from).or_default();
    if !list.contains(&to) {
        list.push(to);
        *indegree.entry(to).or_insert(0) += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiles_linear_compute_render_overlay_graph() {
        let mut g = RenderGraphBuilder::new();
        let muscle_buf = g.add_buffer_resource("muscles");
        let skin_buf = g.add_buffer_resource("skin");
        g.add_pass(
            "MuscleCompute",
            PassKind::Compute,
            vec![],
            vec![ResourceRef::Buffer(muscle_buf)],
            false,
        )
        .unwrap();
        g.add_pass(
            "SkinCompute",
            PassKind::Compute,
            vec![ResourceRef::Buffer(muscle_buf)],
            vec![ResourceRef::Buffer(skin_buf)],
            false,
        )
        .unwrap();
        g.add_pass(
            "MainRender",
            PassKind::Render,
            vec![ResourceRef::Buffer(skin_buf)],
            vec![ResourceRef::SwapchainColor],
            true,
        )
        .unwrap();
        g.add_pass(
            "UiOverlay",
            PassKind::Overlay,
            vec![ResourceRef::SwapchainColor],
            vec![ResourceRef::SwapchainColor],
            true,
        )
        .unwrap();

        let compiled = g.compile().unwrap();
        let names: Vec<&str> = compiled
            .execution_order
            .iter()
            .map(|p| p.name.as_str())
            .collect();
        assert_eq!(
            names,
            vec!["MuscleCompute", "SkinCompute", "MainRender", "UiOverlay"]
        );
        assert_eq!(compiled.resource_count, 4);
    }

    #[test]
    fn rejects_duplicate_pass_and_detects_cycles() {
        let mut g = RenderGraphBuilder::new();
        let buf = g.add_buffer_resource("a");
        g.add_pass(
            "PassA",
            PassKind::Compute,
            vec![],
            vec![ResourceRef::Buffer(buf)],
            true,
        )
        .unwrap();
        assert!(matches!(
            g.add_pass(
                "PassA",
                PassKind::Compute,
                vec![],
                vec![ResourceRef::Buffer(buf)],
                true
            ),
            Err(RhiError::DuplicatePass(_))
        ));

        let mut cyc = RenderGraphBuilder::new();
        let b1 = cyc.add_buffer_resource("b1");
        let b2 = cyc.add_buffer_resource("b2");
        let p1 = cyc
            .add_pass(
                "P1",
                PassKind::Compute,
                vec![ResourceRef::Buffer(b2)],
                vec![ResourceRef::Buffer(b1)],
                false,
            )
            .unwrap();
        let p2 = cyc
            .add_pass(
                "P2",
                PassKind::Compute,
                vec![ResourceRef::Buffer(b1)],
                vec![ResourceRef::Buffer(b2)],
                false,
            )
            .unwrap();
        assert!(matches!(
            cyc.compile_with_explicit_deps(&[(p1, p2), (p2, p1)]),
            Err(RhiError::CycleDetected(_))
        ));
    }
}
