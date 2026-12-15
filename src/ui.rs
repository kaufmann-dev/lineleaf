//! Flat custom widgets and vector icons in the look of the family's desktop apps.

use egui::{
    Align, Align2, Color32, FontId, Frame, Key, Layout, Margin, Modifiers, Painter, Pos2, Rect,
    Response, RichText, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};

use crate::theme;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    BrandMark,
    SidebarLeft,
    InspectorRight,
    FolderOpen,
    Folder,
    FileText,
    Table,
    Plus,
    More,
    Search,
    Close,
    Funnel,
    Wrap,
    Undo,
    Redo,
    ArrowUp,
    ArrowDown,
    BookOpen,
    Pencil,
    Columns,
    Calendar,
    ChevronUp,
    ChevronDown,
    Check,
    AlertCircle,
    WarningTriangle,
}

#[derive(Clone, Copy)]
pub enum SegmentMark {
    Icon(Icon),
    Dot(Color32),
}

/// Paints a crisp vector icon inside `rect`.
pub fn paint_icon(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let s = rect.width().min(rect.height());
    let o = rect.center() - vec2(s * 0.5, s * 0.5);
    let p = |x: f32, y: f32| pos2(o.x + x * s, o.y + y * s);
    let stroke = Stroke::new((s * 0.095).clamp(1.25, 2.0), color);
    let thin = Stroke::new((s * 0.075).clamp(1.0, 1.6), color);
    let arc = |center: Pos2, radius: f32, start: f32, sweep: f32| -> Vec<Pos2> {
        (0..=16)
            .map(|i| {
                let angle = start + sweep * (i as f32 / 16.0);
                center + vec2(angle.cos(), angle.sin()) * radius
            })
            .collect()
    };

    match icon {
        Icon::BrandMark => paint_brand_mark(painter, rect),
        Icon::SidebarLeft | Icon::InspectorRight => {
            let frame = Rect::from_min_max(p(0.12, 0.18), p(0.88, 0.82));
            painter.rect_stroke(frame, 2.0, stroke, StrokeKind::Inside);
            let split = if icon == Icon::SidebarLeft {
                0.38
            } else {
                0.62
            };
            let split_x = o.x + split * s;
            painter.line_segment(
                [pos2(split_x, frame.top()), pos2(split_x, frame.bottom())],
                stroke,
            );
            let fill = if icon == Icon::SidebarLeft {
                Rect::from_min_max(
                    pos2(frame.left() + 2.0, frame.top() + 2.0),
                    pos2(split_x - 1.0, frame.bottom() - 2.0),
                )
            } else {
                Rect::from_min_max(
                    pos2(split_x + 1.0, frame.top() + 2.0),
                    pos2(frame.right() - 2.0, frame.bottom() - 2.0),
                )
            };
            painter.rect_filled(fill, 0.5, color.gamma_multiply(0.35));
        }
        Icon::FolderOpen => {
            painter.add(Shape::closed_line(
                vec![
                    p(0.12, 0.24),
                    p(0.40, 0.24),
                    p(0.50, 0.34),
                    p(0.88, 0.34),
                    p(0.88, 0.80),
                    p(0.12, 0.80),
                ],
                stroke,
            ));
        }
        Icon::Folder => {
            painter.add(Shape::closed_line(
                vec![
                    p(0.12, 0.24),
                    p(0.40, 0.24),
                    p(0.50, 0.34),
                    p(0.88, 0.34),
                    p(0.88, 0.80),
                    p(0.12, 0.80),
                ],
                stroke,
            ));
            painter.rect_filled(
                Rect::from_min_max(p(0.16, 0.38), p(0.84, 0.76)),
                1.0,
                color.gamma_multiply(0.3),
            );
        }
        Icon::FileText => {
            painter.add(Shape::closed_line(
                vec![
                    p(0.22, 0.12),
                    p(0.60, 0.12),
                    p(0.80, 0.32),
                    p(0.80, 0.88),
                    p(0.22, 0.88),
                ],
                stroke,
            ));
            painter.add(Shape::line(
                vec![p(0.58, 0.13), p(0.58, 0.34), p(0.79, 0.34)],
                thin,
            ));
            painter.line_segment([p(0.34, 0.52), p(0.68, 0.52)], thin);
            painter.line_segment([p(0.34, 0.68), p(0.60, 0.68)], thin);
        }
        Icon::Table => {
            let frame = Rect::from_min_max(p(0.14, 0.18), p(0.86, 0.82));
            painter.rect_stroke(frame, 2.0, stroke, StrokeKind::Inside);
            painter.line_segment([p(0.14, 0.40), p(0.86, 0.40)], thin);
            painter.line_segment([p(0.14, 0.61), p(0.86, 0.61)], thin);
            painter.line_segment([p(0.42, 0.18), p(0.42, 0.82)], thin);
        }
        Icon::Plus => {
            painter.line_segment([p(0.5, 0.18), p(0.5, 0.82)], stroke);
            painter.line_segment([p(0.18, 0.5), p(0.82, 0.5)], stroke);
        }
        Icon::More => {
            for y in [0.24, 0.5, 0.76] {
                painter.circle_filled(p(0.5, y), (s * 0.075).max(1.2), color);
            }
        }
        Icon::Search => {
            painter.circle_stroke(p(0.44, 0.44), s * 0.25, stroke);
            painter.line_segment([p(0.63, 0.63), p(0.84, 0.84)], stroke);
        }
        Icon::Close => {
            painter.line_segment([p(0.24, 0.24), p(0.76, 0.76)], stroke);
            painter.line_segment([p(0.76, 0.24), p(0.24, 0.76)], stroke);
        }
        Icon::Funnel => {
            painter.add(Shape::closed_line(
                vec![
                    p(0.14, 0.20),
                    p(0.86, 0.20),
                    p(0.58, 0.52),
                    p(0.58, 0.82),
                    p(0.42, 0.72),
                    p(0.42, 0.52),
                ],
                stroke,
            ));
        }
        Icon::Wrap => {
            painter.line_segment([p(0.14, 0.24), p(0.86, 0.24)], stroke);
            painter.line_segment([p(0.14, 0.76), p(0.40, 0.76)], stroke);
            let mut hook = vec![p(0.14, 0.50), p(0.70, 0.50)];
            hook.extend(arc(
                p(0.70, 0.63),
                s * 0.13,
                -std::f32::consts::FRAC_PI_2,
                std::f32::consts::PI,
            ));
            hook.push(p(0.56, 0.76));
            painter.add(Shape::line(hook, stroke));
            painter.line_segment([p(0.56, 0.76), p(0.64, 0.68)], stroke);
            painter.line_segment([p(0.56, 0.76), p(0.64, 0.84)], stroke);
        }
        Icon::Undo | Icon::Redo => {
            let flip = |point: Pos2| {
                if icon == Icon::Redo {
                    pos2(2.0 * rect.center().x - point.x, point.y)
                } else {
                    point
                }
            };
            let mut path = vec![p(0.20, 0.42)];
            path.push(p(0.58, 0.42));
            path.extend(arc(
                p(0.58, 0.60),
                s * 0.18,
                -std::f32::consts::FRAC_PI_2,
                std::f32::consts::PI,
            ));
            path.push(p(0.36, 0.78));
            painter.add(Shape::line(path.into_iter().map(flip).collect(), stroke));
            painter.add(Shape::line(
                vec![
                    flip(p(0.36, 0.26)),
                    flip(p(0.20, 0.42)),
                    flip(p(0.36, 0.58)),
                ],
                stroke,
            ));
        }
        Icon::ArrowUp | Icon::ArrowDown => {
            let (tip, tail) = if icon == Icon::ArrowUp {
                (0.20, 0.82)
            } else {
                (0.80, 0.18)
            };
            let wing = if icon == Icon::ArrowUp { 0.44 } else { 0.56 };
            painter.line_segment([p(0.5, tail), p(0.5, tip)], stroke);
            painter.add(Shape::line(
                vec![p(0.26, wing), p(0.5, tip), p(0.74, wing)],
                stroke,
            ));
        }
        Icon::BookOpen => {
            painter.add(Shape::closed_line(
                vec![
                    p(0.5, 0.30),
                    p(0.30, 0.22),
                    p(0.10, 0.24),
                    p(0.10, 0.76),
                    p(0.30, 0.74),
                    p(0.5, 0.82),
                    p(0.70, 0.74),
                    p(0.90, 0.76),
                    p(0.90, 0.24),
                    p(0.70, 0.22),
                ],
                stroke,
            ));
            painter.line_segment([p(0.5, 0.30), p(0.5, 0.82)], stroke);
        }
        Icon::Pencil => {
            painter.add(Shape::closed_line(
                vec![
                    p(0.64, 0.16),
                    p(0.84, 0.36),
                    p(0.36, 0.84),
                    p(0.16, 0.84),
                    p(0.16, 0.64),
                ],
                stroke,
            ));
            painter.line_segment([p(0.54, 0.26), p(0.74, 0.46)], thin);
        }
        Icon::Columns => {
            let frame = Rect::from_min_max(p(0.12, 0.18), p(0.88, 0.82));
            painter.rect_stroke(frame, 2.0, stroke, StrokeKind::Inside);
            painter.line_segment([p(0.5, 0.18), p(0.5, 0.82)], stroke);
        }
        Icon::Calendar => {
            let frame = Rect::from_min_max(p(0.14, 0.22), p(0.86, 0.86));
            painter.rect_stroke(frame, 2.0, stroke, StrokeKind::Inside);
            painter.line_segment([p(0.14, 0.42), p(0.86, 0.42)], thin);
            painter.line_segment([p(0.34, 0.12), p(0.34, 0.30)], stroke);
            painter.line_segment([p(0.66, 0.12), p(0.66, 0.30)], stroke);
        }
        Icon::ChevronUp => {
            painter.add(Shape::line(
                vec![p(0.22, 0.62), p(0.5, 0.34), p(0.78, 0.62)],
                stroke,
            ));
        }
        Icon::ChevronDown => {
            painter.add(Shape::line(
                vec![p(0.22, 0.38), p(0.5, 0.66), p(0.78, 0.38)],
                stroke,
            ));
        }
        Icon::Check => {
            painter.add(Shape::line(
                vec![p(0.18, 0.52), p(0.42, 0.74), p(0.84, 0.26)],
                stroke,
            ));
        }
        Icon::AlertCircle => {
            painter.circle_stroke(rect.center(), s * 0.39, stroke);
            painter.line_segment([p(0.50, 0.28), p(0.50, 0.56)], stroke);
            painter.circle_filled(p(0.50, 0.70), (s * 0.065).max(1.0), color);
        }
        Icon::WarningTriangle => {
            painter.add(Shape::closed_line(
                vec![p(0.50, 0.14), p(0.88, 0.82), p(0.12, 0.82)],
                stroke,
            ));
            painter.line_segment([p(0.50, 0.38), p(0.50, 0.60)], stroke);
            painter.circle_filled(p(0.50, 0.71), (s * 0.06).max(1.0), color);
        }
    }
}

