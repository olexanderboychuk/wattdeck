# Task: redesign the WattDeck dashboard (TUI)

WattDeck is my terminal app for EcoFlow power stations. Redesign the Dashboard screen to match the attached mockup `wattdeck-final.html`. The mockup is the visual reference: a character grid (96x28) rendered in HTML. Implement it in the app's existing TUI framework. Do not add a web UI.

Before coding, read the current dashboard code and data model, then give me a short plan. Change only presentation; keep the API/MQTT/data layer, other tabs and key bindings working.

## Layout
1. Header: app name, selected device, connection state, alert count with its key [4], UTC time.
2. Left sidebar (25 cols): device list (selected row inverted, charge %, online/offline, thin bar; unsupported devices dimmed), then Cloud, Live data and Reconnects at the bottom.
3. Flow diagram (main area):
   - inputs as three small boxes: Solar, AC, Car DC;
   - a large Battery box in the middle: big block-digit percentage, bar, stored / total kWh;
   - outputs as three boxes: Sockets, USB, 12 V;
   - wires join inputs to the battery and the battery to outputs.
4. One status line: state and time estimate on the left; In, Out, Net (In - Out) on the right.
5. "Last hour" panel: In and Out history graphs.
6. "Battery health" panel: voltage, current, cell min/max, balance, health, cycles, cell and MOS temperature.
7. Footer: tabs 1-5 and key hints.

## Color = meaning (never decoration)
- amber #f2b84b: input, warnings, offline
- blue #6cb6ff: output
- green #8ccf7e: charge level, healthy
- dim #7d8a96: secondary text; #46525d: borders and inactive wires
- background #1b2127, text #d8dee4
Fall back gracefully on 256-color terminals.

## Behavior
- A wire with power > 0 W is solid (━) and colored; with 0 W it is dashed (┄) and dim. A shared wire segment is lit if any branch using it is active.
- A 0 W value is dim. Bars and wires must never look "full" at 0 W.
- Missing values show "--", never a fake 0.
- Offline: say "offline, last data <age> ago" and dim the values as stale.
- Empty history: show "No power flow yet. Plug in a source or a device."
- Balance: "✓ balanced" if cell delta <= 30 mV (make it a constant), otherwise an amber warning.
- Status: Charging / Discharging / Idle, with time to full or empty when it can be computed.

## Resizing
- Above 96x28: the sidebar stays fixed, the flow and panels stretch in width, and the history graph takes the extra height.
- Below 96 cols: hide the sidebar (device switching stays on ↑↓). Below 28 rows: hide Battery health first, then history.

## Notes
- All numbers in the mockup's charging state are fake demo data. Bind everything to real data.
- Check a possible bug: the current app shows DELTA 2 Max as "offline" while data was updated 1s ago. Find the cause and tell me before changing the logic.

## Done when
It looks like the mockup at 96x28 and works at larger and smaller sizes, in idle, charging, discharging and offline states. Add tests or a demo mode with fake data for these states.
