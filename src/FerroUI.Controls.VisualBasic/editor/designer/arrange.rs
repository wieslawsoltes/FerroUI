//! The commands that put controls in order: beside each other, as large as each other, and in front
//! of each other.

use super::FormWindow;
use crate::editor::VisualBasicCommand;
use ferroui_visualbasic_forms::FormItem;

impl FormWindow {
    /// Runs a command that arranges the selected controls. Says whether it is one.
    pub fn arrange(&self, command: VisualBasicCommand) -> bool {
        use VisualBasicCommand as C;
        let items = self.controls();
        let Some(first) = items.last().map(FormItem::area) else { return false };
        let [left, top, width, height] = first;
        let grid = self.owner.upgrade().map_or(6.0, |owner| owner.options().grid);
        let to_grid = |value: f64| (value / grid).round() * grid;
        let each = |change: &dyn Fn([f64; 4]) -> [f64; 4]| {
            if self.may_edit() {
                items.iter().for_each(|own| own.set_area(change(own.area())));
                self.commit(None);
            }
        };
        match command {
            C::AlignLefts => each(&|own| [left, own[1], own[2], own[3]]),
            C::AlignCenters => each(&|own| [left + (width - own[2]) / 2.0, own[1], own[2], own[3]]),
            C::AlignRights => each(&|own| [left + width - own[2], own[1], own[2], own[3]]),
            C::AlignTops => each(&|own| [own[0], top, own[2], own[3]]),
            C::AlignMiddles => each(&|own| [own[0], top + (height - own[3]) / 2.0, own[2], own[3]]),
            C::AlignBottoms => each(&|own| [own[0], top + height - own[3], own[2], own[3]]),
            C::AlignToGrid => each(&|own| [to_grid(own[0]), to_grid(own[1]), own[2], own[3]]),
            C::SameWidth => each(&|own| [own[0], own[1], width, own[3]]),
            C::SameHeight => each(&|own| [own[0], own[1], own[2], height]),
            C::SameSize => each(&|own| [own[0], own[1], width, height]),
            C::CenterHorizontally | C::CenterVertically => self.center(&items, command == C::CenterHorizontally),
            C::SpaceHorizontally | C::SpaceVertically => self.space(&items, command == C::SpaceHorizontally),
            C::SizeToFit => {
                if self.may_edit() {
                    for item in &items {
                        item.size_to_fit();
                    }
                    self.commit(None);
                }
            }
            C::BringToFront | C::SendToBack | C::BringForward | C::SendBackward => self.order(&items, command),
            _ => return false,
        }
        true
    }

    /// Puts all of them together into the middle of what they are in.
    fn center(&self, items: &[FormItem], is_horizontal: bool) {
        let Some(parent) = items.last().and_then(FormItem::parent).filter(|_| self.may_edit()) else { return };
        let Some(room) = self.host().room_of(&parent) else { return };
        let Some(scale) = items.last().map(|own| self.host().scale_of(own)) else { return };
        let at = usize::from(!is_horizontal);
        let size = if is_horizontal { room.width } else { room.height } / scale;
        let items: Vec<&FormItem> = items.iter().filter(|own| own.parent().as_ref() == Some(&parent)).collect();
        let low = items.iter().map(|own| own.area()[at]).fold(f64::INFINITY, f64::min);
        let high = items.iter().map(|own| own.area()[at] + own.area()[at + 2]).fold(f64::NEG_INFINITY, f64::max);
        let shift = (size - (high - low)) / 2.0 - low;
        for item in items {
            let mut area = item.area();
            area[at] += shift;
            item.set_area(area);
        }
        self.commit(None);
    }

    /// Makes the gaps between them equal. The first and the last one stay.
    fn space(&self, items: &[FormItem], is_horizontal: bool) {
        if items.len() < 3 || !self.may_edit() {
            return;
        }
        let at = usize::from(!is_horizontal);
        let mut sorted: Vec<&FormItem> = items.iter().collect();
        sorted.sort_by(|one, two| one.area()[at].total_cmp(&two.area()[at]));
        let (first, last) = (sorted[0].area(), sorted[sorted.len() - 1].area());
        let between: f64 = sorted[1..sorted.len() - 1].iter().map(|own| own.area()[at + 2]).sum();
        let gap = (last[at] - (first[at] + first[at + 2]) - between) / (sorted.len() - 1) as f64;
        let mut place = first[at] + first[at + 2] + gap;
        for item in &sorted[1..sorted.len() - 1] {
            let mut area = item.area();
            area[at] = place;
            place += area[at + 2] + gap;
            item.set_area(area);
        }
        self.commit(None);
    }

    /// Changes which of them cover others.
    fn order(&self, items: &[FormItem], command: VisualBasicCommand) {
        use VisualBasicCommand as C;
        if !self.may_edit() {
            return;
        }
        let mut sorted: Vec<&FormItem> = items.iter().collect();
        sorted.sort_by_key(|own| own.place());
        // Those that come last are in front, so that the order among them stays.
        if matches!(command, C::SendToBack | C::BringForward) {
            sorted.reverse();
        }
        for item in sorted {
            let at = item.place().unwrap_or(0);
            item.move_to(match command {
                C::BringToFront => usize::MAX,
                C::SendToBack => 0,
                C::BringForward => at + 1,
                _ => at.saturating_sub(1),
            });
        }
        self.commit(None);
    }
}
