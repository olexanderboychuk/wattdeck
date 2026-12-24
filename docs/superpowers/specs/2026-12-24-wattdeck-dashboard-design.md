# WattDeck Dashboard redesign — approved design

## Intent
Replace only the Dashboard screen's presentation with the supplied 96x28 WattDeck mockup, while continuing to use real telemetry and preserving the existing application behavior.

## Goals
- Render the header, fixed 25-column device sidebar, input/battery/output flow, status, Last hour history, Battery health, and footer in the existing Ratatui TUI.
- Use semantic colors and the existing true-color/256-color/basic fallback path.
- Preserve missing-value, zero-power, offline/stale, balance, runtime-estimate, and responsive behavior.
- Provide deterministic rendering tests using the existing mock data/scenarios where practical.

## Non-goals
- No web UI, API/MQTT/data-layer changes, other-tab redesign, or key-binding changes.
- No fix to the reported DELTA 2 Max offline-state logic in this change; its code-derived cause was reported before editing.

## Constraints
- Reference geometry is 96 columns by 28 rows; the sidebar is 25 columns wide.
- Above the reference size, keep the sidebar width fixed, stretch the main flow/panels horizontally, and give extra height to history.
- Below 96 columns hide the sidebar; below 28 rows hide Battery health first and history second.
- Power above 0 W uses active colored wires; zero/missing power uses inactive dim wires. Missing values render `--`, never a fabricated zero.
- Cell balance uses a constant 30 mV threshold. Offline values are dimmed and include last-data age.

## Approaches
1. **Dashboard-only Ratatui cell-grid renderer (approved):** private grid/layout code draws the exact mockup geometry and owns Dashboard header/footer rendering. Other screens continue through the existing layout and global header/footer path.
2. Adapt the old dashboard widgets and `layout::compute`: less exact and risks cross-screen regressions.
3. Add a web UI: explicitly excluded.

## Approved implementation
Use a private cell grid with clipped drawing primitives and a Dashboard-specific responsive layout. Bind it to `App` and the existing `Snapshot`; do not alter telemetry models or services. Route only `Screen::Dashboard` around the old global header/footer path. Add focused Ratatui buffer tests for the reference frame, states, missing/zero values, wires, balance, and resizing.

## Remaining uncertainty
Live-device visual behavior and the reported offline-state race were not reproduced against hardware. The offline cause is code-derived: `DeviceSnapshot::state()` prioritizes `online == false`, and REST snapshots can overwrite fresh MQTT online state. That logic remains unchanged and should be investigated separately.
