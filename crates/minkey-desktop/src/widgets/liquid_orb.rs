use std::cell::Cell;

use iced::gradient::Linear;
use iced::widget::canvas::{self, Cache, Geometry, Path, Stroke, Text, gradient};
use iced::widget::{Canvas, button, container, stack, text};
use iced::{
    Alignment, Background, Border, Color, Element, Font, Gradient, Length, Point, Radians,
    Rectangle, Renderer, Size, Theme, alignment,
};

use crate::icons::{IconKind, icon};
use crate::theme::{AccentId, PaletteTokens, glass_fill};

/* ============================================================================
   Optical Top-Lit Cut-Glass Surface Backdrop
   - Quality (wgpu): Cached Canvas with Top-Lit Fresnel vertical-gradient rim
   - Lite (tiny-skia): Single native frosted container (zero Canvas, zero Stack!)
   ============================================================================ */

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SurfaceCacheKey {
    is_dark: bool,
    accent: AccentId,
    is_rail: bool,
    radius_tenths: u32,
}

pub struct SurfaceState {
    cache: Cache,
    key: Cell<Option<SurfaceCacheKey>>,
}

impl Default for SurfaceState {
    fn default() -> Self {
        Self {
            cache: Cache::new(),
            key: Cell::new(None),
        }
    }
}

pub struct LiquidGlassSurface {
    pub palette: PaletteTokens,
    pub radius: f32,
    pub is_rail: bool,
}

impl<Message> canvas::Program<Message> for LiquidGlassSurface {
    type State = SurfaceState;

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let p = self.palette;
        let current_key = SurfaceCacheKey {
            is_dark: p.is_dark,
            accent: p.accent_id,
            is_rail: self.is_rail,
            radius_tenths: (self.radius * 10.0).round() as u32,
        };
        if state.key.get() != Some(current_key) {
            state.cache.clear();
            state.key.set(Some(current_key));
        }

        let r = self.radius;
        let is_rail = self.is_rail;
        let geom = state.cache.draw(renderer, bounds.size(), |frame| {
            let w = bounds.width;
            let h = bounds.height;

            let pane = Path::new(|b| {
                b.rounded_rectangle(
                    Point::new(0.5, 0.5),
                    Size::new((w - 1.0).max(1.0), (h - 1.0).max(1.0)),
                    r.into(),
                );
            });

            // 1. Airy translucent frosted glass diagonal gradient fill
            let fill = if is_rail {
                gradient::Linear::new(Point::new(0.0, 0.0), Point::new(w * 0.4, h))
                    .add_stop(0.0, p.bg_rail_top)
                    .add_stop(1.0, p.bg_rail_bottom)
            } else {
                gradient::Linear::new(Point::new(0.0, 0.0), Point::new(w * 0.25, h))
                    .add_stop(0.0, p.bg_glass_top)
                    .add_stop(1.0, p.bg_glass_bottom)
            };
            frame.fill(&pane, fill);

            // 2. Top-lit Fresnel specular perimeter stroke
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
        });

        vec![geom]
    }
}

/// Wraps any element in a Liquid Glass surface:
/// - Quality GPU: cached top-lit Fresnel Canvas + content stack
/// - Lite CPU (`tiny-skia`): zero-Canvas, zero-Stack native frosted container for instant 60fps switches
pub fn liquid_glass_panel<'a, Message: 'static>(
    p: PaletteTokens,
    radius: f32,
    is_rail: bool,
    content: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    if p.is_lite {
        let bg = if is_rail {
            glass_fill(p, p.bg_rail_top, p.bg_rail_bottom)
        } else {
            glass_fill(p, p.bg_glass_top, p.bg_glass_bottom)
        };
        let rim = if p.is_dark {
            Color::from_rgba(0.88, 0.95, 1.0, 0.26)
        } else {
            p.border_glass
        };
        return container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(bg),
                text_color: Some(p.text_primary),
                border: Border {
                    color: rim,
                    width: 1.0,
                    radius: radius.into(),
                },
                shadow: iced::Shadow::default(),
                snap: true,
            })
            .into();
    }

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct OrbCacheKey {
    vietnamese_enabled: bool,
    is_dark: bool,
    accent: AccentId,
    hovered: bool,
    pressed: bool,
}

pub struct OrbState {
    hovered: bool,
    pressed: bool,
    cache: Cache,
    key: Cell<Option<OrbCacheKey>>,
}

