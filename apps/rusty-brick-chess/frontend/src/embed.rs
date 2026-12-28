//! Host-controlled binding for the same board rendered by Play, Study and Analysis.
//! This target has no start function. Dropping a handle disposes its Leptos owner.
use brick_chess::{Command, Event, Shape, Widget};
use leptos::prelude::*;
use serde_json::{Value, json};
use std::{cell::Cell, rc::Rc};
use wasm_bindgen::prelude::*;

#[derive(Clone, Copy)]
pub(crate) struct Controller {
    pub widget: RwSignal<Widget>,
    pub reset_input: RwSignal<u64>,
    shapes: RwSignal<Vec<Shape>>,
    evaluation: RwSignal<Option<(f64, String)>>,
    locked: RwSignal<bool>,
}
#[wasm_bindgen]
pub struct BoardHandle {
    state: Controller,
    _mounted: Box<dyn std::any::Any>,
}
fn fail(msg: impl ToString) -> JsValue {
    js_sys::Error::new(&msg.to_string()).into()
}
fn square(name: &str) -> bool {
    brick_chess::scene::name_to_index(name).is_some()
}
fn valid(s: &Shape) -> bool {
    match s {
        Shape::Arrow { from, to, .. } => square(from) && square(to),
        Shape::Circle { square: s, .. } => square(s),
        Shape::Highlight { squares, .. } => squares.iter().all(|s| square(s)),
    }
}
fn apply(w: &mut Widget, cmd: Command) -> Result<Vec<Event>, JsValue> {
    let events = w.apply(cmd);
    for event in &events {
        if let Event::Error { detail, .. } = event {
            return Err(fail(detail));
        }
    }
    Ok(events)
}
#[wasm_bindgen]
impl BoardHandle {
    #[wasm_bindgen(constructor)]
    pub fn new(
        root: web_sys::HtmlElement,
        options: &str,
        notify: js_sys::Function,
    ) -> Result<BoardHandle, JsValue> {
        let opts: Value = serde_json::from_str(options).map_err(fail)?;
        let mut board = Widget::new();
        for key in ["variant", "fen", "pgn", "theme", "pieces", "orientation"] {
            let Some(value) = opts.get(key) else { continue };
            let text = value.as_str().ok_or_else(|| fail(key))?.to_string();
            let cmd = match key {
                "variant" => Command::SetVariant { variant: text },
                "fen" => Command::LoadFen { fen: text },
                "pgn" => Command::LoadPgn { pgn: text },
                "theme" => Command::SetTheme { theme: text },
                "pieces" => Command::SetPieces { pieces: text },
                _ => Command::Orient { color: text },
            };
            apply(&mut board, cmd)?;
        }
        let read_only = opts["readOnly"] == true;
        let coords = opts["coordinates"] != false;
        let lang = opts["language"].as_str().unwrap_or("en").to_owned();
        let bar = opts["evaluation"] == true;
        let slot = Rc::new(Cell::new(None));
        let output = slot.clone();
        let mounted = leptos::mount::mount_to(root, move || {
            let c = Controller {
                widget: RwSignal::new(board),
                reset_input: RwSignal::new(0),
                shapes: RwSignal::new(vec![]),
                evaluation: RwSignal::new(None),
                locked: RwSignal::new(read_only),
            };
            provide_context(c);
            output.set(Some(c));
            let notify = StoredValue::new_local(notify);
            let emit = move |event: Value| {
                notify.with_value(|f| {
                    let _ = f.call1(&JsValue::NULL, &event.to_string().into());
                })
            };
            let draw = Callback::new(move |shape: Shape| {
                if c.locked.get_untracked() {
                    return;
                }
                c.shapes.update(|s| {
                    if let Some(i) = s.iter().position(|old| old == &shape) {
                        s.remove(i);
                    } else {
                        s.push(shape.clone())
                    }
                });
                emit(json!({"event":"shape","shape":shape}));
            });
            view! {<crate::board::Board board_only=true pgn=Signal::derive(String::new)
            lang=Signal::derive(move||lang.clone()) coords=Signal::derive(move||coords)
            interaction_disabled=Signal::derive(move||c.locked.get())
            shapes=Signal::derive(move||c.shapes.get()) on_shape=draw
            on_move=Callback::new(move|(uci,san,fen):(String,String,String)|emit(json!({"event":"move","uci":uci,"san":san,"fen":fen})))
            on_game_over=Callback::new(move|(result,reason):(String,String)|emit(json!({"event":"game_over","result":result,"reason":reason})))

            eval=Signal::derive(move||if bar{c.evaluation.get()}else{None})/>}
        });
        Ok(Self {
            state: slot.get().ok_or_else(|| fail("mount"))?,
            _mounted: Box::new(mounted),
        })
    }
    pub fn dispatch(&self, raw: &str) -> Result<String, JsValue> {
        let cmd: Command = serde_json::from_str(raw).map_err(fail)?;
        let c = self.state;
        let shape = match cmd.clone() {
            Command::Arrow { from, to, color } => Some(Shape::Arrow { from, to, color }),
            Command::Circle { square, color } => Some(Shape::Circle { square, color }),
            Command::Highlight { squares, color } => Some(Shape::Highlight { squares, color }),
            Command::Export { format } => return self.export(&format),
            _ => None,
        };
        if let Some(s) = shape {
            if !valid(&s) {
                return Err(fail("Invalid square"));
            }
            c.shapes.update(|list| list.push(s.clone()));
            return Ok(json!([{"event":"shape","shape":s}]).to_string());
        }
        let clear = matches!(
            cmd,
            Command::LoadPgn { .. }
                | Command::LoadText { .. }
                | Command::LoadFen { .. }
                | Command::Reset { .. }
                | Command::SetVariant { .. }
        );
        let events = c
            .widget
            .try_update(|w| apply(w, cmd))
            .ok_or_else(|| fail("Disposed"))??;
        c.reset_input.update(|n| *n += 1);
        if clear {
            c.shapes.set(vec![]);
        }
        Ok(json!(events).to_string())
    }
    pub fn snapshot(&self) -> String {
        let c = self.state;
        c.widget.with_untracked(|w| {
            json!({
                "fen": w.fen(), "start": w.initial_fen(), "moves": w.san_moves(),
                "ply": w.history_index(), "length": w.history_len()-1,
                "orientation": w.orientation(), "variant": w.variant(),
                "theme": w.theme(), "pieces": w.pieces().slug(),
                "legal": w.current().legal_moves(), "material": crate::board::balance(w),
                "shapes": c.shapes.get_untracked(), "readOnly": c.locked.get_untracked()
            })
            .to_string()
        })
    }
    pub fn export(&self, format: &str) -> Result<String, JsValue> {
        self.state.widget.with_untracked(|w| {
            if format == "svg" {
                let mut scene = w.scene();
                scene.shapes = self.state.shapes.get_untracked();
                return Ok(brick_chess::svg::render(&scene));
            }
            w.export(format).map_err(fail)
        })
    }
    pub fn clear(&self) {
        self.state.shapes.set(vec![]);
    }
    pub fn lock(&self, locked: bool) {
        self.state.locked.set(locked);
        self.state.reset_input.update(|n| *n += 1);
    }
    pub fn evaluate(&self, cp: Option<i32>, mate: Option<i32>) {
        self.state.evaluation.set(crate::model::eval_bar(
            cp.map(|i| i.max(-100000)),
            mate.map(|i| i.max(-100000)),
            true,
        ));
    }
}
