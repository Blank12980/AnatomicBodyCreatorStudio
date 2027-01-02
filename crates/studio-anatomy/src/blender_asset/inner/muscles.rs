//! The muscles under the skin. Each is a strap laid on the flesh from its
//! origin to its insertion, thick in the middle and sunk at its rims, where
//! the next one begins. Addresses are those of the female canon: millimetres
//! on the trunk, shares of the length and degrees around the limbs.
use super::{
    canon::Chart,
    shell::{Shell, Spot},
    smoothstep01,
    solid::along,
    Vec2, Vec3,
};
use At::*;

/// A place on the left half of the body, see [`Chart`].
#[derive(Clone, Copy, Debug)]
pub(super) enum At {
    /// Front and back of the trunk: across and height.
    Front(f32, f32),
    Back(f32, f32),
    /// Height of the trunk and degrees from the front around the left side.
    Side(f32, f32),
    /// Top of the shoulder: across and depth.
    Top(f32, f32),
    Arm(f32, f32),
    Fore(f32, f32),
    Thigh(f32, f32),
    Shin(f32, f32),
    /// Height of the neck and degrees, as on the trunk.
    Neck(f32, f32),
    /// Millimetres of the head, the eye line is zero.
    Skull(f32, f32, f32),
    /// Back and palm of the hand: share of the way to the knuckles, and
    /// across from the first (-1) to the last of them (1).
    Dorsum(f32, f32),
    Palm(f32, f32),
    /// Share of the first bone of the thumb and degrees from its back.
    Thumb(f32, f32),
    /// The same for the foot, from the ankle to the balls of the toes.
    Instep(f32, f32),
    Sole(f32, f32),
    /// Both edges of the foot, with the height over the ground.
    Medial(f32, f32),
    Lateral(f32, f32),
}

pub(super) struct Strap {
    pub name: &'static str,
    /// Places of its middle line. The half width is in degrees on limbs and
    /// neck, in millimetres on the trunk.
    path: &'static [(At, f32)],
    /// Share of the length that is sinew at either end.
    sinew: [f32; 2],
    /// Lies this much lower than its neighbours, millimetres.
    deep: f32,
}

const fn strap(
    name: &'static str,
    sinew: [f32; 2],
    deep: f32,
    path: &'static [(At, f32)],
) -> Strap {
    Strap {
        name,
        path,
        sinew,
        deep,
    }
}

/// The part of the body a strap is set in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ground {
    Trunk,
    Neck,
    Head,
    Arm,
    Fore,
    Hand,
    Thigh,
    Shin,
    Foot,
}

/// White from end to end.
const SHEET: [f32; 2] = [1.0, 1.0];

