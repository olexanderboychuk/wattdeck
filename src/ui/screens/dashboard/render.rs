use ratatui::Frame;
use ratatui::buffer::{Buffer, Cell};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::Widget;

use crate::app::{App, Screen};
use crate::config::settings::{ColorMode, TempUnit};
use crate::input::Action;
use crate::services::ConnState;
use crate::telemetry::history::Sample;
use crate::telemetry::models::{Channel, DeviceState};
use crate::telemetry::runtime::{Estimate, State, estimate};
use crate::ui::snapshot::Snapshot;
use crate::ui::theme::{Theme, basic_color, rgb_to_256};
use crate::utils::formatting::{amps, percent, temp, volts, watts};

/// Render the mockup's character grid directly into Ratatui's frame buffer.
pub fn draw(app: &App, snap: &Snapshot<'_>, frame: &mut Frame, area: Rect) {
    frame.render_widget(DashboardWidget { app, snap }, area);
}

struct DashboardWidget<'a, 'b, 'c> {
    app: &'a App,
    snap: &'b Snapshot<'c>,
}

impl Widget for DashboardWidget<'_, '_, '_> {
    fn render(self, area: Rect, buffer: &mut Buffer) {
        let palette = Palette::new(&self.app.theme);
        let mut grid = Grid::new(
            buffer,
            area,
            palette.background,
            palette.text,
            self.app.theme.unicode,
        );
        grid.clear();
        render_dashboard(&mut grid, self.app, self.snap, &palette);
    }
}

#[derive(Clone, Copy)]
struct Palette {
    background: Color,
    text: Color,
    dim: Color,
    border: Color,
    input: Color,
    output: Color,
    charge: Color,
    warning: Color,
}

impl Palette {
    fn new(theme: &Theme) -> Self {
        fn rgb(theme: &Theme, r: u8, g: u8, b: u8) -> Color {
            match theme.mode {
                ColorMode::TrueColor | ColorMode::Auto => Color::Rgb(r, g, b),
                ColorMode::Ansi256 => Color::Indexed(rgb_to_256(r, g, b)),
                ColorMode::Basic => basic_color(r, g, b),
            }
        }
        Self {
            background: rgb(theme, 27, 33, 39),
            text: rgb(theme, 216, 222, 228),
            dim: rgb(theme, 125, 138, 150),
            border: rgb(theme, 70, 82, 93),
            input: rgb(theme, 242, 184, 75),
            output: rgb(theme, 108, 182, 255),
            charge: rgb(theme, 140, 207, 126),
            warning: rgb(theme, 242, 184, 75),
        }
    }
}

struct Grid<'a> {
    buffer: &'a mut Buffer,
    area: Rect,
    unicode: bool,
    background: Color,
    foreground: Color,
}

impl<'a> Grid<'a> {
    fn new(
        buffer: &'a mut Buffer,
        area: Rect,
        background: Color,
        foreground: Color,
        unicode: bool,
    ) -> Self {
        Self {
            buffer,
            area,
            unicode,
            background,
            foreground,
        }
    }

    fn clear(&mut self) {
        let (fg, bg) = (self.foreground, self.background);
        for y in 0..self.area.height {
            for x in 0..self.area.width {
                if let Some(cell) = self.cell_mut(x, y) {
                    cell.set_char(' ');
                    cell.set_fg(fg);
                    cell.set_bg(bg);
                    cell.modifier = Modifier::empty();
                }
            }
        }
    }

    fn cell_mut(&mut self, x: u16, y: u16) -> Option<&mut Cell> {
        if x >= self.area.width || y >= self.area.height {
            return None;
        }
        self.buffer
            .cell_mut((self.area.x.saturating_add(x), self.area.y.saturating_add(y)))
    }

    fn style(&self, fg: Color) -> Style {
        Style::default().fg(fg).bg(self.background)
    }

    fn style_bg(&self, fg: Color, bg: Color) -> Style {
        Style::default().fg(fg).bg(bg)
    }

    fn put(&mut self, x: u16, y: u16, ch: char, style: Style) {
        if let Some(cell) = self.cell_mut(x, y) {
            cell.set_char(ch);
            cell.set_style(style);
        }
    }

    fn text(&mut self, x: u16, y: u16, text: &str, style: Style) {
        self.text_limited(x, y, u16::MAX, text, style);
    }

    fn text_limited(&mut self, x: u16, y: u16, max_width: u16, text: &str, style: Style) {
        for (i, ch) in text.chars().take(max_width as usize).enumerate() {
            let Ok(dx) = u16::try_from(i) else { break };
            self.put(x.saturating_add(dx), y, ch, style);
        }
    }

