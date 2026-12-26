use iced::advanced::widget::{Id, Operation, Tree, operation::Scrollable};
use iced::advanced::{Clipboard, Layout, Shell, Widget, mouse};
use iced::{Element, Event, Point, Rectangle, Task, Vector};

const PIXELS_PER_STEP: f32 = 60.0;

pub struct ContextArea<'a, Message> {
    content: Element<'a, Message>,
    on_right_press: Box<dyn Fn(Point) -> Message + 'a>,
    on_zoom: Option<Box<dyn Fn(i8) -> Message + 'a>>,
}

#[derive(Default)]
struct ZoomState {
    modifiers: iced::keyboard::Modifiers,
    pixels: f32,
}

impl ZoomState {
    fn step(&mut self, delta: mouse::ScrollDelta) -> i8 {
        match delta {
            mouse::ScrollDelta::Lines { y: 0.0, .. } => 0,
            mouse::ScrollDelta::Lines { y, .. } => y.signum() as i8,
            mouse::ScrollDelta::Pixels { y, .. } => {
                self.pixels += y;
                let whole = (self.pixels / PIXELS_PER_STEP).trunc();
                self.pixels -= whole * PIXELS_PER_STEP;
                whole.clamp(-1.0, 1.0) as i8
            }
        }
    }
}

pub fn context_area<'a, Message>(
    content: impl Into<Element<'a, Message>>, on_right_press: impl Fn(Point) -> Message + 'a,
) -> ContextArea<'a, Message> {
    ContextArea { content: content.into(), on_right_press: Box::new(on_right_press), on_zoom: None }
}

impl<'a, Message> ContextArea<'a, Message> {
    #[must_use]
    pub fn on_zoom(mut self, on_zoom: impl Fn(i8) -> Message + 'a) -> Self {
        self.on_zoom = Some(Box::new(on_zoom));
        self
    }
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for ContextArea<'_, Message> {
    fn tag(&self) -> iced::advanced::widget::tree::Tag {
        iced::advanced::widget::tree::Tag::of::<ZoomState>()
    }

    fn state(&self) -> iced::advanced::widget::tree::State {
        iced::advanced::widget::tree::State::new(ZoomState::default())
    }

    forward!(content: children, diff, size, layout, operate, mouse_interaction, draw, overlay<Message>);

    fn update(
        &mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor,
        renderer: &iced::Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, viewport: &Rectangle,
    ) {
        let zoom = tree.state.downcast_mut::<ZoomState>();
        if let Event::Keyboard(iced::keyboard::Event::ModifiersChanged(modifiers)) = event {
            zoom.modifiers = *modifiers;
        }
        if let (Some(on_zoom), Event::Mouse(mouse::Event::WheelScrolled { delta })) = (&self.on_zoom, event)
            && zoom.modifiers.command()
            && cursor.is_over(layout.bounds())
        {
            let step = zoom.step(*delta);
            if step != 0 {
                shell.publish(on_zoom(step));
            }
            shell.capture_event();
            return;
        }
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        if let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) = event
            && let Some(position) = cursor.position_over(layout.bounds())
        {
            shell.publish((self.on_right_press)(position));
        }
    }
}

impl<'a, Message: 'a> From<ContextArea<'a, Message>> for Element<'a, Message> {
    fn from(area: ContextArea<'a, Message>) -> Self {
        Element::new(area)
    }
}

struct Reveal {
    target: Id,
    top: f32,
    bottom: f32,
}

impl<T> Operation<T> for Reveal {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        operate(self);
    }

    fn scrollable(
        &mut self, id: Option<&Id>, bounds: Rectangle, _content_bounds: Rectangle, translation: Vector,
        state: &mut dyn Scrollable,
    ) {
        if id != Some(&self.target) {
            return;
        }
        scroll_into(state, bounds, translation, self.top, self.bottom);
    }
}

pub(super) fn scroll_into(state: &mut dyn Scrollable, bounds: Rectangle, translation: Vector, top: f32, bottom: f32) {
    let offset = translation.y;
    let target = if top < offset {
        top
    } else if bottom > offset + bounds.height {
        bottom - bounds.height
    } else {
        return;
    };
    state.scroll_to(iced::widget::scrollable::AbsoluteOffset { x: None, y: Some(target.max(0.0)) });
}

pub fn reveal<T: Send + 'static>(target: Id, top: f32, bottom: f32) -> Task<T> {
    iced::advanced::widget::operate(Reveal { target, top, bottom })
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::Size;
    use iced::advanced::layout;
    use iced::widget::{Space, mouse_area};

    #[test]
    fn a_touchpad_zooms_a_step_only_after_enough_travel() {
        let mut zoom = ZoomState::default();
        let pixels = |y: f32| mouse::ScrollDelta::Pixels { x: 0.0, y };
        assert_eq!(zoom.step(pixels(5.0)), 0);
        assert_eq!(zoom.step(pixels(55.0)), 1);
        assert_eq!(zoom.step(pixels(-59.0)), 0);
        assert_eq!(zoom.step(pixels(-1.0)), -1);
        assert_eq!(zoom.step(mouse::ScrollDelta::Lines { x: 1.0, y: 0.0 }), 0, "a sideways wheel does not zoom");
        assert_eq!(zoom.step(mouse::ScrollDelta::Lines { x: 0.0, y: -1.0 }), -1);
    }

    #[test]
    fn right_press_reaches_context_area_after_child_captures_it() {
        let child = mouse_area(Space::new().width(100).height(100)).on_right_press(1);
        let mut element: Element<'_, u8> = context_area(child, |_| 2).into();
        let mut tree = Tree::new(&element);
        let renderer =
            iced::Renderer::Secondary(iced_tiny_skia::Renderer::new(iced::Font::DEFAULT, iced::Pixels(14.0)));
        let node = element.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, Size::new(100.0, 100.0)),
        );
        let mut messages = Vec::new();
        let mut shell = Shell::new(&mut messages);
        element.as_widget_mut().update(
            &mut tree,
            &Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)),
            Layout::new(&node),
            mouse::Cursor::Available(Point::new(20.0, 20.0)),
            &renderer,
            &mut iced::advanced::clipboard::Null,
            &mut shell,
            &Rectangle::with_size(Size::new(100.0, 100.0)),
        );
        assert_eq!(messages, [1, 2]);
    }
}