/// The app icon (`assets/icon.svg`) without its tile: a cyan page with a folded corner and three
/// lines, and an amber leaf over its lower right. Coordinates are those of the SVG.
fn paint_brand_mark(painter: &Painter, rect: Rect) {
    let s = rect.width().min(rect.height());
    // The emblem spans about x 96..446 and y 74..434 of the 512 canvas.
    const CENTER: (f32, f32) = (271.0, 254.0);
    const SPAN: f32 = 364.0;
    let q = |x: f32, y: f32| rect.center() + vec2(x - CENTER.0, y - CENTER.1) * (s / SPAN);
    let r = |units: f32| units * s / SPAN;
    let arc = |cx: f32, cy: f32, radius: f32, from: f32, to: f32| -> Vec<Pos2> {
        (0..=8)
            .map(|i| {
                let angle = (from + (to - from) * i as f32 / 8.0).to_radians();
                q(cx + radius * angle.cos(), cy + radius * angle.sin())
            })
            .collect()
    };

    // The page with rounded corners, cut where the corner folds.
    let mut page = arc(124.0, 102.0, 28.0, 180.0, 270.0);
    page.extend([q(306.0, 74.0), q(388.0, 156.0)]);
    page.extend(arc(360.0, 406.0, 28.0, 0.0, 90.0));
    page.extend(arc(124.0, 406.0, 28.0, 90.0, 180.0));
    painter.add(Shape::convex_polygon(page, theme::CYAN, Stroke::NONE));
    let mut fold = vec![q(306.0, 74.0)];
    fold.extend(arc(326.0, 136.0, 20.0, 180.0, 90.0));
    fold.push(q(388.0, 156.0));
    painter.add(Shape::convex_polygon(fold, theme::BONE, Stroke::NONE));

    for (y, width) in [(188.0, 150.0), (248.0, 214.0), (308.0, 136.0)] {
        painter.rect_filled(
            Rect::from_min_max(q(132.0, y), q(132.0 + width, y + 32.0)),
            r(16.0),
            theme::CYAN_DARK,
        );
    }

    // The leaf: the overlap of two circles of radius 132 through its stem and its tip, cut out
    // of the page by a dark halo, with a dark midrib.
    let (stem, tip, radius) = ((268.0_f32, 410.0_f32), (434.0_f32, 244.0_f32), 132.0_f32);
    let half = (tip.0 - stem.0).hypot(tip.1 - stem.1) * 0.5;
    // The centres sit on the perpendicular through the middle, which runs at 45 degrees.
    let offset = (radius * radius - half * half).sqrt() / std::f32::consts::SQRT_2;
    let middle = ((stem.0 + tip.0) * 0.5, (stem.1 + tip.1) * 0.5);
    let side = |center: (f32, f32), from: (f32, f32), to: (f32, f32)| {
        let start = (from.1 - center.1).atan2(from.0 - center.0).to_degrees();
        let end = (to.1 - center.1).atan2(to.0 - center.0).to_degrees();
        arc(
            center.0,
            center.1,
            radius,
            start,
            start + (end - start).rem_euclid(360.0),
        )
    };
    let mut leaf = side((middle.0 + offset, middle.1 + offset), stem, tip);
    leaf.extend(side((middle.0 - offset, middle.1 - offset), tip, stem));
    painter.add(Shape::convex_polygon(
        leaf.clone(),
        theme::OUTLINE,
        Stroke::new(r(24.0), theme::OUTLINE),
    ));
    painter.add(Shape::convex_polygon(leaf, theme::AMBER, Stroke::NONE));
    let midrib = Stroke::new(r(16.0).max(1.0), theme::OUTLINE);
    let (start, end) = (q(260.0, 418.0), q(388.0, 290.0));
    painter.line_segment([start, end], midrib);
    for point in [start, end] {
        painter.circle_filled(point, midrib.width * 0.5, theme::OUTLINE);
    }
}

