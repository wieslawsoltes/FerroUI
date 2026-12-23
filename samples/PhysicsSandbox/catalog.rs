//! Navigation metadata and task-oriented entry points for the studio.

use crate::icons::{icon_label, Icons};
use crate::scenes::SceneKind;
use ferroui_base::layout::HorizontalAlignment;
use ferroui_base::media::TextWrapping;
use ferroui_view::prelude::*;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StudioPage {
    Home,
    CompositorShaders,
    LiveUiTree,
    FluxRelay,
    NodeGraph,
    DataGraph,
    Scene(SceneKind),
}

impl StudioPage {
    pub(crate) fn from_key(key: &str) -> Self {
        match key {
            "compositor" => Self::CompositorShaders,
            "ui" => Self::LiveUiTree,
            "game" | "flux" | "flux-relay" => Self::FluxRelay,
            "nodegraph" => Self::NodeGraph,
            "data" | "datagraph" => Self::DataGraph,
            key => SceneKind::ALL
                .into_iter()
                .find(|scene| scene.key() == key)
                .map(Self::Scene)
                .unwrap_or(Self::Home),
        }
    }

    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Home => "Overview",
            Self::CompositorShaders => "Composition & effects",
            Self::LiveUiTree => "Interactive workspace",
            Self::FluxRelay => "Flux Relay",
            Self::NodeGraph => "Parametric workspace",
            Self::DataGraph => "Data & geometry",
            Self::Scene(kind) => kind.title(),
        }
    }

    pub(crate) fn icon(self) -> &'static str {
        match self {
            Self::Home => Icons::HOME,
            Self::CompositorShaders => Icons::SPARKLE,
            Self::LiveUiTree => Icons::LAYERS,
            Self::FluxRelay => Icons::MAGNET,
            Self::NodeGraph => Icons::NODE_GRAPH,
            Self::DataGraph => Icons::NODE_GRAPH,
            Self::Scene(SceneKind::Playground) => Icons::CUBE,
            Self::Scene(SceneKind::GpuParticles) => Icons::WATER,
            Self::Scene(SceneKind::ClothSoftBody) => Icons::CLOTH,
            Self::Scene(SceneKind::UiSprings) => Icons::UI_MOTION,
            Self::Scene(SceneKind::RagdollWrecking) => Icons::SHATTER,
            Self::Scene(SceneKind::VehicleTerrain) => Icons::VEHICLE,
            Self::Scene(SceneKind::CharacterDemo) => Icons::PERSON,
            Self::Scene(SceneKind::LaserGravity) => Icons::ORBIT,
        }
    }
}

fn gallery_card(
    page: StudioPage,
    description: &'static str,
    navigate: Rc<dyn Fn(StudioPage)>,
) -> Element {
    group_box()
        .width(288.0)
        .header(icon_label(page.icon(), page.title(), 16.0))
        .content(
            stack_panel()
                .spacing(12.0)
                .child(
                    text_block()
                        .text(description)
                        .text_wrapping(TextWrapping::Wrap),
                )
                .child(
                    button()
                        .horizontal_alignment(HorizontalAlignment::Left)
                        .content("Open workspace")
                        .on_click(move |_| navigate(page)),
                ),
        )
        .into()
}

fn section_title(title: &'static str, description: &'static str) -> Element {
    stack_panel()
        .spacing(6.0)
        .child(text_block().text(title).dynamic_resource(
            ferroui_base::StyledElement::theme_property(),
            "SubtitleTextBlockStyle",
        ))
        .child(
            text_block()
                .text(description)
                .text_wrapping(TextWrapping::Wrap),
        )
        .into()
}

pub(crate) fn build_home_page(gpu_available: bool, navigate: Rc<dyn Fn(StudioPage)>) -> Element {
    let open_ui = navigate.clone();
    let open_playground = navigate.clone();
    let open_game = navigate.clone();
    let hero = stack_panel()
        .spacing(16.0)
        .child(crate::showcase_style::page_header(
            "Build interfaces that feel alive.",
            "Explore visual programming, purposeful motion, and physical simulation with the built-in WinUI controls.",
        ))
        .child(
            wrap_panel()
                .item_spacing(8.0)
                .line_spacing(8.0)
                .child(
                    button()
                        .content(icon_label(Icons::LAYERS, "Open interactive workspace", 16.0))
                        .on_click(move |_| open_ui(StudioPage::LiveUiTree)),
                )
                .child(
                    button()
                        .content(icon_label(Icons::MAGNET, "Play Flux Relay", 16.0))
                        .on_click(move |_| open_game(StudioPage::FluxRelay)),
                )
                .child(
                    button()
                        .content("Explore the physics lab")
                        .on_click(move |_| open_playground(StudioPage::Scene(SceneKind::Playground))),
                ),
        )
        .child(
            text_block()
                .text(if gpu_available {
                    "GPU compute available · CPU fallback available · Light and dark themes"
                } else {
                    "CPU simulation ready · Light and dark themes"
                })
                .dynamic_resource(
                    ferroui_base::StyledElement::theme_property(),
                    "CaptionTextBlockStyle",
                ),
        );

    let interfaces = wrap_panel()
        .item_spacing(12.0)
        .line_spacing(12.0)
        .child(gallery_card(
            StudioPage::LiveUiTree,
            "Edit a document, triage an inbox, and adjust a task using spring-driven built-in controls.",
            navigate.clone(),
        ))
        .child(gallery_card(
            StudioPage::CompositorShaders,
            "Compare motion and visual effects on real workspace cards, then tune the response.",
            navigate.clone(),
        ));
    let definitions = wrap_panel()
        .item_spacing(12.0)
        .line_spacing(12.0)
        .child(gallery_card(
            StudioPage::DataGraph,
            "Analyze measurements, process labels, sample signals, generate geometry, and apply decision rules.",
            navigate.clone(),
        ))
        .child(gallery_card(
            StudioPage::NodeGraph,
            "Connect parameters to physics simulation and inspect five complete live definitions.",
            navigate.clone(),
        ));

    let games = wrap_panel()
        .item_spacing(12.0)
        .line_spacing(12.0)
        .child(gallery_card(
            StudioPage::FluxRelay,
            "Route energy capsules through magnetic fields, gravity and physical gates. Play a complete puzzle campaign built from live UI controls.",
            navigate.clone(),
        ));

    let mut experiments = wrap_panel().item_spacing(12.0).line_spacing(12.0);
    for kind in SceneKind::ALL {
        experiments = experiments.child(gallery_card(
            StudioPage::Scene(kind),
            kind.description(),
            navigate.clone(),
        ));
    }

    scroll_viewer()
        .content(
            stack_panel()
                .margin(24.0)
                .spacing(28.0)
                .child(hero)
                .child(section_title(
                    "Interface patterns",
                    "Practical interactions composed from FerroUI controls and the WinUI 3 theme.",
                ))
                .child(interfaces)
                .child(section_title(
                    "Visual programming",
                    "One reusable graph engine for data, geometry, rules, and simulation.",
                ))
                .child(definitions)
                .child(section_title(
                    "Play with physics",
                    "A complete game with real collisions, forces and constraints driving the control tree.",
                ))
                .child(games)
                .child(section_title(
                    "Simulation lab",
                    "Eight focused experiments. Select a scene to see its controls and tools.",
                ))
                .child(experiments),
        )
        .into()
}
