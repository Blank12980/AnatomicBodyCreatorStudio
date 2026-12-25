# Technical Passport

Технический паспорт репозитория **AnatomicBodyCreatorStudio** для быстрого онбординга разработчиков.

## Текущий статус

- **Фаза:** Pre-MVP (архитектурное проектирование и документация).
- **Исходный код:** Cargo workspace и Python-пакет ещё не созданы. Команды сборки, линтинга и тестирования будут добавлены сюда сразу после инициализации workspace.

## Целевой технологический стек

| Компонент | Целевое решение | Статус |
| --- | --- | --- |
| Целевая ОС | Windows (x86_64) | Утверждено |
| Основной язык | Rust (Cargo workspace, 12 крейтов) | Запланировано |
| Графика / Compute | `wgpu` (бэкенд DX12) за собственным RHI → миграция на чистый DX12/Vulkan | Запланировано |
| Шейдеры | WGSL (compute + vertex/fragment) | Запланировано |
| Второй язык / DCC-мост | Python через PyO3 + `maturin` (`.pyd` для Blender и Maya) | Запланировано |
| Экспорт MVP | `glTF 2.0` / `VRM` | Запланировано |

## Текущая структура репозитория

```text
.
├── .gitignore                 # Исключения локальных рабочих каталогов, Rust/Python артефактов
├── ARCHITECTURE.md            # Архитектура системы, 12 крейтов и база шейдеров
├── CHANGELOG.md               # Журнал изменений
├── DEPLOY.md                  # Целевой план сборки и релизов (Windows)
├── DESIGN.md                  # Поэтапный UX-пайплайн и визуальный язык
├── PASSPORT.md                # Этот файл
└── README.md                  # Обзор проекта и ссылки
```

## Планируемая структура Cargo Workspace (не создана)

Подробные границы и зависимости описаны в [ARCHITECTURE.md](ARCHITECTURE.md#4-модульная-структура-workspace-на-rust-12-крейтов).

```text
crates/
├── studio-math/       # L0: математика, кватернионы, сплайны, шум
├── studio-schema/     # L0: сериализуемые схемы, пресеты качества, параметры манекена
├── studio-rig/        # L1: параметрический скелет, ROM, IK/FK
├── studio-anatomy/    # L1: аналитические объём-сохраняющие мышцы и квад-кожа
├── studio-physics/    # L1: XPBD мягкие ткани, коллизии (задел под FEM)
├── studio-io/         # L1: экспорт/импорт glTF, VRM, проекты
├── studio-rhi/        # L2: абстракция RHI, handle-based IDs (slotmap), Render Graph
├── studio-rhi-wgpu/   # L2: реализация RHI поверх wgpu (DX12)
├── studio-render/     # L2: пайплайны Real (PBR/SSS) и Anime (NPR/Cel), WGSL-шейдеры
├── studio-py/         # L3: PyO3 (embedded Command Queue + standalone .pyd для Blender/Maya)
├── studio-ui/         # L3: 2D-чертёжная доска, Layer Peeler, инспекторы, темы
└── studio-app/        # L3: точка входа Windows-приложения, телеметрия, цикл кадра
```

## Проверки и конвенции (для предстоящего кода)

- Строгое соблюдение границ слоёв DAG: крейты L0–L1 не зависят от графического API и UI; `studio-render` общается с GPU только через `studio-rhi`.
- Python (`studio-py`) строго изолирован от hot path 60+ FPS (взаимодействие через Command Queue или батч-API).
- GPU-структуры в RHI используют `#[repr(C)]` / `bytemuck::Pod` с явным 16-байтным выравниванием.
- Не подавлять предупреждения компилятора и анализаторов (`#[allow(...)]`, `# type: ignore`) без обоснования.
- После инициализации workspace и настройки GitHub Actions сюда будут добавлены точные команды `cargo fmt --check`, `cargo clippy`, `cargo test` и проверки чистоты Git-индекса.