fn focus_ring(ui: &Ui, response: &Response, radius: f32) {
    if response.has_focus() {
        ui.painter().rect_stroke(
            response.rect,
            radius,
            Stroke::new(2.0, theme::FOCUS),
            StrokeKind::Inside,
        );
    }
}

/// Square flat icon button (28 × 28) with crisp hover, active and focus states.
pub fn icon_button(ui: &mut Ui, icon: Icon, label: &str, active: bool, tooltip: &str) -> Response {
    sized_icon_button(ui, icon, label, active, tooltip, 28.0)
}

/// A flat icon button of `size` points.
pub fn sized_icon_button(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    active: bool,
    tooltip: &str,
    size: f32,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, active, label));
    let (fill, border, fg) = if active {
        (theme::SELECTED, theme::BORDER_STRONG, theme::TEXT)
    } else if response.hovered() {
        (theme::HOVERED, theme::BORDER, theme::TEXT)
    } else {
        (Color32::TRANSPARENT, Color32::TRANSPARENT, theme::MUTED)
    };
    ui.painter().rect(
        rect,
        theme::RADIUS,
        fill,
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    focus_ring(ui, &response, theme::RADIUS);
    let glyph = (size * 0.54).round();
    paint_icon(
        ui.painter(),
        Rect::from_center_size(rect.center(), vec2(glyph, glyph)),
        icon,
        fg,
    );
    if tooltip.is_empty() {
        response
    } else {
        response.on_hover_text(tooltip)
    }
}