pub(super) const STRAPS: &[Strap] = &[
    // Head and neck.
    strap(
        "Mus_Temporalis",
        [0.05, 0.16],
        0.0,
        &[
            (Skull(60.0, 62.0, -20.0), 12.0),
            (Skull(66.0, 48.0, -10.0), 31.0),
            (Skull(70.0, 28.0, 4.0), 37.0),
            (Skull(70.0, 8.0, 20.0), 24.0),
            (Skull(64.0, -12.0, 30.0), 8.0),
        ],
    ),
    strap(
        "Mus_Masseter",
        [0.12, 0.08],
        0.0,
        &[
            (Skull(60.0, -18.0, 36.0), 12.0),
            (Skull(60.0, -38.0, 25.0), 15.5),
            (Skull(54.0, -58.0, 13.0), 14.0),
            (Skull(48.0, -68.0, 8.0), 9.0),
        ],
    ),
    strap(
        "Mus_Sternocleidomastoid_St",
        [0.06, 0.10],
        0.0,
        &[
            (Neck(1507.0, 111.0), 11.0),
            (Neck(1470.0, 87.0), 14.0),
            (Neck(1432.0, 55.0), 13.0),
            (Neck(1400.0, 27.0), 10.0),
            (Front(8.0, 1367.0), 5.0),
        ],
    ),
    strap(
        "Mus_Sternocleidomastoid_Cl",
        [0.06, 0.06],
        0.6,
        &[
            (Neck(1496.0, 106.0), 10.0),
            (Neck(1450.0, 86.0), 14.0),
            (Neck(1412.0, 62.0), 15.0),
            (Front(36.0, 1371.0), 11.0),
        ],
    ),
    strap(
        "Mus_SpleniusCapitis",
        [0.05, 0.05],
        0.4,
        &[
            (Neck(1516.0, 138.0), 13.0),
            (Neck(1460.0, 134.0), 18.0),
            (Neck(1414.0, 130.0), 17.0),
        ],
    ),
    strap(
        "Mus_Scalenes",
        [0.05, 0.05],
        1.0,
        &[
            (Neck(1462.0, 112.0), 11.0),
            (Neck(1426.0, 106.0), 16.0),
            (Neck(1394.0, 96.0), 18.0),
        ],
    ),
    strap(
        "Mus_Sternohyoid",
        [0.05, 0.10],
        0.4,
        &[
            (Neck(1444.0, 13.0), 11.0),
            (Neck(1408.0, 13.0), 13.0),
            (Front(8.0, 1370.0), 7.0),
        ],
    ),
    // Chest and belly.
    strap(
        "Mus_PecMajor_Clav",
        [0.04, 0.16],
        0.0,
        &[
            (Front(24.0, 1354.0), 13.0),
            (Front(62.0, 1344.0), 19.0),
            (Front(98.0, 1326.0), 18.0),
            (Arm(0.06, 32.0), 17.0),
            (Arm(0.20, 22.0), 9.0),
        ],
    ),
    strap(
        "Mus_PecMajor_Stern",
        [0.04, 0.14],
        0.0,
        &[
            (Front(11.0, 1292.0), 33.0),
            (Front(50.0, 1292.0), 34.0),
            (Front(88.0, 1296.0), 26.0),
            (Arm(0.10, 48.0), 18.0),
            (Arm(0.24, 30.0), 9.0),
        ],
    ),
    strap(
        "Mus_PecMajor_Costal",
        [0.05, 0.14],
        0.2,
        &[
            (Front(15.0, 1238.0), 18.0),
            (Front(54.0, 1246.0), 22.0),
            (Front(92.0, 1264.0), 20.0),
            (Arm(0.12, 66.0), 14.0),
            (Arm(0.24, 38.0), 7.0),
        ],
    ),
    strap(
        "Mus_RectusAb_0",
        [0.10, 0.12],
        0.0,
        &[
            (Front(33.0, 1220.0), 24.0),
            (Front(33.0, 1194.0), 27.5),
            (Front(33.0, 1167.0), 26.5),
        ],
    ),
    strap(
        "Mus_RectusAb_1",
        [0.12, 0.12],
        0.0,
        &[
            (Front(33.0, 1165.0), 26.5),
            (Front(32.5, 1139.0), 27.5),
            (Front(32.0, 1112.0), 26.5),
        ],
    ),
    strap(
        "Mus_RectusAb_2",
        [0.12, 0.12],
        0.0,
        &[
            (Front(32.0, 1110.0), 26.5),
            (Front(31.5, 1084.0), 27.0),
            (Front(31.0, 1057.0), 26.0),
        ],
    ),
    strap(
        "Mus_RectusAb_3",
        [0.06, 0.14],
        0.0,
        &[
            (Front(31.0, 1055.0), 26.0),
            (Front(28.0, 1010.0), 24.0),
            (Front(21.0, 960.0), 18.0),
            (Front(12.0, 908.0), 10.0),
        ],
    ),
    strap(
        "Fascia_LineaAlba",
        SHEET,
        4.0,
        &[
            (Front(0.0, 1230.0), 34.0),
            (Front(0.0, 1190.0), 58.0),
            (Front(0.0, 1130.0), 62.0),
            (Front(0.0, 1050.0), 60.0),
            (Front(0.0, 980.0), 46.0),
            (Front(0.0, 900.0), 14.0),
        ],
    ),
    strap(
        "Mus_Serratus_0",
        [0.04, 0.06],
        0.4,
        &[
            (Side(1276.0, 112.0), 9.0),
            (Side(1262.0, 90.0), 12.0),
            (Side(1248.0, 68.0), 9.0),
        ],
    ),
    strap(
        "Mus_Serratus_1",
        [0.04, 0.06],
        0.4,
        &[
            (Side(1250.0, 112.0), 9.0),
            (Side(1236.0, 90.0), 12.0),
            (Side(1222.0, 67.0), 9.0),
        ],
    ),
    strap(
        "Mus_Serratus_2",
        [0.04, 0.06],
        0.4,
        &[
            (Side(1224.0, 112.0), 9.0),
            (Side(1210.0, 90.0), 12.0),
            (Side(1196.0, 67.0), 9.0),
        ],
    ),
    strap(
        "Mus_Serratus_3",
        [0.04, 0.06],
        0.4,
        &[
            (Side(1198.0, 110.0), 9.0),
            (Side(1184.0, 90.0), 11.0),
            (Side(1172.0, 70.0), 8.0),
        ],
    ),
    strap(
        "Mus_ExternalOblique",
        [0.04, 0.34],
        0.2,
        &[
            (Side(1240.0, 54.0), 12.0),
            (Side(1206.0, 58.0), 30.0),
            (Side(1156.0, 63.0), 38.0),
            (Side(1102.0, 63.0), 42.0),
            (Side(1050.0, 58.0), 42.0),
            (Front(76.0, 1004.0), 30.0),
            (Front(47.0, 950.0), 16.0),
            (Front(26.0, 912.0), 7.0),
        ],
    ),
    strap(
        "Mus_ExternalOblique_Post",
        [0.05, 0.08],
        0.3,
        &[
            (Side(1172.0, 98.0), 20.0),
            (Side(1120.0, 104.0), 34.0),
            (Side(1066.0, 104.0), 36.0),
            (Side(1020.0, 98.0), 26.0),
        ],
    ),
    // Back.
    strap(
        "Mus_Trap_Upper",
        [0.05, 0.05],
        0.0,
        &[
            (Neck(1516.0, 166.0), 14.0),
            (Neck(1468.0, 160.0), 21.0),
            (Neck(1426.0, 146.0), 28.0),
            (Top(60.0, -40.0), 25.0),
            (Top(96.0, -30.0), 21.0),
            (Top(128.0, -18.0), 13.0),
        ],
    ),
    strap(
        "Mus_Trap_Mid",
        [0.10, 0.08],
        0.0,
        &[
            (Back(1.0, 1346.0), 50.0),
            (Back(36.0, 1350.0), 42.0),
            (Back(82.0, 1360.0), 23.0),
            (Back(124.0, 1366.0), 10.0),
        ],
    ),
    strap(
        "Mus_Trap_Lower",
        [0.08, 0.10],
        0.0,
        &[
            (Back(2.0, 1186.0), 5.0),
            (Back(12.0, 1230.0), 15.0),
            (Back(26.0, 1282.0), 27.0),
            (Back(56.0, 1332.0), 19.0),
        ],
    ),
    strap(
        "Mus_Rhomboid",
        [0.06, 0.06],
        1.6,
        &[
            (Back(12.0, 1322.0), 28.0),
            (Back(40.0, 1294.0), 34.0),
            (Back(66.0, 1262.0), 26.0),
        ],
    ),
    strap(
        "Mus_Infraspinatus",
        [0.04, 0.16],
        0.2,
        &[
            (Back(62.0, 1284.0), 21.0),
            (Back(94.0, 1302.0), 25.0),
            (Back(126.0, 1322.0), 17.0),
            (Arm(0.10, -165.0), 13.0),
        ],
    ),
    strap(
        "Mus_TeresMajor",
        [0.05, 0.14],
        0.3,
        &[
            (Back(78.0, 1238.0), 12.0),
            (Back(106.0, 1260.0), 16.0),
            (Back(130.0, 1284.0), 14.0),
            (Arm(0.14, 168.0), 13.0),
        ],
    ),
    strap(
        "Mus_LatissimusDorsi",
        [0.12, 0.10],
        0.4,
        &[
            (Back(18.0, 1040.0), 24.0),
            (Back(40.0, 1096.0), 44.0),
            (Back(68.0, 1154.0), 58.0),
            (Back(100.0, 1212.0), 44.0),
            (Side(1262.0, 122.0), 22.0),
            (Arm(0.14, 130.0), 15.0),
            (Arm(0.24, 108.0), 8.0),
        ],
    ),
    strap(
        "Mus_ErectorSpinae",
        [0.20, 0.10],
        1.2,
        &[
            (Back(22.0, 990.0), 12.0),
            (Back(27.0, 1060.0), 21.0),
            (Back(28.0, 1130.0), 21.0),
            (Back(24.0, 1200.0), 15.0),
            (Back(18.0, 1260.0), 9.0),
        ],
    ),
    strap(
        "Fascia_Thoracolumbar",
        SHEET,
        0.3,
        &[
            (Back(0.0, 896.0), 8.0),
            (Back(0.0, 936.0), 18.0),
            (Back(0.0, 985.0), 40.0),
            (Back(0.0, 1030.0), 52.0),
            (Back(0.0, 1080.0), 46.0),
            (Back(0.0, 1130.0), 27.0),
            (Back(0.0, 1196.0), 3.5),
        ],
    ),
    strap(
        "Fascia_Nuchae",
        SHEET,
        1.8,
        &[
            (Neck(1522.0, 180.0), 8.0),
            (Neck(1456.0, 180.0), 8.0),
            (Neck(1400.0, 180.0), 9.0),
            (Back(0.0, 1360.0), 10.0),
            (Back(0.0, 1280.0), 7.0),
            (Back(0.0, 1180.0), 6.0),
            (Back(0.0, 1110.0), 5.0),
        ],
    ),
    // Shoulder and arm.
    strap(
        "Mus_Deltoid_Ant",
        [0.05, 0.12],
        0.0,
        &[
            (Front(103.0, 1370.0), 13.0),
            (Arm(0.06, -12.0), 28.0),
            (Arm(0.20, -22.0), 29.0),
            (Arm(0.34, -48.0), 20.0),
            (Arm(0.47, -74.0), 8.0),
        ],
    ),
    strap(
        "Mus_Deltoid_Lat",
        [0.05, 0.12],
        0.0,
        &[
            (Arm(-0.09, -96.0), 16.0),
            (Arm(0.07, -88.0), 32.0),
            (Arm(0.20, -88.0), 32.0),
            (Arm(0.34, -86.0), 23.0),
            (Arm(0.48, -84.0), 9.0),
        ],
    ),
    strap(
        "Mus_Deltoid_Post",
        [0.08, 0.12],
        0.0,
        &[
            (Back(114.0, 1350.0), 14.0),
            (Arm(0.07, -160.0), 30.0),
            (Arm(0.20, -148.0), 30.0),
            (Arm(0.34, -118.0), 21.0),
            (Arm(0.47, -94.0), 8.0),
        ],
    ),
    strap(
        "Mus_Biceps_Long",
        [0.10, 0.12],
        0.0,
        &[
            (Arm(0.16, -2.0), 10.0),
            (Arm(0.32, -16.0), 27.0),
            (Arm(0.50, -22.0), 35.0),
            (Arm(0.68, -20.0), 34.0),
            (Arm(0.84, -8.0), 21.0),
            (Arm(0.99, 6.0), 9.0),
        ],
    ),
    strap(
        "Mus_Biceps_Short",
        [0.10, 0.12],
        0.0,
        &[
            (Arm(0.16, 42.0), 12.0),
            (Arm(0.32, 40.0), 27.0),
            (Arm(0.50, 41.0), 35.0),
            (Arm(0.68, 40.0), 34.0),
            (Arm(0.84, 30.0), 21.0),
            (Arm(0.99, 12.0), 9.0),
        ],
    ),
    strap(
        "Mus_Brachialis",
        [0.05, 0.05],
        0.8,
        &[
            (Arm(0.42, -68.0), 14.0),
            (Arm(0.60, -64.0), 22.0),
            (Arm(0.78, -56.0), 24.0),
            (Arm(0.95, -40.0), 16.0),
        ],
    ),
    strap(
        "Mus_Brachialis_Med",
        [0.05, 0.05],
        0.9,
        &[
            (Arm(0.46, 86.0), 12.0),
            (Arm(0.68, 82.0), 18.0),
            (Arm(0.92, 62.0), 14.0),
        ],
    ),
    strap(
        "Mus_Triceps_Long",
        [0.06, 0.32],
        0.0,
        &[
            (Arm(0.10, 150.0), 16.0),
            (Arm(0.28, 138.0), 36.0),
            (Arm(0.46, 134.0), 47.0),
            (Arm(0.62, 144.0), 40.0),
            (Arm(0.78, 166.0), 25.0),
            (Arm(0.97, 180.0), 15.0),
        ],
    ),
    strap(
        "Mus_Triceps_Lat",
        [0.06, 0.32],
        0.0,
        &[
            (Arm(0.20, -150.0), 16.0),
            (Arm(0.34, -134.0), 34.0),
            (Arm(0.50, -126.0), 46.0),
            (Arm(0.64, -138.0), 39.0),
            (Arm(0.78, -164.0), 24.0),
            (Arm(0.97, -180.0), 14.0),
        ],
    ),
    strap(
        "Mus_Brachioradialis",
        [0.05, 0.42],
        0.0,
        &[
            (Arm(0.80, -64.0), 13.0),
            (Arm(0.97, -52.0), 23.0),
            (Fore(0.14, -34.0), 28.0),
            (Fore(0.30, -20.0), 27.0),
            (Fore(0.48, -10.0), 20.0),
            (Fore(0.70, -6.0), 10.0),
            (Fore(0.95, -8.0), 7.0),
        ],
    ),
    strap(
        "Mus_ExtensorCarpiRadialis",
        [0.05, 0.45],
        0.1,
        &[
            (Arm(0.93, -88.0), 12.0),
            (Fore(0.10, -70.0), 22.0),
            (Fore(0.26, -60.0), 25.0),
            (Fore(0.44, -50.0), 19.0),
            (Fore(0.66, -38.0), 11.0),
            (Fore(0.97, -36.0), 8.0),
        ],
    ),
    strap(
        "Mus_ExtensorDig",
        [0.06, 0.36],
        0.1,
        &[
            (Arm(0.99, -110.0), 10.0),
            (Fore(0.14, -102.0), 21.0),
            (Fore(0.32, -96.0), 27.0),
            (Fore(0.52, -88.0), 25.0),
            (Fore(0.74, -82.0), 19.0),
            (Fore(0.98, -78.0), 18.0),
        ],
    ),
    strap(
        "Mus_ExtensorCarpiUlnaris",
        [0.06, 0.36],
        0.1,
        &[
            (Fore(0.02, -134.0), 10.0),
            (Fore(0.16, -138.0), 21.0),
            (Fore(0.36, -138.0), 25.0),
            (Fore(0.58, -138.0), 20.0),
            (Fore(0.80, -142.0), 12.0),
            (Fore(0.98, -144.0), 8.0),
        ],
    ),
    strap(
        "Mus_FlexorCarpiU",
        [0.06, 0.36],
        0.0,
        &[
            (Arm(0.98, 116.0), 12.0),
            (Fore(0.12, 142.0), 26.0),
            (Fore(0.32, 152.0), 29.0),
            (Fore(0.55, 154.0), 25.0),
            (Fore(0.78, 150.0), 14.0),
            (Fore(0.98, 138.0), 9.0),
        ],
    ),
    strap(
        "Mus_FlexorDigitorum",
        [0.06, 0.36],
        0.2,
        &[
            (Arm(0.97, 100.0), 12.0),
            (Fore(0.12, 104.0), 24.0),
            (Fore(0.32, 110.0), 28.0),
            (Fore(0.54, 110.0), 27.0),
            (Fore(0.76, 104.0), 20.0),
            (Fore(0.98, 96.0), 14.0),
        ],
    ),
    strap(
        "Mus_FlexorCarpiR",
        [0.06, 0.42],
        0.0,
        &[
            (Arm(0.96, 88.0), 12.0),
            (Fore(0.12, 72.0), 22.0),
            (Fore(0.32, 66.0), 26.0),
            (Fore(0.54, 66.0), 20.0),
            (Fore(0.76, 66.0), 11.0),
            (Fore(0.97, 64.0), 8.0),
        ],
    ),
    strap(
        "Mus_PronatorTeres",
        [0.06, 0.12],
        0.4,
        &[
            (Arm(0.95, 72.0), 12.0),
            (Fore(0.08, 46.0), 20.0),
            (Fore(0.20, 28.0), 20.0),
            (Fore(0.32, 6.0), 12.0),
        ],
    ),
    strap(
        "Mus_FlexorPollicis",
        [0.10, 0.30],
        0.8,
        &[
            (Fore(0.40, 30.0), 14.0),
            (Fore(0.60, 26.0), 24.0),
            (Fore(0.80, 26.0), 24.0),
            (Fore(0.98, 28.0), 16.0),
        ],
    ),
    strap(
        "Mus_AbductorPollicis",
        [0.10, 0.30],
        0.2,
        &[
            (Fore(0.56, -66.0), 9.0),
            (Fore(0.72, -46.0), 14.0),
            (Fore(0.86, -24.0), 12.0),
            (Fore(0.99, -10.0), 8.0),
        ],
    ),
    // Hip and thigh.
    strap(
        "Mus_GluteusMaximus",
        [0.10, 0.10],
        0.0,
        &[
            (Back(42.0, 960.0), 27.0),
            (Back(74.0, 942.0), 37.0),
            (Back(110.0, 918.0), 37.0),
            (Thigh(0.075, -112.0), 27.0),
            (Thigh(0.18, -98.0), 9.0),
        ],
    ),
    strap(
        "Mus_GluteusMaximus_Inf",
        [0.08, 0.10],
        0.0,
        &[
            (Back(13.0, 922.0), 22.0),
            (Back(46.0, 901.0), 34.0),
            (Back(84.0, 877.0), 36.0),
            (Thigh(0.17, -138.0), 31.0),
            (Thigh(0.28, -116.0), 10.0),
        ],
    ),
    strap(
        "Mus_GluteusMedius",
        [0.10, 0.12],
        0.3,
        &[
            (Side(1026.0, 108.0), 46.0),
            (Side(990.0, 108.0), 52.0),
            (Side(944.0, 99.0), 32.0),
            (Thigh(0.02, -94.0), 14.0),
        ],
    ),
    strap(
        "Mus_TFL",
        [0.06, 0.16],
        0.0,
        &[
            (Side(1004.0, 62.0), 9.0),
            (Thigh(-0.07, -52.0), 17.0),
            (Thigh(0.04, -62.0), 21.0),
            (Thigh(0.17, -75.0), 13.0),
        ],
    ),
    strap(
        "Fascia_ITBand",
        SHEET,
        0.0,
        &[
            (Thigh(0.02, -86.0), 6.0),
            (Thigh(0.14, -88.0), 15.0),
            (Thigh(0.35, -98.0), 14.0),
            (Thigh(0.60, -99.0), 13.0),
            (Thigh(0.85, -92.0), 12.0),
            (Thigh(1.00, -80.0), 12.0),
            (Shin(0.05, -56.0), 10.0),
        ],
    ),
    strap(
        "Mus_Sartorius",
        [0.04, 0.14],
        0.0,
        &[
            (Front(112.0, 994.0), 8.0),
            (Thigh(0.05, -24.0), 12.0),
            (Thigh(0.18, 14.0), 14.0),
            (Thigh(0.36, 44.0), 15.0),
            (Thigh(0.56, 67.0), 15.0),
            (Thigh(0.76, 89.0), 14.0),
            (Thigh(0.93, 106.0), 13.0),
            (Shin(0.06, 72.0), 11.0),
        ],
    ),
    strap(
        "Mus_RectusFemoris",
        [0.08, 0.20],
        0.0,
        &[
            (Thigh(0.0, -38.0), 7.0),
            (Thigh(0.10, -20.0), 21.0),
            (Thigh(0.22, -9.0), 29.0),
            (Thigh(0.42, -6.0), 33.0),
            (Thigh(0.60, -4.0), 29.0),
            (Thigh(0.77, -1.0), 19.0),
            (Thigh(0.92, 0.0), 15.0),
        ],
    ),
    strap(
        "Mus_VastusLateralis",
        [0.06, 0.12],
        0.1,
        &[
            (Thigh(0.06, -92.0), 14.0),
            (Thigh(0.22, -66.0), 34.0),
            (Thigh(0.42, -60.0), 44.0),
            (Thigh(0.60, -57.0), 44.0),
            (Thigh(0.76, -50.0), 37.0),
            (Thigh(0.90, -33.0), 21.0),
            (Thigh(0.98, -21.0), 9.0),
        ],
    ),
    strap(
        "Mus_VastusMedialis",
        [0.06, 0.10],
        0.0,
        &[
            (Thigh(0.32, 34.0), 8.0),
            (Thigh(0.52, 34.0), 26.0),
            (Thigh(0.68, 43.0), 35.0),
            (Thigh(0.82, 47.0), 36.0),
            (Thigh(0.93, 40.0), 24.0),
            (Thigh(1.00, 22.0), 9.0),
        ],
    ),
    strap(
        "Mus_AdductorLongus",
        [0.10, 0.08],
        0.3,
        &[
            (Front(18.0, 902.0), 8.0),
            (Thigh(0.10, 62.0), 24.0),
            (Thigh(0.24, 66.0), 30.0),
            (Thigh(0.40, 68.0), 22.0),
            (Thigh(0.53, 64.0), 9.0),
        ],
    ),
    strap(
        "Mus_Pectineus",
        [0.06, 0.08],
        0.5,
        &[
            (Front(34.0, 922.0), 9.0),
            (Thigh(0.06, 38.0), 21.0),
            (Thigh(0.18, 34.0), 12.0),
        ],
    ),
    strap(
        "Mus_Iliopsoas",
        [0.05, 0.10],
        1.2,
        &[
            (Front(86.0, 968.0), 9.0),
            (Front(84.0, 938.0), 15.0),
            (Thigh(0.05, 6.0), 15.0),
            (Thigh(0.14, 14.0), 9.0),
        ],
    ),
    strap(
        "Mus_Gracilis",
        [0.05, 0.28],
        0.1,
        &[
            (Thigh(0.07, 100.0), 12.0),
            (Thigh(0.17, 98.0), 20.0),
            (Thigh(0.40, 97.0), 19.0),
            (Thigh(0.65, 102.0), 13.0),
            (Thigh(0.88, 118.0), 8.0),
            (Shin(0.07, 86.0), 8.0),
        ],
    ),
    strap(
        "Mus_AdductorMagnus",
        [0.05, 0.08],
        0.5,
        &[
            (Thigh(0.02, 124.0), 24.0),
            (Thigh(0.20, 122.0), 27.0),
            (Thigh(0.42, 118.0), 21.0),
            (Thigh(0.62, 112.0), 9.0),
        ],
    ),
    strap(
        "Mus_BicepsFemoris",
        [0.08, 0.22],
        0.0,
        &[
            (Thigh(0.05, -172.0), 14.0),
            (Thigh(0.26, -160.0), 31.0),
            (Thigh(0.46, -148.0), 40.0),
            (Thigh(0.66, -141.0), 36.0),
            (Thigh(0.84, -138.0), 20.0),
            (Thigh(0.98, -128.0), 10.0),
            (Shin(0.04, -104.0), 8.0),
        ],
    ),
    strap(
        "Mus_Semitendinosus",
        [0.08, 0.34],
        0.0,
        &[
            (Thigh(0.05, 168.0), 14.0),
            (Thigh(0.26, 163.0), 29.0),
            (Thigh(0.46, 163.0), 33.0),
            (Thigh(0.66, 160.0), 26.0),
            (Thigh(0.84, 152.0), 11.0),
            (Thigh(0.98, 138.0), 8.0),
            (Shin(0.07, 98.0), 7.0),
        ],
    ),
    strap(
        "Mus_Semimembranosus",
        [0.06, 0.10],
        0.5,
        &[
            (Thigh(0.28, 138.0), 13.0),
            (Thigh(0.50, 134.0), 25.0),
            (Thigh(0.70, 134.0), 30.0),
            (Thigh(0.86, 136.0), 24.0),
            (Thigh(1.00, 134.0), 11.0),
        ],
    ),
    // Knee and lower leg.
    strap(
        "Tendon_Patella",
        SHEET,
        0.5,
        &[
            (Thigh(0.88, 0.0), 16.0),
            (Thigh(0.985, 0.0), 24.0),
            (Shin(0.045, 0.0), 14.0),
            (Shin(0.10, 0.0), 10.0),
        ],
    ),
    strap(
        "Mus_Gastroc_Med",
        [0.05, 0.12],
        0.0,
        &[
            (Thigh(0.95, 154.0), 13.0),
            (Shin(0.06, 147.0), 27.0),
            (Shin(0.18, 141.0), 39.0),
            (Shin(0.30, 141.0), 40.0),
            (Shin(0.41, 150.0), 29.0),
            (Shin(0.49, 164.0), 12.0),
        ],
    ),
    strap(
        "Mus_Gastroc_Lat",
        [0.05, 0.12],
        0.0,
        &[
            (Thigh(0.95, -154.0), 12.0),
            (Shin(0.06, -147.0), 25.0),
            (Shin(0.17, -142.0), 36.0),
            (Shin(0.28, -143.0), 36.0),
            (Shin(0.38, -152.0), 25.0),
            (Shin(0.45, -166.0), 11.0),
        ],
    ),
    strap(
        "Mus_Soleus",
        [0.04, 0.24],
        1.2,
        &[
            (Shin(0.29, 180.0), 48.0),
            (Shin(0.42, 180.0), 76.0),
            (Shin(0.57, 180.0), 62.0),
            (Shin(0.72, 180.0), 38.0),
            (Shin(0.86, 180.0), 18.0),
        ],
    ),
    strap(
        "Tendon_Achilles",
        SHEET,
        0.5,
        &[
            (Shin(0.38, 180.0), 9.0),
            (Shin(0.50, 180.0), 22.0),
            (Shin(0.60, 180.0), 20.0),
            (Shin(0.74, 180.0), 16.0),
            (Shin(0.90, 180.0), 14.0),
            (Shin(1.06, 180.0), 12.0),
        ],
    ),
    strap(
        "Mus_TibialisAnterior",
        [0.05, 0.36],
        0.0,
        &[
            (Shin(0.04, -34.0), 14.0),
            (Shin(0.18, -34.0), 26.0),
            (Shin(0.36, -29.0), 26.0),
            (Shin(0.56, -18.0), 19.0),
            (Shin(0.76, 2.0), 12.0),
            (Shin(0.95, 24.0), 9.0),
            (Instep(0.16, -0.62), 6.0),
            (Instep(0.38, -1.02), 6.0),
        ],
    ),
    strap(
        "Mus_ExtensorDigLongus",
        [0.05, 0.36],
        0.2,
        &[
            (Shin(0.05, -64.0), 10.0),
            (Shin(0.22, -70.0), 19.0),
            (Shin(0.44, -64.0), 21.0),
            (Shin(0.68, -48.0), 16.0),
            (Shin(0.96, -18.0), 14.0),
        ],
    ),
    strap(
        "Mus_PeroneusLongus",
        [0.05, 0.36],
        0.0,
        &[
            (Shin(0.02, -92.0), 12.0),
            (Shin(0.20, -102.0), 22.0),
            (Shin(0.42, -104.0), 23.0),
            (Shin(0.64, -108.0), 17.0),
            (Shin(0.84, -122.0), 10.0),
            (Shin(0.99, -122.0), 8.0),
            (Lateral(0.10, 28.0), 5.0),
            (Lateral(0.34, 20.0), 5.0),
        ],
    ),
    strap(
        "Mus_FlexorDigLongus",
        [0.06, 0.36],
        0.5,
        &[
            (Shin(0.36, 86.0), 13.0),
            (Shin(0.58, 84.0), 20.0),
            (Shin(0.80, 94.0), 16.0),
            (Shin(0.98, 108.0), 9.0),
            (Medial(0.04, 40.0), 5.0),
            (Medial(0.24, 26.0), 5.0),
        ],
    ),
    strap(
        "Fascia_Tibia",
        SHEET,
        1.3,
        &[
            (Shin(0.07, 30.0), 19.0),
            (Shin(0.25, 34.0), 25.0),
            (Shin(0.50, 40.0), 24.0),
            (Shin(0.75, 48.0), 20.0),
            (Shin(0.94, 62.0), 20.0),
        ],
    ),
    strap(
        "Fascia_Knee_Lat",
        SHEET,
        0.5,
        &[
            (Thigh(0.86, -58.0), 12.0),
            (Thigh(0.95, -56.0), 27.0),
            (Shin(0.03, -52.0), 26.0),
            (Shin(0.09, -34.0), 14.0),
        ],
    ),
    strap(
        "Fascia_Knee_Med",
        SHEET,
        0.5,
        &[
            (Thigh(0.92, 64.0), 14.0),
            (Thigh(0.985, 60.0), 30.0),
            (Shin(0.05, 54.0), 27.0),
            (Shin(0.11, 40.0), 15.0),
        ],
    ),
    // Hand.
    strap(
        "Tendon_Extensor_Index",
        SHEET,
        0.0,
        &[
            (Fore(0.90, -70.0), 5.0),
            (Dorsum(-0.04, -0.24), 2.4),
            (Dorsum(0.35, -0.55), 2.2),
            (Dorsum(0.80, -0.92), 2.4),
            (Dorsum(1.08, -1.04), 2.8),
        ],
    ),
    strap(
        "Tendon_Extensor_Middle",
        SHEET,
        0.0,
        &[
            (Fore(0.90, -76.0), 5.0),
            (Dorsum(-0.04, -0.08), 2.4),
            (Dorsum(0.35, -0.20), 2.2),
            (Dorsum(0.80, -0.31), 2.4),
            (Dorsum(1.08, -0.35), 2.8),
        ],
    ),
    strap(
        "Tendon_Extensor_Ring",
        SHEET,
        0.0,
        &[
            (Fore(0.90, -82.0), 5.0),
            (Dorsum(-0.04, 0.08), 2.4),
            (Dorsum(0.35, 0.16), 2.2),
            (Dorsum(0.80, 0.30), 2.4),
            (Dorsum(1.06, 0.34), 2.8),
        ],
    ),
    strap(
        "Tendon_Extensor_Little",
        SHEET,
        0.0,
        &[
            (Fore(0.90, -88.0), 5.0),
            (Dorsum(-0.04, 0.24), 2.4),
            (Dorsum(0.35, 0.52), 2.2),
            (Dorsum(0.76, 0.88), 2.2),
            (Dorsum(1.00, 1.00), 2.6),
        ],
    ),
    strap(
        "Mus_Interosseus_1",
        [0.10, 0.20],
        0.3,
        &[
            (Dorsum(0.26, -1.05), 5.0),
            (Dorsum(0.50, -1.24), 8.5),
            (Dorsum(0.74, -1.24), 7.5),
            (Dorsum(0.94, -1.14), 3.5),
        ],
    ),
    strap(
        "Mus_Interosseus_2",
        [0.10, 0.20],
        0.7,
        &[
            (Dorsum(0.28, -0.46), 3.5),
            (Dorsum(0.58, -0.60), 5.0),
            (Dorsum(0.92, -0.67), 3.0),
        ],
    ),
    strap(
        "Mus_Interosseus_3",
        [0.10, 0.20],
        0.7,
        &[
            (Dorsum(0.28, 0.00), 3.5),
            (Dorsum(0.58, 0.00), 5.0),
            (Dorsum(0.92, 0.00), 3.0),
        ],
    ),
    strap(
        "Mus_Interosseus_4",
        [0.10, 0.20],
        0.7,
        &[
            (Dorsum(0.28, 0.44), 3.5),
            (Dorsum(0.56, 0.58), 5.0),
            (Dorsum(0.88, 0.67), 3.0),
        ],
    ),
    strap(
        "Tendon_ExtensorPollicis",
        SHEET,
        0.0,
        &[
            (Fore(0.94, -34.0), 6.0),
            (Dorsum(0.04, -0.72), 2.4),
            (Thumb(0.35, 0.0), 2.4),
            (Thumb(0.95, 0.0), 2.6),
            (Thumb(1.40, 0.0), 2.6),
        ],
    ),
    strap(
        "Mus_Thenar",
        [0.08, 0.16],
        0.0,
        &[
            (Palm(0.14, -0.30), 7.0),
            (Thumb(0.25, 140.0), 11.0),
            (Thumb(0.62, 140.0), 10.0),
            (Thumb(1.02, 130.0), 5.0),
        ],
    ),
    strap(
        "Mus_AdductorPollicis",
        [0.08, 0.12],
        0.7,
        &[
            (Palm(0.62, -0.05), 10.0),
            (Palm(0.58, -0.60), 10.0),
            (Palm(0.50, -1.02), 7.0),
        ],
    ),
    strap(
        "Mus_Hypothenar",
        [0.08, 0.16],
        0.0,
        &[
            (Palm(0.10, 0.52), 6.0),
            (Palm(0.34, 0.92), 9.5),
            (Palm(0.66, 1.06), 8.0),
            (Palm(0.96, 1.02), 3.5),
        ],
    ),
    strap(
        "Fascia_Palmaris",
        SHEET,
        0.3,
        &[
            (Palm(-0.02, 0.0), 4.0),
            (Palm(0.28, 0.0), 8.0),
            (Palm(0.56, 0.02), 16.0),
            (Palm(0.80, 0.02), 23.0),
        ],
    ),
    // Foot.
    strap(
        "Tendon_ExtensorHallucis",
        SHEET,
        0.0,
        &[
            (Shin(0.92, -6.0), 5.0),
            (Instep(0.04, -0.18), 3.0),
            (Instep(0.50, -0.58), 2.6),
            (Instep(0.98, -0.92), 2.8),
            (Instep(1.22, -0.88), 2.6),
        ],
    ),
    strap(
        "Tendon_Extensor_Toe2",
        SHEET,
        0.6,
        &[
            (Shin(0.88, -14.0), 5.0),
            (Instep(0.06, 0.08), 2.4),
            (Instep(0.52, -0.16), 2.2),
            (Instep(1.02, -0.36), 2.4),
        ],
    ),
    strap(
        "Tendon_Extensor_Toe3",
        SHEET,
        0.6,
        &[
            (Shin(0.88, -18.0), 5.0),
            (Instep(0.06, 0.18), 2.4),
            (Instep(0.52, 0.12), 2.2),
            (Instep(1.00, 0.06), 2.4),
        ],
    ),
    strap(
        "Tendon_Extensor_Toe4",
        SHEET,
        0.6,
        &[
            (Shin(0.88, -22.0), 5.0),
            (Instep(0.06, 0.28), 2.4),
            (Instep(0.50, 0.38), 2.2),
            (Instep(0.96, 0.46), 2.4),
        ],
    ),
    strap(
        "Tendon_Extensor_Toe5",
        SHEET,
        0.6,
        &[
            (Shin(0.88, -26.0), 5.0),
            (Instep(0.06, 0.38), 2.4),
            (Instep(0.46, 0.64), 2.2),
            (Instep(0.90, 0.88), 2.4),
        ],
    ),
    strap(
        "Mus_ExtensorDigBrevis",
        [0.10, 0.20],
        0.8,
        &[
            (Instep(0.10, 0.72), 7.0),
            (Instep(0.34, 0.62), 9.0),
            (Instep(0.62, 0.36), 7.0),
            (Instep(0.84, 0.18), 3.5),
        ],
    ),
    strap(
        "Mus_AbductorHallucis",
        [0.10, 0.30],
        0.0,
        &[
            (Medial(-0.26, 20.0), 7.0),
            (Medial(0.10, 22.0), 10.0),
            (Medial(0.48, 19.0), 9.0),
            (Medial(0.94, 15.0), 4.0),
        ],
    ),
    strap(
        "Mus_AbductorDigMinimi",
        [0.10, 0.30],
        0.0,
        &[
            (Lateral(-0.26, 15.0), 6.0),
            (Lateral(0.10, 14.0), 8.0),
            (Lateral(0.46, 12.0), 7.0),
            (Lateral(0.86, 10.0), 3.5),
        ],
    ),
    strap(
        "Fascia_Plantar",
        SHEET,
        0.3,
        &[
            (Sole(-0.27, 0.0), 7.0),
            (Sole(0.05, -0.05), 11.0),
            (Sole(0.50, 0.0), 19.0),
            (Sole(0.92, 0.0), 27.0),
        ],
    ),
];

