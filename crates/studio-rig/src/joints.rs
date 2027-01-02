use serde::{Deserialize, Serialize};

/// Stable joint identifier for the humanoid skeleton.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub struct JointId(pub u32);

/// Anatomical Range-of-Motion cone constraint around a joint's rest axis.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RomConeLimit {
    pub swing_x_min_deg: f32,
    pub swing_x_max_deg: f32,
    pub swing_z_min_deg: f32,
    pub swing_z_max_deg: f32,
    pub twist_min_deg: f32,
    pub twist_max_deg: f32,
}

impl RomConeLimit {
    pub const FREE: Self = Self {
        swing_x_min_deg: -180.0,
        swing_x_max_deg: 180.0,
        swing_z_min_deg: -180.0,
        swing_z_max_deg: 180.0,
        twist_min_deg: -180.0,
        twist_max_deg: 180.0,
    };
}

/// Complete 41-joint parametric humanoid skeleton (`+Y` up, `+Z` forward, `+X` = character Left).
#[repr(u32)]
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub enum HumanoidJoint {
    Hips = 0,
    Spine = 1,
    Chest = 2,
    UpperChest = 3,
    Neck = 4,
    Head = 5,
    Jaw = 6,
    LeftEye = 7,
    RightEye = 8,
    LeftClavicle = 9,
    LeftScapula = 10,
    LeftUpperArm = 11,
    LeftUpperArmTwist = 12,
    LeftLowerArm = 13,
    LeftForearmTwist = 14,
    LeftHand = 15,
    LeftThumbProximal = 16,
    LeftIndexProximal = 17,
    LeftMiddleProximal = 18,
    RightClavicle = 19,
    RightScapula = 20,
    RightUpperArm = 21,
    RightUpperArmTwist = 22,
    RightLowerArm = 23,
    RightForearmTwist = 24,
    RightHand = 25,
    RightThumbProximal = 26,
    RightIndexProximal = 27,
    RightMiddleProximal = 28,
    LeftUpperLeg = 29,
    LeftLowerLeg = 30,
    LeftFoot = 31,
    LeftToes = 32,
    RightUpperLeg = 33,
    RightLowerLeg = 34,
    RightFoot = 35,
    RightToes = 36,
    LeftIndexDistal = 37,
    LeftMiddleDistal = 38,
    RightIndexDistal = 39,
    RightMiddleDistal = 40,
}

impl HumanoidJoint {
    pub const COUNT: usize = 41;

    pub const ALL: [Self; Self::COUNT] = [
        Self::Hips,
        Self::Spine,
        Self::Chest,
        Self::UpperChest,
        Self::Neck,
        Self::Head,
        Self::Jaw,
        Self::LeftEye,
        Self::RightEye,
        Self::LeftClavicle,
        Self::LeftScapula,
        Self::LeftUpperArm,
        Self::LeftUpperArmTwist,
        Self::LeftLowerArm,
        Self::LeftForearmTwist,
        Self::LeftHand,
        Self::LeftThumbProximal,
        Self::LeftIndexProximal,
        Self::LeftMiddleProximal,
        Self::RightClavicle,
        Self::RightScapula,
        Self::RightUpperArm,
        Self::RightUpperArmTwist,
        Self::RightLowerArm,
        Self::RightForearmTwist,
        Self::RightHand,
        Self::RightThumbProximal,
        Self::RightIndexProximal,
        Self::RightMiddleProximal,
        Self::LeftUpperLeg,
        Self::LeftLowerLeg,
        Self::LeftFoot,
        Self::LeftToes,
        Self::RightUpperLeg,
        Self::RightLowerLeg,
        Self::RightFoot,
        Self::RightToes,
        Self::LeftIndexDistal,
        Self::LeftMiddleDistal,
        Self::RightIndexDistal,
        Self::RightMiddleDistal,
    ];

