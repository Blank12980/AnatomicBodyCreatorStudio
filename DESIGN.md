---
version: alpha
name: AnatomicBodyCreatorStudio
description: Atelier Drafting Instrument — 4-theme technical design system with customizable accent and viewport background, pairing a pencil-drawn rag-paper 2D drafting board (Stage 1) with an interactive 3D studio viewport (Stages 2–5).
colors:
  primary: "#74BCA4"
  studio-void: "#121615"
  studio-panel: "#171D1B"
  studio-elevated: "#1E2623"
  studio-inset: "#0E1211"
  chalk-primary: "#E5ECE9"
  chalk-secondary: "#A6B4AE"
  chalk-tertiary: "#75857E"
  chalk-muted: "#505E58"
  hairline-subtle: "#242E2A"
  hairline-default: "#313E39"
  hairline-emphasis: "#495B54"
  verdigris-dark: "#74BCA4"
  verdigris-dark-dim: "#20362F"
  tension-dark: "#D96E5E"
  axis-cobalt-dark: "#6FA0C9"
  caution-dark: "#D4A54B"
  pass-dark: "#5EBA8C"
  frame-atelier: "#161B1A"
  paper-canvas: "#F2F0E9"
  paper-surface: "#EAE7DE"
  paper-inset: "#E2DED3"
  ink-primary: "#171D1B"
  ink-secondary: "#43504B"
  ink-tertiary: "#5C6B65"
  ink-muted: "#8B9792"
  rule-paper: "#CBC6B8"
  rule-strong: "#9DA6A0"
  verdigris-light: "#1F6B56"
  tension-light: "#B24435"
  axis-cobalt-light: "#3B6C94"
  caution-light: "#8F6418"
  pass-light: "#24684B"
  hc-dark-canvas: "#050706"
  hc-dark-panel: "#0B0F0D"
  hc-dark-ink: "#FFFFFF"
  hc-dark-border: "#6C7E77"
  hc-dark-accent: "#88E0C2"
  hc-light-canvas: "#FAF9F5"
  hc-light-panel: "#F2F0E8"
  hc-light-ink: "#090B0A"
  hc-light-border: "#54615C"
  hc-light-accent: "#0E4D3C"
  accent-preset-cobalt: "#6E9ED0"
  accent-preset-terracotta: "#D47A68"
  accent-preset-ochre: "#CCA14E"
  accent-preset-indigo: "#7C8FC7"
typography:
  sans:
    fontFamily: "'IBM Plex Sans', 'Segoe UI', system-ui, sans-serif"
  mono:
    fontFamily: "'IBM Plex Mono', 'Consolas', ui-monospace, monospace"
  caption:
    fontFamily: "'IBM Plex Sans', 'Segoe UI', system-ui, sans-serif"
    fontSize: "11px"
    lineHeight: "15px"
    fontWeight: 500
    letterSpacing: "0.02em"
  body-sm:
    fontFamily: "'IBM Plex Sans', 'Segoe UI', system-ui, sans-serif"
    fontSize: "12px"
    lineHeight: "18px"
    fontWeight: 400
    letterSpacing: "0em"
  body:
    fontFamily: "'IBM Plex Sans', 'Segoe UI', system-ui, sans-serif"
    fontSize: "14px"
    lineHeight: "21px"
    fontWeight: 400
    letterSpacing: "0em"
  heading-sm:
    fontFamily: "'IBM Plex Sans', 'Segoe UI', system-ui, sans-serif"
    fontSize: "17px"
    lineHeight: "22px"
    fontWeight: 600
    letterSpacing: "-0.01em"
  heading-md:
    fontFamily: "'IBM Plex Sans', 'Segoe UI', system-ui, sans-serif"
    fontSize: "20px"
    lineHeight: "26px"
    fontWeight: 600
    letterSpacing: "-0.015em"
  heading-lg:
    fontFamily: "'IBM Plex Sans', 'Segoe UI', system-ui, sans-serif"
    fontSize: "24px"
    lineHeight: "30px"
    fontWeight: 600
    letterSpacing: "-0.02em"
  measure:
    fontFamily: "'IBM Plex Mono', 'Consolas', ui-monospace, monospace"
    fontSize: "12px"
    lineHeight: "16px"
    fontWeight: 500
    letterSpacing: "0.01em"
rounded:
  xs: "3px"
  sm: "6px"
  md: "7px"
  lg: "12px"
  pill: "9999px"
spacing:
  base: "4px"
  s1: "12px"
  s2: "16px"
  s3: "8px"
  s4: "6px"
  s5: "10px"
  s6: "4px"
  s7: "24px"
  rail: "56px"
  inspector: "304px"
  topbar: "48px"
  touch-min: "40px"
