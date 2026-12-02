//! Shared visual tokens and reusable primitives for Settings, History and Indicator.
use eframe::egui::{
    self, Color32, CornerRadius, FontId, Frame, Margin, Rect, Response, RichText, Sense, Stroke,
    StrokeKind, TextStyle, Vec2,
};

/// Adaptive colour palette derived from the current dark/light mode.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub canvas: Color32,
    pub card: Color32,
    pub card_border: Color32,
    pub inset: Color32,
    pub inset_border: Color32,
    pub divider: Color32,
    pub control_bg: Color32,
    pub control_hover: Color32,
    pub control_border: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub on_accent: Color32,
    pub dark_mode: bool,
}

impl Palette {
    pub fn from_ui(ui: &egui::Ui) -> Self {
        Self::for_mode(ui.visuals().dark_mode)
    }

    pub fn for_mode(dark_mode: bool) -> Self {
        if dark_mode {
            Self {
                canvas: Color32::from_rgb(20, 20, 22),
                card: Color32::from_rgb(28, 28, 31),
                card_border: Color32::from_rgb(46, 46, 52),
                inset: Color32::from_rgb(23, 23, 26),
                inset_border: Color32::from_rgb(40, 40, 46),
                divider: Color32::from_rgb(40, 40, 46),
                control_bg: Color32::from_rgb(38, 38, 43),
                control_hover: Color32::from_rgb(48, 48, 54),
                control_border: Color32::from_rgb(60, 60, 68),
                text_primary: Color32::from_rgb(242, 242, 247),
                text_secondary: Color32::from_rgb(142, 142, 147),
                accent: Color32::from_rgb(10, 132, 255),
                accent_hover: Color32::from_rgb(42, 150, 255),
                on_accent: Color32::WHITE,
                dark_mode: true,
            }
        } else {
            Self {
                canvas: Color32::from_rgb(245, 245, 247),
                card: Color32::WHITE,
                card_border: Color32::from_rgb(226, 226, 232),
                inset: Color32::from_rgb(248, 248, 250),
                inset_border: Color32::from_rgb(232, 232, 238),
                divider: Color32::from_rgb(235, 235, 240),
                control_bg: Color32::from_rgb(249, 249, 251),
                control_hover: Color32::from_rgb(238, 238, 244),
                control_border: Color32::from_rgb(212, 212, 220),
                text_primary: Color32::from_rgb(29, 29, 31),
                text_secondary: Color32::from_rgb(110, 110, 115),
                accent: Color32::from_rgb(0, 122, 255),
                accent_hover: Color32::from_rgb(24, 138, 255),
                on_accent: Color32::WHITE,
                dark_mode: false,
            }
        }
    }

    /// Subtle tinted background for pills and badges.
    pub fn soft_tint(&self, colour: Color32) -> Color32 {
        let alpha = if self.dark_mode { 38 } else { 26 };
        Color32::from_rgba_unmultiplied(colour.r(), colour.g(), colour.b(), alpha)
    }

    /// Subtle tinted border for pills and badges.
    pub fn soft_border(&self, colour: Color32) -> Color32 {
        let alpha = if self.dark_mode { 90 } else { 70 };
        Color32::from_rgba_unmultiplied(colour.r(), colour.g(), colour.b(), alpha)
    }

    /// Legible foreground colour for text on a soft-tinted badge.
    pub fn badge_text(&self, colour: Color32) -> Color32 {
        if self.dark_mode {
            // Gently lighten saturated accents for crisp legibility on dark surfaces.
            Color32::from_rgb(
                colour.r().saturating_add(45),
                colour.g().saturating_add(45),
                colour.b().saturating_add(45),
            )
        } else {
            // Deepen enough for crisp contrast on light tinted surfaces.
            Color32::from_rgb(
                ((colour.r() as u16 * 64) / 100) as u8,
                ((colour.g() as u16 * 64) / 100) as u8,
                ((colour.b() as u16 * 64) / 100) as u8,
            )
        }
    }
}

/// Applies the app's typography, spacing and widget visuals to both Dark and Light themes.
pub fn apply(ctx: &egui::Context) {
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        let dark_mode = theme == egui::Theme::Dark;
        let mut style = (*ctx.style_of(theme)).clone();
        configure_style(&mut style, dark_mode);
        ctx.set_style_of(theme, style);
    }
}

