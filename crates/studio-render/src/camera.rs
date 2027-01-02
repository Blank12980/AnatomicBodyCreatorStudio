use studio_math::{camera, GpuCameraUniform, Mat4, Vec3};
use studio_schema::CameraPresetId;

const MIN_PITCH_RAD: f32 = -1.48;
const MAX_PITCH_RAD: f32 = 1.48;
const MIN_DISTANCE: f32 = 0.45;
const MAX_DISTANCE: f32 = 12.0;
const NEAR_Z: f32 = 0.05;
const FAR_Z: f32 = 80.0;

/// Full per-frame camera matrices supporting TAA jitter, GTAO, SSR, and DOF.
#[derive(Clone, Copy, Debug)]
pub struct CameraMatrices {
    pub view: Mat4,
    pub inv_view: Mat4,
    pub proj: Mat4,
    pub inv_proj: Mat4,
    pub view_proj: Mat4,
    pub inv_view_proj: Mat4,
    pub unjittered_view_proj: Mat4,
    pub inv_unjittered_view_proj: Mat4,
    pub proj_scale: f32,
    pub near_z: f32,
    pub far_z: f32,
    pub focus_distance: f32,
}

#[derive(Clone, Copy, Debug)]
struct CameraPose {
    yaw: f32,
    pitch: f32,
    distance: f32,
    target: Vec3,
}

#[derive(Clone, Copy, Debug)]
struct CameraFlight {
    start: CameraPose,
    end: CameraPose,
    elapsed: f32,
    duration: f32,
}

/// Interactive orbit camera supporting smooth interruptible preset flights (`flyCameraTo`).
#[derive(Clone, Debug)]
pub struct OrbitCamera {
    yaw: f32,
    pitch: f32,
    distance: f32,
    target: Vec3,
    fov_y_rad: f32,
    parallax_yaw: f32,
    parallax_pitch: f32,
    active_preset: CameraPresetId,
    flight: Option<CameraFlight>,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        let pose = Self::preset_pose(CameraPresetId::ThreeQuarter);
        Self {
            yaw: pose.yaw,
            pitch: pose.pitch,
            distance: pose.distance,
            target: pose.target,
            fov_y_rad: 38.0_f32.to_radians(),
            parallax_yaw: 0.0,
            parallax_pitch: 0.0,
            active_preset: CameraPresetId::ThreeQuarter,
            flight: None,
        }
    }
}

impl OrbitCamera {
    #[must_use]
    fn preset_pose(preset: CameraPresetId) -> CameraPose {
        match preset {
            CameraPresetId::Front => CameraPose {
                yaw: 0.0,
                pitch: 0.06,
                distance: 3.1,
                target: Vec3::new(0.0, 0.85, 0.0),
            },
            CameraPresetId::Side => CameraPose {
                yaw: std::f32::consts::FRAC_PI_2,
                pitch: 0.06,
                distance: 3.1,
                target: Vec3::new(0.0, 0.85, 0.0),
            },
            CameraPresetId::Back => CameraPose {
                yaw: std::f32::consts::PI,
                pitch: 0.06,
                distance: 3.1,
                target: Vec3::new(0.0, 0.85, 0.0),
            },
            CameraPresetId::Top => CameraPose {
                yaw: 0.0,
                pitch: 1.42,
                distance: 3.4,
                target: Vec3::new(0.0, 0.85, 0.0),
            },
            CameraPresetId::ThreeQuarter => CameraPose {
                yaw: 0.58,
                pitch: 0.28,
                distance: 3.25,
                target: Vec3::new(0.0, 0.82, 0.0),
            },
            CameraPresetId::Face => CameraPose {
                yaw: 0.16,
                pitch: 0.05,
                distance: 1.05,
                target: Vec3::new(0.0, 1.48, 0.0),
            },
        }
    }

    #[must_use]
    pub const fn active_preset(&self) -> CameraPresetId {
        self.active_preset
    }

    #[must_use]
    pub const fn is_flying(&self) -> bool {
        self.flight.is_some()
    }

    pub fn set_fov_deg(&mut self, fov_deg: f32) {
        self.fov_y_rad = fov_deg.clamp(28.0, 58.0).to_radians();
    }

