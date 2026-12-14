//! State-change motion for GPUI, from the duration and easing tokens. GPUI applies hover and
//! selection styles instantly, so `Motion` remembers the colour each element last rendered with.
//! When the target changes (hover, select, theme, anything) a new generation starts an eased tween
//! from the old colour. The first render of an element is still, so nothing flashes at startup.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, Div, Hsla, IntoElement, Rgba, SharedString,
    Stateful, StatefulInteractiveElement, Styled,
};

use super::tokens::{Theme, Tok};

/// Background and text colour, tweened together.
type Pair = (Hsla, Option<Hsla>);

struct Entry {
    from: Pair,
    to: Pair,
    generation: u32,
}

#[derive(Default)]
struct Inner {
    hot: Option<SharedString>,
    entries: HashMap<SharedString, Entry>,
}

/// Shared by the studio and every element closure that renders during the frame.
#[derive(Clone)]
pub struct Motion {
    inner: Rc<RefCell<Inner>>,
    /// Re-renders the studio after a hover change.
    notify: Rc<dyn Fn(&mut App)>,
    /// `prefers-reduced-motion`: set `OMARKI_REDUCED_MOTION=1`. Durations collapse to 1ms, as the
    /// web tokens do.
    pub reduced: bool,
    dur: Duration,
    ease: Rc<dyn Fn(f32) -> f32>,
}

impl Motion {
    pub fn new(th: &Theme, notify: impl Fn(&mut App) + 'static) -> Self {
        let reduced = std::env::var_os("OMARKI_REDUCED_MOTION").is_some_and(|v| v != "0");
        Motion {
            inner: Default::default(),
            notify: Rc::new(notify),
            reduced,
            dur: if reduced {
                Duration::from_millis(1)
            } else {
                Duration::from_secs_f32(th.duration_ms("fast") / 1000.0)
            },
            ease: Rc::new(ease(th, "out")),
        }
    }

    pub fn is_hot(&self, key: &str) -> bool {
        self.inner.borrow().hot.as_deref() == Some(key)
    }

    /// Makes `el` report hover changes for `key`.
    pub fn hoverable(&self, el: Stateful<Div>, key: SharedString) -> Stateful<Div> {
        let m = self.clone();
        el.on_hover(move |on, _, cx| {
            let changed = {
                let mut i = m.inner.borrow_mut();
                let was = i.hot.as_ref() == Some(&key);
                if was != *on {
                    i.hot = if *on { Some(key.clone()) } else { None };
                    true
                } else {
                    false
                }
            };
            if changed {
                (m.notify)(cx);
            }
        })
    }

    /// Background that eases to `target` whenever the target changes.
    pub fn bg(&self, el: Stateful<Div>, key: SharedString, target: Hsla) -> AnyElement {
        self.style(el, key, target, None)
    }

    /// Background and text colour that ease to their targets whenever either changes.
    pub fn style(
        &self,
        el: Stateful<Div>,
        key: SharedString,
        bg: Hsla,
        fg: Option<Hsla>,
    ) -> AnyElement {
        let target = (bg, fg);
        let (from, generation) = {
            let mut i = self.inner.borrow_mut();
            let e = i.entries.entry(key.clone()).or_insert(Entry {
                from: target,
                to: target,
                generation: 0,
            });
            if e.to != target {
                e.from = e.to;
                e.to = target;
                e.generation += 1;
            }
            (e.from, e.generation)
        };
        let apply = move |el: Stateful<Div>, t: f32| {
            let el = el.bg(mix(from.0, bg, t));
            match (from.1, fg) {
                (Some(a), Some(b)) => el.text_color(mix(a, b, t)),
                (_, Some(b)) => el.text_color(b),
                _ => el,
            }
        };
        if generation == 0 || from == target {
            return apply(el, 1.0).into_any_element();
        }
        let ease = self.ease.clone();
        el.with_animation(
            SharedString::from(format!("{key}#{generation}")),
            Animation::new(self.dur).with_easing(move |t| ease(t)),
            apply,
        )
        .into_any_element()
    }
}

impl Motion {
    /// An element whose colour eases to `target` whenever it changes. `build` draws the element in
    /// a given colour, so colours baked into children (icons) animate too.
    pub fn tint(
        &self,
        key: SharedString,
        target: Hsla,
        build: impl Fn(Hsla) -> Stateful<Div> + 'static,
    ) -> AnyElement {
        let pair = (target, None);
        let (from, generation) = {
            let mut i = self.inner.borrow_mut();
            let e = i.entries.entry(key.clone()).or_insert(Entry {
                from: pair,
                to: pair,
                generation: 0,
            });
            if e.to != pair {
                e.from = e.to;
                e.to = pair;
                e.generation += 1;
            }
            (e.from.0, e.generation)
        };
        if generation == 0 || from == target {
            return build(target).into_any_element();
        }
        let ease = self.ease.clone();
        build(from)
            .with_animation(
                SharedString::from(format!("{key}#{generation}")),
                Animation::new(self.dur).with_easing(move |t| ease(t)),
                move |_, t| build(mix(from, target, t)),
            )
            .into_any_element()
    }
}

/// `cubic-bezier(x1, y1, x2, y2)` as an easing function, solved like the browser does.
pub fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32) -> impl Fn(f32) -> f32 + Clone {
    move |t: f32| {
        let bez = |a: f32, b: f32, s: f32| {
            let u = 1.0 - s;
            3.0 * u * u * s * a + 3.0 * u * s * s * b + s * s * s
        };
        // Newton then bisection on x(s) = t.
        let mut s = t;
        for _ in 0..8 {
            let x = bez(x1, x2, s) - t;
            let u = 1.0 - s;
            let dx = 3.0 * u * u * x1 + 6.0 * u * s * (x2 - x1) + 3.0 * s * s * (1.0 - x2);
            if dx.abs() < 1e-6 {
                break;
            }
            s = (s - x / dx).clamp(0.0, 1.0);
        }
        bez(y1, y2, s)
    }
}

pub fn ease(th: &Theme, name: &str) -> impl Fn(f32) -> f32 + Clone + 'static {
    let raw = match th.token(&format!("motion.ease.{name}")) {
        Tok::Text(s) => s,
        other => panic!("motion.ease.{name}: {other:?}"),
    };
    let nums: Vec<f32> = raw
        .trim_start_matches("cubic-bezier(")
        .trim_end_matches(')')
        .split(',')
        .filter_map(|v| v.trim().parse().ok())
        .collect();
    assert_eq!(nums.len(), 4, "motion.ease.{name} is a cubic-bezier");
    cubic_bezier(nums[0], nums[1], nums[2], nums[3])
}

pub fn mix(a: Hsla, b: Hsla, t: f32) -> Hsla {
    let (a, b): (Rgba, Rgba) = (a.into(), b.into());
    let l = |x: f32, y: f32| x + (y - x) * t;
    Rgba {
        r: l(a.r, b.r),
        g: l(a.g, b.g),
        b: l(a.b, b.b),
        a: l(a.a, b.a),
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::cubic_bezier;

    #[test]
    fn bezier_hits_its_ends_and_eases_out() {
        let out = cubic_bezier(0.16, 1.0, 0.3, 1.0);
        assert!(out(0.0).abs() < 1e-3);
        assert!((out(1.0) - 1.0).abs() < 1e-3);
        assert!(
            out(0.25) > 0.6,
            "ease-out is mostly done early: {}",
            out(0.25)
        );
        let linear = cubic_bezier(0.0, 0.0, 1.0, 1.0);
        assert!((linear(0.5) - 0.5).abs() < 1e-2);
    }
}