/// A strap on one side of a body, millimetres.
#[derive(Default)]
pub(super) struct Laid {
    pub spots: Vec<Spot>,
    /// Way down from the flesh.
    pub sinks: Vec<f32>,
    pub uvs: Vec<Vec2>,
    /// Share of sinew.
    pub white: Vec<f32>,
    /// Light that is lost in the furrow beside a muscle.
    pub shade: Vec<f32>,
    /// Share of the way from its first end to the last.
    pub gone: Vec<f32>,
    pub faces: Vec<[u32; 3]>,
}

/// Breadth of a man's body against the canon.
fn breadth(at: At, wide: f32) -> f32 {
    match at {
        // Broad shoulders over a waist that is only a little wider.
        Front(_, y) | Back(_, y) | Side(y, _) => {
            1.0 + (wide - 1.0) * (0.42 + 0.58 * smoothstep01((y - 1060.0) / 240.0))
        }
        _ => 1.0,
    }
}

impl Chart {
    /// A place on the skin, the way out of it, and the length of one unit of
    /// width there.
    pub(super) fn spot(&self, at: At) -> (Vec3, Vec3, f32) {
        let limb = |limb: &super::canon::Limb, t: f32, turn: f32| {
            let unit = limb.radius((t, turn)).to_radians();
            (limb.find((t, turn)), limb.way(turn), unit)
        };
        let trunk = &self.trunk;
        let wide = breadth(at, trunk.wide);
        let across = |x: f32| x * wide / trunk.wide;
        match at {
            Front(x, y) => (trunk.find(across(x), y, false), Vec3::Z, wide),
            Back(x, y) => (trunk.find(across(x), y, true), Vec3::NEG_Z, wide),
            Top(x, z) => (trunk.top(x, z), Vec3::new(0.25, 1.0, 0.0), trunk.wide),
            Side(y, turn) => {
                let share = (1340.0 - y) / 460.0;
                let (p, way, _) = limb(&self.waist, share, -turn);
                (p, way, wide)
            }
            Skull(x, y, z) => {
                let (size, eye) = self.head;
                let p = Vec3::new(x, y, z) * size + Vec3::Y * eye;
                (p, Vec3::new(1.0, 0.0, 0.15), size)
            }
            Dorsum(t, s) | Palm(t, s) => {
                let hand = &self.hand;
                let way = hand.back * if matches!(at, Palm(..)) { -1.0 } else { 1.0 };
                let p = hand.from + hand.along * t + hand.across * s + way * 14.0;
                (p, way, hand.along.length() / 91.0)
            }
            Thumb(t, turn) => {
                let [a, b] = self.thumb;
                let line = (b - a).normalize_or(Vec3::NEG_Y);
                // Its nail looks away from the fingers.
                let back = self.hand.back - self.hand.across.normalize_or(Vec3::NEG_Z);
                let back = back.reject_from(line).normalize_or(Vec3::Z);
                let side = line.cross(back);
                let palm = side * -side.dot(self.hand.back).signum();
                let (sin, cos) = turn.to_radians().sin_cos();
                let way = back * cos + palm * sin;
                (
                    a.lerp(b, t) + way * 12.0,
                    way,
                    self.hand.along.length() / 91.0,
                )
            }
            Instep(t, s) | Sole(t, s) => {
                let foot = &self.foot;
                let on = foot.from + foot.along * t + foot.across * s;
                let size = foot.along.length() / 138.0;
                if matches!(at, Sole(..)) {
                    (on.with_y(-6.0), Vec3::NEG_Y, size)
                } else {
                    // The front of the ankle lies far from the joint in it.
                    (
                        on + foot.back * (36.0 - 24.0 * t.clamp(0.0, 1.0)),
                        foot.back,
                        size,
                    )
                }
            }
            Medial(t, y) | Lateral(t, y) => {
                let foot = &self.foot;
                let side = if matches!(at, Medial(..)) { -1.0 } else { 1.0 };
                let size = foot.along.length() / 138.0;
                let on = foot.from + foot.along * t + foot.across * (1.5 * side);
                (on.with_y(y * size), Vec3::X * side, size)
            }
            Neck(y, turn) => limb(&self.neck, (y - 1390.0) / 100.0, turn),
            Arm(t, turn) => limb(&self.arm, t, turn),
            Fore(t, turn) => limb(&self.forearm, t, turn),
            Thigh(t, turn) => limb(&self.thigh, t, turn),
            Shin(t, turn) => limb(&self.shin, t, turn),
        }
    }
}