    /// Sets non-destructive cursor parallax offset (used on Start Menu / Settings).
    pub fn set_parallax(&mut self, offset_yaw: f32, offset_pitch: f32) {
        self.parallax_yaw = offset_yaw;
        self.parallax_pitch = offset_pitch;
    }

    pub fn fly_to_custom(
        &mut self,
        yaw: f32,
        pitch: f32,
        distance: f32,
        target: Vec3,
        duration_sec: f32,
    ) {
        let end = CameraPose {
            yaw,
            pitch: pitch.clamp(MIN_PITCH_RAD, MAX_PITCH_RAD),
            distance: distance.clamp(MIN_DISTANCE, MAX_DISTANCE),
            target,
        };
        if duration_sec <= 0.0 {
            self.apply_pose(end);
            self.flight = None;
            return;
        }
        self.flight = Some(CameraFlight {
            start: self.current_pose(),
            end,
            elapsed: 0.0,
            duration: duration_sec,
        });
    }

    pub fn fly_to(&mut self, preset: CameraPresetId, duration_sec: f32) {
        self.active_preset = preset;
        let end = Self::preset_pose(preset);
        if duration_sec <= 0.0 {
            self.apply_pose(end);
            self.flight = None;
            return;
        }
        self.flight = Some(CameraFlight {
            start: self.current_pose(),
            end,
            elapsed: 0.0,
            duration: duration_sec,
        });
    }

    pub fn cancel_flight(&mut self) {
        self.flight = None;
    }

    pub fn update(&mut self, dt_sec: f32) {
        let Some(mut flight) = self.flight else {
            return;
        };
        flight.elapsed += dt_sec.max(0.0);
        let raw_t = (flight.elapsed / flight.duration).clamp(0.0, 1.0);
        let t = 1.0 - (1.0 - raw_t).powi(3);
        let yaw = lerp_angle(flight.start.yaw, flight.end.yaw, t);
        let pitch = flight.start.pitch + (flight.end.pitch - flight.start.pitch) * t;
        let distance = flight.start.distance + (flight.end.distance - flight.start.distance) * t;
        let target = flight.start.target.lerp(flight.end.target, t);
        self.apply_pose(CameraPose {
            yaw,
            pitch,
            distance,
            target,
        });
        if raw_t >= 1.0 {
            self.flight = None;
        } else {
            self.flight = Some(flight);
        }
    }

    pub fn orbit_delta(&mut self, delta_yaw: f32, delta_pitch: f32) {
        self.cancel_flight();
        self.yaw += delta_yaw;
        self.pitch = (self.pitch + delta_pitch).clamp(MIN_PITCH_RAD, MAX_PITCH_RAD);
    }

    pub fn pan_delta(&mut self, delta_right: f32, delta_up: f32) {
        self.cancel_flight();
        let eye = self.eye_position();
        let forward = (self.target - eye).normalize_or_zero();
        let right = forward.cross(Vec3::Y).normalize_or_zero();
        let up = right.cross(forward).normalize_or_zero();
        let scale = self.distance * 0.0018;
        self.target += right * (-delta_right * scale) + up * (delta_up * scale);
    }

    pub fn zoom_delta(&mut self, scroll_steps: f32) {
        self.cancel_flight();
        let factor = (1.0 - scroll_steps * 0.12).clamp(0.5, 1.8);
        self.distance = (self.distance * factor).clamp(MIN_DISTANCE, MAX_DISTANCE);
    }

    #[must_use]
    pub fn eye_position(&self) -> Vec3 {
        let eff_pitch = (self.pitch + self.parallax_pitch).clamp(MIN_PITCH_RAD, MAX_PITCH_RAD);
        let eff_yaw = self.yaw + self.parallax_yaw;
        let cos_p = eff_pitch.cos();
        let offset = Vec3::new(
            self.distance * cos_p * eff_yaw.sin(),
            self.distance * eff_pitch.sin(),
            self.distance * cos_p * eff_yaw.cos(),
        );
        self.target + offset
    }

