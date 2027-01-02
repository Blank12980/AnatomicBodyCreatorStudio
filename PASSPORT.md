# Technical Passport

Технический паспорт репозитория **AnatomicBodyCreatorStudio** для быстрого онбординга разработчиков.

## Текущий статус

- **Фаза:** **MVP (`M0`–`M7`) реализован полностью** на **нативном DirectX 12 (`studio-rhi-dx12`)** с реальными скульпт-моделями `Female` / `Male` из Blender (`assets/characters/*.abcs`), 3D-диегетическими панелями интерфейса (`studio-ui::diegetic` + `ab_glyph`) и неблокирующим асинхронным лоадером запуска и операций в стиле `Atelier` (`28/28` автопроверок в `studio-testbench --check all --strict` проходят на `DX12 Native`).
- **Исходный код:** Cargo workspace из **12 продуктовых крейтов** (`crates/*`) и внешнего контроллера проверки этапов (`tools/studio-testbench`). Зависимости `wgpu` и `egui-wgpu` полностью удалены из workspace.

## Технологический стек

| Компонент | Решение | Статус |
| --- | --- | --- |
| Целевая ОС | Windows (`x86_64-pc-windows-msvc`) | Утверждено |
| Основной язык | Rust (`rustc >= 1.95`, edition `2021`, Cargo workspace) | Активно (`M0`–`M7`) |
| Графика / Compute | Нативный **DirectX 12** (`windows = "0.62"`, `raw-window-handle = "0.6"`, `ID3D12Device` / `DXGI`) в `studio-rhi-dx12` | Активно (`M0`–`M7`) |
| Шейдеры | **21 HLSL SM 5.1** шейдер (`48` стадий, `D3DCompile` с O3 и параллельной компиляцией, 4 compute + 17 graphics/post) | Активно (`M0`–`M7`) |
| Ассеты персонажей | `ABCS` v1 (`assets/characters/female_canon.abcs`, `male_canon.abcs`), 85 deform-костей, real stump caps и `Blink_L/R` | Активно |
| UI (3D-студия) | 3D-диегетические панели (`studio-ui::diegetic`), чистый Rust-растеризатор `ab_glyph = "0.2.33"` (кириллица), raycast + 3D-кубы акцента, нативные диалоги Windows (`rfd = "0.18"`, `default-features = false`) | Активно |
| UI (Testbench) | `egui = "0.38.1"` + `egui-winit = "0.38.1"` → адаптер `OverlayDrawBatch` в `studio-rhi-dx12` | Активно (`M0`–`M7`) |
| Изображения и скриншоты | `image = "0.25.10"` (`png`, `jpeg`, `webp`) | Активно (`M2`, `M5`, `--capture-dir`) |
| Протокол Testbench ↔ App | JSON-lines IPC (`stdin`/`stdout`, логи строго в `stderr`) + `--override-file` (RON/JSON) | Активно (`M0`–`M7`) |
| Второй язык / DCC-мост | Python 3.12 через `pyo3 = "0.30.1"` (`CommandQueue` + cdylib `character_studio.pyd`) | Активно (`M7`) |
| Экспорт | Конфигурация студии `.json` (`anatomic-studio-model` v1), `glTF 2.0 (.glb)` со скелетом и морфами, `VRM 1.0 (.vrm)` с T-позой, выражениями и пружинами, со строгой валидацией | Активно (`M6`) |

## Структура репозитория