    fn right(&mut self, right_x: u16, y: u16, text: &str, style: Style) {
        let len = text.chars().count() as i32;
        let start = right_x as i32 - len + 1;
        let width = self.area.width as i32;
        for (i, ch) in text.chars().enumerate() {
            let col = start + i as i32;
            if col >= 0 && col <= right_x as i32 && col < width {
                self.put(col as u16, y, ch, style);
            }
        }
    }

    fn boxed(&mut self, x: u16, y: u16, width: u16, height: u16, title: &str, border: Color) {
        if width < 2 || height < 2 {
            return;
        }
        let (tl, tr, bl, br, horizontal, vertical) = if self.unicode {
            ('╭', '╮', '╰', '╯', '─', '│')
        } else {
            ('+', '+', '+', '+', '-', '|')
        };
        let border_style = self.style(border);
        for i in 0..width {
            self.put(
                x.saturating_add(i),
                y,
                if i == 0 {
                    tl
                } else if i == width - 1 {
                    tr
                } else {
                    horizontal
                },
                border_style,
            );
            self.put(
                x.saturating_add(i),
                y.saturating_add(height - 1),
                if i == 0 {
                    bl
                } else if i == width - 1 {
                    br
                } else {
                    horizontal
                },
                border_style,
            );
        }
        for j in 1..height - 1 {
            self.put(x, y.saturating_add(j), vertical, border_style);
            self.put(
                x.saturating_add(width - 1),
                y.saturating_add(j),
                vertical,
                border_style,
            );
        }
        if !title.is_empty() {
            let title_style = self.style(self.foreground).add_modifier(Modifier::BOLD);
            self.put(x.saturating_add(2), y, ' ', title_style);
            self.text_limited(
                x.saturating_add(3),
                y,
                width.saturating_sub(4),
                title,
                title_style,
            );
        }
    }

    fn bar(&mut self, x: u16, y: u16, width: u16, fraction: f64, active: Color, inactive: Color) {
        let filled = (width as f64 * fraction.clamp(0.0, 1.0)).round() as u16;
        for i in 0..width {
            let filled_cell = i < filled;
            let ch = match (self.unicode, filled_cell) {
                (true, true) => '━',
                (true, false) => '─',
                (false, true) => '#',
                (false, false) => '.',
            };
            let style = self.style(if filled_cell { active } else { inactive });
            self.put(x.saturating_add(i), y, ch, style);
        }
    }
}

#[derive(Clone, Copy)]
struct DashboardLayout {
    sidebar: bool,
    sidebar_height: u16,
    main_x: u16,
    main_width: u16,
    history_y: u16,
    history_height: u16,
    health_y: u16,
    show_history: bool,
    show_health: bool,
}

fn layout(width: u16, height: u16) -> DashboardLayout {
    let sidebar = width >= 96;
    let main_x = if sidebar { 26 } else { 0 };
    let extra_height = height.saturating_sub(28);
    let show_health = height >= 28;
    // Drop health first, then history when a six-row box cannot fit above the footer.
    let show_history = height >= 22;
    DashboardLayout {
        sidebar,
        sidebar_height: if sidebar {
            24.min(height.saturating_sub(3))
        } else {
            0
        },
        main_x,
        main_width: width.saturating_sub(main_x),
        history_y: 15,
        history_height: if show_history { 6 + extra_height } else { 0 },
        health_y: 22 + extra_height,
        show_history,
        show_health,
    }
}

fn render_dashboard(grid: &mut Grid<'_>, app: &App, snap: &Snapshot<'_>, palette: &Palette) {
    if grid.area.width == 0 || grid.area.height == 0 {
        return;
    }
    let layout = layout(grid.area.width, grid.area.height);
    draw_header(grid, app, snap, palette);
    if layout.sidebar && layout.sidebar_height >= 3 {
        draw_sidebar(grid, app, 0, 2, 25, layout.sidebar_height, palette);
    }
    if layout.main_width > 0 {
        draw_flow(grid, app, snap, layout, palette);
        if grid.area.height >= 15 {
            draw_status(grid, snap, layout.main_x, layout.main_width, palette);
        }
        if layout.show_history {
            draw_history(
                grid,
                snap,
                layout.main_x,
                layout.history_y,
                layout.main_width,
                layout.history_height,
                palette,
            );
        }
        if layout.show_health {
            draw_health(
                grid,
                app,
                snap,
                layout.main_x,
                layout.health_y,
                layout.main_width,
                4,
                palette,
            );
        }
    }
    if grid.area.height > 1 {
        draw_footer(grid, app, palette);
    }
}

