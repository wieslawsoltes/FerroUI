use crate::renderer::{Presentation, Renderer, Stage};
use ferroui_base::{Ref, Visual};
use ferroui_controls::{Control, TopLevel};
use ferroui_inspect::{
    Inspector, KeyboardFocus, KeyboardInput, Permissions, keyboard_focus, keyboard_input,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Input<A> {
    frame: u64,
    next_frame: u64,
    action: A,
}

impl<A> Input<A> {
    fn stage<'a>(&self, renderer: &'a Renderer) -> Result<&'a Stage, String> {
        let stage = renderer.stage(self.frame)?;
        if self.next_frame <= self.frame {
            return Err("Use a new canvas frame for preview input".into());
        }
        Ok(stage)
    }
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum Action {
    Click { x: f64, y: f64 },
    Scroll { x: f64, y: f64, dx: f64, dy: f64 },
    Text { text: String },
    Key { key: String },
}

#[derive(Serialize)]
pub(crate) struct KeyboardPresentation {
    #[serde(flatten)]
    presentation: Presentation,
    focus: Option<KeyboardFocus>,
}

pub(crate) fn keyboard(
    renderer: &mut Renderer,
    request: Input<KeyboardInput>,
) -> Result<KeyboardPresentation, String> {
    let stage = request.stage(renderer)?;
    let host = apply_input(stage, |host| {
        keyboard_input(host, request.action).map(|_| ())
    })?;
    let presentation = renderer.present(request.next_frame, false)?;
    let focus = renderer
        .stage(request.next_frame)?
        .sources
        .run(|| keyboard_focus(&host));
    Ok(KeyboardPresentation {
        presentation,
        focus,
    })
}

pub(crate) fn input(
    renderer: &mut Renderer,
    request: Input<Action>,
) -> Result<Presentation, String> {
    let stage = request.stage(renderer)?;
    apply_input(stage, |host| {
        let inspector = Inspector::shared();
        let mut inspector = inspector.borrow_mut();
        let (tool, args) = match request.action {
            Action::Click { x, y } => {
                let (x, y) = point(host, x, y)?;
                (
                    "click",
                    json!({ "node_id": inspector.node_id(host), "x": x, "y": y }),
                )
            }
            Action::Scroll { x, y, dx, dy } => {
                if !(-64.0..=64.0).contains(&dx) || !(-64.0..=64.0).contains(&dy) {
                    return Err("Scroll in steps of at most 64 wheel increments".into());
                }
                let (x, y) = point(host, x, y)?;
                (
                    "scroll",
                    json!({ "node_id": inspector.node_id(host), "x": x, "y": y, "delta_x": dx, "delta_y": dy }),
                )
            }
            Action::Text { text } if !text.is_empty() && text.len() <= 8192 => {
                let control = focused(host)?;
                (
                    "type_text",
                    json!({ "node_id": inspector.node_id(&control), "text": text }),
                )
            }
            Action::Key { key } if !key.is_empty() && key.len() <= 64 => {
                let control = focused(host)?;
                (
                    "press_key",
                    json!({ "node_id": inspector.node_id(&control), "key": key }),
                )
            }
            Action::Text { .. } | Action::Key { .. } => {
                return Err("Enter a valid preview input".into());
            }
        };
        inspector
            .execute(
                tool,
                &args,
                Permissions {
                    allow_input: true,
                    ..Default::default()
                },
            )
            .map(|_| ())
    })?;
    renderer.present(request.next_frame, false)
}

fn apply_input(
    stage: &Stage,
    action: impl FnOnce(&Ref<Control>) -> Result<(), String>,
) -> Result<Ref<Control>, String> {
    let host = stage.session.borrow().preview_host().upcast();
    let triggers = stage.session.borrow().capture_state_trigger_input();
    stage.sources.run(|| action(&host))?;
    stage.sources.run(|| {
        let mut session = stage.session.borrow_mut();
        for trigger in triggers.finish() {
            session.preview_state(trigger.owner, &trigger.group, Some(&trigger.state))?;
        }
        Ok::<(), String>(())
    })?;
    Ok(host)
}

fn point(host: &Control, x: f64, y: f64) -> Result<(f64, f64), String> {
    if !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) {
        return Err("Choose a point inside the canvas".into());
    }
    let size = host.bounds().size();
    Ok((size.width * x, size.height * y))
}

fn focused(host: &Ref<Control>) -> Result<Ref<Control>, String> {
    TopLevel::get_top_level(Some(host))
        .and_then(|top| top.focus_manager().get_focused_element())
        .and_then(|element| element.cast::<Control>())
        .filter(|control| {
            host.upcast_ref::<Visual>()
                .is_visual_ancestor_of(control.upcast_ref::<Visual>())
        })
        .ok_or_else(|| "Click a focusable control in the preview first".into())
}
