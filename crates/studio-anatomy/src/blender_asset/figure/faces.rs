//! Expressions of an exported model, named like the presets of VRM 1.0.
use super::super::{
    deform_sculpted_character, joined, CausalDeformParams, EvaluatedSculptedCharacter,
    EvaluatedSculptedSubmesh, FacePose, Mat4, SculptedCharacterAsset,
};
use super::{Bind, Morph, Vec3};
use studio_schema::{FacialExpressionPreset, MeshDetailLevel};

/// How one expression is made.
struct Face {
    name: &'static str,
    mood: FacialExpressionPreset,
    pose: FacePose,
}

fn all() -> Vec<Face> {
    use FacialExpressionPreset::{Angry, Happy, Neutral, Sad, Surprised};
    let calm = FacePose::default();
    let lids = |lids: [f32; 2]| FacePose { lids, ..calm };
    let moods = [
        ("happy", Happy),
        ("angry", Angry),
        ("sad", Sad),
        ("surprised", Surprised),
    ];
    let poses = [
        ("relaxed", FacePose::RELAXED),
        ("blink", lids([1.0, 1.0])),
        ("blinkLeft", lids([1.0, 0.0])),
        ("blinkRight", lids([0.0, 1.0])),
    ];
    let moods = moods.map(|(name, mood)| Face {
        name,
        mood,
        pose: calm,
    });
    let poses = poses.into_iter().chain(FacePose::VOWELS);
    let poses = poses.map(|(name, pose)| Face {
        name,
        mood: Neutral,
        pose,
    });
    moods.into_iter().chain(poses).collect()
}

/// The bare head at rest and in every expression.
pub(super) struct Faces {
    rest: EvaluatedSculptedCharacter,
    moved: Vec<(&'static str, EvaluatedSculptedCharacter)>,
}

impl Faces {
    /// `still` is the figure without any expression.
    pub fn new(
        asset: &SculptedCharacterAsset,
        still: &CausalDeformParams,
        detail: MeshDetailLevel,
    ) -> Self {
        // Clothes and hair take most of the time and do not change a face.
        let bare = CausalDeformParams {
            hair_style: 0,
            outfit_style: 0,
            linea: Default::default(),
            wardrobe: Default::default(),
            hair_offsets: Vec::new(),
            ..still.clone()
        };
        let rest = deform_sculpted_character(asset, &bare, detail);
        let moved = std::thread::scope(|s| {
            let jobs: Vec<_> = all()
                .into_iter()
                .map(|face| {
                    let bare = &bare;
                    s.spawn(move || {
                        let p = CausalDeformParams {
                            expression_preset: face.mood,
                            expression_intensity: 1.0,
                            face_pose: face.pose,
                            ..bare.clone()
                        };
                        (face.name, deform_sculpted_character(asset, &p, detail))
                    })
                })
                .collect();
            jobs.into_iter().map(joined).collect()
        });
        Self { rest, moved }
    }

    /// Way of every point of this surface in each expression. `head` is the
    /// number of its joint, and `on_head` tells what hangs on it.
    pub fn morphs(
        &self,
        sm: &EvaluatedSculptedSubmesh,
        binds: &[Bind],
        head: usize,
        on_head: &[bool],
    ) -> Vec<Morph> {
        let same = |s: &&EvaluatedSculptedSubmesh| {
            s.name == sm.name
                && s.material_id == sm.material_id
                && s.vertices.len() == sm.vertices.len()
        };
        let Some(rest) = self.rest.submeshes.iter().find(same) else {
            return Vec::new();
        };
        let at = self.rest.pose.mats[head];
        self.moved
            .iter()
            .filter_map(|(name, face)| {
                let moved = face.submeshes.iter().find(same)?;
                let back = at * face.pose.mats[head].inverse();
                Some(Morph {
                    name,
                    deltas: deltas(rest, moved, binds, on_head, back),
                })
            })
            .collect()
    }
}

/// Differences in the resting head's space. `back` undoes the nod inside an
/// expression, and only what hangs on the head may move.
fn deltas(
    rest: &EvaluatedSculptedSubmesh,
    face: &EvaluatedSculptedSubmesh,
    binds: &[Bind],
    on_head: &[bool],
    back: Mat4,
) -> Vec<(u32, Vec3)> {
    let share = |(joints, weights): &Bind| -> f32 {
        let held = joints.iter().zip(weights);
        held.filter(|(j, _)| on_head[usize::from(**j)])
            .map(|(_, w)| w)
            .sum()
    };
    let points = rest.vertices.iter().zip(&face.vertices);
    (0u32..)
        .zip(points.zip(binds))
        .filter_map(|(i, ((a, b), bind))| {
            let d = (back.transform_point3(b.pos) - a.pos) * share(bind).min(1.0);
            (d.length_squared() > 4e-9).then_some((i, d))
        })
        .collect()
}
