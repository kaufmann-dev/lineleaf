//! Flat custom widgets and vector icons in the look of the family's desktop apps.

use egui::{
    Align, Align2, Color32, FontId, Frame, Layout, Margin, Painter, Pos2, Rect, Response, RichText,
    Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2,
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
    Eye,
    EyeOff,
    Clock,
    BookOpen,
    Pencil,
    Columns,
    Calendar,
    ChevronUp,
    ChevronDown,
    ChevronRight,
    Check,
    Copy,
    Trash,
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
        Icon::Eye | Icon::EyeOff => {
            let mut outline = arc(
                p(0.5, 0.86),
                s * 0.50,
                -std::f32::consts::PI * 0.78,
                std::f32::consts::PI * 0.56,
            );
            outline.extend(arc(
                p(0.5, 0.14),
                s * 0.50,
                std::f32::consts::PI * 0.22,
                std::f32::consts::PI * 0.56,
            ));
            painter.add(Shape::closed_line(outline, stroke));
            painter.circle_stroke(p(0.5, 0.5), s * 0.11, stroke);
            if icon == Icon::EyeOff {
                painter.line_segment([p(0.18, 0.16), p(0.82, 0.84)], stroke);
            }
        }
        Icon::Clock => {
            painter.circle_stroke(p(0.5, 0.5), s * 0.36, stroke);
            painter.add(Shape::line(
                vec![p(0.5, 0.28), p(0.5, 0.5), p(0.66, 0.60)],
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
        Icon::ChevronRight => {
            painter.add(Shape::line(
                vec![p(0.38, 0.22), p(0.66, 0.50), p(0.38, 0.78)],
                stroke,
            ));
        }
        Icon::Check => {
            painter.add(Shape::line(
                vec![p(0.18, 0.52), p(0.42, 0.74), p(0.84, 0.26)],
                stroke,
            ));
        }
        Icon::Copy => {
            painter.rect_stroke(
                Rect::from_min_max(p(0.34, 0.34), p(0.84, 0.84)),
                1.5,
                stroke,
                StrokeKind::Inside,
            );
            painter.add(Shape::line(
                vec![
                    p(0.34, 0.64),
                    p(0.18, 0.64),
                    p(0.18, 0.18),
                    p(0.64, 0.18),
                    p(0.64, 0.34),
                ],
                stroke,
            ));
        }
        Icon::Trash => {
            painter.line_segment([p(0.14, 0.26), p(0.86, 0.26)], stroke);
            painter.add(Shape::line(
                vec![p(0.38, 0.26), p(0.38, 0.14), p(0.62, 0.14), p(0.62, 0.26)],
                thin,
            ));
            painter.add(Shape::closed_line(
                vec![p(0.24, 0.26), p(0.30, 0.86), p(0.70, 0.86), p(0.76, 0.26)],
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

/// The app icon (`assets/icon.svg`) without its tile: a slate page with a Markdown heading and a
/// JSONL table. Coordinates are those of the SVG.
fn paint_brand_mark(painter: &Painter, rect: Rect) {
    let s = rect.width().min(rect.height());
    let o = rect.center() - vec2(s * 0.5, s * 0.5);
    // The emblem's own transform, then its content box (about 340 units) into the square.
    let q = |x: f32, y: f32| {
        let x = (x - 256.0) * 1.12 + 256.0;
        let y = (y - 256.0) * 1.12 + 258.0;
        pos2(
            o.x + ((x - 256.0) / 350.0 + 0.5) * s,
            o.y + ((y - 258.0) / 350.0 + 0.5) * s,
        )
    };
    let r = |units: f32| units * 1.12 / 350.0 * s;
    let rounded = |x: f32, y: f32, w: f32, h: f32, radius: f32, color: Color32| {
        painter.rect_filled(
            Rect::from_min_max(q(x, y), q(x + w, y + h)),
            r(radius),
            color,
        );
    };
    let (x0, y0, x1, y1, fold) = (120.0, 106.0, 392.0, 406.0, 50.0);

    // The page with its folded corner and a dark outline.
    painter.add(Shape::convex_polygon(
        vec![
            q(x0, y0),
            q(x1 - fold, y0),
            q(x1, y0 + fold),
            q(x1, y1),
            q(x0, y1),
        ],
        theme::SLATE,
        Stroke::new(r(16.0).max(1.0), theme::OUTLINE),
    ));
    painter.add(Shape::convex_polygon(
        vec![q(x1 - fold, y0), q(x1, y0 + fold), q(x1 - fold, y0 + fold)],
        theme::BONE,
        Stroke::NONE,
    ));

    // The amber heading mark and the title.
    let (hx, hy, hs) = (x0 + 26.0, y0 + 30.0, 46.0);
    let hash = Stroke::new(r(hs * 0.2).max(1.0), theme::AMBER);
    for (a, b) in [
        ((0.38, 0.0), (0.30, 1.0)),
        ((0.72, 0.0), (0.64, 1.0)),
        ((0.12, 0.32), (0.94, 0.32)),
        ((0.06, 0.68), (0.88, 0.68)),
    ] {
        painter.line_segment(
            [
                q(hx + hs * a.0, hy + hs * a.1),
                q(hx + hs * b.0, hy + hs * b.1),
            ],
            hash,
        );
    }
    rounded(x0 + 88.0, y0 + 40.0, 120.0, 26.0, 13.0, theme::BONE);

    // The table: a header and three rows, one cell being edited.
    let (left, width, height, gap) = (x0 + 26.0, x1 - x0 - 52.0, 30.0, 10.0);
    let split = width * 0.36;
    for (row, (a, b)) in [
        (theme::BONE_SOFT, theme::BONE_SOFT),
        (theme::CYAN, theme::AMBER),
        (theme::CYAN, theme::CYAN),
        (theme::CYAN, theme::CYAN),
    ]
    .into_iter()
    .enumerate()
    {
        let y = y0 + 112.0 + row as f32 * (height + gap);
        rounded(left, y, split - 6.0, height, 7.0, a);
        rounded(left + split + 6.0, y, width - split - 6.0, height, 7.0, b);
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
            let key_galley =
                painter.layout_no_wrap(text.into(), FontId::monospace(10.5), theme::MUTED);
            let key_width = key_galley.size().x + 10.0;
            let key_rect = Rect::from_center_size(
                pos2(rect.right() - 7.0 - key_width * 0.5, rect.center().y),
                vec2(key_width, 18.0),
            );
            painter.rect(
                key_rect,
                theme::RADIUS_SM,
                theme::WELL,
                Stroke::new(1.0, theme::BORDER),
                StrokeKind::Inside,
            );
            painter.galley(
                key_rect.center() - key_galley.size() * 0.5,
                key_galley,
                theme::MUTED,
            );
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

/// Recessed segmented switcher with an icon or a colour dot per segment.
pub fn layout_segments<T: PartialEq + Copy>(
    ui: &mut Ui,
    value: &mut T,
    choices: &[(T, &str, SegmentMark, &str)],
) -> bool {
    let mut changed = false;
    Frame::new()
        .fill(theme::WELL)
        .stroke(Stroke::new(1.0, theme::BORDER_SUBTLE))
        .corner_radius(theme::RADIUS)
        .inner_margin(2.0)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for &(choice, name, mark, tooltip) in choices {
                    let selected = *value == choice;
                    let galley = ui.painter().layout_no_wrap(
                        name.into(),
                        FontId::proportional(12.5),
                        theme::TEXT,
                    );
                    let mark_w = match mark {
                        SegmentMark::Dot(_) => 11.0,
                        SegmentMark::Icon(_) => 16.0,
                    };
                    let width = (galley.size().x + mark_w + 14.0).ceil();
                    let (rect, response) =
                        ui.allocate_exact_size(vec2(width, 24.0), Sense::click());
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(egui::Role::Button, true, selected, name)
                    });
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
                    let mut x = rect.left() + 7.0;
                    match mark {
                        SegmentMark::Dot(color) => {
                            painter.circle_filled(pos2(x + 3.0, rect.center().y), 3.0, color);
                        }
                        SegmentMark::Icon(icon) => {
                            paint_icon(
                                painter,
                                Rect::from_center_size(
                                    pos2(x + 6.0, rect.center().y),
                                    vec2(12.0, 12.0),
                                ),
                                icon,
                                fg,
                            );
                        }
                    }
                    x += mark_w;
                    painter.galley(pos2(x, rect.center().y - galley.size().y * 0.5), galley, fg);
                    if response.on_hover_text(tooltip).clicked() && !selected {
                        *value = choice;
                        changed = true;
                    }
                }
            });
        });
    changed
}

/// Equal-width recessed segmented selector for mutually exclusive options.
pub fn segmented_toggle<T: PartialEq + Copy>(
    ui: &mut Ui,
    value: &mut T,
    choices: &[(T, &str, &str)],
) -> bool {
    let mut changed = false;
    Frame::new()
        .fill(theme::WELL)
        .stroke(Stroke::new(1.0, theme::BORDER_SUBTLE))
        .corner_radius(theme::RADIUS)
        .inner_margin(2.0)
        .show(ui, |ui| {
            let gap = 2.0;
            let count = choices.len().max(1) as f32;
            let width = ((ui.available_width() - gap * (count - 1.0)) / count).max(24.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for &(choice, label, tooltip) in choices {
                    let selected = *value == choice;
                    let (rect, response) =
                        ui.allocate_exact_size(vec2(width, 24.0), Sense::click());
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(egui::Role::Button, true, selected, label)
                    });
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
                    ui.painter().rect(
                        rect,
                        theme::RADIUS_SM,
                        fill,
                        Stroke::new(1.0, border),
                        StrokeKind::Inside,
                    );
                    focus_ring(ui, &response, theme::RADIUS_SM);
                    ui.painter().text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        label,
                        FontId::proportional(11.5),
                        fg,
                    );
                    if response.on_hover_text(tooltip).clicked() && !selected {
                        *value = choice;
                        changed = true;
                    }
                }
            });
        });
    changed
}

