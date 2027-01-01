//! Automation of the control: the peer of a rich text block, with a child for each heading of the
//! document, so that a screen reader can move from heading to heading and read their levels.

use crate::MarkdownTextBlock;
use ferroui_base::{ferro_class, instantiate, FerroObjectImpl, Rect, Ref, WeakRef};
use ferroui_controls::automation::peers::{
    AutomationControlType, AutomationPeer, AutomationPeerImpl, AutomationPeerImplExt, ControlAutomationPeer,
    ControlAutomationPeerImpl, RichTextBlockAutomationPeer,
};
use ferroui_controls::documents::Paragraph;
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

/// The automation peer of [`MarkdownTextBlock`]: the text of a rich text block, with its links,
/// embedded controls and one [`MarkdownHeadingAutomationPeer`] for each heading.
#[repr(C)]
pub struct MarkdownTextBlockAutomationPeer {
    base: RichTextBlockAutomationPeer,
    /// The heading peers and the build of the document they were made for.
    headings: RefCell<(u64, Vec<Ref<AutomationPeer>>)>,
}

ferro_class!(MarkdownTextBlockAutomationPeer: RichTextBlockAutomationPeer);
ferroui_base::ferro_class_info!(MarkdownTextBlockAutomationPeer {});

#[ferroui_base::ferro_override]
impl FerroObjectImpl for MarkdownTextBlockAutomationPeer {}
#[ferroui_base::ferro_override]
impl ControlAutomationPeerImpl for MarkdownTextBlockAutomationPeer {}
#[ferroui_base::ferro_override]
impl AutomationPeerImpl for MarkdownTextBlockAutomationPeer {
    fn get_or_create_children_core(this: &Self) -> Rc<Vec<Ref<AutomationPeer>>> {
        let children = Self::parent_get_or_create_children_core(this);
        let headings = this.heading_peers();
        if headings.is_empty() {
            children
        } else {
            Rc::new(children.iter().cloned().chain(headings).collect())
        }
    }
}

impl MarkdownTextBlockAutomationPeer {
    /// Creates the peer of `owner`.
    pub fn new(owner: &MarkdownTextBlock) -> Ref<Self> {
        instantiate(Self {
            base: RichTextBlockAutomationPeer::construct(owner),
            headings: RefCell::new((u64::MAX, Vec::new())),
        })
    }

    fn try_markdown(&self) -> Option<Ref<MarkdownTextBlock>> {
        ControlAutomationPeer::try_owner(self)?.cast()
    }

    /// The peers of the headings of the current document; made again after a build.
    fn heading_peers(&self) -> Vec<Ref<AutomationPeer>> {
        let Some(owner) = self.try_markdown() else { return Vec::new() };
        let generation = owner.generation();
        if self.headings.borrow().0 != generation {
            let container: Ref<AutomationPeer> = self.to_ref().upcast();
            let peers = owner
                .headings()
                .into_iter()
                .map(|(paragraph, level)| MarkdownHeadingAutomationPeer::new(&owner, &paragraph, level, &container).upcast())
                .collect();
            *self.headings.borrow_mut() = (generation, peers);
        }
        self.headings.borrow().1.clone()
    }
}

/// The automation peer of a heading of a [`MarkdownTextBlock`]: text with a heading level from
/// 1 to 6, bounded by the lines of the heading.
#[repr(C)]
pub struct MarkdownHeadingAutomationPeer {
    base: AutomationPeer,
    owner: WeakRef<MarkdownTextBlock>,
    paragraph: WeakRef<Paragraph>,
    level: u8,
    parent: RefCell<Option<WeakRef<AutomationPeer>>>,
}

ferro_class!(MarkdownHeadingAutomationPeer: AutomationPeer);
ferroui_base::ferro_class_info!(MarkdownHeadingAutomationPeer {});

#[ferroui_base::ferro_override]
impl FerroObjectImpl for MarkdownHeadingAutomationPeer {}