    #[must_use]
    pub fn build_matrices(
        &self,
        width_px: f32,
        height_px: f32,
        jitter_ndc: [f32; 2],
    ) -> CameraMatrices {
        let w = width_px.max(1.0);
        let h = height_px.max(1.0);
        let aspect = w / h;
        let eye = self.eye_position();
        let view = camera::rh::view::look_at_mat4(eye, self.target, Vec3::Y);
        let inv_view = view.inverse();
        let base_proj =
            camera::rh::proj::directx::perspective(self.fov_y_rad, aspect, NEAR_Z, FAR_Z);
        let jittered_proj =
            Mat4::from_translation(Vec3::new(jitter_ndc[0], jitter_ndc[1], 0.0)) * base_proj;
        let unjittered_view_proj = base_proj * view;
        let inv_unjittered_view_proj = unjittered_view_proj.inverse();
        let view_proj = jittered_proj * view;
        let inv_view_proj = view_proj.inverse();
        CameraMatrices {
            view,
            inv_view,
            proj: jittered_proj,
            inv_proj: jittered_proj.inverse(),
            view_proj,
            inv_view_proj,
            unjittered_view_proj,
            inv_unjittered_view_proj,
            proj_scale: 0.5 * base_proj.y_axis.y.abs(),
            near_z: NEAR_Z,
            far_z: FAR_Z,
            focus_distance: self.distance,
        }
    }

    #[must_use]
    pub fn build_uniform_from_matrices(
        &self,
        mats: &CameraMatrices,
        width_px: f32,
        height_px: f32,
        elapsed_sec: f32,
        unjittered: bool,
    ) -> GpuCameraUniform {
        let w = width_px.max(1.0);
        let h = height_px.max(1.0);
        let eye = self.eye_position();
        let (vp, ivp) = if unjittered {
            (mats.unjittered_view_proj, mats.inv_unjittered_view_proj)
        } else {
            (mats.view_proj, mats.inv_view_proj)
        };
        GpuCameraUniform {
            view_proj: vp.to_cols_array_2d(),
            inv_view_proj: ivp.to_cols_array_2d(),
            camera_pos_time: [eye.x, eye.y, eye.z, elapsed_sec],
            viewport_params: [w, h, self.distance, 0.0],
        }
    }

    #[must_use]
    pub fn build_uniform(
        &self,
        width_px: f32,
        height_px: f32,
        elapsed_sec: f32,
    ) -> GpuCameraUniform {
        let mats = self.build_matrices(width_px, height_px, [0.0, 0.0]);
        self.build_uniform_from_matrices(&mats, width_px, height_px, elapsed_sec, true)
    }

    fn current_pose(&self) -> CameraPose {
        CameraPose {
            yaw: self.yaw,
            pitch: self.pitch,
            distance: self.distance,
            target: self.target,
        }
    }

    fn apply_pose(&mut self, pose: CameraPose) {
        self.yaw = pose.yaw;
        self.pitch = pose.pitch.clamp(MIN_PITCH_RAD, MAX_PITCH_RAD);
        self.distance = pose.distance.clamp(MIN_DISTANCE, MAX_DISTANCE);
        self.target = pose.target;
    }
}

fn lerp_angle(a: f32, b: f32, t: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    let mut diff = ((b - a + std::f32::consts::PI).rem_euclid(tau)) - std::f32::consts::PI;
    if diff < -std::f32::consts::PI {
        diff += tau;
    }
    a + diff * t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_camera_presets_produce_finite_uniforms() {
        let mut cam = OrbitCamera::default();
        for preset in CameraPresetId::ALL {
            cam.fly_to(preset, 0.0);
            let u = cam.build_uniform(1280.0, 720.0, 1.5);
            assert!(u.view_proj.iter().flatten().all(|v| v.is_finite()));
            assert!(u.inv_view_proj.iter().flatten().all(|v| v.is_finite()));
            assert!(u.camera_pos_time.iter().all(|v| v.is_finite()));
        }
    }

    #[test]
    fn drag_cancels_active_flight() {
        let mut cam = OrbitCamera::default();
        cam.fly_to(CameraPresetId::Back, 0.6);
        assert!(cam.is_flying());
        cam.orbit_delta(0.1, 0.0);
        assert!(!cam.is_flying());
    }
}