fn draw_header(grid: &mut Grid<'_>, app: &App, snap: &Snapshot<'_>, palette: &Palette) {
    let mut x = 1;
    grid.text(
        x,
        0,
        "WattDeck",
        grid.style(palette.text).add_modifier(Modifier::BOLD),
    );
    x += 8;
    grid.text(x, 0, "   ", grid.style(palette.text));
    x += 3;
    if let Some(device) = snap.device {
        let stale = device.is_stale(snap.at, app.stale_window_secs());
        grid.text(
            x,
            0,
            &device.product_name,
            grid.style(if device.online {
                palette.text
            } else {
                palette.dim
            }),
        );
        x = x.saturating_add(device.product_name.chars().count() as u16 + 2);
        let age = age_text(device.seconds_since_update(snap.at));
        let (status, color) = if !device.online {
            (format!("○ offline, last data {age} ago"), palette.warning)
        } else if stale {
            (format!("○ stale, last data {age} ago"), palette.warning)
        } else {
            ("● online".to_string(), palette.charge)
        };
        grid.text(x, 0, &status, grid.style(color));
    } else {
        grid.text(x, 0, "no device selected", grid.style(palette.dim));
    }
    let alerts = app.alert_count();
    let right = format!(
        "{} alert{} [{}]   {} UTC",
        alerts,
        if alerts == 1 { "" } else { "s" },
        app.keys.key_for(Action::Alerts),
        app.now.format("%H:%M:%S")
    );
    if right.chars().count() < grid.area.width as usize {
        let style = grid.style(palette.warning);
        grid.right(grid.area.width - 1, 0, &right, style);
    }
}

fn draw_sidebar(
    grid: &mut Grid<'_>,
    app: &App,
    x: u16,
    y: u16,
    width: u16,
    height: u16,
    palette: &Palette,
) {
    grid.boxed(x, y, width, height, "Devices", palette.border);
    let transport_y = y.saturating_add(height.saturating_sub(5));
    let bottom = y.saturating_add(height - 1);
    for (slot, index) in app.visible_devices().into_iter().enumerate() {
        let row = y.saturating_add(2).saturating_add((slot as u16) * 5);
        if row.saturating_add(2) >= transport_y || row.saturating_add(2) >= bottom {
            break;
        }
        let device = &app.devices[index];
        let selected = index == app.selected;
        let state = device.state(app.now, app.stale_window_secs());
        let unsupported = state == DeviceState::Unsupported;
        let offline = !device.online || unsupported;
        if selected {
            let inverted = grid.style_bg(palette.background, palette.text);
            for col in 2..21 {
                grid.put(col, row, ' ', inverted);
            }
            grid.text_limited(3, row, 18, &device.product_name, inverted);
        } else {
            grid.text_limited(
                3,
                row,
                20,
                &device.product_name,
                grid.style(if offline { palette.dim } else { palette.text }),
            );
        }
        let low = device
            .battery
            .soc
            .is_some_and(|soc| soc <= app.config.alerts.battery_low_percent as f64);
        let soc_color = if offline {
            palette.dim
        } else if low {
            palette.warning
        } else {
            palette.charge
        };
        let soc_style = grid.style(soc_color);
        grid.text(3, row + 1, &percent(device.battery.soc), soc_style);
        let status = if unsupported {
            "not supported"
        } else if device.online {
            "online"
        } else {
            "offline"
        };
        let status_color = if unsupported {
            palette.dim
        } else if device.online {
            palette.charge
        } else {
            palette.warning
        };
        let status_style = grid.style(status_color);
        grid.right(23, row + 1, status, status_style);
        if !unsupported {
            let fraction = device.battery.soc.unwrap_or(0.0) / 100.0;
            let bar_color = if offline { palette.dim } else { soc_color };
            grid.bar(3, row + 2, 20, fraction, bar_color, palette.border);
        }
    }
    if height >= 8 {
        for (row, label, state) in [
            (transport_y, "Cloud", app.connection.rest()),
            (transport_y + 1, "Live data", app.connection.mqtt()),
        ] {
            grid.text(2, row, label, grid.style(palette.dim));
            let (status, color) = match state {
                ConnState::Connected => ("● ok", palette.charge),
                ConnState::Offline => ("○ offline", palette.warning),
                _ => ("● problems", palette.warning),
            };
            let style = grid.style(color);
            grid.right(23, row, status, style);
        }
        let reconnects = app
            .connection
            .rest_info()
            .reconnects
            .max(app.connection.mqtt_info().reconnects);
        grid.text(2, transport_y + 2, "Reconnects", grid.style(palette.dim));
        let style = grid.style(palette.text);
        grid.right(23, transport_y + 2, &reconnects.to_string(), style);
    }
}

fn channel(snap: &Snapshot<'_>, label: &str) -> Option<Channel> {
    snap.channels
        .iter()
        .find(|channel| channel.label == label)
        .copied()
}

fn channel_value(channel: Option<Channel>) -> (Option<f64>, bool) {
    channel
        .map(|channel| (channel.value, channel.supported))
        .unwrap_or((None, true))
}

