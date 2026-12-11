use iced::widget::canvas::{self, Frame, Geometry, Path, Stroke, Text, gradient};
use iced::widget::{Canvas, container, stack};
use iced::{Alignment, Color, Element, Font, Length, Point, Rectangle, Renderer, Size, Theme, alignment};

use crate::icons::{IconKind, icon};
use crate::theme::PaletteTokens;

/* ============================================================================
   Optical Top-Lit Cut-Glass Surface Backdrop (with optional Backlit Color Glow)
   Gives every card a real bright top specular rim & soft internal light bleed!
   ============================================================================ */

pub struct LiquidGlassSurface {
    pub palette: PaletteTokens,
    pub radius: f32,
    pub is_rail: bool,
}

impl<Message> canvas::Program<Message> for LiquidGlassSurface {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        let p = self.palette;
        let r = self.radius;

        let pane = Path::new(|b| {
            b.rounded_rectangle(
                Point::new(0.5, 0.5),
                Size::new((w - 1.0).max(1.0), (h - 1.0).max(1.0)),
                r.into(),
            );
        });

        // 1. Airy translucent frosted glass diagonal gradient fill
        let fill = if self.is_rail {
            gradient::Linear::new(Point::new(0.0, 0.0), Point::new(w * 0.4, h))
                .add_stop(0.0, p.bg_rail_top)
                .add_stop(1.0, p.bg_rail_bottom)
        } else {
            gradient::Linear::new(Point::new(0.0, 0.0), Point::new(w * 0.25, h))
                .add_stop(0.0, p.bg_glass_top)
                .add_stop(1.0, p.bg_glass_bottom)
        };
        frame.fill(&pane, fill);

        // 2. Top-lit Fresnel specular perimeter stroke (brighter along top edge, softer along bottom)
        let rim_grad = if p.is_dark {
            gradient::Linear::new(Point::new(0.0, 0.0), Point::new(0.0, h))
                .add_stop(0.0, Color::from_rgba(0.95, 0.98, 1.0, 0.42))
                .add_stop(0.32, Color::from_rgba(0.84, 0.93, 1.0, 0.20))
                .add_stop(1.0, Color::from_rgba(0.75, 0.88, 1.0, 0.14))
        } else {
            gradient::Linear::new(Point::new(0.0, 0.0), Point::new(0.0, h))
                .add_stop(0.0, Color::from_rgba(1.0, 1.0, 1.0, 0.98))
                .add_stop(0.45, Color::from_rgba(0.94, 0.97, 1.0, 0.78))
                .add_stop(1.0, Color::from_rgba(0.76, 0.85, 0.96, 0.56))
        };
        let mut grad_stroke = Stroke::default().with_width(1.15);
        grad_stroke.style = canvas::Style::Gradient(rim_grad.into());
        frame.stroke(&pane, grad_stroke);

        vec![frame.into_geometry()]
    }
}