```text
.
├── .github/workflows/         # CI (windows-latest) и проверка гигиены Git-индекса
├── .gitignore                 # Исключения /dev/, локальных AI-файлов, target/, Python-артефактов
├── Cargo.toml                 # Корневой workspace (12 крейтов + studio-testbench)
├── assets/
│   ├── characters/            # Базы ABCS v1, каталоги *.linea, вставки *.atlas и встраиваемая таблица lore.json
│   ├── wardrobe/              # Библиотеки LINEA для Blender 5.3, каталог, рендеры и UV-шаблоны
│   └── testbench/
│       ├── mvp_stages.ron     # Единый реестр этапов M0..M7, требований, проверок и Blender MCP
│       └── overrides/*.ron    # Пресеты подменяемых входных данных для этапов M0..M7
├── crates/
│   ├── studio-math/           # L0: glam, Mulberry32/fbm_tileable, geom, FrameTelemetry, 16B GPU-типы (включая GpuFaceDetailUniform 208 B)
│   ├── studio-schema/         # L0: 4 темы, AccentConfig, ViewportBackgroundConfig, FaceAnatomyParams/FaceDetailParams/FaceArchetypePreset, UxStage, IPC
│   ├── studio-rig/            # L1: 41-костный HumanoidJoint, ParamGraph (RON/TOML), ROM-солвер и связки
│   ├── studio-anatomy/        # L1: параметрическая база (26 мышц, V=const) и персонаж ABCS в blender_asset/:
│   │   └── src/blender_asset/ #     inner (скелет, мышцы и жир внутри кожи), canon и surface (форма и сглаживание кожи), portrait и couture (лицо и рисованный образ),
│   │                          #     couture/closet (каталог одежды), hair (конструктор причёсок), bust (правила формы груди), stump (культи),
│   │                          #     guard (руки снаружи тела и одежды), figure (модель для GLB и VRM). Подробно — в ARCHITECTURE.md
│   ├── studio-physics/        # L1: XpbdSoftBodySolver, AnatomicalSoftBodySolver, hair::HairSolver (пряди ABCS со столкновениями)
│   ├── studio-io/             # L1: model_config (JSON v1 + PNG prints), image_loader, glTF 2.0 / VRM 1.0 экспорт/валидатор, signoff/Markdown
│   ├── studio-rhi/            # L2: изоляция GPU (slotmap IDs, OverlayDrawBatch, DiegeticPanelQuad, RenderGraphBuilder)
│   ├── studio-rhi-dx12/       # L2: единственный нативный DX12 бэкенд (G-buffer MRT, GTAO, SSR, OIDN, TAA/SMAA/FXAA, DOF, Karis Bloom, AgX, PMREM, 3D UI, Picking, Compute)
│   ├── studio-render/         # L2: Orbit/Ortho камеры, procedural_textures (PMREM/Sobel), scene_mesh, 21 HLSL SM 5.1 шейдер, графы M0..M7
│   ├── studio-py/             # L3: CommandQueue + EmbeddedScriptRunner + нативный cdylib PyO3 (character_studio.pyd)
│   ├── studio-ui/             # L3: canvas (ab_glyph), diegetic 3D UI (7 станций, включая Developer; страницы образа, причёски и гардероба), Atelier Startup & In-App Loaders, темы Testbench
│   └── studio-app/            # L3: нативная 3D-студия DX12 (без egui/wgpu, .abcs, 3D-панели, async boot loader + fade-out, --capture-dir, IPC), motion/ (походка, поворот, мимика)
├── tools/
│   ├── studio-testbench/      # Внешний контроллер запуска studio-app, подмены данных и QA (DX12 UI-only + CLI)
│   └── wardrobe/              # Проверка и сборка геометрии LINEA и ATLAS в фоновом Blender
├── docs/
│   ├── LINEA.md               # Примерка LINEA в DX12 и Blender, настройки ATLAS
│   └── MVP_TESTBENCH.md       # Руководство по этапам M0..M7 и двухпроцессному Testbench
├── ARCHITECTURE.md            # Архитектура системы, DX12-конвейер и слои L1→L2→L3
├── CHANGELOG.md               # Журнал изменений
├── DEPLOY.md                  # Сборка, проверки перед выпуском и CI (Windows)
├── PASSPORT.md                # Этот файл
└── README.md                  # Обзор проекта и быстрый старт
```

## Канонические команды проверки и запуска

