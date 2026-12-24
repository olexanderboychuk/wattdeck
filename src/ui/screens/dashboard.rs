mod render;

use ratatui::Frame;
use ratatui::layout::Rect;

use crate::app::App;
use crate::ui::snapshot::Snapshot;

/// Draw only the Dashboard screen; its renderer owns the complete mockup layout.
pub fn draw(app: &App, snap: &Snapshot, frame: &mut Frame, area: Rect) {
    render::draw(app, snap, frame, area);
}

#[cfg(test)]
mod tests {
    use super::draw;
    use chrono::{Duration, Utc};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::buffer::Buffer;
    use ratatui::style::Color;

    use crate::app::{Alert, AlertKind, App};
    use crate::config::Config;
    use crate::config::settings::ColorMode;
    use crate::services::telemetry_service::Scenario;
    use crate::services::{ConnState, Level, Transport, TransportInfo};
    use crate::telemetry::history::Sample;
    use crate::telemetry::models::{DeviceSnapshot, Source};
    use crate::ui::snapshot::{self, Snapshot};

    const DIM: Color = Color::Rgb(125, 138, 150); // #7d8a96
    const AMBER: Color = Color::Rgb(242, 184, 75); // #f2b84b
    const BLUE: Color = Color::Rgb(108, 182, 255); // #6cb6ff
    const TEXT: Color = Color::Rgb(216, 222, 228); // #d8dee4
    const BG: Color = Color::Rgb(27, 33, 39); // #1b2127

    fn fixture() -> App {
        let mut app = App::new(Config::default(), true, Scenario::SolarCharging);
        app.now = Utc::now();
        app.theme.mode = ColorMode::TrueColor;
        app.theme.unicode = true;

        let mut rest = TransportInfo::new(ConnState::Connected);
        rest.last_ok = Some(app.now);
        app.connection.set(Transport::Rest, rest, app.now);
        let mut mqtt = TransportInfo::new(ConnState::Connected);
        mqtt.last_ok = Some(app.now);
        mqtt.reconnects = 1;
        app.connection.set(Transport::Mqtt, mqtt, app.now);

        let mut delta = DeviceSnapshot::new("DELTA2MAX1234", "DELTA 2 Max", 81);
        delta.online = true;
        delta.source = Source::Mock;
        delta.last_update = app.now;
        delta.last_mqtt = Some(app.now);
        delta.last_rest = Some(app.now);
        delta
            .raw
            .insert("bms_bmsStatus.soc".into(), serde_json::json!(64.0));
        delta.battery.soc = Some(64.0);
        delta.battery.soc_display = Some(64.0);
        delta.battery.remaining_wh = Some(1370.0);
        delta.battery.capacity_wh = Some(2140.0);
        delta.battery.soh = Some(99.0);
        delta.battery.cycles = Some(90.0);
        delta.battery.volt_v = Some(53.4);
        delta.battery.amp_a = Some(-0.04);
        delta.battery.temp_c = Some(23.0);
        delta.battery.min_cell_temp_c = Some(21.0);
        delta.battery.max_cell_temp_c = Some(23.0);
        delta.battery.max_mos_temp_c = Some(25.0);
        delta.battery.cell_volts = vec![3.324, 3.327, 3.325];
        delta.settings.max_charge_soc = Some(100.0);
        delta.power.total_in_w = Some(620.0);
        delta.power.total_out_w = Some(240.0);
        delta.power.solar_in_w = Some(420.0);
        delta.power.ac_in_w = Some(200.0);
        delta.power.dc_in_w = Some(0.0);
        delta.power.ac_out_w = Some(195.0);
        delta.power.usb_out_w = Some(45.0);
        delta.power.car_out_w = Some(0.0);
        delta.power.dc_out_w = Some(0.0);
        app.devices.push(delta);

        let mut river = DeviceSnapshot::new("RIVERMINI1234", "RIVER Mini", 72);
        river.online = false;
        river.last_update = app.now;
        river.last_refusal = Some("unsupported product".into());
        app.devices.push(river);

        for (kind, level, text) in [
            (AlertKind::BatteryLow, Level::Warn, "Battery low"),
            (AlertKind::HighTemp, Level::Info, "Temperature notice"),
        ] {
            app.alerts.push_back(Alert {
                sn: "DELTA2MAX1234".into(),
                kind,
                level,
                text: text.into(),
                at: app.now,
            });
        }
        app
    }

