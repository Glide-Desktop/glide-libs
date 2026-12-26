use std::fmt::Display;
use std::time::{Duration, Instant};

use glide_iced::Paint;
use glide_iced::style::{self, R2, SP1, SP2, SP3};
use glide_iced::widgets;
use glide_theme::{TextStyle, component};
use iced::advanced::layout::Layout;
use iced::advanced::widget::{Operation, Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell, input_method};
use iced::widget::text_editor;
use iced::widget::{Space, button as control, container, row, text_input};
use iced::{
    Alignment, Background, Border, Color, Element, Event, Fill, Length, Padding, Rectangle, Renderer, Theme, keyboard,
    mouse, touch, window,
};

use super::buttons::{Tone, button_style};
use super::{Icon, icon, text};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Validity {
    #[default]
    Neutral,
    Valid,
    Invalid,
}

#[must_use]
pub fn input_style(paint: &Paint, status: text_input::Status) -> text_input::Style {
    let mut style = style::field(paint, status);
    style.background = Background::Color(Color::TRANSPARENT);
    style.border = Border::default();
    if status == text_input::Status::Disabled {
        style.value = paint.fg_4();
    }
    style
}

const BLINKING: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy)]
pub(super) struct Rest {
    created: Instant,
    active: Instant,
}

impl Default for Rest {
    fn default() -> Self {
        let now = Instant::now();
        Self { created: now, active: now }
    }
}

impl Rest {
    pub(super) fn wake(&mut self) {
        self.active = Instant::now();
    }

    pub(super) fn still(&mut self, event: &Event) -> Option<Event> {
        match event {
            Event::Keyboard(keyboard::Event::KeyPressed { .. })
            | Event::InputMethod(input_method::Event::Commit(_))
            | Event::Mouse(mouse::Event::ButtonPressed(_))
            | Event::Touch(touch::Event::FingerPressed { .. })
            | Event::Window(window::Event::Focused) => self.wake(),
            Event::InputMethod(input_method::Event::Preedit(typed, _)) if !typed.is_empty() => self.wake(),
            Event::Window(window::Event::RedrawRequested(now))
                if now.saturating_duration_since(self.active) >= BLINKING =>
            {
                return Some(Event::Window(window::Event::RedrawRequested(self.created)));
            }
            _ => {}
        }
        None
    }
}

struct Resting<'a, M> {
    content: Element<'a, M>,
}

#[must_use]
pub fn resting_caret<'a, M: 'a>(input: impl Into<Element<'a, M>>) -> Element<'a, M> {
    Element::new(Resting { content: input.into() })
}

impl<M> Widget<M, Theme, Renderer> for Resting<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Rest>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Rest::default())
    }

    forward!(content: children, diff, size, size_hint, layout, draw, mouse_interaction, overlay<M>);

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        tree.state.downcast_mut::<Rest>().wake();
        self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &Renderer,
        clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, M>, viewport: &Rectangle,
    ) {
        let still = tree.state.downcast_mut::<Rest>().still(event);
        let before = shell.redraw_request();
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            still.as_ref().unwrap_or(event),
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        if still.is_some() {
            Shell::replace_redraw_request(shell, before);
        }
    }
}

fn styled<'a, M: Clone + 'a>(paint: &Paint, input: text_input::TextInput<'a, M>) -> Element<'a, M> {
    let paint = *paint;
    resting_caret(
        input
            .size(TextStyle::BODY.size_px)
            .padding(Padding::from([SP1, 0.0]))
            .style(move |_, status| input_style(&paint, status)),
    )
}

fn well<'a, M: 'a>(paint: &Paint, content: impl Into<Element<'a, M>>, validity: Validity) -> Element<'a, M> {
    let inner =
        container(content).height(component::CONTROL).padding(Padding::from([0.0, SP3])).center_y(component::CONTROL);
    match validity {
        Validity::Neutral => widgets::field(inner, paint),
        Validity::Valid => widgets::tinted_field(inner, paint, paint.ok(), paint.ok_soft()),
        Validity::Invalid => widgets::tinted_field(inner, paint, paint.danger(), paint.danger_soft()),
    }
}

#[must_use]
pub fn field<'a, M: Clone + 'a>(paint: &Paint, input: text_input::TextInput<'a, M>) -> Element<'a, M> {
    well(paint, styled(paint, input), Validity::Neutral)
}

#[must_use]
pub fn field_with<'a, M: Clone + 'a>(
    paint: &Paint, lead: Option<Element<'a, M>>, input: text_input::TextInput<'a, M>, trailing: Vec<Element<'a, M>>,
) -> Element<'a, M> {
    let mut content = row![].spacing(SP2).align_y(Alignment::Center);
    if let Some(lead) = lead {
        content = content.push(lead);
    }
    content = content.push(styled(paint, input));
    for element in trailing {
        content = content.push(element);
    }
    well(paint, content, Validity::Neutral)
}

#[must_use]
pub fn inline_style(paint: &Paint, status: text_input::Status) -> text_input::Style {
    let border = match status {
        text_input::Status::Focused { .. } => paint.acc_bg(),
        text_input::Status::Hovered => paint.fill_3(),
        text_input::Status::Active | text_input::Status::Disabled => paint.line_2(),
    };
    text_input::Style {
        background: Background::Color(paint.view_bg()),
        border: Border { color: border, width: 1.0, radius: R2.into() },
        ..style::field(paint, status)
    }
}

#[must_use]
pub fn inline_field<'a, M: Clone + 'a>(
    paint: &Paint, input: text_input::TextInput<'a, M>, style: TextStyle,
) -> Element<'a, M> {
    let tokens = *paint;
    let input = input
        .size(style.size_px)
        .padding(Padding::from([1.0, SP1]))
        .style(move |_, status| input_style(&tokens, status));
    widgets::field(resting_caret(input), paint)
}

#[must_use]
pub fn validated_field<'a, M: Clone + 'a>(
    paint: &Paint, input: text_input::TextInput<'a, M>, validity: Validity,
) -> Element<'a, M> {
    well(paint, styled(paint, input), validity)
}