/// Text button with an optional leading vector icon and an optional trailing shortcut keycap.
pub fn action_button(
    ui: &mut Ui,
    icon: Option<Icon>,
    label: &str,
    active: bool,
    shortcut: Option<&str>,
) -> Response {
    let kind = if active {
        Kind::Primary
    } else {
        Kind::Secondary
    };
    let mut button = Button::new(label, kind);
    button.icon = icon;
    button.shortcut = shortcut;
    button.show(ui)
}

/// How a button looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Secondary,
    Primary,
    Danger,
}

fn kind_colors(kind: Kind, hovered: bool) -> (Color32, Color32, Color32) {
    match (kind, hovered) {
        (Kind::Secondary, false) => (theme::CONTROL, theme::BORDER_SUBTLE, theme::TEXT),
        (Kind::Secondary, true) => (theme::HOVERED, theme::BORDER, theme::TEXT),
        (Kind::Primary, false) => (theme::SELECTED, theme::BORDER_STRONG, theme::TEXT),
        (Kind::Primary, true) => (theme::SELECTED, theme::TEXT_SECONDARY, theme::TEXT),
        (Kind::Danger, false) => (theme::ERROR_BG, theme::ERROR_BORDER, theme::ERROR),
        (Kind::Danger, true) => (theme::ERROR_BORDER, theme::ERROR, theme::TEXT),
    }
}

/// A text button with an optional leading icon and trailing shortcut keycap.
#[derive(Clone, Copy, Debug)]
pub struct Button<'a> {
    pub icon: Option<Icon>,
    pub label: &'a str,
    pub kind: Kind,
    pub shortcut: Option<&'a str>,
}

impl<'a> Button<'a> {
    pub fn new(label: &'a str, kind: Kind) -> Self {
        Self {
            icon: None,
            label,
            kind,
            shortcut: None,
        }
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    fn width(&self, ui: &Ui) -> f32 {
        let label = ui
            .painter()
            .layout_no_wrap(self.label.into(), FontId::proportional(12.5), theme::TEXT)
            .size()
            .x;
        let icon = if self.icon.is_some() { 18.0 } else { 0.0 };
        let key = self.shortcut.map_or(0.0, |text| {
            ui.painter()
                .layout_no_wrap(text.into(), FontId::monospace(10.5), theme::MUTED)
                .size()
                .x
                + 18.0
        });
        (label + icon + key + 18.0).ceil()
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        let width = self.width(ui);
        let (rect, response) = ui.allocate_exact_size(vec2(width, 28.0), Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::Role::Button,
                true,
                self.kind == Kind::Primary,
                self.label,
            )
        });
        let (fill, border, fg) = kind_colors(self.kind, response.hovered());
        let painter = ui.painter();
        painter.rect(
            rect,
            theme::RADIUS,
            fill,
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );
        focus_ring(ui, &response, theme::RADIUS);
        let mut x = rect.left() + 9.0;
        if let Some(icon) = self.icon {
            let icon_rect =
                Rect::from_center_size(pos2(x + 7.0, rect.center().y), vec2(14.0, 14.0));
            paint_icon(painter, icon_rect, icon, fg);
            x += 18.0;
        }
        let galley = painter.layout_no_wrap(self.label.into(), FontId::proportional(12.5), fg);
        painter.galley(pos2(x, rect.center().y - galley.size().y * 0.5), galley, fg);
        if let Some(text) = self.shortcut {
            paint_keycap(painter, pos2(rect.right() - 7.0, rect.center().y), text);
        }
        response
    }
}

/// A row of buttons placed at the start, centre or end of the available width. Returns the
/// index of the clicked one.
pub fn button_row(ui: &mut Ui, align: Align, buttons: &[Button<'_>]) -> Option<usize> {
    let gap = theme::SPACING;
    let total: f32 = buttons.iter().map(|button| button.width(ui)).sum::<f32>()
        + gap * buttons.len().saturating_sub(1) as f32;
    let free = (ui.available_width() - total).max(0.0);
    let offset = match align {
        Align::Min => 0.0,
        Align::Center => free * 0.5,
        Align::Max => free,
    };
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(offset);
        for (index, button) in buttons.iter().enumerate() {
            if index > 0 {
                ui.add_space(gap);
            }
            if button.show(ui).clicked() {
                clicked = Some(index);
            }
        }
    });
    clicked
}