fn channel_text(channel: Option<Channel>) -> String {
    let (value, supported) = channel_value(channel);
    if supported {
        watts(value)
    } else {
        "n/a".to_string()
    }
}

fn channel_active(channel: Option<Channel>) -> bool {
    channel
        .and_then(|channel| channel.value)
        .is_some_and(|value| value > 0.0)
}

fn channel_color(channel: Option<Channel>, input: bool, offline: bool, palette: &Palette) -> Color {
    if offline || !channel_active(channel) {
        palette.dim
    } else if input {
        palette.input
    } else {
        palette.output
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_channel_box(
    grid: &mut Grid<'_>,
    x: u16,
    y: u16,
    width: u16,
    title: &str,
    channel: Option<Channel>,
    input: bool,
    offline: bool,
    palette: &Palette,
) {
    grid.boxed(x, y, width, 3, title, palette.border);
    let active = channel_active(channel);
    let label_style = grid.style(if offline || !active {
        palette.dim
    } else {
        palette.text
    });
    grid.text(x + 2, y + 1, title, label_style);
    let text = channel_text(channel);
    let value_style = grid.style(channel_color(channel, input, offline, palette));
    grid.right(x + width - 2, y + 1, &text, value_style);
}

fn draw_flow(
    grid: &mut Grid<'_>,
    app: &App,
    snap: &Snapshot<'_>,
    layout: DashboardLayout,
    palette: &Palette,
) {
    let offline = snap.device.is_some_and(|device| !device.online);
    let solar = channel(snap, "solar in");
    let ac = channel(snap, "ac in");
    let car = channel(snap, "dc in");
    let sockets = channel(snap, "ac out");
    let usb = channel(snap, "usb out");
    let output_12v = channel(snap, "12 V out");
    if layout.main_width < 70 {
        draw_compact_flow(
            grid,
            layout.main_x,
            layout.main_width,
            solar,
            ac,
            car,
            sockets,
            usb,
            output_12v,
            snap.device.and_then(|device| device.battery.soc),
            offline,
            palette,
        );
        return;
    }

    let input_x = layout.main_x;
    let output_x = layout.main_x + layout.main_width - 17;
    let battery_x = layout.main_x + (layout.main_width - 20) / 2;
    let input_bus = input_x + 21;
    let output_bus = output_x - 5;
    let input_active = snap
        .channels
        .iter()
        .filter(|channel| channel.input)
        .any(|channel| channel.value.is_some_and(|value| value > 0.0))
        || snap.totals.in_w.is_some_and(|value| value > 0.0);
    let output_active = snap
        .channels
        .iter()
        .filter(|channel| !channel.input)
        .any(|channel| channel.value.is_some_and(|value| value > 0.0))
        || snap.totals.out_w.is_some_and(|value| value > 0.0);

    draw_channel_box(grid, input_x, 3, 17, "Solar", solar, true, offline, palette);
    draw_channel_box(
        grid,
        input_x,
        6,
        17,
        "Wall (AC)",
        ac,
        true,
        offline,
        palette,
    );
    draw_channel_box(
        grid, input_x, 9, 17, "Car (DC)", car, true, offline, palette,
    );
    draw_channel_box(
        grid, output_x, 3, 17, "Sockets", sockets, false, offline, palette,
    );
    draw_channel_box(grid, output_x, 6, 17, "USB", usb, false, offline, palette);
    draw_channel_box(
        grid, output_x, 9, 17, "12 V", output_12v, false, offline, palette,
    );
    draw_battery(grid, app, snap, battery_x, 3, 20, 9, palette);

    draw_bus(grid, input_bus, input_active, palette.input, palette.border);
    draw_bus(
        grid,
        output_bus,
        output_active,
        palette.output,
        palette.border,
    );
    for (row, branch, input) in [
        (4, solar, true),
        (7, ac, true),
        (10, car, true),
        (4, sockets, false),
        (7, usb, false),
        (10, output_12v, false),
    ] {
        let active = channel_active(branch);
        let color = if input { palette.input } else { palette.output };
        if input {
            draw_wire(grid, input_x + 17, row, 4, active, color, palette.border);
        } else {
            draw_wire(grid, output_bus + 1, row, 4, active, color, palette.border);
        }
    }
    draw_junction(
        grid,
        input_bus,
        4,
        '╮',
        channel_active(solar),
        palette.input,
        palette.border,
    );
    draw_junction(
        grid,
        input_bus,
        7,
        '┼',
        input_active,
        palette.input,
        palette.border,
    );
    draw_junction(
        grid,
        input_bus,
        10,
        '╯',
        channel_active(car),
        palette.input,
        palette.border,
    );
    draw_junction(
        grid,
        output_bus,
        4,
        '╭',
        channel_active(sockets),
        palette.output,
        palette.border,
    );
    draw_junction(
        grid,
        output_bus,
        7,
        '┼',
        output_active,
        palette.output,
        palette.border,
    );
    draw_junction(
        grid,
        output_bus,
        10,
        '╰',
        channel_active(output_12v),
        palette.output,
        palette.border,
    );
    draw_arrow(
        grid,
        input_bus + 1,
        7,
        battery_x.saturating_sub(input_bus + 1),
        input_active,
        palette.input,
        palette.border,
    );
    draw_arrow(
        grid,
        battery_x + 21,
        7,
        output_bus.saturating_sub(battery_x + 21),
        output_active,
        palette.output,
        palette.border,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_compact_flow(
    grid: &mut Grid<'_>,
    x: u16,
    width: u16,
    solar: Option<Channel>,
    ac: Option<Channel>,
    car: Option<Channel>,
    sockets: Option<Channel>,
    usb: Option<Channel>,
    output_12v: Option<Channel>,
    soc: Option<f64>,
    offline: bool,
    palette: &Palette,
) {
    let entries = [
        ("Solar", solar, true),
        ("Wall (AC)", ac, true),
        ("Car (DC)", car, true),
        ("Sockets", sockets, false),
        ("USB", usb, false),
        ("12 V", output_12v, false),
    ];
    for (i, (label, channel, input)) in entries.into_iter().enumerate() {
        let y = 3 + i as u16;
        grid.text(
            x + 1,
            y,
            label,
            grid.style(if offline { palette.dim } else { palette.text }),
        );
        let style = grid.style(channel_color(channel, input, offline, palette));
        grid.right(
            x + width.saturating_sub(1),
            y,
            &channel_text(channel),
            style,
        );
    }
    let battery_color = if offline || soc.is_none() {
        palette.dim
    } else {
        palette.charge
    };
    grid.text(
        x + 1,
        9,
        "Battery",
        grid.style(if offline { palette.dim } else { palette.text }),
    );
    let style = grid.style(battery_color);
    grid.right(x + width.saturating_sub(1), 9, &percent(soc), style);
}

fn draw_bus(grid: &mut Grid<'_>, x: u16, active: bool, color: Color, inactive: Color) {
    let ch = if grid.unicode { '│' } else { '|' };
    let style = grid.style(if active { color } else { inactive });
    for y in 4..=10 {
        grid.put(x, y, ch, style);
    }
}

fn draw_wire(
    grid: &mut Grid<'_>,
    x: u16,
    y: u16,
    length: u16,
    active: bool,
    color: Color,
    inactive: Color,
) {
    for i in 0..length {
        let ch = match (grid.unicode, active) {
            (true, true) => '━',
            (true, false) => '┄',
            (false, true) => '=',
            (false, false) => '-',
        };
        let style = grid.style(if active { color } else { inactive });
        grid.put(x.saturating_add(i), y, ch, style);
    }
}

fn draw_junction(
    grid: &mut Grid<'_>,
    x: u16,
    y: u16,
    unicode: char,
    active: bool,
    color: Color,
    inactive: Color,
) {
    let ch = if grid.unicode { unicode } else { '+' };
    let style = grid.style(if active { color } else { inactive });
    grid.put(x, y, ch, style);
}

fn draw_arrow(
    grid: &mut Grid<'_>,
    x: u16,
    y: u16,
    length: u16,
    active: bool,
    color: Color,
    inactive: Color,
) {
    if length == 0 {
        return;
    }
    if active {
        for i in 0..length {
            let ch = if i + 1 == length && grid.unicode {
                '▶'
            } else if grid.unicode {
                '━'
            } else {
                '='
            };
            let style = grid.style(color);
            grid.put(x.saturating_add(i), y, ch, style);
        }
    } else {
        draw_wire(grid, x, y, length, false, color, inactive);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_battery(
    grid: &mut Grid<'_>,
    app: &App,
    snap: &Snapshot<'_>,
    x: u16,
    y: u16,
    width: u16,
    height: u16,
    palette: &Palette,
) {
    grid.boxed(x, y, width, height, "Battery", palette.border);
    let Some(device) = snap.device else {
        let style = grid.style(palette.dim);
        grid.text(x + 2, y + 2, "--", style);
        return;
    };
    let offline = !device.online;
    let soc = device.battery.soc;
    let color = match soc {
        Some(_) if offline => palette.dim,
        Some(soc) if soc <= app.config.alerts.battery_critical_percent as f64 => palette.warning,
        Some(soc) if soc <= app.config.alerts.battery_low_percent as f64 => palette.warning,
        Some(_) => palette.charge,
        None => palette.dim,
    };
    if let Some(soc) = soc {
        draw_big(
            grid,
            x + 4,
            y + 1,
            &format!("{soc:.0}%"),
            color,
            width.saturating_sub(4),
        );
        grid.bar(
            x + 3,
            y + 6,
            width.saturating_sub(6),
            soc / 100.0,
            color,
            palette.border,
        );
    } else {
        let style = grid.style(palette.dim);
        grid.text(x + 4, y + 2, "--", style);
        grid.bar(
            x + 3,
            y + 6,
            width.saturating_sub(6),
            0.0,
            color,
            palette.border,
        );
    }
    let energy = format!(
        "{} / {} kWh",
        kwh(device.battery.remaining_wh),
        kwh(device.battery.capacity_wh)
    );
    let style = grid.style(palette.dim);
    grid.right(x + width - 3, y + 7, &energy, style);
}

fn kwh(value: Option<f64>) -> String {
    value
        .map(|value| format!("{:.2}", value / 1000.0))
        .unwrap_or_else(|| "--".to_string())
}

fn draw_big(grid: &mut Grid<'_>, x: u16, y: u16, text: &str, color: Color, max_width: u16) {
    for (i, ch) in text.chars().enumerate() {
        let Some(pattern) = digit_pattern(ch) else {
            continue;
        };
        for (row, line) in pattern.iter().enumerate() {
            for (col, pixel) in line.chars().enumerate() {
                let dx = i as u16 * 4 + col as u16;
                if dx >= max_width {
                    continue;
                }
                let pixel = if grid.unicode {
                    pixel
                } else if pixel == '█' {
                    '#'
                } else {
                    ' '
                };
                let style = grid.style(color);
                grid.put(
                    x.saturating_add(dx),
                    y.saturating_add(row as u16),
                    pixel,
                    style,
                );
            }
        }
    }
}

fn digit_pattern(ch: char) -> Option<[&'static str; 5]> {
    match ch {
        '0' => Some(["███", "█ █", "█ █", "█ █", "███"]),
        '1' => Some([" █ ", "██ ", " █ ", " █ ", "███"]),
        '2' => Some(["███", "  █", "███", "█  ", "███"]),
        '3' => Some(["███", "  █", "███", "  █", "███"]),
        '4' => Some(["█ █", "█ █", "███", "  █", "  █"]),
        '5' => Some(["███", "█  ", "███", "  █", "███"]),
        '6' => Some(["███", "█  ", "███", "█ █", "███"]),
        '7' => Some(["███", "  █", "  █", "  █", "  █"]),
        '8' => Some(["███", "█ █", "███", "█ █", "███"]),
        '9' => Some(["███", "█ █", "███", "  █", "███"]),
        '%' => Some(["█ █", "  █", " █ ", "█  ", "█ █"]),
        _ => None,
    }
}

fn draw_status(grid: &mut Grid<'_>, snap: &Snapshot<'_>, x: u16, width: u16, palette: &Palette) {
    let y = 13;
    let (left, left_color) = if let Some(device) = snap.device {
        let estimate = estimate(
            &device.battery,
            &snap.totals,
            &snap.samples,
            device.settings.max_charge_soc.unwrap_or(100.0),
            snap.at,
        );
        let color = match estimate.state {
            State::Charging | State::Full => palette.charge,
            State::Discharging => palette.output,
            State::Idle | State::Unknown => palette.dim,
        };
        (status_text(&estimate), color)
    } else {
        ("State unknown".to_string(), palette.dim)
    };
    let in_text = watts(snap.totals.in_w);
    let out_text = watts(snap.totals.out_w);
    let net_text = net_text(snap.totals.in_w, snap.totals.out_w);
    let net_dim = net_text == "--" || net_text == "0 W";
    let right_len =
        3 + in_text.chars().count() + 6 + out_text.chars().count() + 6 + net_text.chars().count();
    let left_max = width.saturating_sub(right_len as u16 + 1);
    let left_style = grid.style(left_color).add_modifier(Modifier::BOLD);
    grid.text_limited(x, y, left_max, &left, left_style);
    if right_len < width as usize {
        let mut cursor = x + width - right_len as u16;
        let label_style = grid.style(palette.text).add_modifier(Modifier::BOLD);
        for (label, value, color) in [
            ("In ", in_text, snap.totals.in_w),
            ("  Out ", out_text, snap.totals.out_w),
            ("  Net ", net_text, None),
        ] {
            grid.text(cursor, y, label, label_style);
            cursor += label.chars().count() as u16;
            let color = if label == "  Net " {
                if net_dim { palette.dim } else { palette.text }
            } else if color.is_some_and(|value| value > 0.0) {
                if label == "In " {
                    palette.input
                } else {
                    palette.output
                }
            } else {
                palette.dim
            };
            let value_style = grid.style(color);
            grid.text(cursor, y, &value, value_style);
            cursor += value.chars().count() as u16;
        }
    }
}

fn age_text(seconds: f64) -> String {
    let total = seconds.max(0.0).round() as u64;
    if total < 60 {
        format!("{total} s")
    } else if total < 3600 {
        format!("{} m {:02} s", total / 60, total % 60)
    } else {
        format!("{} h {:02} m", total / 3600, (total % 3600) / 60)
    }
}

fn status_text(estimate: &Estimate) -> String {
    let minutes = estimate
        .minutes
        .filter(|minutes| *minutes > 0.0 && !crate::telemetry::runtime::is_sentinel(*minutes));
    let calculated = !matches!(
        estimate.provenance,
        crate::telemetry::models::Provenance::DeviceEstimate
    );
    let suffix = if calculated { " (calc)" } else { "" };
    match estimate.state {
        State::Charging => match minutes {
            Some(minutes) => format!("Charging. Full in {}{}", mock_duration(minutes), suffix),
            None => "Charging. Time to full not reported".to_string(),
        },
        State::Discharging => match minutes {
            Some(minutes) => format!("Discharging. {} left{}", mock_duration(minutes), suffix),
            None => "Discharging. Time left not reported".to_string(),
        },
        State::Idle => "Idle. Nothing charging or drawing".to_string(),
        State::Full => "Fully charged".to_string(),
        State::Unknown => "State unknown".to_string(),
    }
}

fn mock_duration(minutes: f64) -> String {
    let total = minutes.round().max(0.0) as u64;
    if total == 0 {
        "under a minute".to_string()
    } else if total >= 60 {
        format!("{} h {:02} min", total / 60, total % 60)
    } else {
        format!("{total} min")
    }
}

fn net_text(input: Option<f64>, output: Option<f64>) -> String {
    match (input, output) {
        (Some(input), Some(output)) => {
            let net = input - output;
            if net.abs() < 0.5 {
                "0 W".to_string()
            } else if net > 0.0 {
                format!("+{} W", net.round())
            } else {
                format!("{} W", net.round())
            }
        }
        _ => "--".to_string(),
    }
}

fn draw_history(
    grid: &mut Grid<'_>,
    snap: &Snapshot<'_>,
    x: u16,
    y: u16,
    width: u16,
    height: u16,
    palette: &Palette,
) {
    grid.boxed(x, y, width, height, "Last hour", palette.border);
    if height < 3 {
        return;
    }
    if snap.samples.is_empty() {
        let style = grid.style(palette.dim);
        grid.text_limited(
            x + 2,
            y + 2,
            width.saturating_sub(4),
            "No power flow yet. Plug in a source or a device.",
            style,
        );
        return;
    }
    let graph_width = width.saturating_sub(10);
    if graph_width == 0 {
        return;
    }
    let rows_per_series = ((height.saturating_sub(4)) / 2).max(1);
    let max_in = snap
        .samples
        .iter()
        .map(|sample| sample.in_w)
        .fold(0.0, f64::max)
        .max(1.0);
    let max_out = snap
        .samples
        .iter()
        .map(|sample| sample.out_w)
        .fold(0.0, f64::max)
        .max(1.0);
    let any_in = snap.samples.iter().any(|sample| sample.in_w > 0.0);
    let any_out = snap.samples.iter().any(|sample| sample.out_w > 0.0);
    let in_style = grid.style(if any_in {
        palette.input
    } else {
        palette.border
    });
    grid.text(x + 2, y + 2, "in", in_style);
    for row in 0..rows_per_series {
        draw_history_series(
            grid,
            x + 7,
            y + 2 + row,
            graph_width,
            rows_per_series,
            row,
            &snap.samples,
            true,
            max_in,
            palette,
        );
    }
    let out_row = y + 2 + rows_per_series;
    let out_style = grid.style(if any_out {
        palette.output
    } else {
        palette.border
    });
    grid.text(x + 2, out_row, "out", out_style);
    for row in 0..rows_per_series {
        draw_history_series(
            grid,
            x + 7,
            out_row + row,
            graph_width,
            rows_per_series,
            row,
            &snap.samples,
            false,
            max_out,
            palette,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_history_series(
    grid: &mut Grid<'_>,
    x: u16,
    y: u16,
    width: u16,
    rows: u16,
    row: u16,
    samples: &[Sample],
    input: bool,
    max: f64,
    palette: &Palette,
) {
    let any = samples.iter().any(|sample| {
        if input {
            sample.in_w > 0.0
        } else {
            sample.out_w > 0.0
        }
    });
    let color = if any {
        if input { palette.input } else { palette.output }
    } else {
        palette.border
    };
    for col in 0..width {
        let index = (col as usize * samples.len() / width as usize).min(samples.len() - 1);
        let value = if input {
            samples[index].in_w
        } else {
            samples[index].out_w
        };
        let normalized = (value / max).clamp(0.0, 1.0);
        if rows == 1 {
            const SPARKS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
            let ch = if grid.unicode {
                SPARKS[((normalized * 7.0).round() as usize).min(7)]
            } else if normalized > 0.0 {
                '#'
            } else {
                '.'
            };
            let style = grid.style(color);
            grid.put(x.saturating_add(col), y, ch, style);
        } else {
            let threshold = (rows - row) as f64 / rows as f64;
            if normalized >= threshold {
                let ch = if grid.unicode { '█' } else { '#' };
                let style = grid.style(color);
                grid.put(x.saturating_add(col), y.saturating_add(row), ch, style);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_health(
    grid: &mut Grid<'_>,
    app: &App,
    snap: &Snapshot<'_>,
    x: u16,
    y: u16,
    width: u16,
    height: u16,
    palette: &Palette,
) {
    grid.boxed(x, y, width, height, "Battery health", palette.border);
    let Some(device) = snap.device else {
        let style = grid.style(palette.dim);
        grid.text(x + 2, y + 1, "--", style);
        return;
    };
    if height < 3 {
        return;
    }
    let battery = &device.battery;
    let offline = !device.online;
    let value_color = if offline { palette.dim } else { palette.text };
    let cell_part = match battery.cell_range() {
        Some((low, high)) => format!("cells {low:.3}–{high:.3} V"),
        None => "cells --".to_string(),
    };
    let prefix = format!(
        "{}   {}   {} ",
        volts(battery.volt_v),
        amps(battery.amp_a),
        cell_part
    );
    let value_style = grid.style(value_color);
    grid.text(x + 2, y + 1, &prefix, value_style);
    if let Some(delta) = battery.cell_delta_mv() {
        let (text, color) = if delta <= 30.0 + 1e-6 {
            (
                "✓ balanced".to_string(),
                if offline { palette.dim } else { palette.charge },
            )
        } else {
            (
                format!("⚠ {} mV unbalanced", delta.round() as i64),
                if offline {
                    palette.dim
                } else {
                    palette.warning
                },
            )
        };
        let balance_x = x + 2 + prefix.chars().count() as u16;
        let balance_style = grid.style(color);
        grid.text(balance_x, y + 1, &text, balance_style);
    }
    let fahrenheit = app.config.ui.temperature_unit == TempUnit::Fahrenheit;
    let cell_temps = match (battery.min_cell_temp_c, battery.max_cell_temp_c) {
        (Some(low), Some(high)) if fahrenheit => {
            format!("{:.0}–{:.0} °F", low * 1.8 + 32.0, high * 1.8 + 32.0)
        }
        (Some(low), Some(high)) => format!("{low:.0}–{high:.0} °C"),
        _ => "--".to_string(),
    };
    let cycles = battery
        .cycles
        .map(|cycles| format!("{cycles:.0}"))
        .unwrap_or_else(|| "--".to_string());
    let row = format!(
        "health {}   {} cycles   cells {}   MOS {}",
        percent(battery.soh),
        cycles,
        cell_temps,
        temp(battery.max_mos_temp_c, fahrenheit)
    );
    let row_style = grid.style(palette.dim);
    grid.text(x + 2, y + 2, &row, row_style);
}

fn draw_footer(grid: &mut Grid<'_>, app: &App, palette: &Palette) {
    let y = grid.area.height - 1;
    let mut x = 1;
    for (index, screen) in Screen::strip().into_iter().enumerate() {
        let selected = app.screen == screen;
        let prefix = if index == 0 {
            " "
        } else if index == 1 {
            "  "
        } else {
            " "
        };
        let text = format!(
            "{prefix}{} {} ",
            app.keys.key_for(screen_action(screen)),
            screen.label()
        );
        let style = if selected {
            grid.style_bg(palette.background, palette.text)
        } else {
            grid.style(palette.dim)
        };
        grid.text(x, y, &text, style);
        x = x.saturating_add(text.chars().count() as u16);
    }
    let arrows = if grid.unicode { "↑↓" } else { "up/down" };
    let hints = format!(
        "{} device  {} help  {} quit",
        arrows,
        app.keys.key_for(Action::Help),
        app.keys.key_for(Action::Quit)
    );
    if hints.chars().count() < grid.area.width as usize {
        let style = grid.style(palette.dim);
        grid.right(grid.area.width - 1, y, &hints, style);
    }
}

fn screen_action(screen: Screen) -> Action {
    match screen {
        Screen::Dashboard => Action::Dashboard,
        Screen::Devices => Action::Devices,
        Screen::DeviceDetails => Action::Devices,
        Screen::Analytics => Action::Analytics,
        Screen::Alerts => Action::Alerts,
        Screen::Settings => Action::Settings,
        Screen::Help => Action::Help,
    }
}