/// Wraps any element in a true top-lit Apple Liquid Glass surface (Canvas Fresnel rim).
pub fn liquid_glass_panel<'a, Message: 'static>(
    p: PaletteTokens,
    radius: f32,
    is_rail: bool,
    content: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    let surface = Canvas::new(LiquidGlassSurface {
        palette: p,
        radius,
        is_rail,
    })
    .width(Length::Fill)
    .height(Length::Fill);

    stack![surface, content.into()]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/* ============================================================================
   Optical Fresnel Crystal Bubble `VI` / `EN` Orb (1:1 Concept A Hero)
   ============================================================================ */

pub struct LiquidViOrb<Message> {
    pub vietnamese_enabled: bool,
    pub palette: PaletteTokens,
    pub on_press: Message,
}

#[derive(Default)]
pub struct OrbState {
    hovered: bool,
    pressed: bool,
}

impl<Message: Clone + 'static> canvas::Program<Message> for LiquidViOrb<Message> {
    type State = OrbState;

    fn update(
        &self,
        state: &mut Self::State,
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: iced::mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let inside = cursor.is_over(bounds);
        match event {
            canvas::Event::Mouse(iced::mouse::Event::CursorMoved { .. }) => {
                if state.hovered != inside {
                    state.hovered = inside;
                    if !inside {
                        state.pressed = false;
                    }
                    return Some(canvas::Action::request_redraw());
                }
            }
            canvas::Event::Mouse(iced::mouse::Event::ButtonPressed(
                iced::mouse::Button::Left,
            )) if inside => {
                state.pressed = true;
                return Some(canvas::Action::request_redraw().and_capture());
            }
            canvas::Event::Mouse(iced::mouse::Event::ButtonReleased(
                iced::mouse::Button::Left,
            )) if state.pressed => {
                state.pressed = false;
                if inside {
                    return Some(
                        canvas::Action::publish(self.on_press.clone()).and_capture(),
                    );
                }
                return Some(canvas::Action::request_redraw());
            }
            _ => {}
        }
        None
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let p = self.palette;
        let vi = self.vietnamese_enabled;

        let cx = bounds.width * 0.5;
        let cy = bounds.height * 0.5 + if state.pressed { 1.0 } else { 0.0 };
        let base_r = (bounds.width.min(bounds.height) * 0.5) - 2.0;
        let r = if state.pressed { base_r - 1.0 } else { base_r };
        let center = Point::new(cx, cy);

        // 1. Semi-transparent crystal liquid glass interior (outer silky Gaussian aura is rendered by GPU Shadow!)
        let sphere = Path::circle(center, r);
        let body_grad = if vi {
            if p.is_dark {
                gradient::Linear::new(
                    Point::new(cx - r * 0.65, cy - r * 0.9),
                    Point::new(cx + r * 0.65, cy + r * 0.9),
                )
                .add_stop(
                    0.0,
                    Color {
                        a: if state.hovered { 0.58 } else { 0.48 },
                        ..p.accent_light
                    },
                )
                .add_stop(0.55, Color { a: 0.38, ..p.accent })
                .add_stop(1.0, Color { a: 0.56, ..p.accent_deep })
            } else {
                gradient::Linear::new(
                    Point::new(cx - r * 0.65, cy - r * 0.9),
                    Point::new(cx + r * 0.65, cy + r * 0.9),
                )
                .add_stop(0.0, Color { a: 0.78, ..p.accent_light })
                .add_stop(0.55, Color { a: 0.72, ..p.accent })
                .add_stop(1.0, Color { a: 0.86, ..p.accent_deep })
            }
        } else if p.is_dark {
            gradient::Linear::new(
                Point::new(cx - r * 0.6, cy - r * 0.9),
                Point::new(cx + r * 0.6, cy + r * 0.9),
            )
            .add_stop(0.0, Color::from_rgba(0.86, 0.93, 1.0, 0.22))
            .add_stop(1.0, Color::from_rgba(0.45, 0.62, 0.82, 0.16))
        } else {
            gradient::Linear::new(
                Point::new(cx - r * 0.6, cy - r * 0.9),
                Point::new(cx + r * 0.6, cy + r * 0.9),
            )
            .add_stop(0.0, Color::from_rgba(1.0, 1.0, 1.0, 0.92))
            .add_stop(1.0, Color::from_rgba(0.80, 0.88, 0.98, 0.78))
        };
        frame.fill(&sphere, body_grad);

        // 3. True Fresnel inner edge glow rings (brightest right at circumference, clear in center!)
        if vi {
            for (inset, width, alpha) in [
                (4.2, 4.0, 0.10),
                (2.4, 2.6, 0.20),
                (1.1, 1.8, 0.36),
            ] {
                let ring = Path::circle(center, (r - inset).max(4.0));
                frame.stroke(
                    &ring,
                    Stroke::default()
                        .with_color(Color { a: alpha, ..p.accent_light })
                        .with_width(width),
                );
            }
        }

        // 4. Crisp top-lit Fresnel glass rim stroke (bright ice-white at top, luminous cyan at bottom)
        let rim_grad = if vi {
            gradient::Linear::new(Point::new(cx, cy - r), Point::new(cx, cy + r))
                .add_stop(0.0, Color::from_rgba(0.95, 0.99, 1.0, 0.92))
                .add_stop(0.5, Color { a: 0.68, ..p.accent_light })
                .add_stop(1.0, Color { a: 0.80, ..p.accent_glow })
        } else {
            gradient::Linear::new(Point::new(cx, cy - r), Point::new(cx, cy + r))
                .add_stop(0.0, Color::from_rgba(1.0, 1.0, 1.0, 0.65))
                .add_stop(1.0, Color::from_rgba(0.80, 0.90, 1.0, 0.26))
        };
        let mut rim_stroke = Stroke::default().with_width(1.65);
        rim_stroke.style = canvas::Style::Gradient(rim_grad.into());
        frame.stroke(&sphere, rim_stroke);

        // 5. Bold pure white "VI" / frosted "EN"
        let label_color = if vi { Color::WHITE } else { p.text_primary };
        frame.fill_text(Text {
            content: if vi { "VI".to_string() } else { "EN".to_string() },
            position: Point::new(cx, cy + 0.5),
            color: label_color,
            size: 25.5.into(),
            font: Font {
                weight: iced::font::Weight::Bold,
                ..Font::with_name("Segoe UI")
            },
            align_x: alignment::Horizontal::Center.into(),
            align_y: alignment::Vertical::Center,
            ..Text::default()
        });

        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        _state: &Self::State,
        bounds: Rectangle,
        cursor: iced::mouse::Cursor,
    ) -> iced::mouse::Interaction {
        if cursor.is_over(bounds) {
            iced::mouse::Interaction::Pointer
        } else {
            iced::mouse::Interaction::default()
        }
    }
}

