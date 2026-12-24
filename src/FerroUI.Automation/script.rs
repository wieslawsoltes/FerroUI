//! Clean, human-readable declarative script format (`.fauto`) and JSON script representation
//! for authoring, sharing, and replaying complex multi-input UI automation workflows.
//!
//! Example `.fauto` script:
//! ```text
//! suite "ControlCatalog Smoke"
//! var query = "Buttons"
//!
//! step "Search and open Buttons"
//!   click #SearchBox
//!   type "${query}"
//!   press Enter
//!   wait visible contains="Standard" timeout 3000
//!   annotate #SearchBox "Found page" color=blue
//!   screenshot "buttons.png"
//!
//! step "Gamepad and touch verification"
//!   gamepad dpad_down
//!   gamepad a
//!   touch tap 200 260
//!   expect focused
//! ```

use crate::annotation::Rgba;
use crate::error::{AutomationError, Result};
use crate::protocol::{GamepadButton, MouseButton, PointF};
use crate::selector::Selector;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt;

/// A portable automation script containing variables and named test steps.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ScriptSuite {
    pub name: String,
    #[serde(default)]
    pub vars: BTreeMap<String, String>,
    pub steps: Vec<ScriptStep>,
}

/// A named group of automation actions executed sequentially.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScriptStep {
    pub name: String,
    pub actions: Vec<ScriptAction>,
}

/// A single script action.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum ScriptAction {
    Click {
        selector: Selector,
        #[serde(default)]
        button: MouseButton,
        #[serde(default = "default_one")]
        count: u32,
    },
    Move {
        x: f64,
        y: f64,
    },
    Drag {
        from: PointF,
        to: PointF,
        #[serde(default = "default_drag_steps")]
        steps: u32,
    },
    Scroll {
        selector: Option<Selector>,
        delta_x: f64,
        delta_y: f64,
    },
    TypeText {
        selector: Option<Selector>,
        text: String,
    },
    PressKey {
        gesture: String,
    },
    TouchTap {
        point: PointF,
    },
    TouchSwipe {
        from: PointF,
        to: PointF,
        #[serde(default = "default_drag_steps")]
        steps: u32,
    },
    TouchPinch {
        center: PointF,
        start_radius: f64,
        end_radius: f64,
        #[serde(default = "default_drag_steps")]
        steps: u32,
    },
    PenStroke {
        from: PointF,
        to: PointF,
        pressure: f32,
        x_tilt: f32,
        y_tilt: f32,
    },
    Gamepad {
        button: GamepadButton,
        #[serde(default)]
        remote: bool,
    },
    Pattern {
        selector: Selector,
        pattern: String,
        #[serde(default)]
        value: Option<String>,
    },
    WaitVisible {
        selector: Selector,
        timeout_ms: u64,
    },
    WaitAbsent {
        selector: Selector,
        timeout_ms: u64,
    },
    Sleep {
        ms: u64,
    },
    ExpectExists {
        selector: Selector,
    },
    ExpectText {
        selector: Selector,
        contains: String,
    },
    ExpectChecked {
        selector: Selector,
        checked: bool,
    },
    ExpectFocused {
        selector: Option<Selector>,
    },
    Annotate {
        selector: Selector,
        label: String,
        color: Rgba,
    },
    Screenshot {
        name: String,
    },
    VideoStart {
        name: String,
    },
    VideoFrame {
        label: Option<String>,
        delay_ms: u16,
    },
    VideoStop,
    Resize {
        width: f64,
        height: f64,
    },
    AppAction {
        name: String,
        #[serde(default)]
        args: Value,
    },
    VisualAudit {
        #[serde(default)]
        allow_findings: bool,
    },
}

fn default_one() -> u32 {
    1
}

fn default_drag_steps() -> u32 {
    10
}

impl ScriptSuite {
    /// Parses either JSON (when starting with `{`) or the line-based `.fauto` DSL.
    pub fn parse(source: &str) -> Result<Self> {
        let trimmed = source.trim();
        if trimmed.starts_with('{') {
            return serde_json::from_str(trimmed).map_err(Into::into);
        }
        parse_fauto(source)
    }