#[must_use]
pub fn text_field<'a, M: Clone + 'a>(
    paint: &Paint, placeholder: &str, value: &str, on_input: impl Fn(String) -> M + 'a,
) -> Element<'a, M> {
    field(paint, text_input(placeholder, value).on_input(on_input))
}

fn trailing<'a, M: Clone + 'a>(paint: &Paint, glyph: Icon, message: M) -> Element<'a, M> {
    trailing_sized(paint, glyph, 12.0, 22.0, message)
}

fn trailing_sized<'a, M: Clone + 'a>(
    paint: &Paint, glyph: Icon, side: f32, box_side: f32, message: M,
) -> Element<'a, M> {
    let paint = *paint;
    let control = control(container(icon(glyph, side, paint.fg_2())).center(Fill))
        .on_press(message)
        .width(box_side)
        .height(box_side)
        .padding(0);
    widgets::button(control, move |status| {
        let mut style = button_style(&paint, Tone::Ghost, status);
        style.border.radius = glide_theme::shape::R_ROUND.into();
        style
    })
}

#[must_use]
pub fn search_field<'a, M: Clone + 'a>(
    paint: &Paint, placeholder: &str, value: &str, on_input: impl Fn(String) -> M + 'a, on_clear: M,
) -> Element<'a, M> {
    let clear = (!value.is_empty()).then_some(on_clear);
    search_input(paint, text_input(placeholder, value).on_input(on_input), clear, "")
}

#[must_use]
pub fn search_input<'a, M: Clone + 'a>(
    paint: &Paint, input: text_input::TextInput<'a, M>, on_clear: Option<M>, clear_label: &'a str,
) -> Element<'a, M> {
    hinted_search_input(paint, input, on_clear, clear_label, None)
}

#[must_use]
pub fn hinted_search_input<'a, M: Clone + 'a>(
    paint: &Paint, input: text_input::TextInput<'a, M>, on_clear: Option<M>, clear_label: &'a str,
    hint: Option<Element<'a, M>>,
) -> Element<'a, M> {
    sized_search_input(paint, input, on_clear, clear_label, hint, component::CONTROL, SP3)
}

#[must_use]
pub fn sized_search_input<'a, M: Clone + 'a>(
    paint: &Paint, input: text_input::TextInput<'a, M>, on_clear: Option<M>, clear_label: &'a str,
    hint: Option<Element<'a, M>>, height: f32, inset: f32,
) -> Element<'a, M> {
    let lead = icon(Icon::Search, 14.0, paint.fg_3());
    let mut content = row![lead, styled(paint, input)].spacing(SP2).align_y(Alignment::Center);
    if let Some(on_clear) = on_clear {
        content = content.push(super::tooltip(paint, trailing(paint, Icon::Close, on_clear), clear_label));
    } else if let Some(hint) = hint {
        content = content.push(hint);
    }
    let inner = container(content).height(height).padding(Padding::from([0.0, inset])).center_y(height);
    widgets::search_field(inner, paint)
}

#[must_use]
pub fn password_field<'a, M: Clone + 'a>(
    paint: &Paint, placeholder: &str, value: &str, revealed: bool, on_input: impl Fn(String) -> M + 'a, on_reveal: M,
) -> Element<'a, M> {
    secret_input(paint, text_input(placeholder, value).on_input(on_input), revealed, on_reveal, Validity::Neutral)
}

#[must_use]
pub fn secret_input<'a, M: Clone + 'a>(
    paint: &Paint, input: text_input::TextInput<'a, M>, revealed: bool, on_reveal: M, validity: Validity,
) -> Element<'a, M> {
    secret_input_with(paint, input, revealed, on_reveal, validity, Vec::new())
}