    fn render_snapshot(app: &App, snap: &Snapshot<'_>, width: u16, height: u16) -> Buffer {
        let backend = TestBackend::new(width, height);
        let mut terminal = Terminal::new(backend).expect("test terminal");
        terminal
            .draw(|frame| draw(app, snap, frame, frame.area()))
            .expect("dashboard draw");
        terminal.backend().buffer().clone()
    }

    fn render(app: &App, width: u16, height: u16) -> Buffer {
        let snap = snapshot::capture(app);
        render_snapshot(app, &snap, width, height)
    }

    fn render_with_samples(app: &App, width: u16, height: u16, samples: Vec<Sample>) -> Buffer {
        let mut snap = snapshot::capture(app);
        snap.latest = samples.last().copied();
        snap.samples = samples;
        render_snapshot(app, &snap, width, height)
    }

    fn sample(app: &App, seconds_ago: i64, in_w: f64, out_w: f64) -> Sample {
        Sample {
            t: app.now - Duration::seconds(seconds_ago),
            soc: 64.0,
            in_w,
            out_w,
            solar_w: in_w,
            temp_c: 23.0,
            bat_w: in_w - out_w,
        }
    }

    fn row(buffer: &Buffer, y: u16) -> String {
        let mut out = String::new();
        for x in 0..buffer.area.width {
            out.push_str(buffer[(x, y)].symbol());
        }
        out
    }

    fn text(buffer: &Buffer) -> String {
        (0..buffer.area.height)
            .map(|y| row(buffer, y))
            .collect::<Vec<_>>()
            .join("\n")
    }

    // The needles used for style assertions are ASCII, so byte indices are cell
    // indices for this test-only helper.
    fn find_all(buffer: &Buffer, needle: &str) -> Vec<(u16, u16)> {
        assert!(needle.is_ascii(), "style helper expects ASCII: {needle}");
        if buffer.area.width < needle.len() as u16 {
            return Vec::new();
        }
        let mut hits = Vec::new();
        for y in 0..buffer.area.height {
            for x in 0..=(buffer.area.width - needle.len() as u16) {
                if (0..needle.len())
                    .all(|i| buffer[(x + i as u16, y)].symbol() == &needle[i..i + 1])
                {
                    hits.push((x, y));
                }
            }
        }
        hits
    }

    fn assert_all_fg(buffer: &Buffer, needle: &str, expected: Color) {
        let hits = find_all(buffer, needle);
        assert!(!hits.is_empty(), "missing {needle:?} in:\n{}", text(buffer));
        for (x, y) in hits {
            assert_eq!(
                buffer[(x, y)].fg,
                expected,
                "wrong color for {needle:?} at {x},{y}"
            );
        }
    }

    fn panel_bottom(buffer: &Buffer, title: &str) -> u16 {
        let start = (0..buffer.area.height)
            .find(|&y| row(buffer, y).contains(title))
            .unwrap_or_else(|| panic!("missing panel {title}:\n{}", text(buffer)));
        (start + 1..buffer.area.height)
            .find(|&y| row(buffer, y).contains('╰'))
            .unwrap_or_else(|| panic!("missing bottom border for {title}:\n{}", text(buffer)))
    }

    #[test]
    fn reference_frame_contains_mockup_panels() {
        let app = fixture();
        let buffer = render(&app, 96, 28);
        let rendered = text(&buffer);
        for expected in [
            "WattDeck",
            "DELTA 2 Max",
            "Devices",
            "RIVER Mini",
            "not supported",
            "Solar",
            "Wall (AC)",
            "Car (DC)",
            "Battery",
            "Sockets",
            "USB",
            "12 V",
            "Last hour",
            "Battery health",
            "Cloud",
            "Live data",
            "Reconnects",
            "Dashboard",
            "Analytics",
            "Alerts",
            "Settings",
            "2 alerts [4]",
            "UTC",
        ] {
            assert!(
                rendered.contains(expected),
                "missing {expected:?}:\n{rendered}"
            );
        }
    }

    #[test]
    fn selected_sidebar_row_is_inverted() {
        let app = fixture();
        let buffer = render(&app, 96, 28);
        assert_eq!(buffer[(2, 4)].bg, TEXT);
        assert_eq!(buffer[(2, 4)].fg, BG);
    }