/// Clearly separated inspector section with an uppercase header and a flat raised card.
pub fn inspector_section(
    ui: &mut Ui,
    title: &str,
    right: impl FnOnce(&mut Ui),
    body: impl FnOnce(&mut Ui),
) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.horizontal(|ui| {
            ui.label(RichText::new(title).size(10.5).color(theme::MUTED));
            ui.with_layout(Layout::right_to_left(Align::Center), right);
        });
        Frame::new()
            .fill(theme::RAISED)
            .stroke(Stroke::new(1.0, theme::BORDER_SUBTLE))
            .corner_radius(theme::RADIUS)
            .inner_margin(8.0)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                body(ui);
            });
    });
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

/// Compact row toggle with icon, label, optional shortcut keycap and clear on/off indicator.
pub fn display_toggle(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    shortcut: &str,
    active: &mut bool,
) -> Response {
    let width = ui.available_width();
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, 25.0), Sense::click());
    if response.clicked() {
        *active = !*active;
        response.mark_changed();
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, *active, label));
    let (fill, border, fg) = if *active {
        (theme::SELECTED, theme::BORDER_STRONG, theme::TEXT)
    } else if response.hovered() {
        (theme::HOVERED, theme::BORDER, theme::TEXT)
    } else {
        (theme::CONTROL, theme::BORDER_SUBTLE, theme::TEXT_SECONDARY)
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
    paint_icon(
        painter,
        Rect::from_center_size(pos2(rect.left() + 15.0, rect.center().y), vec2(13.0, 13.0)),
        icon,
        fg,
    );
    let mut job =
        egui::text::LayoutJob::simple_singleline(label.into(), FontId::proportional(12.0), fg);
    job.wrap = egui::text::TextWrapping::truncate_at_width((rect.width() - 62.0).max(20.0));
    let galley = painter.layout_job(job);
    painter.galley(
        pos2(rect.left() + 27.0, rect.center().y - galley.size().y * 0.5),
        galley,
        fg,
    );
    if !shortcut.is_empty() {
        let key_rect =
            Rect::from_center_size(pos2(rect.right() - 14.0, rect.center().y), vec2(17.0, 17.0));
        painter.rect(
            key_rect,
            3.0,
            if *active {
                theme::BACKGROUND
            } else {
                theme::WELL
            },
            Stroke::new(1.0, theme::BORDER),
            StrokeKind::Inside,
        );
        painter.text(
            key_rect.center(),
            Align2::CENTER_CENTER,
            shortcut,
            FontId::monospace(10.0),
            if *active { theme::TEXT } else { theme::MUTED },
        );
    }
    response
}

