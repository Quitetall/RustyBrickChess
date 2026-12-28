//! Keyboard focus: moving it to what a render just made, and telling a
//! shortcut from typing.

use gloo_timers::callback::Timeout;
use wasm_bindgen::JsCast;

/// Focuses the element `find` returns once the current render is in the DOM.
/// The view may be gone by then, so `find` reads its `NodeRef`s with `try_`.
pub fn focus_soon(find: impl FnOnce() -> Option<web_sys::Element> + 'static) {
    Timeout::new(0, move || {
        if let Some(element) = find().and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok()) {
            let _ = element.focus();
        }
    })
    .forget();
}

/// Whether a key event is text going into a field, so not a shortcut.
pub fn typing(ev: &web_sys::Event) -> bool {
    ev.target()
        .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
        .is_some_and(|element| {
            matches!(element.tag_name().as_str(), "INPUT" | "TEXTAREA" | "SELECT")
                || element
                    .closest("[contenteditable]")
                    .ok()
                    .flatten()
                    .is_some()
        })
}

/// Local keyboard navigation skips hidden controls and never steals modified
/// browser shortcuts. A dialog cycles Tab, menus and lists use arrow keys.
pub fn navigate(ev: &web_sys::KeyboardEvent, selector: &str, modal: bool) -> bool {
    if ev.alt_key() || ev.ctrl_key() || ev.meta_key() {
        return false;
    }
    let key = ev.key();
    if (modal && key != "Tab")
        || (!modal
            && !matches!(
                key.as_str(),
                "ArrowDown" | "ArrowUp" | "ArrowLeft" | "ArrowRight" | "Home" | "End"
            ))
    {
        return false;
    }
    let Some(root) = ev
        .current_target()
        .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
    else {
        return false;
    };
    let Ok(nodes) = root.query_selector_all(selector) else {
        return false;
    };
    let list = (0..nodes.length())
        .filter_map(|i| nodes.item(i)?.dyn_into::<web_sys::HtmlElement>().ok())
        .filter(|el| el.offset_width() > 0 && el.offset_height() > 0)
        .collect::<Vec<_>>();
    let n = list.len();
    if n == 0 {
        return false;
    }
    let active = leptos::prelude::document().active_element();
    let current = list
        .iter()
        .position(|el| Some(el.as_ref()) == active.as_ref());
    let next = match key.as_str() {
        "Home" => 0,
        "End" => n - 1,
        "ArrowUp" | "ArrowLeft" => (current.unwrap_or(0) + n - 1) % n,
        "Tab" if ev.shift_key() => (current.unwrap_or(0) + n - 1) % n,
        _ => current.map_or(0, |i| (i + 1) % n),
    };
    ev.prevent_default();
    ev.stop_propagation();
    let _ = list[next].focus();
    true
}
pub fn dialog(ev: &web_sys::KeyboardEvent) {
    navigate(
        ev,
        "button:enabled,input:enabled,select:enabled,textarea:enabled,a[href],summary,[tabindex='0']",
        true,
    );
}

/// Tab strips use manual activation (Enter/Space), radios select on movement.
pub fn choices(ev: web_sys::KeyboardEvent) {
    let Some(target) = ev
        .target()
        .and_then(|e| e.dyn_into::<web_sys::Element>().ok())
    else {
        return;
    };
    let radio = target.get_attribute("role").as_deref() == Some("radio");
    if !radio && target.get_attribute("role").as_deref() != Some("tab") {
        return;
    }
    if navigate(
        &ev,
        "button[role=radio]:enabled,button[role=tab]:enabled",
        false,
    ) && radio
        && let Some(el) = leptos::prelude::document()
            .active_element()
            .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
    {
        el.click();
    }
}

/// Restore focus on dismissal unless the selected command already focused
/// a destination. Keep DOM handles local to the effect, outside app state.
pub fn restore_on_close(open: leptos::prelude::RwSignal<bool>) {
    use leptos::prelude::*;
    let mut previous = None;
    Effect::new(move |_| {
        if open.get() {
            previous = document().active_element();
        } else if let Some(origin) = previous.take() {
            focus_soon(move || {
                let current = document().active_element()?;
                (origin.is_connected() && current.tag_name() == "BODY").then_some(origin)
            });
        }
    });
}