fn configure_style(style: &mut egui::Style, dark_mode: bool) {
    let palette = Palette::for_mode(dark_mode);

    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(12.0, 5.0);
    style.spacing.interact_size = Vec2::new(36.0, 26.0);
    style.spacing.combo_height = 240.0;

    style
        .text_styles
        .insert(TextStyle::Heading, FontId::proportional(15.0));
    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(13.5));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::proportional(13.0));
    style
        .text_styles
        .insert(TextStyle::Small, FontId::proportional(11.5));
    style
        .text_styles
        .insert(TextStyle::Monospace, FontId::monospace(12.0));

    let v = &mut style.visuals;
    v.panel_fill = palette.canvas;
    v.window_fill = palette.card;
    v.extreme_bg_color = palette.control_bg;
    v.faint_bg_color = palette.inset;
    v.selection.bg_fill = palette.accent;
    v.selection.stroke = Stroke::new(1.0, palette.on_accent);

    let radius = CornerRadius::same(7);
    v.widgets.noninteractive.bg_fill = palette.card;
    v.widgets.noninteractive.weak_bg_fill = palette.inset;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, palette.card_border);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, palette.text_primary);
    v.widgets.noninteractive.corner_radius = radius;

    v.widgets.inactive.bg_fill = palette.control_bg;
    v.widgets.inactive.weak_bg_fill = palette.control_bg;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, palette.control_border);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, palette.text_primary);
    v.widgets.inactive.corner_radius = radius;

    v.widgets.hovered.bg_fill = palette.control_hover;
    v.widgets.hovered.weak_bg_fill = palette.control_hover;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, palette.accent);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, palette.text_primary);
    v.widgets.hovered.corner_radius = radius;

    v.widgets.active.bg_fill = palette.control_hover;
    v.widgets.active.weak_bg_fill = palette.control_hover;
    v.widgets.active.bg_stroke = Stroke::new(1.5, palette.accent);
    v.widgets.active.fg_stroke = Stroke::new(1.0, palette.text_primary);
    v.widgets.active.corner_radius = radius;

    v.widgets.open.bg_fill = palette.control_hover;
    v.widgets.open.weak_bg_fill = palette.control_hover;
    v.widgets.open.bg_stroke = Stroke::new(1.0, palette.accent);
    v.widgets.open.fg_stroke = Stroke::new(1.0, palette.text_primary);
    v.widgets.open.corner_radius = radius;
}

/// A rounded grouped card container with a subtle 1px border.
pub fn card_frame(palette: &Palette) -> Frame {
    Frame::NONE
        .fill(palette.card)
        .stroke(Stroke::new(1.0, palette.card_border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(16, 12))
}

/// A subtle inset container for secondary metadata or reference notes inside a card.
pub fn inset_frame(palette: &Palette) -> Frame {
    Frame::NONE
        .fill(palette.inset)
        .stroke(Stroke::new(1.0, palette.inset_border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(12, 8))
}

/// A subtle 1px horizontal hairline divider between rows inside a card.
pub fn row_divider(ui: &mut egui::Ui, palette: &Palette) {
    ui.add_space(6.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(1.0, palette.divider),
    );
    ui.add_space(6.0);
}

/// A soft-tinted status or action pill with a leading colour dot.
pub fn status_pill(ui: &mut egui::Ui, palette: &Palette, colour: Color32, text: &str) {
    Frame::NONE
        .fill(palette.soft_tint(colour))
        .stroke(Stroke::new(1.0, palette.soft_border(colour)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.spacing_mut().interact_size.y = 0.0;
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(6.0), Sense::hover());
                ui.painter().circle_filled(dot_rect.center(), 3.0, colour);
                ui.label(
                    RichText::new(text)
                        .small()
                        .strong()
                        .color(palette.badge_text(colour)),
                );
            });
        });
}

/// Primary filled accent button (e.g. Save).
pub fn primary_button(palette: &Palette, label: &str) -> egui::Button<'static> {
    egui::Button::new(
        RichText::new(label.to_string())
            .strong()
            .color(palette.on_accent),
    )
    .fill(palette.accent)
    .stroke(Stroke::NONE)
    .corner_radius(CornerRadius::same(7))
}