/// Flat monospace badge, such as `MD` or `JSONL`.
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

/// The quiet badge of a document format.
pub fn format_badge(ui: &mut Ui, text: &str) -> Response {
    badge(ui, text, theme::TEXT_SECONDARY, theme::WELL, theme::BORDER)
}

/// Flat monospace keyboard shortcut keycap.
pub fn keycap(ui: &mut Ui, text: &str) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.into(), FontId::monospace(11.0), theme::TEXT);
    let size = vec2((galley.size().x + 12.0).max(22.0), 22.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect(
        rect,
        theme::RADIUS_SM,
        theme::WELL,
        Stroke::new(1.0, theme::BORDER),
        StrokeKind::Inside,
    );
    ui.painter()
        .galley(rect.center() - galley.size() * 0.5, galley, theme::TEXT);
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

/// A panel header: uppercase title, a muted note on the right and a hairline below.
pub fn panel_header(ui: &mut Ui, title: &str, right: &str) {
    Frame::new()
        .inner_margin(Margin::symmetric(12, 7))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(title).size(10.5).color(theme::MUTED));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(right)
                            .font(FontId::monospace(10.5))
                            .color(theme::MUTED),
                    );
                });
            });
        });
    hairline(ui);
}

/// Draws a quiet key-value row inside an inspector card.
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

