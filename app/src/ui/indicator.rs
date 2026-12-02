//! The floating indicator: a borderless, transparent, always-on-top pill near the
//! bottom of the screen that never takes focus or mouse clicks.
use crate::indicator::{indicator_position, IndicatorKind, IndicatorView, INDICATOR_SIZE};
use crate::ui::action_colour;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Frame, Pos2, Rect, Sense, Spinner, Stroke,
    StrokeKind, Vec2, ViewportBuilder, ViewportId,
};
use std::time::Duration;
use voice_core::Action;

const FALLBACK_MONITOR: Vec2 = Vec2::new(1440.0, 900.0);
const WAVEFORM_BARS: usize = 17;

pub fn show(ctx: &egui::Context, view: &IndicatorView) {
    let monitor = ctx
        .input(|i| i.viewport().monitor_size)
        .unwrap_or(FALLBACK_MONITOR);
    let builder = ViewportBuilder::default()
        .with_title("Voice Assistant")
        .with_inner_size(INDICATOR_SIZE)
        .with_position(indicator_position(monitor, INDICATOR_SIZE))
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top()
        .with_mouse_passthrough(true)
        .with_active(false)
        .with_taskbar(false)
        .with_resizable(false)
        .with_has_shadow(false);
    ctx.show_viewport_immediate(ViewportId::from_hash_of("indicator"), builder, |ui, _| {
        egui::CentralPanel::default()
            .frame(Frame::NONE)
            .show(ui, |ui| draw(ui, view));
    });
}

fn accent(kind: IndicatorKind) -> Color32 {
    match kind {
        IndicatorKind::Listening => Color32::from_rgb(235, 64, 52),
        IndicatorKind::Working => Color32::from_rgb(245, 166, 35),
        IndicatorKind::Done => Color32::from_rgb(52, 199, 89),
        IndicatorKind::Cancelled => Color32::from_rgb(160, 160, 166),
        IndicatorKind::Problem => Color32::from_rgb(255, 99, 88),
    }
}

fn draw(ui: &mut egui::Ui, view: &IndicatorView) {
    let (rect, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
    let painter = ui.painter_at(rect);
    let pill = rect.shrink(2.0);
    let radius = CornerRadius::same((pill.height() / 2.0) as u8);

    // Subtle dark outer rim for contrast on light desktop wallpapers.
    painter.rect_stroke(
        pill.expand(0.5),
        radius,
        Stroke::new(1.0, Color32::from_black_alpha(120)),
        StrokeKind::Outside,
    );
    // Deep translucent dark glass surface.
    painter.rect_filled(
        pill,
        radius,
        Color32::from_rgba_unmultiplied(22, 22, 26, 242),
    );
    // Crisp 1px inner highlight hairline.
    painter.rect_stroke(
        pill,
        radius,
        Stroke::new(1.0, Color32::from_white_alpha(32)),
        StrokeKind::Inside,
    );

    if let (IndicatorKind::Listening, Some(action)) = (view.kind, view.action) {
        let time = ui.ctx().input(|i| i.time);
        draw_listening(&painter, pill, view, action, time);
        ui.ctx().request_repaint_after(Duration::from_millis(33));
    } else {
        draw_message(ui, &painter, pill, view);
    }
}

fn draw_listening(
    painter: &egui::Painter,
    pill: Rect,
    view: &IndicatorView,
    action: Action,
    time: f64,
) {
    let centre_y = pill.center().y;
    let colour = action_colour(action);

    // Soft-tinted action pill with glowing live dot on the left.
    let chip_font = FontId::proportional(12.5);
    let label = painter.layout_no_wrap(
        action.label().to_string(),
        chip_font,
        Color32::from_rgb(245, 245, 248),
    );
    let dot_space = 14.0;
    let chip_w = label.size().x + dot_space + 18.0;
    let chip = Rect::from_min_size(
        egui::pos2(pill.left() + 10.0, centre_y - 13.0),
        Vec2::new(chip_w, 26.0),
    );
    painter.rect_filled(
        chip,
        CornerRadius::same(13),
        Color32::from_rgba_unmultiplied(colour.r(), colour.g(), colour.b(), 44),
    );
    painter.rect_stroke(
        chip,
        CornerRadius::same(13),
        Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied(colour.r(), colour.g(), colour.b(), 110),
        ),
        StrokeKind::Inside,
    );

    // Live recording dot with gentle pulse halo.
    let dot_center = egui::pos2(chip.left() + 12.0, centre_y);
    let pulse = 0.5 + 0.5 * (time * 4.5).sin() as f32;
    painter.circle_filled(
        dot_center,
        5.5 + pulse * 1.5,
        Color32::from_rgba_unmultiplied(colour.r(), colour.g(), colour.b(), 55),
    );
    painter.circle_filled(dot_center, 3.5, colour);

    painter.galley(
        egui::pos2(chip.left() + 21.0, centre_y - label.size().y / 2.0),
        label,
        Color32::WHITE,
    );

    // Elapsed time on the right in crisp tabular monospace.
    let elapsed = view.elapsed.clone().unwrap_or_default();
    let time_right = pill.right() - 18.0;
    let time_rect = painter.text(
        egui::pos2(time_right, centre_y),
        Align2::RIGHT_CENTER,
        elapsed,
        FontId::monospace(13.5),
        Color32::from_rgb(228, 228, 234),
    );

    // Symmetrical multi-bar capsule waveform fills the space between.
    let wave_left = chip.right() + 16.0;
    let wave_right = time_rect.left() - 16.0;
    if wave_right > wave_left + 20.0 {
        draw_waveform(
            painter, wave_left, wave_right, centre_y, view.level, colour, time,
        );
    }
}

