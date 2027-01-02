//! Sets of icons: `Workbook.IconSets`.

use crate::workbook::WorkbookObject;
use crate::{listed, place_of, Book, Excel};
use ferroui_spreadsheet_core::conditional::{self, IconSetKind};
use ferroui_visualbasic_runtime::{ClassBuilder, Fault, HostObject, Library, Object, Outcome, Value};
use std::rc::Rc;

/// The sets by their `XlIconSet`, from 1 on, and the `XlIcon` of their icons from the lowest value.
const SETS: [(IconSetKind, &[i32]); 20] = [
    (IconSetKind::ThreeArrows, &[3, 2, 1]),
    (IconSetKind::ThreeArrowsGray, &[6, 5, 4]),
    (IconSetKind::ThreeFlags, &[9, 8, 7]),
    (IconSetKind::ThreeTrafficLights1, &[12, 11, 10]),
    (IconSetKind::ThreeTrafficLights2, &[16, 15, 14]),
    (IconSetKind::ThreeSigns, &[18, 17, 10]),
    (IconSetKind::ThreeSymbols, &[21, 20, 19]),
    (IconSetKind::ThreeSymbols2, &[24, 23, 22]),
    (IconSetKind::FourArrows, &[3, 26, 25, 1]),
    (IconSetKind::FourArrowsGray, &[6, 28, 27, 4]),
    (IconSetKind::FourRedToBlack, &[32, 31, 30, 29]),
    (IconSetKind::FourRating, &[38, 39, 40, 41]),
    (IconSetKind::FourTrafficLights, &[13, 12, 11, 10]),
    (IconSetKind::FiveArrows, &[3, 26, 2, 25, 1]),
    (IconSetKind::FiveArrowsGray, &[6, 28, 5, 27, 4]),
    (IconSetKind::FiveRating, &[37, 38, 39, 40, 41]),
    (IconSetKind::FiveQuarters, &[36, 35, 34, 33, 32]),
    (IconSetKind::ThreeStars, &[44, 43, 42]),
    (IconSetKind::ThreeTriangles, &[47, 46, 45]),
    (IconSetKind::FiveBoxes, &[52, 51, 50, 49, 48]),
];

/// The icon of an `XlIcon`; `None` for none.
pub(super) fn icon_of_number(number: i32) -> Outcome<Option<conditional::Icon>> {
    if number == -1 {
        return Ok(None);
    }
    let found = SETS.iter().find_map(|(set, icons)| {
        let index = icons.iter().position(|icon| *icon == number)?;
        Some(conditional::Icon { set: *set, index: index as u8 })
    });
    found.map(Some).ok_or_else(Fault::argument)
}

/// The `XlIconSet` of a set.
pub(crate) fn number_of_set(kind: IconSetKind) -> i32 {
    SETS.iter().position(|(set, _)| *set == kind).map_or(1, |at| at as i32 + 1)
}

pub(crate) fn number_of_icon(icon: Option<conditional::Icon>) -> i32 {
    let found = icon.and_then(|icon| {
        let (_, icons) = SETS.iter().find(|(set, _)| *set == icon.set)?;
        icons.get(usize::from(icon.index))
    });
    found.copied().unwrap_or(-1)
}

/// `Workbook.IconSets`
struct IconSets {
    excel: Excel,
    book: Rc<dyn Book>,
}

impl HostObject for IconSets {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "IconSets")
    }
}

/// `IconSet`
#[derive(Clone)]
pub(super) struct IconSet {
    pub excel: Excel,
    pub book: Rc<dyn Book>,
    pub kind: IconSetKind,
}

impl HostObject for IconSet {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "IconSet")
    }
}

/// `Icon`: one of a set.
pub(crate) struct Icon {
    of: IconSet,
    index: u8,
}

impl HostObject for Icon {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Icon")
    }
}

impl Icon {
    pub(crate) fn icon(&self) -> Option<conditional::Icon> {
        Some(conditional::Icon { set: self.of.kind, index: self.index })
    }
}

pub(super) fn add_to_workbook(class: &mut ClassBuilder<'_, WorkbookObject>) {
    class.get("IconSets As IconSets", |_, this| {
        Ok(Object::new(IconSets { excel: this.excel.clone(), book: this.book.clone() }).into())
    });
}

pub(super) fn add(library: &mut Library) {
    library.class::<IconSets>("IconSets", |class| {
        fn set(this: &IconSets, at: usize) -> Value {
            Object::new(IconSet { excel: this.excel.clone(), book: this.book.clone(), kind: SETS[at].0 }).into()
        }
        crate::common(class, |this| &this.excel, |this| this.excel.book_object(&this.book));
        class
            .get("Count As Long", |_, _| Ok(Value::Long(SETS.len() as i32)))
            .get("Item(Index) As IconSet", |call, this| Ok(set(this, place_of(call, 0, SETS.len(), |_| String::new())?)))
            .is_default()
            .items(|_, this| Ok(listed((0..SETS.len()).map(|at| set(this, at)).collect())));
    });
    library.class::<IconSet>("IconSet", |class| {
        fn icon(this: &IconSet, at: usize) -> Value {
            Object::new(Icon { of: this.clone(), index: at as u8 }).into()
        }
        crate::common(class, |this| &this.excel, |this| this.excel.book_object(&this.book));
        class
            .get("ID As XlIconSet", |_, this| {
                let at = SETS.iter().position(|(kind, _)| *kind == this.kind);
                Ok(Value::Long(at.map_or(-1, |at| at as i32 + 1)))
            })
            .get("Count As Long", |_, this| Ok(Value::Long(this.kind.icon_count() as i32)))
            .get("Item(Index) As Icon", |call, this| {
                Ok(icon(this, place_of(call, 0, this.kind.icon_count(), |_| String::new())?))
            })
            .is_default()
            .items(|_, this| Ok(listed((0..this.kind.icon_count()).map(|at| icon(this, at)).collect())));
    });
    library.class::<Icon>("Icon", |class| {
        crate::common(class, |this| &this.of.excel, |this| Object::new(this.of.clone()));
        class.get("Index As Long", |_, this| Ok(Value::Long(i32::from(this.index) + 1)));
    });
}