components:
  topbar:
    backgroundColor: "{colors.studio-panel}"
    textColor: "{colors.chalk-primary}"
    height: "{spacing.topbar}"
    padding: "{spacing.s1}"
  inspector-panel:
    backgroundColor: "{colors.studio-panel}"
    textColor: "{colors.chalk-secondary}"
    width: "{spacing.inspector}"
    padding: "{spacing.s2}"
    rounded: "{rounded.lg}"
  button-primary:
    backgroundColor: "{colors.primary}"
    textColor: "{colors.studio-void}"
    rounded: "{rounded.sm}"
    padding: "{spacing.s1}"
    height: "32px"
  button-secondary:
    backgroundColor: "{colors.studio-elevated}"
    textColor: "{colors.chalk-primary}"
    rounded: "{rounded.sm}"
    padding: "{spacing.s1}"
    height: "32px"
  input-field:
    backgroundColor: "{colors.studio-inset}"
    textColor: "{colors.chalk-primary}"
    rounded: "{rounded.sm}"
    padding: "{spacing.s3}"
    height: "32px"
  caliper-rail:
    backgroundColor: "{colors.studio-panel}"
    textColor: "{colors.verdigris-dark}"
    width: "{spacing.rail}"
    rounded: "{rounded.md}"
  diagnostic-callout:
    backgroundColor: "{colors.studio-inset}"
    textColor: "{colors.chalk-secondary}"
    rounded: "{rounded.sm}"
    padding: "{spacing.s3}"
---

# AnatomicBodyCreatorStudio — Design System (`Atelier Drafting Instrument`)

## 1. Visual Theme & Atmosphere

AnatomicBodyCreatorStudio combines two physical studio environments inside one quiet instrument language, customizable across **4 themes**, a **user-selectable accent color**, and a **layered 3D viewport background**.

- **Stage 1 (2D Drafting Board) — Pencil-Drawn Paper Technical:** warm rag-paper sheets (`{colors.paper-canvas}`) sit framed inside a dark atelier bezel (`{colors.frame-atelier}`). Hand-drafted academic/architectural pencil aesthetic: fine paper fiber grain, subtle graphite tooth (`feDisplacementMap` on pencil strokes only, never on text), `2H` construction lines with overshoots, full horizontal proportion ticks across views, `HB/2B` anatomical contours (`Front`, `Side` S-curve, `Back` scapulae & spine), `45°` pencil hatching in shadow planes and the active `Smart Top View` cross-section, `45°` architectural dimension ticks, and a corner title stamp (`ЛИСТ 01 · М 1:10`).
- **Stages 2–5 (3D Studio & Diagnostics) — Interactive 3D Viewport:** every stage after Stage 1 renders in true perspective 3D on a transparent HiDPI canvas (`yaw`, `pitch`, `distance`, `targetY`, floor grid, XYZ axes, contact shadow, z-sorted lit skeleton/ROM cone, volume-preserving 3D muscles, canonical quad skin loft with 3D Shader Sweep ring, and 3D Anime cel-shading with hair/outfit and `0–360°` light azimuth). Sparse 2D `DiagnosticCallout` labels project cleanly from real 3D joint coordinates.

The viewport operates in **Experience** mode (mannequin leads, chrome recedes); side panels, parameter controls, and `studio-testbench` operate in **Operate** mode (calm density, crisp alignment, fast 150–250 ms feedback).

## 2. Color

Color carries operational meaning, never decoration. Roughly 60% of every frame is the primary neutral canvas, 30% is secondary surface/structure, and under 10% is the single active accent color plus restrained semantic signals.

- **Customizable accent color (single hue at a time):** defaults to mineral verdigris (`{colors.verdigris-dark}` on dark, `{colors.verdigris-light}` on paper). Users may pick from 5 restrained studio presets (`Вердигри`, `Кобальт`, `Терракота`, `Охра`, `Индиго` — muted architectural tones, zero neon/purple glow) or any custom `#RRGGBB` value. Runtime automatically derives `accent-dim` (`alpha 0.14–0.18`) and WCAG-contrasting `accent-ink` (`#090B0A` or `#FAF9F5` via relative luminance).
- **Four-level text hierarchy:** primary (values and headings), secondary (labels and body), tertiary (units and hints), muted (disabled and inactive ticks).
- **Semantic signals (desaturated, reserved for meaning):** terracotta for muscle tension, ROM hard-stops, and errors; cobalt for world Z-axis and reference bone callouts; ochre for degraded FPS or warnings; sage for passed Testbench checks.