    #[test]
    fn zero_and_missing_power_stay_inactive() {
        let mut app = fixture();
        let device = &mut app.devices[0];
        device.power = Default::default();
        device.power.solar_in_w = Some(0.0);
        let buffer = render(&app, 96, 28);
        let rendered = text(&buffer);
        assert!(
            rendered.contains("In 0 W"),
            "measured zero disappeared:\n{rendered}"
        );
        assert!(
            rendered.contains("Out --"),
            "missing output became a number:\n{rendered}"
        );
        assert!(
            rendered.contains("Net --"),
            "missing net became zero:\n{rendered}"
        );
        assert!(
            rendered.contains("--"),
            "missing channel values were hidden:\n{rendered}"
        );
        assert_all_fg(&buffer, "0 W", DIM);
    }

    #[test]
    fn shared_wire_lights_for_any_active_branch() {
        let mut app = fixture();
        let device = &mut app.devices[0];
        device.power.total_in_w = None;
        device.power.solar_in_w = Some(0.0);
        device.power.ac_in_w = Some(0.0);
        device.power.dc_in_w = Some(50.0);
        device.power.total_out_w = None;
        device.power.ac_out_w = Some(0.0);
        device.power.usb_out_w = Some(0.0);
        device.power.car_out_w = Some(60.0);
        device.power.dc_out_w = Some(0.0);
        let buffer = render(&app, 96, 28);
        assert_eq!(buffer[(47, 7)].symbol(), "┼");
        assert_eq!(
            buffer[(47, 7)].fg,
            AMBER,
            "Car DC must light the shared input bus"
        );
        assert_eq!(buffer[(48, 7)].symbol(), "━");
        assert_eq!(buffer[(74, 7)].symbol(), "┼");
        assert_eq!(
            buffer[(74, 7)].fg,
            BLUE,
            "12 V must light the shared output bus"
        );
    }

    #[test]
    fn offline_shows_last_data_age_and_dim_values() {
        let mut app = fixture();
        let device = &mut app.devices[0];
        device.online = false;
        device.last_update = app.now - Duration::seconds(1);
        let buffer = render(&app, 96, 28);
        let rendered = text(&buffer);
        assert!(
            rendered.contains("offline, last data 1 s ago"),
            "missing offline age:\n{rendered}"
        );
        assert_all_fg(&buffer, "53.4 V", DIM);
    }

    #[test]
    fn empty_history_explains_next_action() {
        let app = fixture();
        let buffer = render(&app, 96, 28);
        assert!(
            text(&buffer).contains("No power flow yet. Plug in a source or a device."),
            "empty history did not explain the next action:\n{}",
            text(&buffer)
        );
    }

    #[test]
    fn balance_threshold_is_30_mv() {
        let mut app = fixture();
        app.devices[0].battery.cell_volts = vec![3.300, 3.330];
        let balanced = text(&render(&app, 96, 28));
        assert!(
            balanced.contains("✓ balanced"),
            "30 mV must be balanced:\n{balanced}"
        );

        app.devices[0].battery.cell_volts = vec![3.300, 3.331];
        let buffer = render(&app, 96, 28);
        let warning = text(&buffer);
        assert!(
            !warning.contains("✓ balanced"),
            "31 mV must not be balanced:\n{warning}"
        );
        assert!(
            warning.contains("31 mV"),
            "the cell delta was not shown:\n{warning}"
        );
        assert_all_fg(&buffer, "31 mV", AMBER);

        app.devices[0].battery.cell_volts = vec![0.0];
        let missing = text(&render(&app, 96, 28));
        assert!(
            missing.contains("cells --"),
            "invalid cells became a fake zero:\n{missing}"
        );
        assert!(
            !missing.contains("✓ balanced"),
            "missing cells must not be balanced:\n{missing}"
        );
    }