Студия читает подготовленные файлы из `assets/characters`. Для обычной сборки и тестов Blender не требуется. При правке исходников пересобирайте модели из корня репозитория. Флаг `--linea` использует обе библиотеки из `assets/wardrobe`. Флаг `--atlas` принимает путь к исходной паре манекенов ATLAS 04, которую автор модели предоставляет отдельно. Каждый флаг обновляет оба файла своей группы.

```powershell
$blender = "C:\Program Files\Blender Foundation\Blender 5.3\blender.exe"
& $blender -b --factory-startup --disable-autoexec --python-exit-code 1 -P tools/wardrobe/compile_meshes.py -- --linea
& $blender -b --factory-startup --disable-autoexec --python-exit-code 1 -P tools/wardrobe/compile_meshes.py -- --atlas "C:\Models\Atlas_Pair.blend"
cargo test -p studio-anatomy -p studio-app -p studio-ui -p studio-io linea
cargo test -p studio-app motion::tissue
```

Проверка [библиотек LINEA](docs/LINEA.md) выполняется отдельно от Rust CI. Нужен Blender 5.3 с его встроенным Python. Для каждой посадки проверяются коллекции, материалы, привязки отделки, коллайдеры, пересечения с телом и 113 пар вещей в покое. Файлы остаются без изменений.

- У колготок и белья проверяются целостность швов, эластичные края и UV. У Noir и Neige дополнительно проверяются совпадение кроя, цвет, строчки и ширина боковин. В M34–M38 допустимы только основа и отделка трусов. На кадрах 1, 6, 12 и 20 проверяется посадка на теле для обеих библиотек. В женской библиотеке дополнительно проверяются все 40 сочетаний пяти вариантов верха с тремя моделями колготок и пятью вариантами низа.
- Для Mono дополнительно проверяются площадь выкройки, самопересечения основы, целостность швов и общая настройка цвета. Для футболок 22–24 проверяются толщина и непрозрачность полотна, высота горловины, непрерывность подола и различия в длине.
- Скрипт проигрывает стартовый комплект до кадра 120 и на восьми контрольных кадрах проверяет пересечения, движение шнурков и жёсткость обуви. Затем с шортами Cargo проверяются три футболки Mono до кадра 20 и три худи Mono до кадра 36, включая движение капюшонов и их отделки.

```powershell
$blender = "C:\Program Files\Blender Foundation\Blender 5.3\blender.exe"
foreach ($fit in 'female','male') {
    & $blender -b --disable-autoexec "assets/wardrobe/LINEA_$fit.blend" --python-exit-code 1 -P tools/wardrobe/verify.py
    if ($LASTEXITCODE -ne 0) { throw "LINEA $fit" }
}
```

В обеих библиотеках `verify.py` дополнительно измеряет зазоры между Box и телом в исходной позе и смещения ткани между соседними кадрами 8–12 до начала поворота. В отдельной сцене захвата M22 скрипт `verify_box.py` повторяет замеры зазоров на кадрах 1, 20, 54 и 96. За все 96 кадров он проверяет встроенный кэш, контакт пальцев во время захвата, пересечения ткани и отделки с телом, шортами и их фурнитурой, передачу движения по подолу, отпускание и перемотку. Проверки покоя охватывают первый контакт с поясом, противоположный рукав и торс. Для оценки растяжения скрипт суммирует длины рёбер вдоль подола и выше захвата, затем сравнивает их до натяжения, на пике и после отпускания.

```powershell
$blender = "C:\Program Files\Blender Foundation\Blender 5.3\blender.exe"
& $blender -b --disable-autoexec assets/wardrobe/LINEA_Box.blend --python-exit-code 1 -P tools/wardrobe/verify_box.py
if ($LASTEXITCODE -ne 0) { throw "LINEA Box" }
```