    /// Serializes this script into clean `.fauto` syntax.
    pub fn to_fauto(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("suite {:?}\n", self.name));
        for (k, v) in &self.vars {
            out.push_str(&format!("var {k} = {v:?}\n"));
        }
        for step in &self.steps {
            out.push_str(&format!("\nstep {:?}\n", step.name));
            for act in &step.actions {
                out.push_str(&format!("  {act}\n"));
            }
        }
        out
    }

    /// Interpolates `${var}` placeholders in a string using `self.vars`.
    pub fn interpolate(&self, input: &str) -> String {
        let mut out = input.to_owned();
        for (k, v) in &self.vars {
            out = out.replace(&format!("${{{k}}}"), v);
        }
        out
    }
}

impl fmt::Display for ScriptAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Click { selector, button, count } => match (button, count) {
                (MouseButton::Right, _) => write!(f, "right_click {selector}"),
                (_, 2) => write!(f, "double_click {selector}"),
                _ => write!(f, "click {selector}"),
            },
            Self::Move { x, y } => write!(f, "move {x} {y}"),
            Self::Drag { from, to, steps } => write!(f, "drag {} {} {} {} {steps}", from.x, from.y, to.x, to.y),
            Self::Scroll { selector, delta_x, delta_y } => match selector {
                Some(sel) => write!(f, "scroll {delta_x} {delta_y} {sel}"),
                None => write!(f, "scroll {delta_x} {delta_y}"),
            },
            Self::TypeText { selector: Some(sel), text } => write!(f, "type {text:?} into {sel}"),
            Self::TypeText { selector: None, text } => write!(f, "type {text:?}"),
            Self::PressKey { gesture } => write!(f, "press {gesture}"),
            Self::TouchTap { point } => write!(f, "touch tap {} {}", point.x, point.y),
            Self::TouchSwipe { from, to, steps } => write!(f, "touch swipe {} {} {} {} {steps}", from.x, from.y, to.x, to.y),
            Self::TouchPinch { center, start_radius, end_radius, steps } => {
                write!(f, "touch pinch {} {} {start_radius} {end_radius} {steps}", center.x, center.y)
            }
            Self::PenStroke { from, to, pressure, x_tilt, y_tilt } => {
                write!(f, "pen stroke {} {} {} {} {pressure} {x_tilt} {y_tilt}", from.x, from.y, to.x, to.y)
            }
            Self::Gamepad { button, remote } => {
                let kind = if *remote { "remote" } else { "gamepad" };
                write!(f, "{kind} {}", format!("{button:?}").to_ascii_lowercase())
            }
            Self::Pattern { selector, pattern, value } => match value {
                Some(v) => write!(f, "pattern {pattern} {v:?} {selector}"),
                None => write!(f, "pattern {pattern} {selector}"),
            },
            Self::WaitVisible { selector, timeout_ms } => write!(f, "wait visible {selector} timeout {timeout_ms}"),
            Self::WaitAbsent { selector, timeout_ms } => write!(f, "wait absent {selector} timeout {timeout_ms}"),
            Self::Sleep { ms } => write!(f, "sleep {ms}"),
            Self::ExpectExists { selector } => write!(f, "expect exists {selector}"),
            Self::ExpectText { selector, contains } => write!(f, "expect text {contains:?} {selector}"),
            Self::ExpectChecked { selector, checked } => write!(f, "expect checked {checked} {selector}"),
            Self::ExpectFocused { selector: Some(sel) } => write!(f, "expect focused {sel}"),
            Self::ExpectFocused { selector: None } => write!(f, "expect focused"),
            Self::Annotate { selector, label, color } => write!(
                f,
                "annotate {selector} {label:?} color=#{:02x}{:02x}{:02x}",
                color.r, color.g, color.b
            ),
            Self::Screenshot { name } => write!(f, "screenshot {name:?}"),
            Self::VideoStart { name } => write!(f, "video start {name:?}"),
            Self::VideoFrame { label: Some(l), delay_ms } => write!(f, "video frame {delay_ms} {l:?}"),
            Self::VideoFrame { label: None, delay_ms } => write!(f, "video frame {delay_ms}"),
            Self::VideoStop => write!(f, "video stop"),
            Self::Resize { width, height } => write!(f, "resize {width} {height}"),
            Self::AppAction { name, args } => write!(f, "action {name} {args}"),
            Self::VisualAudit { allow_findings } => write!(f, "audit {allow_findings}"),
        }
    }
}

