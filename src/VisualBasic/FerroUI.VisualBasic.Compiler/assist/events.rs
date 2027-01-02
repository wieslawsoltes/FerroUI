//! The objects whose events a module can handle: what the two lists over the code have.

use super::meaning::{Declaration, Kind, View};
use crate::Compilation;
use ferroui_visualbasic_runtime::{ModuleKind, Signature};
use ferroui_visualbasic_syntax::{is_same_name, Item, Parameter, Span, TypeNameKind};
use std::rc::Rc;

/// An object with events, or a class that the module implements.
#[derive(Clone, Debug, PartialEq)]
pub struct EventSource {
    /// What is before the line in the names of the procedures, such as `Worksheet`.
    pub name: Rc<str>,
    pub handlers: Vec<Handler>,
}

/// A procedure for an event, which may not be there yet.
#[derive(Clone, Debug, PartialEq)]
pub struct Handler {
    /// The name of the event.
    pub name: Rc<str>,
    /// The procedure without statements, for one that is not there.
    pub text: String,
    /// The procedure.
    pub place: Option<Span>,
}

/// Events that every class has.
const OF_CLASSES: [&str; 2] = ["Initialize", "Terminate"];

fn empty(head: String, end: &str) -> String {
    format!("{head}\n\nEnd {end}\n")
}

impl Compilation {
    /// The objects with events of a module.
    pub fn event_sources(&self, module: usize) -> Vec<EventSource> {
        if !self.has_module(module) || !self.world.sources[module].is_class() {
            return Vec::new();
        }
        let world = &self.world;
        let source = &world.sources[module];
        let view = View::new(world, module, &source.text, &source.module, u32::MAX);
        let place = |name: &str| source.module.procedures().find(|own| is_same_name(&own.name.text, name)).map(|own| own.span);
        let handler = |of: &str, event: &Rc<str>, parameters: String| {
            let name = format!("{of}_{event}");
            let text = empty(format!("Private Sub {name}({parameters})"), "Sub");
            Handler { name: event.clone(), text, place: place(&name) }
        };
        let of_library = |signature: &Signature| {
            let parameters = signature.parameters.iter().map(|own| {
                let way = if own.is_by_ref { "" } else { "ByVal " };
                format!("{way}{} As {}", own.name, own.of.name().rsplit('.').next().unwrap_or_default())
            });
            parameters.collect::<Vec<_>>().join(", ")
        };
        let of_source = |parameters: &[Parameter]| {
            let text = |own: &Parameter| {
                let way = if own.is_by_value { "ByVal " } else { "" };
                let sides = if own.is_array { "()" } else { "" };
                let of = own.of.as_ref().map_or_else(String::new, |of| format!(" As {}", view.name_of(&view.kind_named(of))));
                format!("{way}{}{sides}{of}", own.name.text)
            };
            parameters.iter().map(text).collect::<Vec<_>>().join(", ")
        };
        let events_of = |name: &str, kind: &Kind<'_>| match kind {
            Kind::Class(library, class) => {
                let events = &world.libraries[*library].classes[*class].events;
                events.iter().map(|event| handler(name, &event.name, of_library(event))).collect()
            }
            Kind::Module(at) => {
                let events = world.sources[*at].module.items.iter().filter_map(|item| match item {
                    Item::Event(own) => Some(own),
                    _ => None,
                });
                events.map(|own| handler(name, &own.name.text, of_source(&own.parameters))).collect()
            }
            _ => Vec::new(),
        };

        let mut list: Vec<EventSource> = Vec::new();
        let mut first = EventSource { name: "Class".into(), handlers: Vec::new() };
        if let Some((library, class)) = world.units[module].host {
            first.name = world.libraries[library].classes[class].name.clone();
            first.handlers = events_of(&first.name, &Kind::Class(library, class));
        }
        if source.kind != ModuleKind::Document {
            for name in OF_CLASSES {
                if !first.handlers.iter().any(|own| is_same_name(&own.name, name)) {
                    first.handlers.push(handler(&first.name, &name.into(), String::new()));
                }
            }
        }
        list.push(first);
        for part in &source.parts {
            let library = world.libraries.iter().position(|own| is_same_name(&own.name, &part.library));
            let Some((library, class)) = library.and_then(|at| Some((at, world.libraries[at].class_named(&part.class)?))) else {
                continue;
            };
            list.push(EventSource { name: part.name.clone(), handlers: events_of(&part.name, &Kind::Class(library, class)) });
        }
        for item in &source.module.items {
            match item {
                Item::Variables(own) => {
                    for variable in own.list.iter().filter(|variable| variable.has_events) {
                        let kind = view.kind_of_declaration(module, &Declaration::Variable(variable, false));
                        list.push(EventSource {
                            name: variable.name.text.clone(),
                            handlers: events_of(&variable.name.text, &kind),
                        });
                    }
                }
                Item::Implements(of) => {
                    let (TypeNameKind::Named(names), Kind::Module(at)) = (&of.kind, view.kind_named(of)) else { continue };
                    let Some(name) = names.last().map(|name| name.text.clone()) else { continue };
                    list.push(EventSource { handlers: self.members_to_implement(&view, at, &name, &place), name });
                }
                _ => {}
            }
        }
        list
    }

    /// The procedures that a class has to have for another one that it implements.
    fn members_to_implement(
        &self,
        view: &View<'_>,
        interface: usize,
        name: &str,
        place: &dyn Fn(&str) -> Option<Span>,
    ) -> Vec<Handler> {
        let source = &self.world.sources[interface];
        let mut list = Vec::new();
        for declaration in source.module.items.iter().flat_map(Declaration::all_of).filter(Declaration::is_public) {
            match declaration {
                Declaration::Procedure(own) => {
                    let full = format!("{name}_{}", own.name.text);
                    let words = own.kind.text();
                    let Some(signature) = own.header.of(&source.text).split_once(&*own.name.text) else { continue };
                    let end = words.split(' ').next().unwrap_or_default();
                    let text = empty(format!("Private {words} {full}{}", signature.1.trim_end()), end);
                    list.push(Handler { name: own.name.text.clone(), text, place: place(&full) });
                }
                Declaration::Variable(own, _) => {
                    let full = format!("{name}_{}", own.name.text);
                    let of = view.name_of(&view.kind_of_declaration(interface, &declaration));
                    let text = empty(format!("Private Property Get {full}() As {of}"), "Property")
                        + "\n"
                        + &empty(format!("Private Property Let {full}(ByVal RHS As {of})"), "Property");
                    list.push(Handler { name: own.name.text.clone(), text, place: place(&full) });
                }
                _ => {}
            }
        }
        list
    }
}