/// A macOS-style pill toggle switch.
pub fn toggle_switch(ui: &mut egui::Ui, palette: &Palette, on: &mut bool) -> Response {
    let desired_size = Vec2::new(36.0, 20.0);
    let (rect, mut response) = ui.allocate_exact_size(desired_size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::Role::Switch, ui.is_enabled(), *on, ""));
    if ui.is_rect_visible(rect) {
        let how_on = ui.ctx().animate_bool_responsive(response.id, *on);
        let radius = rect.height() / 2.0;
        let bg = palette.control_border.lerp_to_gamma(palette.accent, how_on);
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(radius as u8), bg);
        if response.hovered() || response.has_focus() {
            painter.rect_stroke(
                rect,
                CornerRadius::same(radius as u8),
                Stroke::new(1.0, palette.accent_hover),
                StrokeKind::Outside,
            );
        }
        let knob_radius = radius - 2.5;
        let knob_x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), how_on);
        let knob_center = egui::pos2(knob_x, rect.center().y);
        painter.circle_filled(knob_center, knob_radius, Color32::WHITE);
    }
    response
}

/// A subtle borderless/outline secondary button for compact actions (e.g. Copy, Remove).
pub fn subtle_button(ui: &mut egui::Ui, palette: &Palette, label: &str) -> Response {
    let button = egui::Button::new(RichText::new(label).small().color(palette.text_primary))
        .fill(palette.control_bg)
        .stroke(Stroke::new(1.0, palette.control_border))
        .corner_radius(CornerRadius::same(6));
    ui.add(button)
}

/// Paints a rounded pill outline with optional fill (used for filter chips).
pub fn filter_chip(ui: &mut egui::Ui, palette: &Palette, label: &str, selected: bool) -> Response {
    let (fill, border, text_colour) = if selected {
        (
            palette.soft_tint(palette.accent),
            palette.soft_border(palette.accent),
            palette.badge_text(palette.accent),
        )
    } else {
        (palette.card, palette.card_border, palette.text_secondary)
    };
    let button = egui::Button::new(RichText::new(label).small().strong().color(text_colour))
        .fill(fill)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(CornerRadius::same(12));
    ui.add(button)
}

/// Helper to draw a vertical accent bar on the left edge of `rect`.
pub fn left_accent_bar(painter: &egui::Painter, rect: Rect, colour: Color32) {
    let bar = Rect::from_min_max(
        egui::pos2(rect.left(), rect.top() + 2.0),
        egui::pos2(rect.left() + 2.5, rect.bottom() - 2.0),
    );
    painter.rect_filled(bar, CornerRadius::same(2), colour);
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::epaint::Shape;

    fn text_colours(shape: &Shape, out: &mut Vec<(String, Color32)>) {
        match shape {
            Shape::Text(t) => {
                let colour = t
                    .galley
                    .job
                    .sections
                    .first()
                    .map(|s| s.format.color)
                    .filter(|c| *c != Color32::PLACEHOLDER)
                    .unwrap_or(t.fallback_color);
                out.push((t.galley.text().to_string(), colour));
            }
            Shape::Vec(shapes) => shapes.iter().for_each(|s| text_colours(s, out)),
            _ => {}
        }
    }

    #[test]
    fn selected_item_uses_on_accent_text_in_light_mode() {
        let ctx = egui::Context::default();
        apply(&ctx);
        ctx.set_theme(egui::Theme::Light);

        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let mut value = 1;
            ui.selectable_value(&mut value, 1, "OpenAI");
        });
        output.textures_delta.clear();

        let mut drawn = Vec::new();
        for clipped in &output.shapes {
            text_colours(&clipped.shape, &mut drawn);
        }
        let palette = Palette::for_mode(false);
        assert!(
            drawn
                .iter()
                .any(|(text, colour)| text == "OpenAI" && *colour == palette.on_accent),
            "expected white text on blue selection in light mode: {drawn:?}"
        );
    }

    #[test]
    fn toggle_switch_renders_without_panicking_in_both_modes() {
        let ctx = egui::Context::default();
        apply(&ctx);
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            ctx.set_theme(theme);
            let mut on = true;
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                let palette = Palette::from_ui(ui);
                toggle_switch(ui, &palette, &mut on);
            });
            output.textures_delta.clear();
            assert!(!output.shapes.is_empty());
        }
    }
}