#[ferroui_base::ferro_override]
impl AutomationPeerImpl for MarkdownHeadingAutomationPeer {
    fn bring_into_view_core(this: &Self) {
        if let Some(owner) = this.owner.upgrade() {
            match this.local_bounds() {
                Some(bounds) => owner.bring_into_view_rect(bounds),
                None => owner.bring_into_view(),
            }
        }
    }
    fn get_accelerator_key_core(_this: &Self) -> Option<String> {
        None
    }
    fn get_access_key_core(_this: &Self) -> Option<String> {
        None
    }
    fn get_automation_control_type_core(_this: &Self) -> AutomationControlType {
        AutomationControlType::Text
    }
    fn get_automation_id_core(_this: &Self) -> Option<String> {
        None
    }
    fn get_bounding_rectangle_core(this: &Self) -> Rect {
        let (Some(owner), Some(bounds)) = (this.owner.upgrade(), this.local_bounds()) else {
            return Rect::default();
        };
        let Some(root) = owner.visual_root() else { return Rect::default() };
        owner.transform_to_visual(&root).map_or_else(Rect::default, |transform| bounds.transform_to_aabb(transform))
    }
    fn get_or_create_children_core(_this: &Self) -> Rc<Vec<Ref<AutomationPeer>>> {
        Rc::new(Vec::new())
    }
    fn get_class_name_core(_this: &Self) -> String {
        "Paragraph".to_owned()
    }
    fn get_labeled_by_core(_this: &Self) -> Option<Ref<AutomationPeer>> {
        None
    }
    fn get_name_core(this: &Self) -> Option<String> {
        this.paragraph.upgrade().and_then(|paragraph| paragraph.inlines().text())
    }
    fn get_heading_level_core(this: &Self) -> i32 {
        i32::from(this.level)
    }
    fn get_parent_core(this: &Self) -> Option<Ref<AutomationPeer>> {
        this.parent.borrow().as_ref().and_then(WeakRef::upgrade)
    }
    fn has_keyboard_focus_core(_this: &Self) -> bool {
        false
    }
    fn is_content_element_core(_this: &Self) -> bool {
        true
    }
    fn is_control_element_core(_this: &Self) -> bool {
        true
    }
    fn is_enabled_core(this: &Self) -> bool {
        this.owner.upgrade().is_some_and(|owner| owner.is_effectively_enabled())
    }
    fn is_keyboard_focusable_core(_this: &Self) -> bool {
        false
    }
    fn set_focus_core(_this: &Self) {}
    fn show_context_menu_core(_this: &Self) -> bool {
        false
    }
    fn try_set_parent(this: &Self, parent: Option<Ref<AutomationPeer>>) -> bool {
        *this.parent.borrow_mut() = parent.map(|peer| peer.downgrade());
        true
    }
    fn is_element_available_core(this: &Self) -> bool {
        this.owner.upgrade().is_some() && this.paragraph.upgrade().is_some()
    }
}

impl MarkdownHeadingAutomationPeer {
    fn new(owner: &MarkdownTextBlock, paragraph: &Ref<Paragraph>, level: u8, parent: &Ref<AutomationPeer>) -> Ref<Self> {
        instantiate(Self {
            base: AutomationPeer::construct(),
            owner: owner.to_ref().downgrade(),
            paragraph: paragraph.downgrade(),
            level,
            parent: RefCell::new(Some(parent.downgrade())),
        })
    }

    /// The heading level, from 1 to 6.
    pub fn level(&self) -> u8 {
        self.level
    }

    /// The UTF-16 range of the heading in the text of the document.
    fn text_range(&self, owner: &MarkdownTextBlock) -> Option<Range<usize>> {
        let paragraph = self.paragraph.upgrade()?;
        let mut offset = 0;
        for block in owner.blocks().snapshot().iter() {
            let length = block.text_length();
            if block.cast::<Paragraph>().is_some_and(|candidate| candidate == paragraph) {
                return Some(offset..offset + length);
            }
            // Blocks are separated by one paragraph separator.
            offset += length + 1;
        }
        None
    }

    /// The bounds of the lines of the heading in the coordinates of the control.
    fn local_bounds(&self) -> Option<Rect> {
        let owner = self.owner.upgrade()?;
        let range = self.text_range(&owner)?;
        owner.get_rects_for_range(range).into_iter().reduce(|first, next| first.union(next))
    }
}