/// Draws a symmetrical vertical capsule-bar waveform responding smoothly to `level`.
fn draw_waveform(
    painter: &egui::Painter,
    left: f32,
    right: f32,
    centre_y: f32,
    level: f32,
    colour: Color32,
    time: f64,
) {
    let available = right - left;
    let bar_w = 3.0;
    let step = available / WAVEFORM_BARS as f32;
    let max_half_h = 12.0;
    let min_half_h = 2.0;
    let mid = (WAVEFORM_BARS - 1) as f32 / 2.0;

    for i in 0..WAVEFORM_BARS {
        let dist = ((i as f32 - mid) / mid).abs();
        // Bell-curve envelope: taller in the middle, tapered toward the ends.
        let envelope = (1.0 - dist * dist * 0.72).max(0.2);
        // Subtle organic ripple so bars feel alive while listening.
        let phase = time * 8.0 + (i as f64) * 0.65;
        let ripple = 0.68 + 0.32 * phase.sin().abs() as f32;
        let active_level = if level.is_finite() {
            level.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let energy = (active_level * 1.15).min(1.0) * envelope * ripple;
        let idle_floor =
            0.08 * envelope * (0.7 + 0.3 * (time * 2.5 + i as f64 * 0.5).sin().abs() as f32);
        let half_h = min_half_h + (max_half_h - min_half_h) * energy.max(idle_floor);

        let x = left + step * (i as f32 + 0.5);
        let bar = Rect::from_center_size(egui::pos2(x, centre_y), Vec2::new(bar_w, half_h * 2.0));
        let alpha = (110.0 + 145.0 * (1.0 - dist * 0.45) * (0.35 + 0.65 * active_level)) as u8;
        let bar_colour = Color32::from_rgba_unmultiplied(colour.r(), colour.g(), colour.b(), alpha);
        painter.rect_filled(bar, CornerRadius::same(2), bar_colour);
    }
}

fn draw_message(ui: &mut egui::Ui, painter: &egui::Painter, pill: Rect, view: &IndicatorView) {
    let colour = accent(view.kind);
    let badge_center = egui::pos2(pill.left() + 24.0, pill.center().y);

    // Soft-tinted circular icon badge.
    painter.circle_filled(
        badge_center,
        12.0,
        Color32::from_rgba_unmultiplied(colour.r(), colour.g(), colour.b(), 40),
    );

    match view.kind {
        IndicatorKind::Working => {
            let spinner_rect = Rect::from_center_size(badge_center, Vec2::splat(14.0));
            ui.put(spinner_rect, Spinner::new().color(colour));
        }
        IndicatorKind::Done => {
            // Crisp vector checkmark.
            let p1 = Pos2::new(badge_center.x - 4.5, badge_center.y + 0.5);
            let p2 = Pos2::new(badge_center.x - 1.2, badge_center.y + 3.8);
            let p3 = Pos2::new(badge_center.x + 5.0, badge_center.y - 3.2);
            painter.line_segment([p1, p2], Stroke::new(2.0, colour));
            painter.line_segment([p2, p3], Stroke::new(2.0, colour));
        }
        IndicatorKind::Cancelled => {
            // Crisp vector cross.
            let d = 3.8;
            painter.line_segment(
                [
                    Pos2::new(badge_center.x - d, badge_center.y - d),
                    Pos2::new(badge_center.x + d, badge_center.y + d),
                ],
                Stroke::new(1.8, colour),
            );
            painter.line_segment(
                [
                    Pos2::new(badge_center.x + d, badge_center.y - d),
                    Pos2::new(badge_center.x - d, badge_center.y + d),
                ],
                Stroke::new(1.8, colour),
            );
        }
        IndicatorKind::Problem => {
            // Crisp vector exclamation mark.
            painter.line_segment(
                [
                    Pos2::new(badge_center.x, badge_center.y - 4.5),
                    Pos2::new(badge_center.x, badge_center.y + 1.0),
                ],
                Stroke::new(2.0, colour),
            );
            painter.circle_filled(Pos2::new(badge_center.x, badge_center.y + 4.2), 1.2, colour);
        }
        IndicatorKind::Listening => {
            painter.circle_filled(badge_center, 4.5, colour);
        }
    }

    let text_left = pill.left() + 46.0;
    let text_right = pill.right() - 18.0;
    painter.text(
        egui::pos2(text_left, pill.center().y),
        Align2::LEFT_CENTER,
        fit(&view.text, ((text_right - text_left) / 7.2) as usize),
        FontId::proportional(13.5),
        Color32::from_rgb(242, 242, 247),
    );
}

/// Shortens `text` with an ellipsis so it fits roughly `max_chars` characters.
fn fit(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars || max_chars < 2 {
        text.to_string()
    } else {
        let mut short: String = text.chars().take(max_chars - 1).collect();
        short.push('…');
        short
    }
}