#[must_use]
pub fn secret_input_with<'a, M: Clone + 'a>(
    paint: &Paint, input: text_input::TextInput<'a, M>, revealed: bool, on_reveal: M, validity: Validity,
    trailing: Vec<Element<'a, M>>,
) -> Element<'a, M> {
    let input = styled(paint, input.secure(!revealed));
    let glyph = if revealed { Icon::EyeOff } else { Icon::Eye };
    let mut content =
        row![input, trailing_sized(paint, glyph, 16.0, 28.0, on_reveal)].spacing(SP2).align_y(Alignment::Center);
    for element in trailing {
        content = content.push(element);
    }
    well(paint, content, validity)
}

#[must_use]
pub fn text_area_style(paint: &Paint, status: text_editor::Status) -> text_editor::Style {
    let border = match status {
        text_editor::Status::Focused { .. } => paint.acc_bg(),
        text_editor::Status::Hovered => paint.fill_3(),
        _ => paint.line_2(),
    };
    text_editor::Style {
        background: Background::Color(paint.view_bg()),
        border: Border { color: border, width: 1.0, radius: R2.into() },
        placeholder: paint.fg_3(),
        value: if status == text_editor::Status::Disabled { paint.fg_4() } else { paint.fg_1() },
        selection: paint.acc_soft(),
    }
}

#[must_use]
pub fn bare_text_area_style(paint: &Paint, status: text_editor::Status) -> text_editor::Style {
    text_editor::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border::default(),
        placeholder: paint.fg_4(),
        value: if status == text_editor::Status::Disabled { paint.fg_4() } else { paint.fg_1() },
        selection: paint.acc_soft(),
    }
}

#[must_use]
pub fn stepper<'a, T: Copy + PartialOrd + Display + 'a, M: Clone + 'a>(
    paint: &Paint, value: T, previous: Option<T>, next: Option<T>, on_change: impl Fn(T) -> M,
) -> Element<'a, M> {
    let paint = *paint;
    let step = |glyph: &'a str, target: Option<T>| {
        let control = control(container(text(glyph, TextStyle::HEAD)).center(Fill))
            .on_press_maybe(target.map(&on_change))
            .width(component::SMALL_CONTROL)
            .height(component::SMALL_CONTROL)
            .padding(0);
        widgets::button(control, move |status| button_style(&paint, Tone::Ghost, status))
    };
    container(
        row![
            step("−", previous),
            container(text(value.to_string(), TextStyle::NUM)).center_x(Length::Fixed(44.0)),
            step("+", next),
            Space::new().width(0)
        ]
        .align_y(Alignment::Center),
    )
    .padding(3)
    .style(move |_| container::Style {
        border: Border { color: paint.line(), width: 1.0, radius: R2.into() },
        ..style::rounded(paint.fill_1(), R2)
    })
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::advanced::layout::Limits;
    use iced::advanced::widget::operation;
    use iced::window::RedrawRequest;

    #[test]
    fn a_caret_blinks_after_input_and_rests_ten_seconds_later() {
        let mut element: Element<'_, String> =
            resting_caret(text_input("", "text").id("name").on_input(std::convert::identity));
        let mut tree = Tree::new(&element);
        let renderer = Renderer::Secondary(iced_tiny_skia::Renderer::new(iced::Font::DEFAULT, iced::Pixels(14.0)));
        let bounds = Rectangle::with_size(iced::Size::new(200.0, 40.0));
        let node = element.as_widget_mut().layout(&mut tree, &renderer, &Limits::new(iced::Size::ZERO, bounds.size()));
        let mut focus = operation::focusable::focus::<()>("name".into());
        element.as_widget_mut().operate(
            &mut tree,
            Layout::new(&node),
            &renderer,
            &mut operation::black_box(&mut focus),
        );
        let mut send = |event: Event, before: Option<Instant>| {
            let mut messages = Vec::new();
            let mut shell = Shell::new(&mut messages);
            if let Some(before) = before {
                shell.request_redraw_at(before);
            }
            element.as_widget_mut().update(
                &mut tree,
                &event,
                Layout::new(&node),
                mouse::Cursor::Unavailable,
                &renderer,
                &mut iced::advanced::clipboard::Null,
                &mut shell,
                &bounds,
            );
            shell.redraw_request()
        };
        let redraw = |at: Instant| Event::Window(window::Event::RedrawRequested(at));
        let now = Instant::now();
        assert!(matches!(send(redraw(now), None), RedrawRequest::At(_)), "the caret blinks right after the focus");
        let later = now + BLINKING + Duration::from_secs(1);
        assert_eq!(send(redraw(later), None), RedrawRequest::Wait, "and asks for nothing once it rests");
        let spinner = later + Duration::from_millis(33);
        assert_eq!(send(redraw(later), Some(spinner)), RedrawRequest::At(spinner), "other timed redraws are kept");
        send(Event::Window(window::Event::Unfocused), None);
        assert_eq!(send(redraw(now), None), RedrawRequest::Wait, "no blinking in an unfocused window");
        send(Event::Window(window::Event::Focused), None);
        assert!(matches!(send(redraw(Instant::now()), None), RedrawRequest::At(_)));
    }
}