/// Recessed segmented switcher with an icon or a colour dot per segment. It takes its own width,
/// so it sits right in layouts of either direction.
pub fn layout_segments<T: PartialEq + Copy>(
    ui: &mut Ui,
    value: &mut T,
    choices: &[(T, &str, SegmentMark, &str)],
) -> bool {
    const PAD: f32 = 2.0;
    let font = FontId::proportional(12.5);
    let galleys: Vec<_> = choices
        .iter()
        .map(|(_, name, ..)| {
            ui.painter()
                .layout_no_wrap((*name).into(), font.clone(), theme::TEXT)
        })
        .collect();
    let widths: Vec<f32> = choices
        .iter()
        .zip(&galleys)
        .map(|((_, _, mark, _), galley)| {
            let mark = match mark {
                SegmentMark::Dot(_) => 11.0,
                SegmentMark::Icon(_) => 16.0,
            };
            (galley.size().x + mark + 14.0).ceil()
        })
        .collect();
    let total = widths.iter().sum::<f32>() + PAD * (choices.len() as f32 + 1.0);
    let (outer, _) = ui.allocate_exact_size(vec2(total, 28.0), Sense::hover());
    ui.painter().rect(
        outer,
        theme::RADIUS,
        theme::WELL,
        Stroke::new(1.0, theme::BORDER_SUBTLE),
        StrokeKind::Inside,
    );
    let mut changed = false;
    let mut x = outer.left() + PAD;
    for ((&(choice, name, mark, tooltip), galley), width) in choices.iter().zip(galleys).zip(widths)
    {
        let rect = Rect::from_min_size(pos2(x, outer.top() + PAD), vec2(width, 24.0));
        x += width + PAD;
        let selected = *value == choice;
        let response = ui.interact(rect, egui::Id::unique(("segment", name)), Sense::click());
        response
            .widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, name));
        let (fill, border, fg) = if selected {
            (theme::SELECTED, theme::BORDER_STRONG, theme::TEXT)
        } else if response.hovered() {
            (theme::HOVERED, Color32::TRANSPARENT, theme::TEXT)
        } else {
            (
                Color32::TRANSPARENT,
                Color32::TRANSPARENT,
                theme::TEXT_SECONDARY,
            )
        };
        let painter = ui.painter();
        painter.rect(
            rect,
            theme::RADIUS_SM,
            fill,
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );
        focus_ring(ui, &response, theme::RADIUS_SM);
        let mut text_x = rect.left() + 7.0;
        match mark {
            SegmentMark::Dot(color) => {
                painter.circle_filled(pos2(text_x + 3.0, rect.center().y), 3.0, color);
                text_x += 11.0;
            }
            SegmentMark::Icon(icon) => {
                paint_icon(
                    painter,
                    Rect::from_center_size(pos2(text_x + 6.0, rect.center().y), vec2(12.0, 12.0)),
                    icon,
                    fg,
                );
                text_x += 16.0;
            }
        }
        painter.galley(
            pos2(text_x, rect.center().y - galley.size().y * 0.5),
            galley,
            fg,
        );
        if response.on_hover_text(tooltip).clicked() && !selected {
            *value = choice;
            changed = true;
        }
    }
    changed
}

/// Quiet clickable micro-link used in section headers.
pub fn micro_action(ui: &mut Ui, text: &str, accessible_label: &str) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(text.into(), FontId::proportional(11.0), theme::MUTED);
    let (rect, response) =
        ui.allocate_exact_size(vec2(galley.size().x + 8.0, 18.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, accessible_label));
    let color = if response.hovered() {
        theme::TEXT
    } else {
        theme::MUTED
    };
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, theme::RADIUS_SM, theme::CONTROL);
    }
    focus_ring(ui, &response, theme::RADIUS_SM);
    ui.painter()
        .galley(rect.center() - galley.size() * 0.5, galley, color);
    response
}

/// Flat monospace badge.
pub fn badge(ui: &mut Ui, text: &str, fg: Color32, bg: Color32, border: Color32) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(text.into(), FontId::monospace(10.5), fg);
    let size = vec2(galley.size().x + 10.0, 18.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect(
        rect,
        theme::RADIUS_SM,
        bg,
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    ui.painter()
        .galley(rect.center() - galley.size() * 0.5, galley, fg);
    response
}

/// The width [`badge`] takes for `text`.
pub fn badge_width(ui: &Ui, text: &str) -> f32 {
    ui.painter()
        .layout_no_wrap(text.into(), FontId::monospace(10.5), theme::TEXT)
        .size()
        .x
        + 10.0
}

/// A quiet badge, such as a column's kind.
pub fn format_badge(ui: &mut Ui, text: &str) -> Response {
    badge(ui, text, theme::TEXT_SECONDARY, theme::WELL, theme::BORDER)
}

/// Severity of a status pill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Success,
    Warning,
    Error,
}

impl Severity {
    fn colors(self) -> (Color32, Color32, Color32, Icon) {
        match self {
            Self::Success => (
                theme::SUCCESS,
                theme::SUCCESS_BG,
                theme::SUCCESS_BORDER,
                Icon::Check,
            ),
            Self::Warning => (
                theme::WARNING,
                theme::WARNING_BG,
                theme::WARNING_BORDER,
                Icon::WarningTriangle,
            ),
            Self::Error => (
                theme::ERROR,
                theme::ERROR_BG,
                theme::ERROR_BORDER,
                Icon::AlertCircle,
            ),
        }
    }
}