/// A clickable card row with an icon well, title and subtitle, for actions on the start screen.
pub fn card_link(ui: &mut Ui, icon: Icon, title: &str, subtitle: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, title));
    let (fill, border, arrow) = if response.hovered() {
        (theme::HOVERED, theme::BORDER, theme::TEXT)
    } else {
        (theme::CONTROL, theme::BORDER_SUBTLE, theme::MUTED)
    };
    let painter = ui.painter();
    painter.rect(
        rect,
        theme::RADIUS,
        fill,
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    focus_ring(ui, &response, theme::RADIUS);
    let well = Rect::from_min_size(
        pos2(rect.left() + 10.0, rect.center().y - 16.0),
        vec2(32.0, 32.0),
    );
    painter.rect(
        well,
        theme::RADIUS_SM,
        theme::WELL,
        Stroke::new(1.0, theme::BORDER_SUBTLE),
        StrokeKind::Inside,
    );
    paint_icon(
        painter,
        Rect::from_center_size(well.center(), vec2(18.0, 18.0)),
        icon,
        theme::TEXT,
    );
    let chevron =
        Rect::from_center_size(pos2(rect.right() - 16.0, rect.center().y), vec2(14.0, 14.0));
    paint_icon(painter, chevron, Icon::ChevronRight, arrow);
    let text_x = well.right() + 11.0;
    let max_width = (chevron.left() - 8.0 - text_x).max(40.0);
    for (text, size, color, y) in [
        (title, 13.0, theme::TEXT, 17.0),
        (subtitle, 11.5, theme::MUTED, 35.0),
    ] {
        let mut job = egui::text::LayoutJob::simple_singleline(
            text.into(),
            FontId::proportional(size),
            color,
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(max_width);
        let galley = painter.layout_job(job);
        painter.galley(
            pos2(text_x, rect.top() + y - galley.size().y * 0.5),
            galley,
            color,
        );
    }
    response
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

/// A text field in the family's look. Returns the response of the field.
pub fn text_field(ui: &mut Ui, text: &mut String, hint: &str, width: f32) -> Response {
    ui.add(
        egui::TextEdit::singleline(text)
            .hint_text(RichText::new(hint).color(theme::MUTED))
            .desired_width(width)
            .margin(Margin::symmetric(8, 5))
            .font(FontId::proportional(12.5)),
    )
}
