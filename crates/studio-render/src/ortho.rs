use studio_math::{camera, project_point, unproject_point, GpuCameraUniform, Mat4, Vec2, Vec3};

/// Four synchronized orthographic projection views for Stage 1 (M2 Drafting Board).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum OrthoViewKind {
    Front,
    Side,
    Back,
    Top,
}

impl OrthoViewKind {
    pub const ALL: [Self; 4] = [Self::Front, Self::Side, Self::Back, Self::Top];

    #[must_use]
    pub const fn label_ru(self) -> &'static str {
        match self {
            Self::Front => "СПЕРЕДИ · FRONT",
            Self::Side => "СБОКУ · SIDE",
            Self::Back => "СЗАДИ · BACK",
            Self::Top => "СВЕРХУ · SMART TOP",
        }
    }

    /// Quadrant offset `(col, row)` inside the 2x2 drafting board (`(0,0)` top-left).
    #[must_use]
    pub const fn quadrant(self) -> (u32, u32) {
        match self {
            Self::Front => (0, 0),
            Self::Side => (1, 0),
            Self::Back => (0, 1),
            Self::Top => (1, 1),
        }
    }
}

/// Manages 4 mathematically synchronized orthographic cameras sharing one character center and height span.
#[derive(Clone, Debug, PartialEq)]
pub struct OrthoCameraRig {
    pub character_height_m: f32,
    pub target: Vec3,
    pub zoom: f32,
}

impl Default for OrthoCameraRig {
    fn default() -> Self {
        Self::new(1.65)
    }
}

impl OrthoCameraRig {
    #[must_use]
    pub fn new(character_height_m: f32) -> Self {
        let h = character_height_m.clamp(1.2, 2.3);
        Self {
            character_height_m: h,
            target: Vec3::new(0.0, h * 0.50, 0.0),
            zoom: 1.0,
        }
    }

    #[must_use]
    pub fn view_proj(&self, view: OrthoViewKind, aspect: f32) -> (Mat4, Vec3) {
        let half_h = (self.character_height_m * 0.62) / self.zoom.clamp(0.4, 3.0);
        let half_w = half_h * aspect.max(0.2);
        let dist = 4.0;
        let (eye, up) = match view {
            OrthoViewKind::Front => (self.target + Vec3::new(0.0, 0.0, dist), Vec3::Y),
            OrthoViewKind::Side => (self.target + Vec3::new(dist, 0.0, 0.0), Vec3::Y),
            OrthoViewKind::Back => (self.target + Vec3::new(0.0, 0.0, -dist), Vec3::Y),
            OrthoViewKind::Top => (
                Vec3::new(self.target.x, self.target.y + dist, self.target.z),
                -Vec3::Z,
            ),
        };
        let half_h_eff = if view == OrthoViewKind::Top {
            half_h * 0.45
        } else {
            half_h
        };
        let half_w_eff = if view == OrthoViewKind::Top {
            half_w * 0.45
        } else {
            half_w
        };
        let v = camera::rh::view::look_at_mat4(eye, self.target, up);
        let p = camera::rh::proj::directx::orthographic(
            -half_w_eff,
            half_w_eff,
            -half_h_eff,
            half_h_eff,
            0.1,
            12.0,
        );
        (p * v, eye)
    }

    #[must_use]
    pub fn build_uniform(
        &self,
        view: OrthoViewKind,
        quad_w: f32,
        quad_h: f32,
        elapsed_sec: f32,
    ) -> GpuCameraUniform {
        let aspect = quad_w.max(1.0) / quad_h.max(1.0);
        let (vp, eye) = self.view_proj(view, aspect);
        GpuCameraUniform {
            view_proj: vp.to_cols_array_2d(),
            inv_view_proj: vp.inverse().to_cols_array_2d(),
            camera_pos_time: [eye.x, eye.y, eye.z, elapsed_sec],
            viewport_params: [quad_w.max(1.0), quad_h.max(1.0), 4.0, 1.0],
        }
    }

    /// Projects a world point to normalized `[0, 1]` UV inside the selected ortho quadrant.
    #[must_use]
    pub fn project_to_quad(
        &self,
        view: OrthoViewKind,
        world: Vec3,
        aspect: f32,
    ) -> Option<(Vec2, f32)> {
        let (vp, _) = self.view_proj(view, aspect);
        project_point(world, vp)
    }

    /// Unprojects normalized `[0, 1]` UV back onto world coordinates at the character's depth plane.
    #[must_use]
    pub fn unproject_from_quad(
        &self,
        view: OrthoViewKind,
        uv: Vec2,
        ndc_z: f32,
        aspect: f32,
    ) -> Vec3 {
        let (vp, _) = self.view_proj(view, aspect);
        unproject_point(uv, ndc_z, vp.inverse())
    }
}