    #[test]
    fn charging_discharging_and_idle_status_are_distinct() {
        let mut charging_app = fixture();
        let device = &mut charging_app.devices[0];
        device.battery.soc = Some(50.0);
        device.battery.amp_a = Some(2.0);
        device.battery.volt_v = Some(50.0);
        device.battery.chg_remain_min = Some(122.0);
        device.power.total_in_w = Some(100.0);
        device.power.total_out_w = Some(0.0);
        let charging = text(&render(&charging_app, 96, 28));
        assert!(
            charging.contains("Charging. Full in 2 h 02 min"),
            "charging estimate missing:\n{charging}"
        );

        let mut discharging_app = fixture();
        let device = &mut discharging_app.devices[0];
        device.battery.soc = Some(50.0);
        device.battery.amp_a = Some(-2.0);
        device.battery.volt_v = Some(50.0);
        device.battery.dsg_remain_min = Some(45.0);
        device.power.total_in_w = Some(0.0);
        device.power.total_out_w = Some(100.0);
        let discharging = text(&render(&discharging_app, 96, 28));
        assert!(
            discharging.contains("Discharging. 45 min left"),
            "discharge estimate missing:\n{discharging}"
        );

        let mut idle_app = fixture();
        let device = &mut idle_app.devices[0];
        device.battery.soc = Some(50.0);
        device.battery.amp_a = Some(0.0);
        device.battery.volt_v = Some(50.0);
        device.power.total_in_w = Some(0.0);
        device.power.total_out_w = Some(0.0);
        let idle = text(&render(&idle_app, 96, 28));
        assert!(
            idle.contains("Idle. Nothing charging or drawing"),
            "idle status missing:\n{idle}"
        );
        let lower = idle.to_lowercase();
        assert!(
            !lower.contains("charging."),
            "idle was labeled charging:\n{idle}"
        );
        assert!(
            !lower.contains("discharging."),
            "idle was labeled discharging:\n{idle}"
        );
    }

    #[test]
    fn narrow_frame_hides_sidebar() {
        let app = fixture();
        let buffer = render(&app, 95, 28);
        assert!(
            !row(&buffer, 2).contains("Devices"),
            "sidebar remained at 95 columns:\n{}",
            text(&buffer)
        );
        assert!(
            row(&buffer, 27).contains("Devices"),
            "footer tabs must remain:\n{}",
            text(&buffer)
        );
    }

    #[test]
    fn short_frame_drops_health_then_history() {
        let app = fixture();
        let health_hidden = text(&render(&app, 96, 27));
        assert!(
            !health_hidden.contains("Battery health"),
            "health must drop below 28 rows:\n{health_hidden}"
        );
        assert!(
            health_hidden.contains("Last hour"),
            "history must remain at 27 rows:\n{health_hidden}"
        );

        let history_hidden = text(&render(&app, 96, 20));
        assert!(
            !history_hidden.contains("Battery health"),
            "health must stay hidden:\n{history_hidden}"
        );
        assert!(
            !history_hidden.contains("Last hour"),
            "history must drop after health:\n{history_hidden}"
        );
    }

    #[test]
    fn larger_frame_grows_history_width_and_height() {
        let app = fixture();
        let samples = vec![
            sample(&app, 60, 100.0, 50.0),
            sample(&app, 30, 200.0, 100.0),
            sample(&app, 0, 300.0, 150.0),
        ];
        let small = render_with_samples(&app, 96, 28, samples.clone());
        let large = render_with_samples(&app, 110, 32, samples);
        let spark = |buffer: &Buffer| {
            buffer
                .content()
                .iter()
                .filter(|cell| "▁▂▃▄▅▆▇█".contains(cell.symbol()))
                .count()
        };
        assert!(
            spark(&large) > spark(&small),
            "history did not grow wider:\nsmall:\n{}\nlarge:\n{}",
            text(&small),
            text(&large)
        );
        assert!(
            panel_bottom(&large, "Last hour") > panel_bottom(&small, "Last hour"),
            "history did not grow taller:\nsmall:\n{}\nlarge:\n{}",
            text(&small),
            text(&large)
        );
    }

    #[test]
    fn compact_frames_and_ascii_fallback_stay_renderable() {
        let app = fixture();
        let tiny = render(&app, 10, 5);
        assert_eq!((tiny.area.width, tiny.area.height), (10, 5));
        assert!(
            row(&tiny, 0).contains("WattDeck"),
            "tiny header was lost:\n{}",
            text(&tiny)
        );

        let compact = render(&app, 69, 20);
        assert_eq!((compact.area.width, compact.area.height), (69, 20));
        assert!(
            text(&compact).contains("Solar"),
            "compact flow disappeared:\n{}",
            text(&compact)
        );

        let mut ascii = fixture();
        ascii.theme.unicode = false;
        let buffer = render(&ascii, 96, 28);
        let rendered = text(&buffer);
        assert!(
            rendered.contains('+'),
            "ASCII box fallback missing:\n{rendered}"
        );
        assert!(
            rendered.contains('#'),
            "ASCII digit/bar fallback missing:\n{rendered}"
        );
        for glyph in ['╭', '━', '█'] {
            assert!(
                !rendered.contains(glyph),
                "Unicode glyph {glyph} leaked into ASCII mode:\n{rendered}"
            );
        }
    }
}