impl Default for OrbState {
    fn default() -> Self {
        Self {
            hovered: false,
            pressed: false,
            cache: Cache::new(),
            key: Cell::new(None),
        }
    }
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
            canvas::Event::Mouse(iced::mouse::Event::CursorLeft) => {
                if state.hovered || state.pressed {
                    state.hovered = false;
                    state.pressed = false;
                    state.cache.clear();
                    return Some(canvas::Action::request_redraw());
                }
            }
            canvas::Event::Mouse(iced::mouse::Event::CursorMoved { .. }) => {
                if state.hovered != inside {
                    state.hovered = inside;
                    if !inside {
                        state.pressed = false;
                    }
                    state.cache.clear();
                    return Some(canvas::Action::request_redraw());
                }
            }
            canvas::Event::Mouse(iced::mouse::Event::ButtonPressed(
                iced::mouse::Button::Left,
            )) if inside => {
                state.pressed = true;
                state.cache.clear();
                return Some(canvas::Action::request_redraw().and_capture());
            }
            canvas::Event::Mouse(iced::mouse::Event::ButtonReleased(
                iced::mouse::Button::Left,
            )) if state.pressed => {
                state.pressed = false;
                state.cache.clear();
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
        let p = self.palette;
        let vi = self.vietnamese_enabled;
        let current_key = OrbCacheKey {
            vietnamese_enabled: vi,
            is_dark: p.is_dark,
            accent: p.accent_id,
            hovered: state.hovered,
            pressed: state.pressed,
        };
        if state.key.get() != Some(current_key) {
            state.cache.clear();
            state.key.set(Some(current_key));
        }

        let hovered = state.hovered;
        let pressed = state.pressed;

        let geom = state.cache.draw(renderer, bounds.size(), |frame| {
            let cx = bounds.width * 0.5;
            let cy = bounds.height * 0.5 + if pressed { 1.0 } else { 0.0 };
            let base_r = (bounds.width.min(bounds.height) * 0.5) - 2.0;
            let r = if pressed { base_r - 1.0 } else { base_r };
            let center = Point::new(cx, cy);

            // 1. Semi-transparent crystal liquid glass interior (outer silky Gaussian aura via GPU Shadow)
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
                            a: if hovered { 0.58 } else { 0.48 },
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

            // 2. True Fresnel inner edge glow rings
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
                            .with_color(Color {
                                a: alpha,
                                ..p.accent_light
                            })
                            .with_width(width),
                    );
                }
            }

            // 3. Crisp top-lit Fresnel glass rim stroke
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

            // 4. Bold high-contrast "VI" / frosted "EN"
            let label_color = if vi {
                if p.is_dark {
                    Color::WHITE
                } else {
                    p.text_on_accent
                }
            } else {
                p.text_primary
            };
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
        });

        vec![geom]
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
    if palette.is_lite {
        // Zero-Canvas native circular Liquid Glass orb for instant `tiny-skia` CPU performance
        let vi_label_color = palette.text_on_accent;
        let label = text(if vietnamese_enabled { "VI" } else { "EN" })
            .size(25.0)
            .font(Font {
                weight: iced::font::Weight::Bold,
                ..Font::with_name("Segoe UI")
            })
            .color(if vietnamese_enabled {
                vi_label_color
            } else {
                palette.text_primary
            });

        return button(
            container(label)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .width(Length::Fixed(72.0))
        .height(Length::Fixed(72.0))
        .padding(0)
        .on_press(on_press)
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered);
            let pressed = matches!(status, button::Status::Pressed);
            let bg = if vietnamese_enabled {
                let c = if pressed {
                    if palette.is_dark {
                        palette.accent_hover
                    } else {
                        palette.accent_deep
                    }
                } else if hovered {
                    palette.accent_light
                } else {
                    palette.accent
                };
                Background::Color(Color {
                    a: if palette.is_dark { 0.92 } else { 0.96 },
                    ..c
                })
            } else if palette.is_dark {
                Background::Color(Color::from_rgba(
                    0.78,
                    0.88,
                    0.98,
                    if hovered { 0.26 } else { 0.19 },
                ))
            } else {
                Background::Color(Color::from_rgba(
                    0.94,
                    0.97,
                    1.0,
                    if hovered { 0.96 } else { 0.86 },
                ))
            };
            let rim = if vietnamese_enabled {
                Color::from_rgba(0.88, 0.97, 1.0, 0.88)
            } else if palette.is_dark {
                Color::from_rgba(0.92, 0.96, 1.0, 0.45)
            } else {
                palette.border_strong
            };
            button::Style {
                background: Some(bg),
                text_color: if vietnamese_enabled {
                    vi_label_color
                } else {
                    palette.text_primary
                },
                border: Border {
                    color: rim,
                    width: 1.75,
                    radius: 999.0.into(),
                },
                shadow: iced::Shadow::default(),
                snap: true,
            }
        })
        .into();
    }

    let orb = Canvas::new(LiquidViOrb {
        vietnamese_enabled,
        palette,
        on_press,
    })
    .width(Length::Fixed(72.0))
    .height(Length::Fixed(72.0));

    let glow_shadow = if vietnamese_enabled {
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
            border: Border {
                radius: 999.0.into(),
                ..Border::default()
            },
            shadow: glow_shadow,
            ..container::Style::default()
        })
        .into()
}

