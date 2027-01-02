//! What the files of the models leave wrong about their bones, put right once
//! on load.
use super::{BoneRole, SculptedBone};

/// Tells every bone which limb it goes with. The files forget the little
/// fingers and the heels.
pub(super) fn sort_limbs(bones: &mut [SculptedBone]) {
    use BoneRole::*;
    let count = bones.len();
    for i in 0..count {
        let up = |&b: &usize| usize::try_from(bones[b].parent).ok().filter(|&p| p < count);
        let line = std::iter::successors(Some(i), up).take(count);
        let roles: Vec<_> = line.map(|b| bones[b].role).collect();
        let slot = roles.iter().find_map(|role| match role {
            UpperArmL => Some(1),
            UpperArmR => Some(2),
            UpperLegL => Some(3),
            UpperLegR => Some(4),
            _ => None,
        });
        if let Some(slot) = slot {
            let far = |r: &BoneRole| matches!(r, LowerArmL | LowerArmR | LowerLegL | LowerLegR);
            bones[i].limb_slot = slot;
            bones[i].is_distal = roles.iter().any(far);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::couture::tests::asset;

    /// The files leave the little fingers and the heels to the trunk, so they
    /// stayed in the air when a limb was taken away.
    #[test]
    fn all_of_a_hand_and_a_foot_goes_with_its_limb() {
        for sex in ["female", "male"] {
            let bones = &asset(sex).bones;
            let limb = |name: &str| {
                let bone = bones.iter().find(|b| b.name == name);
                let bone = bone.unwrap_or_else(|| panic!("{sex} has no {name}"));
                (bone.limb_slot, bone.is_distal)
            };
            for (side, arm, leg) in [("L", 1, 3), ("R", 2, 4)] {
                for digit in ["Thumb", "Index", "Middle", "Ring", "Little"] {
                    for n in 1..=3 {
                        let name = format!("{digit}_0{n}.{side}");
                        assert_eq!(limb(&name), (arm, true), "{sex} {name}");
                    }
                }
                for (name, place) in [
                    ("UpperArm", (arm, false)),
                    ("UpperArmTwist", (arm, false)),
                    ("LowerArm", (arm, true)),
                    ("Hand", (arm, true)),
                    ("Metacarpal_Little", (arm, true)),
                    ("UpperLeg", (leg, false)),
                    ("LowerLeg", (leg, true)),
                    ("Foot", (leg, true)),
                    ("Toes", (leg, true)),
                    ("Heel", (leg, true)),
                    // The shoulder and the hip stay with the trunk.
                    ("Clavicle", (0, false)),
                    ("Scapula", (0, false)),
                    ("Glute", (0, false)),
                ] {
                    assert_eq!(
                        limb(&format!("{name}.{side}")),
                        place,
                        "{sex} {name}.{side}"
                    );
                }
            }
            for name in ["Hips", "Spine", "UpperChest", "Neck", "Head", "Jaw"] {
                let (slot, far) = limb(name);
                assert!(!(1..=4).contains(&slot) && !far, "{sex} {name} {slot}");
            }
        }
    }
}