impl Strap {
    pub fn ground(&self) -> Ground {
        match self.path[self.path.len() / 2].0 {
            Front(..) | Back(..) | Side(..) | Top(..) => Ground::Trunk,
            Neck(..) => Ground::Neck,
            Skull(..) => Ground::Head,
            Dorsum(..) | Palm(..) | Thumb(..) => Ground::Hand,
            Instep(..) | Sole(..) | Medial(..) | Lateral(..) => Ground::Foot,
            Arm(..) => Ground::Arm,
            Fore(..) => Ground::Fore,
            Thigh(..) => Ground::Thigh,
            Shin(..) => Ground::Shin,
        }
    }

    /// The limb on the left it goes with, zero for none, and whether it goes
    /// with the lower half already. Muscles of the trunk that only end on a
    /// limb stay with the trunk.
    pub fn limb(&self) -> (u8, bool) {
        let ground = self.ground();
        let reach = self.path.iter().map(|(at, _)| match *at {
            Arm(t, _) | Thigh(t, _) => t,
            Front(..) | Back(..) | Side(..) | Top(..) | Neck(..) | Skull(..) => 0.0,
            _ => 1.0,
        });
        if reach.fold(0.0, f32::max) < 0.5 {
            return (0, false);
        }
        match ground {
            Ground::Trunk | Ground::Neck | Ground::Head => (0, false),
            Ground::Arm => (1, false),
            Ground::Fore | Ground::Hand => (1, true),
            Ground::Thigh => (3, false),
            Ground::Shin | Ground::Foot => (3, true),
        }
    }

