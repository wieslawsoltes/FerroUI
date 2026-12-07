//! The navigation state of contextual help: what is shown, the history, and inspect mode. It never
//! runs an application command.

use crate::HelpCatalog;
use ferroui_base::Visual;
use serde::{Deserialize, Serialize};
use std::fmt;

const MAX_HISTORY: usize = 64;

/// What a help session does: show topics, or wait for the user to point at a control.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(i32)]
pub enum HelpMode {
    /// Topics are read and navigated.
    #[default]
    Browse = 0,
    /// The host routes the next pointer or focus target to [`HelpSession::inspect_control`].
    Inspect = 1,
}

/// A persistable navigation snapshot, containing only catalog identities.
/// Restore through `HelpSession::restore` to validate it against the current catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HelpSessionSnapshot {
    pub version: u32,
    pub visible: bool,
    pub mode: HelpMode,
    pub current: Option<String>,
    /// `None` represents the help library, which participates in history.
    pub back: Vec<Option<String>>,
    pub forward: Vec<Option<String>>,
}

/// Why a [`HelpSessionSnapshot`] could not be restored.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum HelpSessionError {
    UnsupportedSnapshotVersion(u32),
}
impl fmt::Display for HelpSessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedSnapshotVersion(version) => {
                write!(f, "Unsupported help snapshot version {version}")
            }
        }
    }
}
impl std::error::Error for HelpSessionError {}

/// The state of contextual help in a host: whether it is shown, the current topic, the back and
/// forward history and the mode. A help session never executes application commands. Browsing history is
/// bounded independently of a document's size or lifetime.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HelpSession {
    visible: bool,
    mode: HelpMode,
    current: Option<String>,
    back: Vec<Option<String>>,
    forward: Vec<Option<String>>,
}

impl HelpSession {
    /// Whether help is shown.
    pub fn is_visible(&self) -> bool {
        self.visible
    }
    /// The mode of the session.
    pub fn mode(&self) -> HelpMode {
        self.mode
    }
    /// The identity of the topic shown; `None` for the help library.
    pub fn current_id(&self) -> Option<&str> {
        self.current.as_deref()
    }
    /// Whether there is a topic to go back to.
    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }
    /// Whether there is a topic to go forward to.
    pub fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    /// Unknown topics leave the session entirely unchanged.
    pub fn open(&mut self, catalog: &HelpCatalog, id: &str) -> bool {
        if catalog.get(id).is_none() {
            return false;
        }
        if self.current.as_deref() != Some(id) {
            if self.current.is_some() || self.visible {
                push(&mut self.back, self.current.take());
            }
            self.forward.clear();
            self.current = Some(id.to_owned());
        }
        self.visible = true;
        self.mode = HelpMode::Browse;
        true
    }

    /// Shows the help library (the list of topics), as a step of the history.
    pub fn show_library(&mut self) {
        if self.current.is_some() {
            push(&mut self.back, self.current.take());
            self.forward.clear();
        }
        self.visible = true;
        self.mode = HelpMode::Browse;
    }

    /// Starts inspect mode: the host routes the next pointed or focused control to [`inspect_control`](Self::inspect_control).
    pub fn inspect(&mut self) {
        self.visible = true;
        self.mode = HelpMode::Inspect;
    }

    /// Opens the topic of the first known anchor of `anchors` (the control first, then its ancestors), in inspect mode.
    pub fn inspect_anchor<'a>(
        &mut self,
        catalog: &HelpCatalog,
        anchors: impl IntoIterator<Item = &'a str>,
    ) -> bool {
        let Some(topic) = catalog.resolve_anchor_path(anchors) else {
            return false;
        };
        self.open(catalog, &topic.id);
        self.mode = HelpMode::Inspect;
        true
    }

    /// Opens the topic of the nearest of `control` and its visual ancestors whose name is an
    /// anchor of the catalog ([`HelpCatalog::topic_for_control`]), in inspect mode.
    pub fn inspect_control(&mut self, catalog: &HelpCatalog, control: &Visual) -> bool {
        let Some(topic) = catalog.topic_for_control(control) else {
            return false;
        };
        let id = topic.id.clone();
        self.open(catalog, &id);
        self.mode = HelpMode::Inspect;
        true
    }

    /// Hides help; the history is kept.
    pub fn dismiss(&mut self) {
        self.visible = false;
        self.mode = HelpMode::Browse;
    }
    /// Shows help again where it was.
    pub fn reopen(&mut self) {
        self.visible = true;
    }

    /// Goes back in the history.
    pub fn back(&mut self, catalog: &HelpCatalog) -> bool {
        self.reconcile(catalog);
        let Some(previous) = self.back.pop() else {
            return false;
        };
        push(
            &mut self.forward,
            std::mem::replace(&mut self.current, previous),
        );
        self.visible = true;
        true
    }

    /// Goes forward in the history.
    pub fn forward(&mut self, catalog: &HelpCatalog) -> bool {
        self.reconcile(catalog);
        let Some(next) = self.forward.pop() else {
            return false;
        };
        push(&mut self.back, std::mem::replace(&mut self.current, next));
        self.visible = true;
        true
    }

    /// Reconcile after switching catalogs/plugins. Removed active topics return
    /// to the help library rather than displaying stale content or a false anchor.
    pub fn reconcile(&mut self, catalog: &HelpCatalog) {
        if self
            .current
            .as_deref()
            .is_some_and(|id| catalog.get(id).is_none())
        {
            self.current = None;
        }
        self.back
            .retain(|id| id.as_deref().is_none_or(|id| catalog.get(id).is_some()));
        self.forward
            .retain(|id| id.as_deref().is_none_or(|id| catalog.get(id).is_some()));
    }

    /// A persistable snapshot of the session: identities and presentation state only.
    pub fn snapshot(&self) -> HelpSessionSnapshot {
        HelpSessionSnapshot {
            version: 1,
            visible: self.visible,
            mode: self.mode,
            current: self.current.clone(),
            back: self.back.clone(),
            forward: self.forward.clone(),
        }
    }

    /// Restores a snapshot against the current catalog: topics that are gone are dropped, and each history keeps at most 64 entries.
    pub fn restore(
        snapshot: HelpSessionSnapshot,
        catalog: &HelpCatalog,
    ) -> Result<Self, HelpSessionError> {
        if snapshot.version != 1 {
            return Err(HelpSessionError::UnsupportedSnapshotVersion(snapshot.version));
        }
        let valid_tail = |items: Vec<Option<String>>| {
            let start = items.len().saturating_sub(MAX_HISTORY);
            items
                .into_iter()
                .skip(start)
                .filter(|id| id.as_deref().is_none_or(|id| catalog.get(id).is_some()))
                .collect()
        };
        let mut result = Self {
            visible: snapshot.visible,
            mode: snapshot.mode,
            current: snapshot.current,
            back: valid_tail(snapshot.back),
            forward: valid_tail(snapshot.forward),
        };
        result.reconcile(catalog);
        Ok(result)
    }
}

fn push(history: &mut Vec<Option<String>>, id: Option<String>) {
    if history.last() == Some(&id) {
        return;
    }
    if history.len() == MAX_HISTORY {
        history.remove(0);
    }
    history.push(id);
}
