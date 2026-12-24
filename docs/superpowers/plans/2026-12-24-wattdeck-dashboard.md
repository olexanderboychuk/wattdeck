# WattDeck Dashboard Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace only the WattDeck Dashboard presentation with the approved 96x28 mockup renderer and deterministic state/resize coverage.

**Architecture:** A private Ratatui cell grid and Dashboard-specific responsive layout live in `src/ui/screens/dashboard.rs`. The Dashboard draw entry point will take the frame `Rect`; `src/ui/mod.rs` will bypass the old global header/footer only for `Screen::Dashboard`, leaving every other screen on its existing path. All values come from `App` and `Snapshot`; no service or telemetry model changes are allowed.

**Tech Stack:** Rust 2024, Ratatui 0.28, chrono, existing WattDeck mock scenarios.

**Spec:** `docs/superpowers/specs/2026-12-24-wattdeck-dashboard-design.md`; source requirements: `wattdeck-prompt.md`; visual reference: `wattdeck-final.html`.

## Global Constraints
- Dashboard presentation only; no web UI and no API/MQTT/data-layer, other-tab, or key-binding changes.
- Reference size is exactly 96x28; sidebar width is 25 columns.
- Above 96x28 stretch main flow/panels horizontally and give extra height to history; below 96 columns hide the sidebar; below 28 rows hide Battery health first, then history.
- Amber `#f2b84b` means input/warning/offline, blue `#6cb6ff` output, green `#8ccf7e` charge/healthy, dim `#7d8a96` secondary text, `#46525d` borders/inactive wires, background `#1b2127`, text `#d8dee4`; use the existing 256-color/basic fallback.
- Positive power lights wires; zero/missing power is inactive/dim. Missing values are `--`, never fake zero. Offline shows last-data age and dims stale values.
- Empty history says exactly `No power flow yet. Plug in a source or a device.` Balance is balanced at cell delta <= 30 mV (constant), otherwise amber warning.
- Preserve Charging/Discharging/Idle and computable time-to-full/empty estimates.

## Review Focus
- Zero or missing channel power must not fill a bar or light a wire; a shared bus/central wire must light when any using branch is active.
- Offline/stale/no-data states must show truthful age/`--` and dim stale values rather than invented zeros.
- The 96x28 reference and larger/smaller/tiny frames must not overlap or write outside the frame; sidebar hiding and health/history drop order must match the spec.
- Cell delta exactly 30 mV is balanced, greater than 30 mV is an amber warning, and missing cells show `--`.
- Idle, charging, discharging, full/unknown, and empty-history rendering must use real snapshot/history data and computable estimates only.

---

### Task 1: Write failing Dashboard buffer tests

**Files:**
- Modify: `src/ui/screens/dashboard.rs` test module only.

**Interfaces:**
- Consumes: existing `App`, `Snapshot`, `DeviceSnapshot`, `Sample`, and Ratatui `TestBackend` for deterministic test construction.
- Produces: test-only rendering helpers and behavioral assertions; no production API yet.

- [ ] **Step 1: Add the test harness and reference-frame test**

Add a helper that draws through the existing dashboard entry point into a `TestBackend` and returns visible text/styles. Add `reference_frame_contains_mockup_panels`, asserting the 96x28 frame contains `WattDeck`, `Devices`, `Solar`, `Battery`, `Last hour`, `Battery health`, and the five footer tabs.

- [ ] **Step 2: Run the reference test and observe RED**

Run: `cargo test --lib ui::screens::dashboard::tests::reference_frame_contains_mockup_panels -- --exact`
Expected: FAIL because the current dashboard does not render the mockup panel set.

- [ ] **Step 3: Add focused state and resize tests before production code**