### Themes

The application ships **4 first-class themes** selectable from the top bar (`T` cycles themes): **Тёмная (`Dark`)**, **Светлая (`Light`)**, **Тёмная контрастная (`DarkHighContrast`)**, and **Светлая контрастная (`LightHighContrast`)**.

| Semantic Role | Dark (`Тёмная`) | Light (`Светлая`) | Dark High Contrast (`Тёмная контр.`) | Light High Contrast (`Светлая контр.`) |
| --- | --- | --- | --- | --- |
| Outer atelier frame | `#0E1211` | `#161B1A` | `#000000` | `#090B0A` |
| Primary canvas (base under bg) | `#121615` | `#F2F0E9` | `#050706` | `#FAF9F5` |
| Panel / secondary surface | `#171D1B` | `#EAE7DE` | `#0B0F0D` | `#F2F0E8` |
| Elevated surface / active button | `#1E2623` | `#F7F5EF` | `#131A17` | `#FFFFFF` |
| Inset control / input well | `#0E1211` | `#E2DED3` | `#020303` | `#E6E3D8` |
| Text primary | `#E5ECE9` | `#171D1B` | `#FFFFFF` | `#090B0A` |
| Text secondary | `#A6B4AE` | `#43504B` | `#E2ECE8` | `#1A211E` |
| Text tertiary | `#75857E` | `#5C6B65` | `#C4D2CD` | `#2F3A35` |
| Text muted | `#505E58` | `#8B9792` | `#8CA099` | `#54615C` |
| Border subtle | `#242E2A` | `#D6D1C4` | `#394742` | `#8E9994` |
| Border default | `#313E39` | `#CBC6B8` | `#6C7E77` | `#54615C` |
| Border emphasis | `#495B54` | `#9DA6A0` | `#97ABA3` | `#242E2A` |
| Default accent | `#74BCA4` | `#1F6B56` | `#88E0C2` | `#0E4D3C` |
| Tension / error / ROM limit | `#D96E5E` | `#B24435` | `#FF8C7A` | `#8F1D14` |
| Info / Z-axis / bone callout | `#6FA0C9` | `#3B6C94` | `#8AC4FF` | `#124878` |
| Warning / degraded state | `#D4A54B` | `#8F6418` | `#FFD166` | `#704800` |
| Success / Testbench PASS | `#5EBA8C` | `#24684B` | `#7CE8AE` | `#0E5A35` |

Standard `Dark` and `Light` meet WCAG AA (`>= 4.5:1`) for primary/secondary text; both High Contrast modes target **WCAG AAA (`>= 10:1`)** for primary ink and strong `1px` borders across panels and controls.

### Viewport Background Compositing Stack

Although the studio viewport is fully 3D, users may customize the backdrop behind the mannequin without breaking theme coherence:

1. **Theme base color (`--canvas`)** — always rendered underneath; guarantees translucent backgrounds inherit the active theme (`Dark`, `Light`, `DarkHighContrast`, `LightHighContrast`).
2. **Background media (`None` | `Image` | `Video`)** — user-selected image (`PNG/JPG/WebP`) or looping muted video (`MP4/WebM`), controlled by:
   - **Opacity:** `0–100%` (blends over theme base color)
   - **Blur:** `0–24 px` (rendered with overscan `scale(1.06)` edge guard so blurred borders never bleed)
   - **Dim scrim:** `0–85%` (neutral dimming veil preserving 3D wireframe and callout legibility)
3. **3D Viewport layer** — transparent HiDPI `<canvas>` (perspective grid, XYZ axes, contact shadow, z-sorted skeleton/muscles/skin/look).
4. **Projected 2D callout overlay** — thin dashed leaders and labels anchored to live 3D joint projections.
5. **Floating HUD & Caliper Rail** — solid/tonal theme panels (`no decorative glass blur over controls`).

When `prefers-reduced-motion` is active, animated video backgrounds pause cleanly on their current frame.

## 3. Typography