fn parse_fauto(source: &str) -> Result<ScriptSuite> {
    let mut suite = ScriptSuite {
        name: "Untitled Suite".to_owned(),
        vars: BTreeMap::new(),
        steps: Vec::new(),
    };
    let mut current_step: Option<ScriptStep> = None;

    for (idx, raw_line) in source.lines().enumerate() {
        let line_no = idx + 1;
        let line = strip_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        let expanded = suite.interpolate(line);
        let tokens = tokenize(&expanded)?;
        if tokens.is_empty() {
            continue;
        }
        let cmd = tokens[0].to_ascii_lowercase();
        match cmd.as_str() {
            "suite" => {
                suite.name = tokens
                    .get(1)
                    .cloned()
                    .ok_or_else(|| AutomationError::invalid_input(format!("line {line_no}: suite requires a name")))?;
            }
            "var" => {
                let rest = expanded.strip_prefix(&tokens[0]).unwrap_or("").trim();
                let (k, v) = rest.split_once('=').ok_or_else(|| {
                    AutomationError::invalid_input(format!("line {line_no}: var requires `name = value`"))
                })?;
                suite.vars.insert(k.trim().to_owned(), unquote_token(v.trim()));
            }
            "step" => {
                if let Some(prev) = current_step.take() {
                    suite.steps.push(prev);
                }
                let name = tokens
                    .get(1)
                    .cloned()
                    .ok_or_else(|| AutomationError::invalid_input(format!("line {line_no}: step requires a name")))?;
                current_step = Some(ScriptStep {
                    name,
                    actions: Vec::new(),
                });
            }
            _ => {
                let action = parse_action_line(&cmd, &tokens[1..], &expanded, line_no)?;
                current_step
                    .get_or_insert_with(|| ScriptStep {
                        name: "Default".to_owned(),
                        actions: Vec::new(),
                    })
                    .actions
                    .push(action);
            }
        }
    }
    if let Some(step) = current_step {
        suite.steps.push(step);
    }
    Ok(suite)
}