Add tests named `zero_and_missing_power_stay_inactive`, `shared_wire_lights_for_any_active_branch`, `offline_shows_last_data_age_and_dim_values`, `empty_history_explains_next_action`, `balance_threshold_is_30_mv`, `charging_discharging_and_idle_status_are_distinct`, `narrow_frame_hides_sidebar`, `short_frame_drops_health_then_history`, and `larger_frame_grows_history_width_and_height` as applicable to the final renderer. Use real rendering assertions, including styles where color/zero behavior is the behavior under test. Existing `Scenario::ALL`/mock data may be used for state coverage; manual snapshots are for missing/edge data.

- [ ] **Step 4: Run the focused dashboard test module and observe RED**

Run: `cargo test --lib ui::screens::dashboard::tests`
Expected: FAIL on the new mockup/state/resize assertions, not a test-helper compile error.

### Task 2: Implement the Dashboard-only grid renderer

**Files:**
- Modify: `src/ui/screens/dashboard.rs` production code and its test helper call signature.
- Modify: `src/ui/mod.rs` Dashboard routing only.

**Interfaces:**
- Consumes: Task 1 assertions and existing `Snapshot` fields (`device`, `caps`, `totals`, `channels`, `samples`, `at`) plus `App` devices, connection, alerts, theme, config, and key map.
- Produces: `pub fn draw(app: &App, snap: &Snapshot, frame: &mut Frame, area: Rect)`; private grid/layout/drawing helpers. The test helper changes only from the old `Areas` argument to `frame.area()`; behavioral assertions remain unchanged.

- [ ] **Step 1: Implement clipped grid primitives and Dashboard layout**

Implement character/style cells, text/right-aligned/text-clipping, boxes, thin zero-safe bars, block digits/ASCII fallback, and responsive rectangles. At 96x28 use the mockup coordinates; at larger sizes stretch main widths and history height; at narrower sizes hide sidebar and drop health/history in the required order. Guard tiny frames so all drawing stays inside `area`.

- [ ] **Step 2: Implement data-bound Dashboard panels**

Render header/device sidebar/transport/footer, input and output channel boxes, battery SOC/bar/energy, wires and shared-segment activity, runtime status/In/Out/Net, Last hour In/Out history or the exact empty message, and Battery health/balance/temperature fields. Use `Option` values as `--`; use zero as a real dim zero; use a `BALANCE_DELTA_MV = 30.0` constant. Reuse existing runtime estimation and formatting helpers rather than duplicating data logic.

- [ ] **Step 3: Route only Dashboard around the old chrome**

In `src/ui/mod.rs`, capture the snapshot once as today. For `Screen::Dashboard`, call the new draw with `frame.area()` and skip the old global header/footer; for every other screen, execute the existing header, screen draw, and footer path unchanged. Keep the existing control-dialog overlay behavior.

- [ ] **Step 4: Run focused tests and observe GREEN**

Run: `cargo test --lib ui::screens::dashboard::tests`
Expected: PASS for the reference, state, wire, missing/offline, balance, history, and resize tests.

### Task 3: Verify integration and review the change

**Files:**
- Modify only if a focused test exposes a defect: `src/ui/screens/dashboard.rs`, `src/ui/mod.rs`, or its tests.

- [ ] **Step 1: Run the existing dashboard/layout/theme checks**

Run: `cargo test --lib ui::screens::dashboard::tests`
Run: `cargo test --lib ui::layout::tests`
Run: `cargo test --lib ui::theme::tests`
Expected: PASS for each command.

- [ ] **Step 2: Run formatting, compile, lint, and relevant project tests**

Run: `cargo fmt --check`, `cargo check --all-targets`, `cargo clippy --all-targets -- -D warnings`, and the project test command from `Makefile`/`cargo test` as scoped by the final review. Expected: no errors or warnings; any pre-existing failure must be named, not silently fixed.

- [ ] **Step 3: Perform the final whole-change review**

Review the Dashboard renderer, routing, tests, and spec coverage for consumer-visible regressions. Fix confirmed Critical/Important findings with a new failing test first; do not repeatedly re-review.

- [ ] **Step 4: Record verification and remaining limits**

Report the exact checks run and their observed results, the code-derived offline cause without claiming a live reproduction, and any visual check that could not be performed.
