//! The design system's components for GPUI, built from component tokens only. Same names and
//! anatomy as `design-system/src/css/components.css`.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Div, ElementId, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement,
    Pixels, SharedString, StatefulInteractiveElement, Styled, div, px,
};

use super::fonts::{DISPLAY, SANS};
use super::icons::icon;
use super::motion::Motion;
use super::tokens::{Theme, Tok};

/// Applies a text style (`label`, `body`, `caption`, ...) the way the `.t-*` classes do.
pub trait TextStyled: Styled + Sized {
    fn t(self, th: &Theme, name: &str) -> Self {
        let s = th.text(name);
        self.font_family(if s.display { DISPLAY } else { SANS })
            .text_size(px(s.size))
            .line_height(px(s.line))
            .font_weight(FontWeight(s.weight))
    }
}
impl<T: Styled> TextStyled for T {}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    Primary,
    Secondary,
    Ghost,
    Outline,
}

/// `.n-btn`: pill, label size, medium weight, optional leading icon.
pub fn button(
    th: &Theme,
    m: &Motion,
    id: &'static str,
    label: impl Into<SharedString>,
    leading: Option<&str>,
    variant: Variant,
) -> AnyElement {
    let (bg, hover, press, fg, border) = match variant {
        Variant::Primary => (
            th.comp_color("button", "primary-bg"),
            th.comp_color("button", "primary-bg-hover"),
            th.comp_color("button", "primary-bg-press"),
            th.comp_color("button", "primary-fg"),
            th.comp_color("button", "primary-border"),
        ),
        Variant::Secondary => (
            th.comp_color("button", "secondary-bg"),
            th.comp_color("button", "secondary-bg-hover"),
            th.comp_color("button", "secondary-bg-press"),
            th.comp_color("button", "secondary-fg"),
            th.comp_color("button", "secondary-border"),
        ),
        Variant::Ghost => (
            gpui::transparent_black(),
            th.comp_color("button", "ghost-bg-hover"),
            th.color("bg-active"),
            th.comp_color("button", "ghost-fg"),
            gpui::transparent_black(),
        ),
        Variant::Outline => (
            gpui::transparent_black(),
            th.color("bg-hover"),
            th.color("bg-active"),
            th.color("text-primary"),
            th.comp_color("button", "outline-border"),
        ),
    };
    let size = th.comp_px("button", "icon-size");
    let mix = th.tone_mix();
    let hot = m.is_hot(id);
    let el = div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(th.comp_px("button", "gap"))
        .h(th.comp_px("button", "height-sm"))
        .px(th.comp_px("button", "padding-x-sm"))
        .rounded(th.comp_px("button", "radius"))
        .border(th.comp_px("button", "border-width"))
        .border_color(border)
        .text_color(fg)
        .t(th, "label")
        .cursor_pointer()
        .active(move |s| s.bg(press))
        .when_some(leading, |d, name| d.child(icon(name, size, fg, mix)))
        .child(label.into());
    m.bg(
        m.hoverable(el, id.into()),
        id.into(),
        if hot { hover } else { bg },
    )
}

/// Square ghost control holding one icon, as in `.n-toolbar` (`--button-radius-square`).
pub fn icon_button(
    th: &Theme,
    m: &Motion,
    id: impl Into<SharedString>,
    name: &str,
    selected: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let id: SharedString = id.into();
    let hot = m.is_hot(&id);
    let fg = if selected {
        th.color("text-primary")
    } else {
        th.color("icon-secondary")
    };
    let hover = th.comp_color("button", "ghost-bg-hover");
    let press = th.color("bg-active");
    let s = th.comp_px("button", "height-sm");
    let el = div()
        .id(ElementId::Name(id.clone()))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(s)
        .rounded(th.comp_px("button", "radius-square"))
        .border(th.border_width("thin"))
        .border_color(if selected {
            th.color("border-default")
        } else {
            gpui::transparent_black()
        })
        .cursor_pointer()
        .active(move |d| d.bg(press))
        .on_click(on_click)
        .child(icon(name, th.size("icon-sm"), fg, th.tone_mix()));
    let target = if selected {
        th.color("bg-selected")
    } else if hot {
        hover
    } else {
        gpui::transparent_black()
    };
    m.bg(m.hoverable(el, id.clone()), id, target)
}