pub fn liquid_vi_orb<'a, Message: Clone + 'static>(
    vietnamese_enabled: bool,
    palette: PaletteTokens,
    on_press: Message,
) -> Element<'a, Message> {
    let orb = Canvas::new(LiquidViOrb {
        vietnamese_enabled,
        palette,
        on_press,
    })
    .width(Length::Fixed(72.0))
    .height(Length::Fixed(72.0));

    let glow_shadow = if vietnamese_enabled && !palette.is_lite {
        iced::Shadow {
            color: Color {
                a: if palette.is_dark { 0.56 } else { 0.34 },
                ..palette.accent_glow
            },
            offset: iced::Vector::ZERO,
            blur_radius: 24.0,
        }
    } else {
        iced::Shadow::default()
    };

    // True hardware GPU Gaussian SDF glow (zero stepped rings!)
    container(orb)
        .width(Length::Fixed(72.0))
        .height(Length::Fixed(72.0))
        .style(move |_| container::Style {
            border: iced::Border {
                radius: 999.0.into(),
                ..iced::Border::default()
            },
            shadow: glow_shadow,
            ..container::Style::default()
        })
        .into()
}

/* ============================================================================
   Fresnel Crystal Luminous Circular Glass Icon Orb (Smart EN / Per-App / HUD / Game)
   ============================================================================ */

struct LuminousOrbBackdrop {
    tint: Color,
    active: bool,
    is_dark: bool,
}

impl<Message> canvas::Program<Message> for LuminousOrbBackdrop {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let cx = bounds.width * 0.5;
        let cy = bounds.height * 0.5;
        let r = (bounds.width.min(bounds.height) * 0.5) - 1.5;
        let center = Point::new(cx, cy);

        // Translucent frosted crystal glass sphere (silky Gaussian glow rendered by container Shadow!)
        let circle = Path::circle(center, r);
        let fill = if self.active {
            let top = blend_white(self.tint, 0.32);
            gradient::Linear::new(Point::new(cx - r, cy - r), Point::new(cx + r, cy + r))
                .add_stop(
                    0.0,
                    Color {
                        a: if self.is_dark { 0.62 } else { 0.88 },
                        ..top
                    },
                )
                .add_stop(
                    1.0,
                    Color {
                        a: if self.is_dark { 0.38 } else { 0.72 },
                        ..self.tint
                    },
                )
        } else if self.is_dark {
            gradient::Linear::new(Point::new(cx - r, cy - r), Point::new(cx + r, cy + r))
                .add_stop(0.0, Color::from_rgba(0.86, 0.93, 1.0, 0.22))
                .add_stop(1.0, Color::from_rgba(0.62, 0.74, 0.90, 0.10))
        } else {
            gradient::Linear::new(Point::new(cx - r, cy - r), Point::new(cx + r, cy + r))
                .add_stop(0.0, Color::from_rgba(1.0, 1.0, 1.0, 0.94))
                .add_stop(1.0, Color::from_rgba(0.82, 0.88, 0.96, 0.74))
        };
        frame.fill(&circle, fill);