/// Status pill with a leading icon; long text is cut and shown in full as a tooltip.
pub fn status_pill(ui: &mut Ui, severity: Severity, text: &str) -> Response {
    let (fg, bg, border, icon) = severity.colors();
    let max_width = ui.available_width().clamp(80.0, 420.0);
    let mut job =
        egui::text::LayoutJob::simple_singleline(text.into(), FontId::proportional(11.5), fg);
    job.wrap = egui::text::TextWrapping::truncate_at_width((max_width - 26.0).max(40.0));
    let galley = ui.painter().layout_job(job);
    let width = (galley.size().x + 26.0).min(max_width);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 20.0), Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
    let painter = ui.painter();
    painter.rect(
        rect,
        theme::RADIUS_SM,
        bg,
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    paint_icon(
        painter,
        Rect::from_center_size(pos2(rect.left() + 10.0, rect.center().y), vec2(11.0, 11.0)),
        icon,
        fg,
    );
    painter.galley(
        pos2(rect.left() + 19.0, rect.center().y - galley.size().y * 0.5),
        galley,
        fg,
    );
    response.on_hover_text(text)
}

/// What was clicked in a [`banner`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BannerClick {
    pub action: bool,
    pub dismiss: bool,
}

/// A full-width notice on top of a document, flush with it, with an optional action button and
/// an optional dismiss button.
pub fn banner(
    ui: &mut Ui,
    severity: Severity,
    text: &str,
    action: Option<&str>,
    dismiss: bool,
) -> BannerClick {
    let (_, bg, ..) = severity.colors();
    let mut click = BannerClick::default();
    let frame = Frame::new()
        .fill(bg)
        .inner_margin(Margin::symmetric(12, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                status_pill(ui, severity, text);
                if let Some(label) = action {
                    click.action = action_button(ui, None, label, false, None).clicked();
                }
                if dismiss {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        click.dismiss =
                            icon_button(ui, Icon::Close, "Dismiss", false, "Dismiss").clicked();
                    });
                }
            });
        });
    let rect = frame.response.rect;
    ui.painter().hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        Stroke::new(1.0, theme::BORDER_SUBTLE),
    );
    // The document starts right below.
    ui.add_space(-ui.spacing().item_spacing.y);
    click
}

/// A one-pixel separator line across the available width.
pub fn hairline(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(1.0, theme::BORDER_SUBTLE),
    );
}

/// A short vertical separator between groups of buttons.
pub fn separator(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(8.0, 20.0), Sense::hover());
    ui.painter().vline(
        rect.center().x,
        rect.y_range(),
        Stroke::new(1.0, theme::BORDER_SUBTLE),
    );
}

/// The height of a side panel's header row.
pub const PANEL_HEADER: f32 = 36.0;

/// A side panel's header row with a hairline at its bottom. `content` is laid out from left to right.
pub fn panel_bar(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    let (rect, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), PANEL_HEADER), Sense::hover());
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(vec2(8.0, 0.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    child.spacing_mut().item_spacing.x = 4.0;
    content(&mut child);
    ui.painter().hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        Stroke::new(1.0, theme::BORDER_SUBTLE),
    );
}

/// The uppercase title of a side panel, for [`panel_bar`].
pub fn panel_title(ui: &mut Ui, title: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(title).size(10.5).color(theme::MUTED));
}

/// A quiet key-value row in a side panel.
pub fn info_row(ui: &mut Ui, key: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(key).size(11.5).color(theme::MUTED));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(value)
                        .font(FontId::monospace(11.5))
                        .color(theme::TEXT_SECONDARY),
                )
                .truncate(),
            )
            .on_hover_text(value);
        });
    });
}