```powershell
# Форматирование, линтер, тесты и сборка всего workspace (+ PyO3 cdylib)
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy -p studio-py --features extension-module -- -D warnings
cargo test -p studio-physics -p studio-anatomy -p studio-app -p studio-ui  # Физика, позы, сцены и управление
cargo test --no-fail-fast -p studio-io -p studio-ui -p studio-app -p studio-anatomy atelier_  # Сборка персонажа, привязки, панель и разметка GLB
cargo test --workspace
cargo build -p studio-app -p studio-testbench
cargo build -p studio-py --features extension-module

# Автономный запуск 3D-студии (DX12 Native), smoke-тест с debug layer и захват 78 скриншотов
cargo run -p studio-app
cargo run -p studio-app -- --model path/to/character.json  # Открыть сохранённую конфигурацию .json
$env:STUDIO_DX12_DEBUG='1'; cargo run -p studio-app -- --smoke-frames 15
cargo run -p studio-app -- --capture-dir dev/dx12_shots  # 31–34 Standard, 35–36 Ultra, 37 выбор базы, 38–43 портреты Ultra с волосами и мимикой, 44–48 виды «Астры», 49–50 редактор и пресеты, 51–56 стилизация лица, 57–66 сборка «Камелии», кисти и рисунки глаз, 67–74 овал лица, фигура в анфас и профиль, бег, портрет, A-поза и прыжок, 75–78 поворот лица, профиль с волосами, панель стилизации и мимика, Camellia.glb
cargo run --release -p studio-app -- --look-sheet dev/looks --look peony  # Персонаж: 16 ракурсов, GLB и VRM, затем 19 снимков интерфейса; без --look четыре рисованных образа, --view face оставляет один ракурс
cargo run --release -p studio-app -- --developer             # Сразу открыть сцены движения
cargo run -p studio-app -- --developer --capture-dir dev/motion_shots  # Прыжок, бег и три причёски при повороте
cargo run --release -p studio-app -- --developer --smoke-frames 120  # Живая симуляция DX12

# Внешний контроллер MVP Testbench (запускает studio-app и подменяет данные)
cargo run -p studio-testbench

# CLI-режим Testbench
cargo run -p studio-testbench -- --list
cargo run -p studio-testbench -- --show M0
cargo run -p studio-testbench -- --check all --strict          # 28/28 проверок (DX12 Native, PyO3 и E2E)
cargo run -p studio-testbench -- --check all --no-gpu --strict # Режим CI без GPU (0 FAIL, 0 TODO)
cargo run -p studio-testbench -- --smoke-e2e
cargo run -p studio-testbench -- --smoke-window
```

## Конвенции

- Строгое соблюдение границ слоёв DAG: крейты L0–L1 не зависят от графического API, UI и Python; `studio-rhi` и `studio-render` не зависят от `windows`/`wgpu`; единственная зависимость от `windows` среди 12 продуктовых крейтов находится в `studio-rhi-dx12`, а `wgpu`/`egui-wgpu` запрещены во всём workspace (автопроверка `M0-A1`).
- GPU-структуры в `studio-math` помечаются `#[repr(C)]` и `bytemuck::Pod` с явным 16-байтным выравниванием.
- В `Cargo.toml` настроены `[profile.dev.package."*"] opt-level = 2` (быстрый отклик зависимостей в debug-сборке), тот же уровень для `studio-anatomy` и `studio-physics` (без него сборка персонажа и тесты идут в десятки раз дольше) и `[profile.release] lto = "thin"`, `codegen-units = 1`.
- В `studio-app` все логи `tracing` направляются строго в `stderr`, чтобы `stdout` оставался чистым каналом JSON-lines IPC.
- `unsafe_code = "deny"` и `clippy::all = "warn"` включены на уровне workspace. Локальные исключения `#![allow(unsafe_code)]` строго ограничены FFI-корнями: `crates/studio-rhi-dx12/src/lib.rs` (DX12 COM) и `crates/studio-py/src/py_module.rs` (PyO3).
