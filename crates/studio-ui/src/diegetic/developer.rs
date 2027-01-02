use super::{
    tr, BustPreset, CameraPresetId, CanvasFont, DiegeticSnapshot, PanelBuilder, PhysicsMotionMode,
    SliderId, UiAction,
};

pub(super) fn bust_controls(panel: &mut PanelBuilder<'_>, s: &DiegeticSnapshot, y: f32) {
    for (i, preset) in BustPreset::ALL.into_iter().enumerate() {
        panel.button(
            [20.0 + 148.0 * i as f32, y, 140.0, 40.0],
            preset.label(s.language),
            s.bust_preset == Some(preset),
            UiAction::SetBust(preset),
        );
    }
}

pub(super) fn scenes(p: &mut PanelBuilder<'_>, s: &DiegeticSnapshot) {
    let lang = s.language;
    let pal = p.pal;
    p.text(
        [24.0, 24.0],
        30.0,
        CanvasFont::Bold,
        tr(lang, "Для разработчиков", "Developer mode"),
        pal.text,
    );
    p.text(
        [24.0, 80.0],
        19.0,
        CanvasFont::Bold,
        tr(lang, "Сцены движения", "Motion scenes"),
        pal.accent,
    );
    for (i, mode) in [
        PhysicsMotionMode::Bounce,
        PhysicsMotionMode::Run,
        PhysicsMotionMode::IdleBreath,
        PhysicsMotionMode::WalkSway,
        PhysicsMotionMode::SpinTurn,
    ]
    .into_iter()
    .enumerate()
    {
        let rect = if i < 2 {
            [20.0 + i as f32 * 224.0, 116.0, 216.0, 52.0]
        } else {
            [20.0 + (i - 2) as f32 * 148.0, 176.0, 140.0, 44.0]
        };
        p.button(
            rect,
            mode.label(lang),
            s.physics_motion == mode,
            UiAction::SetPhysicsMotion(mode),
        );
    }
    p.text(
        [24.0, 260.0],
        19.0,
        CanvasFont::Bold,
        tr(lang, "Форма груди", "Bust shape"),
        pal.accent,
    );
    bust_controls(p, s, 296.0);
    p.text(
        [24.0, 382.0],
        19.0,
        CanvasFont::Bold,
        tr(lang, "Воспроизведение", "Playback"),
        pal.accent,
    );
    p.button(
        [20.0, 420.0, 216.0, 48.0],
        if s.paused {
            tr(lang, "Продолжить", "Resume")
        } else {
            tr(lang, "Пауза", "Pause")
        },
        s.paused,
        UiAction::PauseScene,
    );
    p.button(
        [244.0, 420.0, 216.0, 48.0],
        tr(lang, "Сначала", "Restart"),
        false,
        UiAction::RestartScene,
    );
    p.button(
        [20.0, 476.0, 216.0, 44.0],
        tr(lang, "Шаг  1/60 с", "Step  1/60 s"),
        false,
        UiAction::StepScene,
    );
    p.button(
        [244.0, 476.0, 216.0, 44.0],
        tr(lang, "Замедлить  0,25×", "Slow  0.25×"),
        s.slow,
        UiAction::SlowScene,
    );
    p.text(
        [24.0, 532.0],
        19.0,
        CanvasFont::Bold,
        tr(lang, "Причёска", "Hairstyle"),
        pal.accent,
    );
    for (i, label) in [
        tr(lang, "Короткая", "Short"),
        tr(lang, "Каре", "Bob"),
        tr(lang, "Длинные", "Long"),
    ]
    .into_iter()
    .enumerate()
    {
        let style = i as u8 + 1;
        p.button(
            [20.0 + i as f32 * 148.0, 560.0, 140.0, 40.0],
            label,
            s.hair_style == style,
            UiAction::SetHairStyle(style),
        );
    }
    p.text(
        [24.0, 612.0],
        19.0,
        CanvasFont::Bold,
        tr(lang, "Камера", "Camera"),
        pal.accent,
    );
    for (i, (label, cam)) in [
        (tr(lang, "Фронт", "Front"), CameraPresetId::Front),
        ("3/4", CameraPresetId::ThreeQuarter),
        (tr(lang, "Профиль", "Side"), CameraPresetId::Side),
        (tr(lang, "Сзади", "Back"), CameraPresetId::Back),
        (tr(lang, "Лицо", "Face"), CameraPresetId::Face),
    ]
    .into_iter()
    .enumerate()
    {
        p.button(
            [20.0 + i as f32 * 90.0, 644.0, 82.0, 40.0],
            label,
            false,
            UiAction::SelectCameraPreset(cam),
        );
    }
    p.text(
        [24.0, 692.0],
        16.0,
        CanvasFont::Regular,
        tr(
            lang,
            "Пробел — пауза     •     Точка — шаг",
            "Space to pause     •     Period to step",
        ),
        pal.muted,
    );
    p.button(
        [20.0, 724.0, 440.0, 48.0],
        tr(lang, "Вернуться", "Return"),
        false,
        UiAction::LeaveScene,
    );
}