/// A full-width row with an icon, a label and an optional shortcut, for actions on the start
/// screen. The primary row stands out.
pub fn action_row(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    shortcut: Option<&str>,
    primary: bool,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    let kind = if primary {
        Kind::Primary
    } else {
        Kind::Secondary
    };
    let (fill, border, fg) = kind_colors(kind, response.hovered());
    let painter = ui.painter();
    painter.rect(
        rect,
        theme::RADIUS,
        fill,
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    focus_ring(ui, &response, theme::RADIUS);
    paint_icon(
        painter,
        Rect::from_center_size(pos2(rect.left() + 20.0, rect.center().y), vec2(16.0, 16.0)),
        icon,
        fg,
    );
    let galley = painter.layout_no_wrap(label.into(), FontId::proportional(13.0), fg);
    painter.galley(
        pos2(rect.left() + 38.0, rect.center().y - galley.size().y * 0.5),
        galley,
        fg,
    );
    if let Some(text) = shortcut {
        paint_keycap(painter, pos2(rect.right() - 10.0, rect.center().y), text);
    }
    response
}

/// Paints a shortcut keycap whose right edge is centred on `right`.
fn paint_keycap(painter: &Painter, right: Pos2, text: &str) {
    let galley = painter.layout_no_wrap(text.into(), FontId::monospace(10.5), theme::MUTED);
    let width = galley.size().x + 10.0;
    let rect = Rect::from_center_size(pos2(right.x - width * 0.5, right.y), vec2(width, 18.0));
    painter.rect(
        rect,
        theme::RADIUS_SM,
        theme::WELL,
        Stroke::new(1.0, theme::BORDER),
        StrokeKind::Inside,
    );
    painter.galley(rect.center() - galley.size() * 0.5, galley, theme::MUTED);
}

/// What happened in a modal dialog.
pub struct ModalResponse<R> {
    /// What the body returned.
    pub inner: R,
    /// The footer button that was clicked.
    pub clicked: Option<usize>,
    /// The dialog was dismissed: close button, Esc or a click on the backdrop.
    pub dismissed: bool,
}

/// Shows a modal dialog in the family's style: a dimmed backdrop, a title with a close button,
/// a hairline, the body and `buttons` at the bottom right.
pub fn modal<R>(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    width: f32,
    buttons: &[Button<'_>],
    body: impl FnOnce(&mut Ui) -> R,
) -> ModalResponse<R> {
    let mut close = false;
    let mut clicked = None;
    let modal = egui::Modal::new(egui::Id::unique(("modal", id)))
        .backdrop_color(Color32::from_black_alpha(156))
        .frame(
            Frame::new()
                .fill(theme::RAISED)
                .stroke(Stroke::new(1.0, theme::BORDER))
                .corner_radius(theme::RADIUS)
                .inner_margin(18.0),
        )
        .show(ctx, |ui| {
            ui.set_width(width.min(ctx.content_rect().width() - 40.0));
            ui.horizontal(|ui| {
                ui.label(RichText::new(title).size(15.5).color(theme::TEXT));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon_button(ui, Icon::Close, "Close", false, "Close (Esc)").clicked() {
                        close = true;
                    }
                });
            });
            ui.add_space(10.0);
            hairline(ui);
            ui.add_space(12.0);
            let inner = body(ui);
            ui.add_space(theme::SPACING_LG);
            clicked = button_row(ui, Align::Max, buttons);
            inner
        });
    ModalResponse {
        dismissed: close || modal.should_close(),
        inner: modal.inner,
        clicked,
    }
}

/// The raised card used for empty and status screens.
pub fn card_frame() -> Frame {
    Frame::new()
        .fill(theme::RAISED)
        .stroke(Stroke::new(1.0, theme::BORDER))
        .corner_radius(theme::RADIUS)
        .inner_margin(Margin::symmetric(28, 24))
}

/// A message in a tinted box with an icon; it wraps.
pub fn message_box(ui: &mut Ui, severity: Severity, text: &str) {
    let (fg, bg, border, icon) = severity.colors();
    Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(theme::RADIUS_SM)
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(14.0, 16.0), Sense::hover());
                paint_icon(
                    ui.painter(),
                    Rect::from_center_size(rect.center(), vec2(14.0, 14.0)),
                    icon,
                    fg,
                );
                ui.add(egui::Label::new(RichText::new(text).size(12.0).color(fg)).wrap());
            });
        });
}

/// The id of the toolbar's search field. One document is open at a time.
pub fn search_id() -> egui::Id {
    egui::Id::unique("lineleaf-search")
}

/// What a search field did this frame.
#[derive(Default)]
pub struct SearchOutput {
    pub changed: bool,
    /// Enter, Shift+Enter or an arrow button: the match to move by.
    pub step: Option<isize>,
    /// Esc was pressed; the field is empty and gave up the focus.
    pub escaped: bool,
}

/// A search field with a magnifier and, while it holds a query, a clear button and optionally a
/// count such as `2/5` with previous and next buttons. Its width never changes, so nothing moves
/// while typing.
pub fn search_field(
    ui: &mut Ui,
    text: &mut String,
    hint: &str,
    count: Option<&str>,
    steps: bool,
    focus: bool,
) -> SearchOutput {
    const WIDTH: f32 = 220.0;
    const BUTTON: f32 = 22.0;
    let id = search_id();
    let mut output = SearchOutput::default();
    let (rect, _) = ui.allocate_exact_size(vec2(WIDTH, 28.0), Sense::hover());
    let active = !text.is_empty();
    let count = count.filter(|_| active).map(|count| {
        ui.painter()
            .layout_no_wrap(count.into(), FontId::monospace(11.0), theme::MUTED)
    });
    let mut tail = 6.0;
    if active {
        tail += BUTTON + if steps { 2.0 * BUTTON } else { 0.0 };
        tail += count.as_ref().map_or(0.0, |galley| galley.size().x + 6.0);
    }
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    let response = child.add(
        egui::TextEdit::singleline(text)
            .id(id)
            .hint_text(RichText::new(hint).color(theme::MUTED))
            .font(FontId::proportional(12.5))
            .margin(Margin {
                left: 28,
                right: tail.min(120.0) as i8,
                top: 5,
                bottom: 5,
            })
            .desired_width(rect.width())
            .align(Align2::LEFT_CENTER),
    );
    output.changed = response.changed();
    if focus {
        response.request_focus();
        let mut state = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(text.chars().count()),
            )));
        state.store(ui.ctx(), id);
    }
    if response.has_focus() || response.lost_focus() {
        ui.input_mut(|input| {
            if input.consume_key(Modifiers::SHIFT, Key::Enter) {
                output.step = Some(-1);
            } else if input.consume_key(Modifiers::NONE, Key::Enter) {
                output.step = Some(1);
            }
            output.escaped = input.consume_key(Modifiers::NONE, Key::Escape);
        });
        if output.step.is_some() {
            response.request_focus();
        }
    }
    paint_icon(
        ui.painter(),
        Rect::from_center_size(pos2(rect.left() + 15.0, rect.center().y), vec2(13.0, 13.0)),
        Icon::Search,
        theme::MUTED,
    );
    if active {
        let mut x = rect.right() - 3.0 - BUTTON;
        let button = |ui: &mut Ui, icon: Icon, label: &str, tooltip: &str, x: f32| {
            let area =
                Rect::from_min_size(pos2(x, rect.center().y - BUTTON * 0.5), Vec2::splat(BUTTON));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
            sized_icon_button(&mut child, icon, label, false, tooltip, BUTTON).clicked()
        };
        if button(ui, Icon::Close, "Clear search", "Clear (Esc)", x) {
            output.escaped = true;
        }
        if steps {
            x -= BUTTON;
            if button(ui, Icon::ChevronDown, "Next match", "Next match (Enter)", x) {
                output.step = Some(1);
            }
            x -= BUTTON;
            if button(
                ui,
                Icon::ChevronUp,
                "Previous match",
                "Previous match (Shift+Enter)",
                x,
            ) {
                output.step = Some(-1);
            }
        }
        if let Some(galley) = count {
            let at = pos2(
                x - 4.0 - galley.size().x,
                rect.center().y - galley.size().y * 0.5,
            );
            ui.painter().galley(at, galley, theme::MUTED);
        }
    }
    if output.escaped {
        output.changed |= !text.is_empty();
        text.clear();
        ui.memory_mut(|memory| memory.surrender_focus(id));
    }
    output
}