fn parse_action_line(cmd: &str, args: &[String], full_line: &str, line_no: usize) -> Result<ScriptAction> {
    let err = |msg: &str| AutomationError::invalid_input(format!("line {line_no}: {msg}"));
    let rest_after = |prefix_tokens: usize| -> String {
        let mut cursor = full_line.trim();
        for _ in 0..prefix_tokens {
            let mut chars = cursor.char_indices();
            let mut in_quote = None;
            let mut end = cursor.len();
            while let Some((i, c)) = chars.next() {
                if let Some(q) = in_quote {
                    if c == '\\' {
                        let _ = chars.next();
                    } else if c == q {
                        in_quote = None;
                    }
                } else if c == '"' || c == '\'' {
                    in_quote = Some(c);
                } else if c.is_whitespace() {
                    end = i;
                    break;
                }
            }
            cursor = cursor[end..].trim_start();
        }
        cursor.to_owned()
    };

    match cmd {
        "click" => Ok(ScriptAction::Click {
            selector: Selector::parse(&rest_after(1))?,
            button: MouseButton::Left,
            count: 1,
        }),
        "double_click" => Ok(ScriptAction::Click {
            selector: Selector::parse(&rest_after(1))?,
            button: MouseButton::Left,
            count: 2,
        }),
        "right_click" => Ok(ScriptAction::Click {
            selector: Selector::parse(&rest_after(1))?,
            button: MouseButton::Right,
            count: 1,
        }),
        "move" => Ok(ScriptAction::Move {
            x: parse_f64(args.first(), line_no)?,
            y: parse_f64(args.get(1), line_no)?,
        }),
        "drag" => Ok(ScriptAction::Drag {
            from: PointF::new(parse_f64(args.first(), line_no)?, parse_f64(args.get(1), line_no)?),
            to: PointF::new(parse_f64(args.get(2), line_no)?, parse_f64(args.get(3), line_no)?),
            steps: args.get(4).and_then(|s| s.parse().ok()).unwrap_or(10),
        }),
        "scroll" => {
            let dx = parse_f64(args.first(), line_no)?;
            let dy = parse_f64(args.get(1), line_no)?;
            let tail = rest_after(3);
            let selector = if tail.is_empty() {
                None
            } else {
                Some(Selector::parse(&tail)?)
            };
            Ok(ScriptAction::Scroll {
                selector,
                delta_x: dx,
                delta_y: dy,
            })
        }
        "type" => {
            let text = args.first().cloned().ok_or_else(|| err("type requires text"))?;
            let selector = if args.get(1).is_some_and(|w| w.eq_ignore_ascii_case("into")) {
                Some(Selector::parse(&rest_after(3))?)
            } else {
                None
            };
            Ok(ScriptAction::TypeText { selector, text })
        }
        "press" => Ok(ScriptAction::PressKey {
            gesture: args.first().cloned().ok_or_else(|| err("press requires key gesture"))?,
        }),
        "touch" => {
            let sub = args.first().map(|s| s.to_ascii_lowercase()).unwrap_or_default();
            match sub.as_str() {
                "tap" => Ok(ScriptAction::TouchTap {
                    point: PointF::new(parse_f64(args.get(1), line_no)?, parse_f64(args.get(2), line_no)?),
                }),
                "swipe" => Ok(ScriptAction::TouchSwipe {
                    from: PointF::new(parse_f64(args.get(1), line_no)?, parse_f64(args.get(2), line_no)?),
                    to: PointF::new(parse_f64(args.get(3), line_no)?, parse_f64(args.get(4), line_no)?),
                    steps: args.get(5).and_then(|s| s.parse().ok()).unwrap_or(10),
                }),
                "pinch" => Ok(ScriptAction::TouchPinch {
                    center: PointF::new(parse_f64(args.get(1), line_no)?, parse_f64(args.get(2), line_no)?),
                    start_radius: parse_f64(args.get(3), line_no)?,
                    end_radius: parse_f64(args.get(4), line_no)?,
                    steps: args.get(5).and_then(|s| s.parse().ok()).unwrap_or(10),
                }),
                _ => Err(err("touch expects `tap`, `swipe`, or `pinch`")),
            }
        }
        "pen" => {
            if args.first().map(|s| s.to_ascii_lowercase()).as_deref() != Some("stroke") {
                return Err(err("pen expects `stroke x1 y1 x2 y2 [pressure] [xtilt] [ytilt]`"));
            }
            Ok(ScriptAction::PenStroke {
                from: PointF::new(parse_f64(args.get(1), line_no)?, parse_f64(args.get(2), line_no)?),
                to: PointF::new(parse_f64(args.get(3), line_no)?, parse_f64(args.get(4), line_no)?),
                pressure: args.get(5).and_then(|s| s.parse().ok()).unwrap_or(0.75),
                x_tilt: args.get(6).and_then(|s| s.parse().ok()).unwrap_or(15.0),
                y_tilt: args.get(7).and_then(|s| s.parse().ok()).unwrap_or(-10.0),
            })
        }
        "gamepad" | "remote" => {
            let btn_name = args.first().ok_or_else(|| err("gamepad requires a button name"))?;
            let button = parse_gamepad_button(btn_name)?;
            Ok(ScriptAction::Gamepad {
                button,
                remote: cmd == "remote",
            })
        }
        "pattern" => {
            let pattern = args.first().cloned().ok_or_else(|| err("pattern requires pattern name"))?;
            if pattern.eq_ignore_ascii_case("set_value") || pattern.eq_ignore_ascii_case("set_range_value") {
                let value = args.get(1).cloned().ok_or_else(|| err("pattern requires value"))?;
                let selector = Selector::parse(&rest_after(3))?;
                Ok(ScriptAction::Pattern {
                    selector,
                    pattern,
                    value: Some(value),
                })
            } else {
                let selector = Selector::parse(&rest_after(2))?;
                Ok(ScriptAction::Pattern {
                    selector,
                    pattern,
                    value: None,
                })
            }
        }
        "wait" => {
            let kind = args.first().map(|s| s.to_ascii_lowercase()).unwrap_or_default();
            let raw_rest = rest_after(2);
            let (sel_part, timeout_ms) = if let Some((left, right)) = raw_rest.rsplit_once(" timeout ") {
                let ms = right
                    .trim()
                    .strip_suffix("ms")
                    .or_else(|| right.trim().strip_suffix('s'))
                    .and_then(|n| {
                        let v: u64 = n.trim().parse().ok()?;
                        Some(if right.trim().ends_with("ms") { v } else { v * 1000 })
                    })
                    .or_else(|| right.trim().parse::<u64>().ok())
                    .unwrap_or(3000);
                (left.trim(), ms)
            } else {
                (raw_rest.as_str(), 3000)
            };
            let selector = Selector::parse(sel_part)?;
            match kind.as_str() {
                "visible" => Ok(ScriptAction::WaitVisible { selector, timeout_ms }),
                "absent" => Ok(ScriptAction::WaitAbsent { selector, timeout_ms }),
                _ => Err(err("wait expects `visible` or `absent`")),
            }
        }
        "sleep" => Ok(ScriptAction::Sleep {
            ms: args.first().and_then(|s| s.parse().ok()).ok_or_else(|| err("sleep requires ms"))?,
        }),
        "expect" => {
            let sub = args.first().map(|s| s.to_ascii_lowercase()).unwrap_or_default();
            match sub.as_str() {
                "exists" => Ok(ScriptAction::ExpectExists {
                    selector: Selector::parse(&rest_after(2))?,
                }),
                "text" => Ok(ScriptAction::ExpectText {
                    contains: args.get(1).cloned().ok_or_else(|| err("expect text requires substring"))?,
                    selector: Selector::parse(&rest_after(3))?,
                }),
                "checked" => {
                    let checked = args
                        .get(1)
                        .map(|v| v.eq_ignore_ascii_case("true"))
                        .ok_or_else(|| err("expect checked requires true|false"))?;
                    Ok(ScriptAction::ExpectChecked {
                        selector: Selector::parse(&rest_after(3))?,
                        checked,
                    })
                }
                "focused" => {
                    let tail = rest_after(2);
                    Ok(ScriptAction::ExpectFocused {
                        selector: if tail.is_empty() {
                            None
                        } else {
                            Some(Selector::parse(&tail)?)
                        },
                    })
                }
                _ => Err(err("expect requires `exists`, `text`, `checked`, or `focused`")),
            }
        }
        "annotate" => {
            let sel_tok = args.first().ok_or_else(|| err("annotate requires selector"))?;
            let label = args.get(1).cloned().ok_or_else(|| err("annotate requires label"))?;
            let color = args
                .get(2)
                .and_then(|c| c.strip_prefix("color=").or(Some(c.as_str())))
                .map(Rgba::parse)
                .transpose()?
                .unwrap_or(Rgba::BLUE);
            Ok(ScriptAction::Annotate {
                selector: Selector::parse(sel_tok)?,
                label,
                color,
            })
        }
        "screenshot" => Ok(ScriptAction::Screenshot {
            name: args.first().cloned().ok_or_else(|| err("screenshot requires filename"))?,
        }),
        "video" => {
            let sub = args.first().map(|s| s.to_ascii_lowercase()).unwrap_or_default();
            match sub.as_str() {
                "start" => Ok(ScriptAction::VideoStart {
                    name: args.get(1).cloned().ok_or_else(|| err("video start requires filename"))?,
                }),
                "frame" => Ok(ScriptAction::VideoFrame {
                    delay_ms: args.get(1).and_then(|s| s.parse().ok()).unwrap_or(250),
                    label: args.get(2).cloned(),
                }),
                "stop" => Ok(ScriptAction::VideoStop),
                _ => Err(err("video expects `start`, `frame`, or `stop`")),
            }
        }
        "resize" => Ok(ScriptAction::Resize {
            width: parse_f64(args.first(), line_no)?,
            height: parse_f64(args.get(1), line_no)?,
        }),
        "action" => {
            let name = args.first().cloned().ok_or_else(|| err("action requires name"))?;
            let tail = rest_after(2);
            let args = if tail.is_empty() {
                Value::Null
            } else {
                serde_json::from_str(&tail).unwrap_or(Value::String(tail))
            };
            Ok(ScriptAction::AppAction { name, args })
        }
        "audit" => Ok(ScriptAction::VisualAudit {
            allow_findings: args.first().is_some_and(|v| v.eq_ignore_ascii_case("true")),
        }),
        other => Err(err(&format!("unknown command '{other}'"))),
    }
}