/// `.n-tabs`: a track with a raised indicator on the selected tab.
pub fn tabs(
    th: &Theme,
    m: &Motion,
    id: &'static str,
    items: &[&'static str],
    selected: usize,
    on_select: impl Fn(usize, &mut gpui::Window, &mut gpui::App) + Clone + 'static,
) -> impl IntoElement {
    let pad = match th.comp("tabs", "padding") {
        Tok::Px(v) => px(v),
        _ => px(3.0),
    };
    div()
        .flex()
        .w_full()
        .p(pad)
        .gap(th.comp_px("tabs", "gap"))
        .rounded(th.comp_px("tabs", "radius"))
        .bg(th.comp_color("tabs", "bg"))
        .children(items.iter().enumerate().map(|(i, label)| {
            let on = i == selected;
            let key: SharedString = format!("{id}-{i}").into();
            let hot = m.is_hot(&key);
            let f = on_select.clone();
            let el = div()
                .id((id, i))
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .h(th.comp_px("tabs", "height") - pad * 2.0)
                .rounded(th.comp_px("tabs", "tab-radius"))
                .border(th.border_width("thin"))
                .t(th, "label")
                .cursor_pointer()
                .border_color(if on {
                    th.comp_color("tabs", "indicator-border")
                } else {
                    gpui::transparent_black()
                })
                .on_click(move |_, w, cx| f(i, w, cx))
                .child(*label);
            let (bg, fg) = if on {
                (
                    th.comp_color("tabs", "indicator-bg"),
                    th.comp_color("tabs", "fg-selected"),
                )
            } else if hot {
                (gpui::transparent_black(), th.comp_color("tabs", "fg-hover"))
            } else {
                (gpui::transparent_black(), th.comp_color("tabs", "fg"))
            };
            m.style(m.hoverable(el, key.clone()), key, bg, Some(fg))
        }))
}

/// A thin divider, `.n-divider`.
pub fn divider(th: &Theme) -> Div {
    div()
        .h(th.border_width("thin"))
        .w_full()
        .flex_none()
        .bg(th.color("border-subtle"))
}

/// A panel section: caption-sized heading in tertiary text, then content.
pub fn section(th: &Theme, title: &'static str, body: Vec<AnyElement>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(th.space("2"))
        .px(th.space("4"))
        .py(th.space("3"))
        .child(
            div()
                .t(th, "caption")
                .font_weight(FontWeight(th.text("label").weight))
                .text_color(th.color("text-secondary"))
                .child(title),
        )
        .children(body)
}

/// Two fields side by side on equal columns, for values that come in pairs (W and H, gap and padding).
pub fn pair(th: &Theme, a: AnyElement, b: AnyElement) -> AnyElement {
    div()
        .flex()
        .gap(th.space("2"))
        .child(a)
        .child(b)
        .into_any_element()
}

/// `.n-kbd`: a key hint.
pub fn kbd(th: &Theme, keys: &'static str) -> Div {
    div()
        .px(th.space("1-5"))
        .h(th.size("icon-lg"))
        .flex()
        .items_center()
        .rounded(th.radius("xs"))
        .border(th.border_width("thin"))
        .border_color(th.color("border-default"))
        .bg(th.color("bg-raised"))
        .t(th, "micro")
        .text_color(th.color("text-tertiary"))
        .child(keys)
}

pub fn color_swatch(th: &Theme, c: Hsla, size: Pixels) -> Div {
    div()
        .size(size)
        .flex_none()
        .rounded(th.radius("xs"))
        .border(th.border_width("thin"))
        .border_color(th.color("border-strong"))
        .bg(c)
}