    /// Lays the strap on the flesh. `side` is one on the left and minus one
    /// on the right, `core` the depth of the ground it is set in.
    pub fn lay(&self, chart: &Chart, flesh: &Shell, side: f32, core: f32) -> Option<Laid> {
        let mirror = Vec3::new(side, 1.0, 1.0);
        let mut knots = Vec::with_capacity(self.path.len());
        for &(at, half) in self.path {
            let (p, way, unit) = chart.spot(at);
            let spot = flesh.land(p * mirror, way * mirror)?;
            knots.push((spot.at, spot.out, half * unit));
        }
        let points: Vec<Vec3> = knots.iter().map(|k| k.0).collect();
        let outs: Vec<Vec3> = knots.iter().map(|k| k.1).collect();
        let halves: Vec<f32> = knots.iter().map(|k| k.2).collect();
        const FINE: usize = 96;
        let at = |k: usize| along(&points, k as f32 / FINE as f32);
        let mut way = vec![0.0; FINE + 1];
        for k in 0..FINE {
            way[k + 1] = way[k] + at(k).distance(at(k + 1));
        }
        let length = way[FINE];
        // Rows stand close at both ends, which are round.
        let close = [0.0, 2.2, 5.0, 9.0, 14.5].map(|d: f32| d.min(0.46 * length));
        let between = ((length - 2.0 * close[4]) / 9.0).ceil().max(1.0);
        let step = (length - 2.0 * close[4]) / between;
        let inner = (1..between as usize).map(|k| close[4] + step * k as f32);
        let far = close.iter().rev().map(|d| length - d);
        let rows: Vec<f32> = close.iter().copied().chain(inner).chain(far).collect();
        let widest = halves.iter().fold(0.0_f32, |a, &b| a.max(b));
        let columns = ((2.0 * widest / 7.0).ceil() as usize).clamp(8, 20);
        // Columns stand close at the rims.
        let across: Vec<f32> = (0..=columns)
            .map(|k| {
                let s = 2.0 * k as f32 / columns as f32 - 1.0;
                1.32 * s - 0.32 * s * s * s
            })
            .collect();
        let mut middle = Vec::with_capacity(rows.len());
        for &goal in &rows {
            let k = way.partition_point(|&w| w < goal).clamp(1, FINE);
            let part = (goal - way[k - 1]) / (way[k] - way[k - 1]).max(1e-4);
            let t = (k as f32 - 1.0 + part.clamp(0.0, 1.0)) / FINE as f32;
            let spot = flesh.land(along(&points, t), along(&outs, t))?;
            middle.push((spot, along(&halves, t).max(1.5)));
        }
        let sheet = self.sinew == SHEET;
        let last = rows.len() - 1;
        let mut laid = Laid::default();
        for (r, &gone) in rows.iter().enumerate() {
            let (spot, half) = middle[r];
            let ahead = middle[(r + 1).min(last)].0.at - middle[r.saturating_sub(1)].0.at;
            let left = spot.out.cross(ahead).normalize_or(Vec3::X);
            let mut row = vec![spot; across.len()];
            for way in [-1.0, 1.0] {
                let (mut here, mut ahead, mut reached) = (spot, left * way, 0.0);
                let mut order: Vec<_> = (0..=columns).filter(|&k| across[k] * way > 0.0).collect();
                order.sort_by(|&a, &b| across[a].abs().total_cmp(&across[b].abs()));
                for k in order {
                    let goal = half * across[k].abs();
                    while goal - reached > 1e-3 {
                        let step = (goal - reached).min(5.0);
                        here = flesh.land(here.at + ahead * step, here.out)?;
                        ahead = ahead.reject_from_normalized(here.out).normalize_or(ahead);
                        reached += step;
                    }
                    row[k] = here;
                }
            }
            let ends = [gone, length - gone];
            // A belly tapers off into both ends, and they are round.
            let taper = 1.0 - smoothstep01(ends[0].min(ends[1]) / (0.17 * length));
            let round = if sheet {
                14.0
            } else {
                (0.62 * half).clamp(5.0, 15.0)
            };
            let end = (1.0 - ends[0].min(ends[1]) / round).max(0.0);
            for (k, &v) in across.iter().enumerate() {
                let rim = (v.abs().powf(2.6) + end.powf(2.6)).powf(1.0 / 2.6).min(1.0);
                let flat = if sheet { 0.0 } else { 0.40 * taper * core };
                let fall = if sheet {
                    // Flat right up to its sides, but it thins out at the ends.
                    let side = 1.0 - (1.0 - v.abs().powf(7.0)).max(0.0).powf(0.7);
                    side.max(end * end * (3.0 - 2.0 * end))
                } else {
                    1.0 - (1.0 - rim.powf(2.5)).max(0.0).powf(0.62)
                };
                let top = self.deep + flat;
                let white = if sheet {
                    1.0
                } else {
                    // Sinew runs up the middle of the muscle in a point.
                    let sides = self.sinew.iter().zip(ends).map(|(&reach, end)| {
                        let reach = reach * length * (1.16 - 0.55 * v * v);
                        1.0 - smoothstep01((end - 0.45 * reach) / (0.55 * reach + 1.0))
                    });
                    sides.fold(0.0, f32::max)
                };
                laid.spots.push(row[k]);
                laid.sinks.push(top + (core + 1.4 - top).max(0.6) * fall);
                laid.uvs.push(Vec2::new(half * v, gone) * 0.0024);
                laid.white.push(white);
                laid.gone.push(gone / length);
                laid.shade
                    .push(smoothstep01((rim - 0.55) / 0.42) * if sheet { 0.3 } else { 1.0 });
            }
        }
        let wide = across.len() as u32;
        for r in 0..last as u32 {
            for k in 0..wide - 1 {
                let a = r * wide + k;
                laid.faces.push([a, a + wide, a + wide + 1]);
                laid.faces.push([a, a + wide + 1, a + 1]);
            }
        }
        Some(laid)
    }
}