fn parse_gamepad_button(name: &str) -> Result<GamepadButton> {
    match name.to_ascii_lowercase().as_str() {
        "up" | "dpad_up" | "dpadup" => Ok(GamepadButton::DpadUp),
        "down" | "dpad_down" | "dpaddown" => Ok(GamepadButton::DpadDown),
        "left" | "dpad_left" | "dpadleft" => Ok(GamepadButton::DpadLeft),
        "right" | "dpad_right" | "dpadright" => Ok(GamepadButton::DpadRight),
        "a" | "enter" => Ok(GamepadButton::A),
        "b" | "escape" => Ok(GamepadButton::B),
        "x" | "space" => Ok(GamepadButton::X),
        "y" => Ok(GamepadButton::Y),
        "lb" | "left_shoulder" | "leftshoulder" => Ok(GamepadButton::LeftShoulder),
        "rb" | "right_shoulder" | "rightshoulder" => Ok(GamepadButton::RightShoulder),
        "back" => Ok(GamepadButton::Back),
        "start" => Ok(GamepadButton::Start),
        "menu" => Ok(GamepadButton::Menu),
        _ => Err(AutomationError::invalid_input(format!(
            "unknown gamepad button '{name}'"
        ))),
    }
}

fn parse_f64(token: Option<&String>, line_no: usize) -> Result<f64> {
    token
        .ok_or_else(|| AutomationError::invalid_input(format!("line {line_no}: expected number")))?
        .parse::<f64>()
        .map_err(|_| AutomationError::invalid_input(format!("line {line_no}: invalid float")))
}

