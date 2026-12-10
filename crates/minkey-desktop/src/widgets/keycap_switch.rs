use iced::widget::canvas::{self, Frame, Geometry, Path, Stroke, Text};
use iced::widget::Canvas;
use iced::{Color, Element, Font, Length, Point, Rectangle, Renderer, Size, Theme, alignment};

use crate::theme::PaletteTokens;

/// Sculptural 3D tactile mechanical keycap button (`VI` / `EN`) — signature centerpiece of Concept 1.
pub struct TactileKeycap<Message> {
    pub vietnamese_enabled: bool,
    pub palette: PaletteTokens,
    pub on_press: Message,
}

#[derive(Default)]
pub struct KeycapState {
    hovered: bool,
    pressed: bool,
}

impl<Message: Clone + 'static> canvas::Program<Message> for TactileKeycap<Message> {
    type State = KeycapState;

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
        let w = bounds.width;
        let h = bounds.height;
        let p = self.palette;
        let vi = self.vietnamese_enabled;

        let press_offset = if state.pressed { 2.0 } else { 0.0 };

        // Base colors for sculpted keycap body vs raised top dish
        let (base_col, top_col, rim_col, label_col) = if vi {
            let base = p.accent_deep;
            let top = if state.hovered {
                p.accent_light
            } else {
                p.accent
            };
            (base, top, Color::from_rgba(1.0, 1.0, 1.0, 0.34), Color::WHITE)
        } else if p.is_dark {
            (
                Color::from_rgb8(28, 31, 39),
                if state.hovered {
                    Color::from_rgb8(50, 55, 68)
                } else {
                    Color::from_rgb8(42, 46, 57)
                },
                Color::from_rgba(1.0, 1.0, 1.0, 0.14),
                p.text_primary,
            )
        } else {
            (
                Color::from_rgb8(203, 210, 222),
                if state.hovered {
                    Color::from_rgb8(238, 241, 246)
                } else {
                    Color::from_rgb8(228, 232, 240)
                },
                Color::from_rgba(1.0, 1.0, 1.0, 0.72),
                p.text_primary,
            )
        };

        // 1. Subtle recessed ambient drop under the keycap (Quality mode only)
        if !p.is_lite {
            let shadow_path = rounded_rect(Point::new(2.0, 5.0), Size::new(w - 4.0, h - 5.0), 15.0);
            frame.fill(
                &shadow_path,
                Color::from_rgba(0.0, 0.0, 0.0, if p.is_dark { 0.42 } else { 0.16 }),
            );
        }

        // 2. Outer beveled keycap skirt (creates physical 3D mechanical keycap thickness)
        let skirt = rounded_rect(
            Point::new(1.0, 1.0 + press_offset * 0.5),
            Size::new(w - 2.0, h - 3.0 - press_offset * 0.5),
            16.0,
        );
        frame.fill(&skirt, base_col);
        frame.stroke(
            &skirt,
            Stroke::default()
                .with_color(Color::from_rgba(0.0, 0.0, 0.0, if p.is_dark { 0.35 } else { 0.14 }))
                .with_width(1.0),
        );

        // 3. Raised sculpted keycap top dish (slightly offset upward for physical overhead light angle)
        let inset_x = 5.5;
        let inset_top = 3.5 + press_offset;
        let dish_h = (h - 14.5 - press_offset * 0.4).max(20.0);
        let dish = rounded_rect(
            Point::new(inset_x, inset_top),
            Size::new(w - inset_x * 2.0, dish_h),
            11.5,
        );
        frame.fill(&dish, top_col);

        // 4. Crisp specular bevel rim on top dish
        frame.stroke(
            &dish,
            Stroke::default().with_color(rim_col).with_width(1.2),
        );

        // 5. Crisp bold centered monogram ("VI" or "EN")
        frame.fill_text(Text {
            content: if vi { "VI".to_string() } else { "EN".to_string() },
            position: Point::new(w * 0.5, inset_top + dish_h * 0.5),
            color: label_col,
            size: 26.0.into(),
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

pub fn tactile_keycap_vi<'a, Message: Clone + 'static>(
    vietnamese_enabled: bool,
    palette: PaletteTokens,
    on_press: Message,
) -> Element<'a, Message> {
    Canvas::new(TactileKeycap {
        vietnamese_enabled,
        palette,
        on_press,
    })
    .width(Length::Fixed(78.0))
    .height(Length::Fixed(78.0))
    .into()
}

/// Minimalist brand keycap emblem `M` for the titlebar & About card.
pub struct BrandEmblem {
    pub palette: PaletteTokens,
}

impl<Message> canvas::Program<Message> for BrandEmblem {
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

        let outer = rounded_rect(Point::ORIGIN, Size::new(s, s), s * 0.27);
        frame.fill(&outer, p.accent);
        frame.stroke(
            &outer,
            Stroke::default()
                .with_color(Color::from_rgba(1.0, 1.0, 1.0, 0.22))
                .with_width(1.0),
        );

        let inner_pad = s * 0.16;
        let inner = rounded_rect(
            Point::new(inner_pad, inner_pad),
            Size::new(s - inner_pad * 2.0, s - inner_pad * 2.0),
            s * 0.16,
        );
        frame.fill(&inner, Color::from_rgba(1.0, 1.0, 1.0, 0.18));

        frame.fill_text(Text {
            content: "M".to_string(),
            position: Point::new(s * 0.5, s * 0.51),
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

pub fn brand_emblem<'a, Message: 'static>(palette: PaletteTokens, size: f32) -> Element<'a, Message> {
    Canvas::new(BrandEmblem { palette })
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .into()
}

fn rounded_rect(origin: Point, size: Size, radius: f32) -> Path {
    Path::new(|b| {
        b.rounded_rectangle(origin, size, radius.into());
    })
}