- **Interface family:** `{typography.sans.fontFamily}` covers Cyrillic and Latin cleanly on Windows (`IBM Plex Sans` with `Segoe UI` fallback).
- **Measurement & ID family:** `{typography.mono.fontFamily}` is restricted strictly to physical measurements (`1.65 m`, `7.0 H`), joint angles (`118 deg`), volume delta (`ΔV 0.3%`), frame timing (`16.4 ms`), stage/requirement IDs (`M0-R1`), and WGSL/JSON code. It is never used as decorative "technical" prose.
- **Scale ratio `1.2` (Operate density):** `11px` caption → `12px` compact body/controls → `14px` prose body → `17px` panel heading → `20px` sheet/stage heading → `24px` view heading.
- **Weight beats size:** inside parameter rows, a single `12px` size separates value (`600` primary), label (`500` secondary), and unit (`400` tertiary).
- **Tabular numerals:** every dynamic number (FPS, ms, cm, head ratio, angle, progress ratio) enforces `font-variant-numeric: tabular-nums` to eliminate layout jitter.
- **Measure & tracking:** prose stays within `65–75ch`; headings tighten tracking (`-0.01em` to `-0.02em`).

## 4. Spacing & Grid

- **Base unit:** `4px` (`{spacing.base}`). Every padding, gap, and icon nudge snaps to multiples of `4px` (with rare `2px` optical alignment inside badges).
- **Density values:** workbench-tight inside the inspector (`12px` horizontal group padding, `8px` row stack gap, `6px` label-to-control gap), generous breathing room around the 3D mannequin (`>= 80%` viewport share on `1440x900`).
- **Concentric corner radii:** outer framed shell `R1 = 12px` (`{rounded.lg}`), border `B = 1px`, inner inset `S6 = 4px` → inner radius `R2 = R1 − B − S6 = 7px` (`{rounded.md}`); controls `R3 = 6px` (`{rounded.sm}`); micro pills `R4 = height / 2` (`{rounded.pill}`).
- **Depth strategy (committed per mode):**
  - *Dark Wireframe:* **hairline borders + tonal steps** (`#0E1211 → #121615 → #171D1B → #1E2623`). No soft drop shadows on dark.
  - *Light Paper Technical:* **dark outer bezel + crisp paper rule + subtle 3-layer ring lift** on floating sheets (`0 0 0 1px rgba(23,29,27,0.08), 0 1px 2px rgba(23,29,27,0.06), 0 4px 12px rgba(23,29,27,0.05)`).

## 5. Layout & Composition

- **Primary focal point:** the character figure (four synchronized ortho turnaround views on Stage 1; the 3D articulated mannequin on Stages 2–5).
- **Shell anatomy (`1440x900` reference, usable down to `1024x640`):**
  - *Top bar (`48px`):* studio identity, 5-stage progress rail (`1 Чертёж · 2 Скелет · 3 Мышцы · 4 Кожа · 5 Образ`), compact 4-theme selector (`Тёмная`, `Светлая`, `Тёмн. контр.`, `Светл. контр.`), `Anime / Real` profile switch, reduced-motion toggle, inspector toggle, and compact monochrome telemetry (`60 FPS · 16.4 ms · 1% low 58`).
  - *Main canvas (`flex: 1`):* either the pencil-drawn 2x2 drafting sheet (`Front / Side / Back / Smart Top View` with `ЛИСТ 01 · М 1:10` stamp) framed inside `{colors.frame-atelier}`, or the transparent HiDPI 3D studio viewport composited over the customizable theme-inherited background stack with projected 2D callouts.
  - *Signature right-edge rail (`90–96px` in prototype / `56px+` compact native with non-overlapping labels):* **Anatomical Caliper & Layer Peeler Rail** — proportion ruler (`cm` / `head` units) and slice marker on Stage 1; continuous layer transparency peel (`Skeleton 0% → Deep Muscles 25% → Superficial 50% → Fascia/Skin 75% → Look 100%`) with live `ΔV/V` readout on Stages 2–5.
  - *Collapsible right inspector (`304px`, toggled with `Tab`):* contextual controls grouped next to the visual effect they drive, including **«Оформление и фон»** (5 accent presets + `#RRGGBB` color picker, background source `Нет / Изображение / Видео`, opacity, blur, dim sliders) and Stage 5 `Азимут света 0–360°`.
- **Two-window layout (`studio-app` + `studio-testbench`):** `studio-testbench` runs as a separate lightweight controller window (`940x860` default, docked left) launching `studio-app` (`900x860`, docked right) via `--override-file` and JSON-lines IPC. QA checklists never clutter `studio-app`.

## 6. Components

Every interactive component specifies all states: `default`, `hover`, `active`, `focus-visible`, `disabled`, plus data states `loading`, `empty`, and `error` where applicable.