/// One entry of a menu.
#[derive(Clone, Copy, Debug)]
pub enum MenuEntry<'a> {
    Action(&'a str),
    /// An action with its keyboard shortcut.
    Shortcut(&'a str, &'a str),
    /// An option that is on or off.
    Check(&'a str, bool),
    /// An action that removes something.
    Danger(&'a str),
    Separator,
}

/// The frame of a menu.
pub fn menu_frame() -> Frame {
    Frame::new()
        .fill(theme::RAISED)
        .stroke(Stroke::new(1.0, theme::BORDER_STRONG))
        .corner_radius(theme::RADIUS)
        .inner_margin(4.0)
}

/// Shows menu entries as wide as the widest of them. Returns the index of the clicked entry.
pub fn menu_items(ui: &mut Ui, entries: &[MenuEntry<'_>]) -> Option<usize> {
    let font = FontId::proportional(12.5);
    let key_font = FontId::proportional(11.5);
    let checks = entries
        .iter()
        .any(|entry| matches!(entry, MenuEntry::Check(..)));
    let lead = if checks { 30.0 } else { 10.0 };
    let measure = |text: &str, font: &FontId| {
        ui.painter()
            .layout_no_wrap(text.into(), font.clone(), theme::TEXT)
            .size()
            .x
    };
    let width = entries
        .iter()
        .map(|entry| match *entry {
            MenuEntry::Action(label) | MenuEntry::Check(label, _) | MenuEntry::Danger(label) => {
                lead + measure(label, &font) + 14.0
            }
            MenuEntry::Shortcut(label, key) => {
                lead + measure(label, &font) + 28.0 + measure(key, &key_font) + 10.0
            }
            MenuEntry::Separator => 0.0,
        })
        .fold(150.0, f32::max)
        .ceil();
    ui.set_width(width);
    ui.spacing_mut().item_spacing.y = 2.0;
    let mut clicked = None;
    for (index, entry) in entries.iter().enumerate() {
        let (label, key, checked, danger) = match *entry {
            MenuEntry::Separator => {
                hairline(ui);
                continue;
            }
            MenuEntry::Action(label) => (label, None, None, false),
            MenuEntry::Shortcut(label, key) => (label, Some(key), None, false),
            MenuEntry::Check(label, on) => (label, None, Some(on), false),
            MenuEntry::Danger(label) => (label, None, None, true),
        };
        let (rect, response) = ui.allocate_exact_size(vec2(width, 26.0), Sense::click());
        response.widget_info(|| match checked {
            Some(on) => egui::WidgetInfo::selected(egui::Role::MenuItemCheckBox, true, on, label),
            None => egui::WidgetInfo::labeled(egui::Role::MenuItem, true, label),
        });
        let painter = ui.painter();
        if response.hovered() || response.has_focus() {
            painter.rect_filled(
                rect,
                theme::RADIUS_SM,
                if danger {
                    theme::ERROR_BG
                } else {
                    theme::HOVERED
                },
            );
        }
        let color = if danger { theme::ERROR } else { theme::TEXT };
        if checked == Some(true) {
            paint_icon(
                painter,
                Rect::from_center_size(pos2(rect.left() + 16.0, rect.center().y), vec2(12.0, 12.0)),
                Icon::Check,
                color,
            );
        }
        painter.text(
            pos2(rect.left() + lead, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            font.clone(),
            color,
        );
        if let Some(key) = key {
            painter.text(
                pos2(rect.right() - 10.0, rect.center().y),
                Align2::RIGHT_CENTER,
                key,
                key_font.clone(),
                theme::MUTED,
            );
        }
        if response.clicked() {
            clicked = Some(index);
        }
    }
    clicked
}