pub(super) fn physics(p: &mut PanelBuilder<'_>, s: &DiegeticSnapshot) {
    let lang = s.language;
    let pal = p.pal;
    p.text(
        [24.0, 24.0],
        30.0,
        CanvasFont::Bold,
        tr(lang, "Ткани и волосы", "Tissue and hair"),
        pal.text,
    );
    p.button(
        [20.0, 84.0, 216.0, 48.0],
        if s.soft_physics_enabled {
            tr(lang, "Включена", "Enabled")
        } else {
            tr(lang, "Выключена", "Disabled")
        },
        s.soft_physics_enabled,
        UiAction::ToggleSoftPhysics,
    );
    p.button(
        [244.0, 84.0, 216.0, 48.0],
        tr(lang, "Импульс", "Impulse"),
        false,
        UiAction::TriggerPhysicsImpulse,
    );
    for (i, (label, val, range, id)) in [
        (
            tr(lang, "Амплитуда", "Amplitude"),
            s.soft_jiggle,
            [0.0, 2.0],
            SliderId::SoftJiggle,
        ),
        (
            tr(lang, "Упругость", "Stiffness"),
            s.soft_stiffness,
            [0.2, 2.0],
            SliderId::SoftStiffness,
        ),
        (
            tr(lang, "Затухание", "Damping"),
            s.soft_damping,
            [0.15, 1.5],
            SliderId::SoftDamping,
        ),
        (
            tr(lang, "Гравитация, g", "Gravity, g"),
            s.soft_gravity,
            [0.0, 2.0],
            SliderId::SoftGravity,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        p.slider(
            [24.0, 172.0 + 72.0 * i as f32, 432.0],
            label,
            val,
            range,
            format!("{val:.2}"),
            id,
        );
    }
    p.text(
        [24.0, 464.0],
        19.0,
        CanvasFont::Bold,
        tr(
            lang,
            "Смещение груди по вертикали",
            "Vertical breast displacement",
        ),
        pal.accent,
    );
    p.text(
        [24.0, 498.0],
        16.0,
        CanvasFont::Regular,
        tr(
            lang,
            "Относительно грудной клетки, мм",
            "Relative to the chest, mm",
        ),
        pal.muted,
    );
    for (i, label) in [tr(lang, "Слева", "Left"), tr(lang, "Справа", "Right")]
        .into_iter()
        .enumerate()
    {
        let y = 548.0 + 64.0 * i as f32;
        let mm = s.tissue_mm[i];
        let extent = (mm * 4.6).clamp(-140.0, 140.0);
        p.text([24.0, y], 18.0, CanvasFont::Regular, label, pal.text);
        p.text_r(
            [456.0, y],
            19.0,
            CanvasFont::Mono,
            &format!("{mm:+.1}"),
            pal.text,
        );
        p.fill_rounded_rect(100.0, y + 8.0, 280.0, 6.0, 3.0, pal.track);
        p.fill_rounded_rect(
            240.0 + extent.min(0.0),
            y + 8.0,
            extent.abs().max(1.0),
            6.0,
            3.0,
            pal.accent,
        );
        p.fill_rounded_rect(239.0, y + 2.0, 2.0, 18.0, 1.0, pal.text);
    }
    p.text(
        [24.0, 660.0],
        18.0,
        CanvasFont::Bold,
        tr(
            lang,
            "Смещение кончиков, макс.",
            "Max. hair tip displacement",
        ),
        pal.accent,
    );
    p.text_r(
        [456.0, 660.0],
        19.0,
        CanvasFont::Mono,
        &format!("{:.1} {}", s.hair_tip_mm, tr(lang, "мм", "mm")),
        pal.text,
    );
    p.text(
        [24.0, 708.0],
        17.0,
        CanvasFont::Regular,
        tr(lang, "Шаг симуляции", "Simulation step"),
        pal.muted,
    );
    p.text_r(
        [456.0, 708.0],
        17.0,
        CanvasFont::Mono,
        tr(lang, "1/240 с", "1/240 s"),
        pal.text,
    );
    p.text(
        [24.0, 748.0],
        16.0,
        CanvasFont::Regular,
        tr(
            lang,
            "Правки в сцене не меняют персонажа.",
            "Scene edits leave the character unchanged.",
        ),
        pal.muted,
    );
}