    #[must_use]
    pub const fn id(self) -> JointId {
        JointId(self as u32)
    }

    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }

    #[must_use]
    pub const fn parent(self) -> Option<Self> {
        match self {
            Self::Hips => None,
            Self::Spine => Some(Self::Hips),
            Self::Chest => Some(Self::Spine),
            Self::UpperChest => Some(Self::Chest),
            Self::Neck => Some(Self::UpperChest),
            Self::Head => Some(Self::Neck),
            Self::Jaw | Self::LeftEye | Self::RightEye => Some(Self::Head),
            Self::LeftClavicle => Some(Self::UpperChest),
            Self::LeftScapula => Some(Self::LeftClavicle),
            Self::LeftUpperArm => Some(Self::LeftScapula),
            Self::LeftUpperArmTwist => Some(Self::LeftUpperArm),
            Self::LeftLowerArm => Some(Self::LeftUpperArmTwist),
            Self::LeftForearmTwist => Some(Self::LeftLowerArm),
            Self::LeftHand => Some(Self::LeftForearmTwist),
            Self::LeftThumbProximal | Self::LeftIndexProximal | Self::LeftMiddleProximal => {
                Some(Self::LeftHand)
            }
            Self::RightClavicle => Some(Self::UpperChest),
            Self::RightScapula => Some(Self::RightClavicle),
            Self::RightUpperArm => Some(Self::RightScapula),
            Self::RightUpperArmTwist => Some(Self::RightUpperArm),
            Self::RightLowerArm => Some(Self::RightUpperArmTwist),
            Self::RightForearmTwist => Some(Self::RightLowerArm),
            Self::RightHand => Some(Self::RightForearmTwist),
            Self::RightThumbProximal | Self::RightIndexProximal | Self::RightMiddleProximal => {
                Some(Self::RightHand)
            }
            Self::LeftUpperLeg => Some(Self::Hips),
            Self::LeftLowerLeg => Some(Self::LeftUpperLeg),
            Self::LeftFoot => Some(Self::LeftLowerLeg),
            Self::LeftToes => Some(Self::LeftFoot),
            Self::RightUpperLeg => Some(Self::Hips),
            Self::RightLowerLeg => Some(Self::RightUpperLeg),
            Self::RightFoot => Some(Self::RightLowerLeg),
            Self::RightToes => Some(Self::RightFoot),
            Self::LeftIndexDistal => Some(Self::LeftIndexProximal),
            Self::LeftMiddleDistal => Some(Self::LeftMiddleProximal),
            Self::RightIndexDistal => Some(Self::RightIndexProximal),
            Self::RightMiddleDistal => Some(Self::RightMiddleProximal),
        }
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Hips => "Hips",
            Self::Spine => "Spine",
            Self::Chest => "Chest",
            Self::UpperChest => "UpperChest",
            Self::Neck => "Neck",
            Self::Head => "Head",
            Self::Jaw => "Jaw",
            Self::LeftEye => "LeftEye",
            Self::RightEye => "RightEye",
            Self::LeftClavicle => "LeftClavicle",
            Self::LeftScapula => "LeftScapula",
            Self::LeftUpperArm => "LeftUpperArm",
            Self::LeftUpperArmTwist => "LeftUpperArmTwist",
            Self::LeftLowerArm => "LeftLowerArm",
            Self::LeftForearmTwist => "LeftForearmTwist",
            Self::LeftHand => "LeftHand",
            Self::LeftThumbProximal => "LeftThumbProximal",
            Self::LeftIndexProximal => "LeftIndexProximal",
            Self::LeftMiddleProximal => "LeftMiddleProximal",
            Self::RightClavicle => "RightClavicle",
            Self::RightScapula => "RightScapula",
            Self::RightUpperArm => "RightUpperArm",
            Self::RightUpperArmTwist => "RightUpperArmTwist",
            Self::RightLowerArm => "RightLowerArm",
            Self::RightForearmTwist => "RightForearmTwist",
            Self::RightHand => "RightHand",
            Self::RightThumbProximal => "RightThumbProximal",
            Self::RightIndexProximal => "RightIndexProximal",
            Self::RightMiddleProximal => "RightMiddleProximal",
            Self::LeftUpperLeg => "LeftUpperLeg",
            Self::LeftLowerLeg => "LeftLowerLeg",
            Self::LeftFoot => "LeftFoot",
            Self::LeftToes => "LeftToes",
            Self::RightUpperLeg => "RightUpperLeg",
            Self::RightLowerLeg => "RightLowerLeg",
            Self::RightFoot => "RightFoot",
            Self::RightToes => "RightToes",
            Self::LeftIndexDistal => "LeftIndexDistal",
            Self::LeftMiddleDistal => "LeftMiddleDistal",
            Self::RightIndexDistal => "RightIndexDistal",
            Self::RightMiddleDistal => "RightMiddleDistal",
        }
    }

    /// Maps this joint to its canonical VRM 1.0 `VRMC_vrm.humanoid.humanBones` key, if any.
    #[must_use]
    pub const fn vrm_humanoid_name(self) -> Option<&'static str> {
        match self {
            Self::Hips => Some("hips"),
            Self::Spine => Some("spine"),
            Self::Chest => Some("chest"),
            Self::UpperChest => Some("upperChest"),
            Self::Neck => Some("neck"),
            Self::Head => Some("head"),
            Self::Jaw => Some("jaw"),
            Self::LeftEye => Some("leftEye"),
            Self::RightEye => Some("rightEye"),
            Self::LeftClavicle => Some("leftShoulder"),
            Self::LeftUpperArm => Some("leftUpperArm"),
            Self::LeftLowerArm => Some("leftLowerArm"),
            Self::LeftHand => Some("leftHand"),
            Self::LeftThumbProximal => Some("leftThumbProximal"),
            Self::LeftIndexProximal => Some("leftIndexProximal"),
            Self::LeftMiddleProximal => Some("leftMiddleProximal"),
            Self::LeftIndexDistal => Some("leftIndexDistal"),
            Self::LeftMiddleDistal => Some("leftMiddleDistal"),
            Self::RightClavicle => Some("rightShoulder"),
            Self::RightUpperArm => Some("rightUpperArm"),
            Self::RightLowerArm => Some("rightLowerArm"),
            Self::RightHand => Some("rightHand"),
            Self::RightThumbProximal => Some("rightThumbProximal"),
            Self::RightIndexProximal => Some("rightIndexProximal"),
            Self::RightMiddleProximal => Some("rightMiddleProximal"),
            Self::RightIndexDistal => Some("rightIndexDistal"),
            Self::RightMiddleDistal => Some("rightMiddleDistal"),
            Self::LeftUpperLeg => Some("leftUpperLeg"),
            Self::LeftLowerLeg => Some("leftLowerLeg"),
            Self::LeftFoot => Some("leftFoot"),
            Self::LeftToes => Some("leftToes"),
            Self::RightUpperLeg => Some("rightUpperLeg"),
            Self::RightLowerLeg => Some("rightLowerLeg"),
            Self::RightFoot => Some("rightFoot"),
            Self::RightToes => Some("rightToes"),
            Self::LeftScapula
            | Self::LeftUpperArmTwist
            | Self::LeftForearmTwist
            | Self::RightScapula
            | Self::RightUpperArmTwist
            | Self::RightForearmTwist => None,
        }
    }

    /// Physiological Range-of-Motion cone limit for this joint.
    #[must_use]
    pub const fn rom_limit(self) -> RomConeLimit {
        match self {
            Self::LeftClavicle | Self::RightClavicle => RomConeLimit {
                swing_x_min_deg: -15.0,
                swing_x_max_deg: 20.0,
                swing_z_min_deg: -10.0,
                swing_z_max_deg: 35.0,
                twist_min_deg: -10.0,
                twist_max_deg: 10.0,
            },
            Self::LeftScapula | Self::RightScapula => RomConeLimit {
                swing_x_min_deg: -20.0,
                swing_x_max_deg: 25.0,
                swing_z_min_deg: -15.0,
                swing_z_max_deg: 40.0,
                twist_min_deg: -15.0,
                twist_max_deg: 15.0,
            },
            Self::LeftUpperArm | Self::RightUpperArm => RomConeLimit {
                swing_x_min_deg: -55.0,
                swing_x_max_deg: 170.0,
                swing_z_min_deg: -30.0,
                swing_z_max_deg: 170.0,
                twist_min_deg: -85.0,
                twist_max_deg: 85.0,
            },
            Self::LeftLowerArm | Self::RightLowerArm => RomConeLimit {
                swing_x_min_deg: 0.0,
                swing_x_max_deg: 142.0,
                swing_z_min_deg: -5.0,
                swing_z_max_deg: 5.0,
                twist_min_deg: -90.0,
                twist_max_deg: 90.0,
            },
            Self::LeftForearmTwist | Self::RightForearmTwist => RomConeLimit {
                swing_x_min_deg: 0.0,
                swing_x_max_deg: 0.0,
                swing_z_min_deg: 0.0,
                swing_z_max_deg: 0.0,
                twist_min_deg: -90.0,
                twist_max_deg: 90.0,
            },
            Self::LeftUpperLeg | Self::RightUpperLeg => RomConeLimit {
                swing_x_min_deg: -30.0,
                swing_x_max_deg: 125.0,
                swing_z_min_deg: -25.0,
                swing_z_max_deg: 55.0,
                twist_min_deg: -45.0,
                twist_max_deg: 45.0,
            },
            Self::LeftLowerLeg | Self::RightLowerLeg => RomConeLimit {
                swing_x_min_deg: 0.0,
                swing_x_max_deg: 145.0,
                swing_z_min_deg: -5.0,
                swing_z_max_deg: 5.0,
                twist_min_deg: -15.0,
                twist_max_deg: 15.0,
            },
            Self::Neck | Self::Head => RomConeLimit {
                swing_x_min_deg: -45.0,
                swing_x_max_deg: 55.0,
                swing_z_min_deg: -35.0,
                swing_z_max_deg: 35.0,
                twist_min_deg: -65.0,
                twist_max_deg: 65.0,
            },
            Self::Spine | Self::Chest | Self::UpperChest => RomConeLimit {
                swing_x_min_deg: -25.0,
                swing_x_max_deg: 45.0,
                swing_z_min_deg: -25.0,
                swing_z_max_deg: 25.0,
                twist_min_deg: -35.0,
                twist_max_deg: 35.0,
            },
            _ => RomConeLimit::FREE,
        }
    }
}