- **Stage Rail Step:** `32px` height, icon (`16px` stroke `1.5px`) + short label, active fill uses subtle verdigris tint + `1px` full border (never a one-sided bar). Keyboard reachable via `1`–`5`.
- **Mode Preview Switch (`Paper / Studio`, `Anime / Real`):** segmented control where each button renders a tiny swatch/curve preview of the actual difference it toggles.
- **Anatomical Caliper & Layer Peeler Rail:** vertical track (`4px`), tactile rectangular thumb with center notch, snap tick marks (`0 / 25 / 50 / 75 / 100%`), hit target `>= 40px` wide, keyboard arrows step `5%` (`Shift` steps `1%`).
- **Param Slider Row:** label (`12px` / `500` secondary) paired with tabular mono value (`12px` / `600` primary + unit) directly above a compact `4px` track; double-click resets to profile default.
- **Compact slider (dense pages):** label on the left and a mono value on the right, `8px` track below, `26px` hit area, pitch of `35px` or more. Two columns of `215px` fit one panel. Values around a neutral middle show a sign. A slider of colour paints its track with the colours it leads to.
- **Colour field:** one row of twelve `27px` swatches, then hue, saturation and brightness as compact sliders. The chosen swatch has a ring, a mixed colour has none. A caption switch picks what is being dyed.
- **Switched-off control:** a slider or button with nothing to change on the current character keeps its place, so the page does not jump when it comes back. Label, track and fill are drawn at `0.42` opacity, the knob and the hit area are gone. A slider names what is missing in two or three muted words at the right end of its label: «нет чёлки», «без рукавов», «выберите эмоцию». A range that the character limits ends at that limit instead of being switched off.
- **Diagnostic Callout (Stages 2–5):** routed thin orthogonal/angled dashed line anchored to a `3px` joint dot, terminating at a sparse inset label pill (`Clavicle–Scapula`, `ΔV 0.3%`, `ROM 118° / 135°`).
- **Camera Preset Strip:** `1: Front`, `2: Side`, `3: Back`, `4: Top`, `5: 3/4`, `6: Face` (`tabular-nums`, instant flight cancellation on drag).
- **Status / Error Strip:** inline non-modal banner inside the affected surface naming problem + recovery action (e.g., invalid WGSL hot-reload keeps the previous valid frame and shows line/error).
- **Buttons:** `primary` (solid verdigris accent, dark ink), `secondary` (elevated surface + hairline), `ghost` (transparent until hover). Press feedback `scale(0.97)` over `120ms`; `disabled` at `0.42` opacity with `not-allowed` cursor.
- **Icons:** custom `1.5px` geometric single-color inline SVG icons (`16px`/`18px`). Zero emoji or Unicode pictograms used as icons.
- **Startup & In-App Loaders (`studio-ui::loader`):**
  - *Atelier Startup Loader:* replaces the initial blank/frozen frame. Uses the active theme `canvas` (`#121615` / `#F2F0E9` / HC variants, direct sRGB clear matching `DXGI_FORMAT_R8G8B8A8_UNORM`) with a subtle `48px` drafting grid (`border-subtle`) and corner L-bracket caliper ticks (`border-default`). A centered `540×372` card (`surface`, `1px` `border-default`, `12px` radius; hairline lift on light themes, no shadow on dark) holds a `64×64` anti-aliased SDF hourglass emblem (`accent` sand + `ink-primary` frame) inside a determinate progress ring, title/subtitle, active step label paired with tabular mono `%`, smooth 60 FPS inset accent progress bar, 5-row subsystem checklist (`Done` sage check, `Active` accent ring, `Pending` hollow ring, `Failed` terracotta dot), and GPU adapter/elapsed footer. Transitions into the live 3D studio via a `240ms` quadratic fade-out (`0ms` under `reduced_motion`).
  - *Atelier In-App Loader:* fullscreen themed scrim (`frame` at ~72% dark / ~62% light) with a centered compact `408×124` card (`surface`, `1px` `border-default`, `12px` radius), rotating indeterminate progress ring around the SDF hourglass, heading, elapsed mono timer, operation reason, and smooth oscillating accent bar.

### Start menu character

- The menu shows **«Пион»** to the right of the panel, turned slightly towards it. Settings, Presets and About share this stage. The camera frames the panel and the figure from the hat to the socks.
- Rest is an open contrapposto: weight on one leg, elbows soft, hands meeting loosely in front of the waist. Arms never hang straight down.
- Eyes lead and the head follows the cursor while it is inside the window. Outside it she looks at the viewer. On a hovered button the head takes a smaller share of the gaze, so the face stays readable.
- Each button has its own mood and gesture:

| Button | Mood | Gesture |
| --- | --- | --- |
| Создать персонажа | joy | hands raised together |
| Продолжить | wink | open hand towards the panel |
| Пресеты | surprise | hand at the chin |
| Настройки | smirk | hand on the hat brim |
| Для разработчиков | frown | hands on the hips |
| О программе | shy | hands behind the back |

