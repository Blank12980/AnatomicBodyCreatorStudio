# MVP Testbench и этапы приёмки (`M0`–`M7`)

Документ описывает разбиение MVP формата **Anime** на 8 независимо проверяемых этапов, требования и критерии приёмки, матрицу применимости **Blender MCP** и двухпроцессную архитектуру `studio-testbench` ↔ `studio-app`.

Единый машиночитаемый источник истины по этапам, требованиям и автопроверкам — [mvp_stages.ron](../assets/testbench/mvp_stages.ron), пресеты подмены входных данных — каталог [assets/testbench/overrides/](../assets/testbench/overrides/).

## 1. Архитектура: 3D-студия `studio-app` + внешний контроллер `studio-testbench`

Поскольку интерфейс самой студии (`studio-app`) полностью трёхмерный, **`studio-testbench` не дублирует 3D-вьюпорт внутри себя**. Вместо этого работают два отдельных процесса:

1. **`studio-app.exe` (реальное 3D-приложение DX12/WGSL):**
   - В обычном запуске работает полностью автономно как полноэкранный 3D-вьюпорт студии.
   - При запуске с `--override-file <PATH>` и `--testbench-ipc` принимает стартовый `StudioOverrideBundle` (RON/JSON) и живые команды по JSON-lines IPC (`stdin`), а обратно в `stdout` отдаёт `Ready`, `OverrideAck`, `Pong`, `Telemetry` (FPS, `frameMs`, `1% low`, список пассов `Render Graph`) и `ShuttingDown`. Все логи `tracing` пишутся строго в `stderr`.
2. **`studio-testbench.exe` (лёгкий внешний контроллер QA, UI-only `wgpu`):**
   - Запускает реальный процесс `studio-app.exe` рядом со своим окном.
   - Подменяет входные данные для изолированной проверки каждого этапа (`StageIsolationMode`, тема, камера, сетка, пропорции/поза скелета, масштаб мышц, `Layer Peeler`, XPBD, параметры рендера).
   - Показывает живую телеметрию, ответ `OverrideAck`, актуальный список пассов `Render Graph`, хвост логов IPC/`stderr`, требования и чек-лист приёмки, результаты автопроверок и протоколы Blender MCP.

## 2. Декомпозиция MVP на этапы (`M0`–`M7`)

| Этап | Название | Крейты | Статус | Пресет подмены | Роль Blender MCP |
| --- | --- | --- | --- | --- | --- |
| **M0** | Фундамент Workspace, RHI-граница и Testbench | Все 12 крейтов (DAG), `studio-rhi`, `studio-rhi-wgpu`, `tools/studio-testbench` | `ReadyForQa` (7/7) | `m0_baseline.ron` | **Не нужен** |
| **M1** | Параметрический скелет, анатомические связки и ROM | `studio-math`, `studio-schema`, `studio-rig` | `ReadyForQa` (3/3) | `m1_rig_isolation.ron` | **Опционально** |
| **M2** | 2D-чертёжная доска (4 орто-проекции) | `studio-rhi`, `studio-render`, `studio-ui`, `studio-io` | `ReadyForQa` (3/3) | `m2_drafting_board.ron` | **Не нужен** |
| **M3** | Мышцы ($V = \text{const}$), XPBD и Compute-пайплайн | `studio-anatomy`, `studio-physics`, `studio-render` | `ReadyForQa` (3/3) | `m3_muscles_xpbd.ron` | **Опционально** |
| **M4** | Каноническая quad-кожа, фасция, Shader Sweep и Layer Peeler | `studio-anatomy`, `studio-render`, `studio-ui` | `ReadyForQa` (3/3) | `m4_skin_layer_peeler.ron` | **Рекомендован** |
| **M5** | Anime NPR-рендерер, пост-обработка и студийный свет | `studio-render`, `studio-schema`, `studio-ui` | `ReadyForQa` (3/3) | `m5_anime_npr.ron` | **Опционально** |
| **M6** | Атрибуты (волосы, одежда) и экспорт glTF 2.0 / VRM | `studio-anatomy`, `studio-physics`, `studio-render`, `studio-io` | `ReadyForQa` (3/3) | `m6_export_roundtrip.ron` | **Критически полезен** |
| **M7** | Python-мост (`studio-py` / PyO3) и сквозная приёмка MVP | `studio-py`, `studio-app`, `tools/studio-testbench` | `ReadyForQa` (3/3) | `m7_python_bridge.ron` | **Рекомендован** |

### Принцип использования Blender MCP

Ядро студии, `studio-app`, `studio-testbench` и CI работают **100% автономно без запущенного Blender**. Blender MCP используется как внешний инструмент ассет-аудита и round-trip QA на этапах `M4` (аудит quad-топологии и UV), `M6` (round-trip импорт `.glb`/`.vrm`, Armature, веса, тестовая поза и turnaround) и `M7` (проверка импорта `.pyd` во встроенном Python Blender), а также опционально на `M1`/`M3`/`M5`.

## 3. Команды запуска

```powershell
# Сборка обоих приложений
cargo build -p studio-app -p studio-testbench

# Автономный запуск самой 3D-студии
cargo run -p studio-app
cargo run -p studio-app -- --smoke-frames 5

# Запуск внешнего контроллера Testbench (из него открывается окно studio-app)
cargo run -p studio-testbench

# CLI-режим Testbench
cargo run -p studio-testbench -- --list
cargo run -p studio-testbench -- --show M0
cargo run -p studio-testbench -- --check all --strict          # 28/28 (вкл. DX12 compute, PyO3 и E2E)
cargo run -p studio-testbench -- --check all --no-gpu --strict # Режим CI без GPU (20 PASS, 8 SKIP, 0 FAIL)
cargo run -p studio-testbench -- --smoke-e2e         # Отдельный E2E-прогон studio-app + IPC
cargo run -p studio-testbench -- --smoke-window      # 5 кадров UI-окна Testbench
```

## 4. Работа в GUI Testbench

- **Верхняя панель:** статус процесса `studio-app.exe`, кнопки **Запустить studio-app / Перезапустить / Остановить** и живая телеметрия из `studio-app` (`FPS`, `frameMs`, `1% low`, DX12-бэкенд).
- **Левая панель:** выбор этапов `M0`–`M7` (при выборе этапа подгружается соответствующий `.ron`-пресет подмены данных), прогресс приёмки, сохранение `signoff.json` (`dev/testbench-reports/signoff.json`), экспорт Markdown-отчёта и запуск всех автопроверок.
- **Центральная область (4 вкладки):**
  1. `Подмена данных (Overrides)` — выбор/сброс пресета, авто-отправка в `studio-app`, кнопка `Ping IPC` (RTT), редакторы параметров изоляции/темы/камеры/сетки/скелета/анатомии/рендера, актуальный список пассов `Render Graph` и журнал IPC/`stderr`.
  2. `Требования и приёмка` — вход/выход этапа, требования с метриками, шагами проверки, вердиктами и заметками.
  3. `Автопроверки` — запуск `M0-A1..M0-A7` (и слотов `M1`–`M7`).
  4. `Blender MCP` — роль, обоснование, протокол и копируемый промпт.