fn strip_comment(line: &str) -> &str {
    if line.trim_start().starts_with('#') {
        return "";
    }
    let bytes = line.as_bytes();
    let mut quote: Option<u8> = None;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
        } else if b == b'"' || b == b'\'' {
            quote = Some(b);
        } else if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            return &line[..i];
        }
        i += 1;
    }
    line
}

fn tokenize(line: &str) -> Result<Vec<String>> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut chars = line.chars().peekable();
    let mut quote: Option<char> = None;
    let mut had_token = false;

    while let Some(c) = chars.next() {
        if let Some(q) = quote {
            if c == '\\' {
                if let Some(escaped) = chars.next() {
                    match escaped {
                        'n' => cur.push('\n'),
                        't' => cur.push('\t'),
                        other => cur.push(other),
                    }
                }
            } else if c == q {
                quote = None;
            } else {
                cur.push(c);
            }
        } else if c == '"' || c == '\'' {
            quote = Some(c);
            had_token = true;
        } else if c.is_whitespace() {
            if had_token || !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
                had_token = false;
            }
        } else {
            cur.push(c);
            had_token = true;
        }
    }
    if quote.is_some() {
        return Err(AutomationError::invalid_input("unterminated string literal"));
    }
    if had_token || !cur.is_empty() {
        out.push(cur);
    }
    Ok(out)
}

fn unquote_token(s: &str) -> String {
    if s.len() >= 2 && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\''))) {
        s[1..s.len() - 1].to_owned()
    } else {
        s.to_owned()
    }
}