- After 2.5 s without mouse movement, or 7 s while a button stays hovered, she starts the idle cycle: wave, rings, hands behind, hat, thinking, hips. A gesture holds for 4.2 s with 1.8 s of rest between two. Moving the cursor ends it at once.
- All changes run through damped springs. A gesture may be interrupted at any moment and never jumps. Reduced motion removes gestures and head tracking and keeps the facial response.

### Drawn light

- Drawn skin turns from light to shade over a soft edge with a warm terminator. Cheeks, nose and lips stay rosier than the forehead. The chin casts a clear shade on the neck, which separates the face from it at any distance.
- Drawn eyes are read first. The iris is narrower than the eye, dark at the top and lit from below, with white on both sides and a lid shadow over it. The fringe never crosses a pupil from the front, and the outer lashes are the heaviest strokes of the face.
- Hair is a few large locks with one or two thin slits each. Strands that repeat at an even pitch look like stripes and are left out.
- A wide second lamp stands opposite the key light. The back, the nape and a face against the light keep their form at any camera and light angle, one step dimmer than the lit side. A figure never turns into a flat patch of shade.
- The rim light fades on parts thinner than a pixel, and the skin outline stays behind the features. Small faces must not show dots or dashes around the mouth.
- The Real toggle keeps the same sculpture and uses natural highlights on hair and iris.

### Native workspace inspection

- **«Создать персонажа»** previews the two canonical bases side by side with uncovered heads. The selected base enters the editor with the same skin tone, hair selection and clothing as the preview. Hair remains optional. The Mira preset keeps its own styling.
- **«Уровень детализации»** controls the evaluated surface independently of the Anime / Real toggle. Std refines the head, shoulders, hands and feet. High refines the whole body. Ultra adds a second local pass to High. Draft retains the control mesh.

- The right **«Анатомия и свет»** panel uses three 40 px layer buttons. **«Сравнить»** changes those buttons to pairs and replaces the layer slider with the divider, which moves between 25% and 75% of the viewport width. The top bar owns Single / Triad and Anime / Real. Selecting a layer or comparison returns to Single.
- **«Напряжение»** replaces the picking readout with separate muscle and skin peaks. The legend uses the theme accent, caution and tension tokens with explicit labels. The last slider on **«Мышцы / жир»** uses the same elbow control as the pose panel.
- The light angle is followed by outline width in Anime or shadows and microdetail in Real. The outline uses projected normals in pixel units. A broad, theme-aware studio light fades into the floor grid behind the model. The material highlights stay independent of the UI accent.
- Tab hides the 3D panels and clears their hit regions in the workspace and motion lab. Tab or Escape restores the controls. Space and Period pause and step through the motion in either view.

### Ready characters

- **«Лор персонажей»** shares the bottom row of the gallery with **«Сброс в базу»**. It opens a read-only table inside the same 600 × 720 panel. Group outfits under their character and mark the classic outfit with both an accent and a text label. **«← Пресеты»** restores the gallery without changing the edited character.

- **«Пресеты»** opens the gallery **«Готовые персонажи»**. One press puts a complete figure on stage. Groups run from finished characters to single changes:

| Group | Buttons |
| --- | --- |
| Рисованные герои | Пион, Лотос, Ирис, Клён |
| На каждый день | Прогулка, Улица, Уют, Классика, Спорт, Вечер |
| Модели студии | Мира, Астра, Камелия |
| Пресеты каузальности | Песочные часы, Рост и культи, Мягкие ткани, Атлет, Подмигивание, Своя причёска |

- Causal presets are two-line cards: a name and what changes, with the layer first. **«Сброс в базу»** spans the full width below them. Illustrated heroes open L3 at **«Рисунок»**, everyday looks at **«Гардероб»**.

### Character pages