        // Fresnel glass perimeter highlight
        let rim = if self.active {
            Color::from_rgba(1.0, 1.0, 1.0, if self.is_dark { 0.68 } else { 0.74 })
        } else if self.is_dark {
            Color::from_rgba(0.88, 0.94, 1.0, 0.28)
        } else {
            Color::from_rgba(1.0, 1.0, 1.0, 0.95)
        };
        frame.stroke(&circle, Stroke::default().with_color(rim).with_width(1.25));

        vec![frame.into_geometry()]
    }
}

pub fn luminous_icon_orb<'a, Message: 'static>(
    kind: IconKind,
    tint: Color,
    active: bool,
    palette: PaletteTokens,
) -> Element<'a, Message> {
    let icon_color = if active {
        Color::WHITE
    } else if palette.is_dark {
        Color::from_rgba(0.92, 0.96, 1.0, 0.84)
    } else {
        palette.text_secondary
    };
    let bg = Canvas::new(LuminousOrbBackdrop {
        tint,
        active,
        is_dark: palette.is_dark,
    })
    .width(Length::Fixed(40.0))
    .height(Length::Fixed(40.0));

    let fg = container(icon(kind, 18.0, icon_color))
        .width(Length::Fixed(40.0))
        .height(Length::Fixed(40.0))
        .align_x(Alignment::Center)
        .align_y(Alignment::Center);

    let glow = if active && !palette.is_lite {
        iced::Shadow {
            color: Color {
                a: if palette.is_dark { 0.58 } else { 0.32 },
                ..tint
            },
            offset: iced::Vector::ZERO,
            blur_radius: 18.0,
        }
    } else {
        iced::Shadow::default()
    };

    container(
        stack![bg, fg]
            .width(Length::Fixed(40.0))
            .height(Length::Fixed(40.0)),
    )
    .width(Length::Fixed(40.0))
    .height(Length::Fixed(40.0))
    .style(move |_| container::Style {
        border: iced::Border {
            radius: 999.0.into(),
            ..iced::Border::default()
        },
        shadow: glow,
        ..container::Style::default()
    })
    .into()
}

/* ============================================================================
   Glowing Frosted Glass Brand Emblem (`M`) for Floating Rail & About Card
   ============================================================================ */

pub struct LiquidBrandEmblem {
    pub palette: PaletteTokens,
}

impl<Message> canvas::Program<Message> for LiquidBrandEmblem {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let s = bounds.width.min(bounds.height);
        let p = self.palette;

        let outer = Path::new(|b| {
            b.rounded_rectangle(Point::ORIGIN, Size::new(s, s), (s * 0.28).into());
        });
        let grad = gradient::Linear::new(Point::ORIGIN, Point::new(s, s))
            .add_stop(0.0, p.accent_light)
            .add_stop(0.55, p.accent)
            .add_stop(1.0, p.accent_deep);
        frame.fill(&outer, grad);

        frame.stroke(
            &outer,
            Stroke::default()
                .with_color(Color::from_rgba(1.0, 1.0, 1.0, 0.56))
                .with_width(1.2),
        );

        frame.fill_text(Text {
            content: "M".to_string(),
            position: Point::new(s * 0.5, s * 0.52),
            color: Color::WHITE,
            size: (s * 0.52).into(),
            font: Font {
                weight: iced::font::Weight::Bold,
                ..Font::with_name("Segoe UI")
            },
            align_x: alignment::Horizontal::Center.into(),
            align_y: alignment::Vertical::Center,
            ..Text::default()
        });

        vec![frame.into_geometry()]
    }
}

pub fn brand_emblem<'a, Message: 'static>(
    palette: PaletteTokens,
    size: f32,
) -> Element<'a, Message> {
    Canvas::new(LiquidBrandEmblem { palette })
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .into()
}

fn blend_white(c: Color, factor: f32) -> Color {
    Color {
        r: c.r + (1.0 - c.r) * factor,
        g: c.g + (1.0 - c.g) * factor,
        b: c.b + (1.0 - c.b) * factor,
        a: c.a,
    }
}