/* ============================================================================
   Fresnel Crystal Luminous Circular Glass Icon Orb (Zero Canvas & Zero Stack!)
   ============================================================================ */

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

    let bg = if active {
        let top = blend_white(tint, 0.32);
        let c_top = Color {
            a: if palette.is_dark { 0.64 } else { 0.88 },
            ..top
        };
        let c_bot = Color {
            a: if palette.is_dark { 0.40 } else { 0.72 },
            ..tint
        };
        if palette.is_lite {
            Background::Color(Color {
                a: if palette.is_dark { 0.58 } else { 0.84 },
                ..tint
            })
        } else {
            Background::Gradient(Gradient::Linear(
                Linear::new(Radians(std::f32::consts::FRAC_PI_4 * 3.0))
                    .add_stop(0.0, c_top)
                    .add_stop(1.0, c_bot),
            ))
        }
    } else if palette.is_dark {
        if palette.is_lite {
            Background::Color(Color::from_rgba(0.76, 0.85, 0.96, 0.16))
        } else {
            Background::Gradient(Gradient::Linear(
                Linear::new(Radians(std::f32::consts::FRAC_PI_4 * 3.0))
                    .add_stop(0.0, Color::from_rgba(0.86, 0.93, 1.0, 0.22))
                    .add_stop(1.0, Color::from_rgba(0.62, 0.74, 0.90, 0.10)),
            ))
        }
    } else if palette.is_lite {
        Background::Color(Color::from_rgba(0.92, 0.96, 1.0, 0.86))
    } else {
        Background::Gradient(Gradient::Linear(
            Linear::new(Radians(std::f32::consts::FRAC_PI_4 * 3.0))
                .add_stop(0.0, Color::from_rgba(1.0, 1.0, 1.0, 0.94))
                .add_stop(1.0, Color::from_rgba(0.82, 0.88, 0.96, 0.74)),
        ))
    };

    let rim = if active {
        Color::from_rgba(1.0, 1.0, 1.0, if palette.is_dark { 0.68 } else { 0.74 })
    } else if palette.is_dark {
        Color::from_rgba(0.88, 0.94, 1.0, 0.28)
    } else {
        Color::from_rgba(1.0, 1.0, 1.0, 0.95)
    };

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

    container(icon(kind, 18.0, icon_color))
        .width(Length::Fixed(40.0))
        .height(Length::Fixed(40.0))
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            background: Some(bg),
            border: Border {
                color: rim,
                width: 1.25,
                radius: 999.0.into(),
            },
            shadow: glow,
            snap: true,
            ..container::Style::default()
        })
        .into()
}

/* ============================================================================
   Glowing Frosted Glass Brand Emblem (`M`) — Pure Native Container (Zero Canvas!)
   ============================================================================ */

pub fn brand_emblem<'a, Message: 'static>(
    palette: PaletteTokens,
    size: f32,
) -> Element<'a, Message> {
    let bg = if palette.is_lite {
        Background::Color(palette.accent)
    } else {
        Background::Gradient(Gradient::Linear(
            Linear::new(Radians(std::f32::consts::FRAC_PI_4 * 3.0))
                .add_stop(0.0, palette.accent_light)
                .add_stop(0.55, palette.accent)
                .add_stop(1.0, palette.accent_deep),
        ))
    };

    container(
        text("M")
            .size(size * 0.52)
            .font(Font {
                weight: iced::font::Weight::Bold,
                ..Font::with_name("Segoe UI")
            })
            .color(palette.text_on_accent),
    )
    .width(Length::Fixed(size))
    .height(Length::Fixed(size))
    .align_x(Alignment::Center)
    .align_y(Alignment::Center)
    .style(move |_| container::Style {
        background: Some(bg),
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.56),
            width: 1.2,
            radius: (size * 0.28).into(),
        },
        shadow: iced::Shadow::default(),
        snap: true,
        ..container::Style::default()
    })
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