- L3 has ten pages in two rows of five `26px` selectors. The first row contains **«Облик»**, **«Причёска»**, **«Гардероб»**, **LINEA** and **«Мимика»**. The second holds **«Рисунок»**, **«Костюм»**, **«Кисти»**, **«Стиль»** and **ATLAS**.
- **LINEA** shows six layers. The left button selects the fabric to edit. Arrows cycle through numbered cuts. Show dye swatches and image controls only when the selected layer is worn. The hem control appears for supported tees. Both fitting pages keep the motion row above the camera buttons.
- **ATLAS** starts hidden for every character. The panel explains visibility and export consequences and offers a direct show action. When enabled it offers reveal, hide, motion settings and reset. Appearance and proportions never gate the page.
- **«Облик»** is the overview: skin, iris, six hairstyles (**«Нет»**, **«Короткая»**, **«Каре»**, **«Длинные»**, **«Пряди»**, **«Своя»**) and the outfit row. Two `40px` buttons lead to the hair designer and to the closet.
- **«Причёска»** goes from whole to detail: eight ready cuts, fringe, sides, back, ten shape sliders in two columns, then colour. The back is split into loose and tied hair. The caption switch **«Основной» / «Концы»** chooses the dyed part, and two sliders below set the fade and the streaks.
- **«Гардероб»** starts with six ready outfits. Each kind of garment is one row with **«Нет»** first: top, bottom, shoes, socks, headwear, wrist. The caption of the wrist row chooses the hand. Five fit sliders and **«Заправить верх»** follow, then six dye areas with one colour field. Print buttons appear only for the top and the bottom.
- Touching a control of either page puts on what it belongs to. Nothing has to be switched on first, and no option stays highlighted while its part is not worn.
- Both pages end with **«Портрет»**, **«В полный рост»** and **«Сзади»**, because hair and clothes are judged from all sides. **«Рисунок»**, **«Костюм»**, **«Кисти»** and **«Стиль»** pair full-body framing with an export: rigged GLB on the first, labelled GLB on the other three.

### Developer scenes

- Female character previews and developer scenes use a black bra and briefs. The female L3 outfit row has seven equal-width options: **«Нет»**, **«Спорт»**, **«Трико»**, **«Бельё»**, **«Астра»**, **«Кутюр»** and **«Вещи»**. Selecting **«Бельё»** replaces colour swatches with the fabric description, **«Вещи»** points to the closet. Sport, **«Трико»** and **«Астра»** retain their palette. **«Кутюр»** replaces the dyes with four named schemes, and so does the hairstyle **«Пряди»**. Astra swatches tint the main cloth while keeping the lining, metalwork and jewellery distinct. The male row leaves out the three sets that are cut for the female figure.
- **«Астра»** in the gallery loads the full female Anime look and opens L3 at **«Облик»**. The button of the same name in that panel changes only the outfit.
- The L2 inspector separates **«Грудь»**, **«Ягодицы»** and **«Мышцы / жир»**. The two shape panels place a three-angle camera strip above the sliders: seven at a 60 px pitch for **«Ягодицы»**, ten compact ones at a 43 px pitch for **«Грудь»**. Both panels remain editable for every character, regardless of appearance or proportions. Local shapes sit below the sliders. Each shape panel and each of the first six Face sections ends with two 40 px actions that copy the matching part of Mira or reset that section. The full-face action lives with the face presets.
- The seventh Face section **«Стилизация»** uses the last slot of the second selector row. Place **«Лицо Астры»** and **«Сброс стиля»** side by side below the shared camera controls. Group eight percentage sliders at a 40 px pitch, with profile depth directly above the cheek-to-chin curve. Place the two gaze angles, blink and jaw opening below them at a 41 px pitch. The full-width **«Физика лица и тела»** button reflects the shared physics switch. The face transfer action also appears in **«Брови / Прес.»**.
- **«Рисунок»** runs from whole to detail: complete looks, parts of the look, costume palette, hair palette, embroidery, pupil motif, then three sliders at a 47 px pitch. A look button is active only while all three parts and both palettes match it. Palettes are 42 px swatches with the scheme name to the right, taken from the painted atlas colours. The male model keeps complete looks, sculpted locks, hair palette and tip colour, with one line explaining that a look switches the model. In **«Костюм»** the painted cut replaces trim and dye controls with embroidery and palette. Button hit areas stop above the hash strip at y = 774.
- Style groups whole-character, face and body actions separately. Its twelve compact sliders use a 38 px pitch. Keep stance and limb thickness together above the full-body and export actions. Outfit shows the base above individual pieces and trim. Hands highlights the edited side, with a separate close-up button. Finger and bracelet buttons reflect attachments on that side. Copy mirrors jewellery and polish while leaving the pose alone.
- Camera-relative panels scale their depth, size and offsets together at close range. This keeps the controls in front of the character while preserving projected hit areas during a camera move.
- The start menu and the workspace physics tab both open **«Для разработчиков»**. Two camera-relative panels use the existing palette, Cyrillic fonts, segmented controls and physical slider knobs. The animated figure stays in the centre. The left panel groups scenes, shape presets, playback, hairstyles, camera views and return. The hairstyle selector highlights one of Short, Bob or Long and defaults to Long. The Back (3) and Face (6) presets show the ends of the locks and the fringe. A separate reading below the tissue gauges shows the maximum distance of any tip from its rest position in head space, measured in millimetres for the current frame. The right panel shares physics controls between tissue and hair. Its two signed displacement readings in millimetres refer to the left and right breast only.
- The selected scene and silhouette use the active accent. Pause changes its label to **«Продолжить»**. Slow playback and the physics switch retain independent states. A centred zero mark and signed numbers make displacement readable without colour. The display reports local solver displacement including gravitational settling.
- Space toggles playback, Period advances one 1/60 s frame and pauses, and Escape returns to the previous screen. Reduced motion opens the lab paused. Changing silhouettes preserves the current phase. The same shape controls appear under the female L2 sculpt sliders.

## 7. Motion & Interaction

- **Operating principle:** fast, damped, analytical motion — never bouncy, never blocking user input. Panels repaint only when a shown value changes, so live motion on stage leaves them alone.
- **UI micro-interactions:** `120–180ms` using `cubic-bezier(0.23, 1, 0.32, 1)` (ease-out). Press scale `0.97`. Repeated keyboard actions (camera `1–6` step, slider scrub, `Tab` inspector toggle) run with zero artificial delay.
- **Stage transitions (authorship moment):** `0.8–1.2s` ease-in-out (`cubic-bezier(0.77, 0, 0.175, 1)`) for collapsing the 4 ortho drafting sheets into the 3D skeleton, cascading muscle attachment (deep → superficial), and sweeping the Shader Sweep organic rim wave across the canonical skin.
- **Camera flights:** interruptible immediately on pointer drag or wheel scroll (`cancel_flight()`).
- **Reduced motion (`prefers-reduced-motion: reduce` or user toggle):** stage transitions, Shader Sweep, and camera flights snap immediately (`0ms`) to the settled end state while retaining subtle opacity/color state cues.
- **Performance rule:** only GPU-composited properties (`transform`, `opacity`, shader uniforms) animate in the hot path.

## 8. Voice & Brand

- **Register:** concise, factual, craftsman-like Russian UI labels paired with established English 3D/anatomy terms where standard (`ROM`, `XPBD`, `Layer Peeler`, `Shader Sweep`, `Front/Side/Back/Top`, `UV`, `glTF/VRM`).
- **Action naming:** buttons state exact verbs (`Запустить studio-app`, `Запустить Shader Sweep`, `Сбросить позу`, `Сохранить .json`, `Загрузить .json`, `Экспорт .glb / .vrm`, `Скопировать промпт`).
- **Model configuration controls (`.json`):** `Workspace` right wing groups **«Сохранить .json»** / **«Загрузить .json»** above GLB/VRM export and Reset/Settings (`420×816` panel); `Settings → Экспорт / Скрипты` exposes full-width **«Сохранить модель (.json)»** / **«Загрузить модель (.json)»** with a drag-and-drop hint and status line; `Presets` places **«Загрузить .json»** alongside **«Сброс в базу»** and **«Лор персонажей»** and displays a compact truncated status readout beside the causal hashes.
- **Errors:** name the concrete failure and recovery path (e.g., `Не удалось прочитать PNG-референс: проверьте целостность файла. Текущая подложка сохранена.`). No vague apologies or exclamation marks.

## 9. Anti-patterns

Explicit prohibitions enforced during implementation and review:

- **No purple or neon presets:** never introduce violet/cyan glowing borders, bloomed HUD panels, or generic "AI 3D generator" gradients.
- **No stark `#FFFFFF` SaaS background** in light mode — always use warm rag-paper (`{colors.paper-canvas}`) framed by `{colors.frame-atelier}`.
- **No eyebrow kickers** above headings and no decorative `01 / 02 / 03` numbering unless sequence represents real pipeline order (`Stages 1–5`).
- **No one-sided vertical accent bars** (`border-left: 3px solid ...`) on rounded cards or banners — use a full subtle border, tonal fill, or leading SVG icon.
- **No gradient text**, decorative glassmorphism blur over controls, or heavy drop shadows on dark mode.
- **No emoji or Unicode symbols standing in for icons** — draw crisp `1.5px` SVG icons in one consistent stroke weight.
- **No nested bordered card-inside-card stacks** where whitespace and tonal shift suffice.
- **No QA checklists inside `studio-app`:** verification harnesses and override controls belong exclusively in `studio-testbench`.
- **No decorative monospace prose:** keep monospace strictly for measurements, IDs, coordinates, and code.
- **No dead controls or missing states:** every visible control must work or explicitly display a disabled/planned explanation tied to its milestone (`M1`–`M7`).
