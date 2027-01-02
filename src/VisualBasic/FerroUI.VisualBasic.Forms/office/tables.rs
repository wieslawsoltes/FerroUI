//! The records of the controls: the bits of their masks with the values that they stand for.

use super::fields::Field;
use super::fields::Shape::{Byte, Flag, Font, Guid, Long, Pair, Picture, Short, Text, Texts, Word};

/// 2.2.1.2
pub(super) const COMMAND_BUTTON: &[Field] = &[
    Field(0, Long, "ForeColor"),
    Field(1, Long, "BackColor"),
    Field(2, Long, "VariousPropertyBits"),
    Field(3, Text, "Caption"),
    Field(4, Long, "PicturePosition"),
    Field(5, Pair, "Size"),
    Field(6, Byte, "MousePointer"),
    Field(7, Picture, "Picture"),
    Field(8, Word, "Accelerator"),
    Field(9, Flag, "TakeFocusOnClick"),
    Field(10, Picture, "MouseIcon"),
];

/// 2.2.3.2
pub(super) const IMAGE: &[Field] = &[
    Field(2, Flag, "AutoSize"),
    Field(3, Long, "BorderColor"),
    Field(4, Long, "BackColor"),
    Field(5, Byte, "BorderStyle"),
    Field(6, Byte, "MousePointer"),
    Field(7, Byte, "PictureSizeMode"),
    Field(8, Byte, "SpecialEffect"),
    Field(9, Pair, "Size"),
    Field(10, Picture, "Picture"),
    Field(11, Byte, "PictureAlignment"),
    Field(12, Flag, "PictureTiling"),
    Field(13, Long, "VariousPropertyBits"),
    Field(14, Picture, "MouseIcon"),
];

/// 2.2.4.2
pub(super) const LABEL: &[Field] = &[
    Field(0, Long, "ForeColor"),
    Field(1, Long, "BackColor"),
    Field(2, Long, "VariousPropertyBits"),
    Field(3, Text, "Caption"),
    Field(4, Long, "PicturePosition"),
    Field(5, Pair, "Size"),
    Field(6, Byte, "MousePointer"),
    Field(7, Long, "BorderColor"),
    Field(8, Word, "BorderStyle"),
    Field(9, Word, "SpecialEffect"),
    Field(10, Picture, "Picture"),
    Field(11, Word, "Accelerator"),
    Field(12, Picture, "MouseIcon"),
];

/// 2.2.5.2: text boxes, lists, combo boxes, check boxes, option buttons and toggle buttons.
pub(super) const MORPH_DATA: &[Field] = &[
    Field(0, Long, "VariousPropertyBits"),
    Field(1, Long, "BackColor"),
    Field(2, Long, "ForeColor"),
    Field(3, Long, "MaxLength"),
    Field(4, Byte, "BorderStyle"),
    Field(5, Byte, "ScrollBars"),
    Field(6, Byte, "DisplayStyle"),
    Field(7, Byte, "MousePointer"),
    Field(8, Pair, "Size"),
    Field(9, Word, "PasswordChar"),
    Field(10, Long, "ListWidth"),
    Field(11, Word, "BoundColumn"),
    Field(12, Short, "TextColumn"),
    Field(13, Short, "ColumnCount"),
    Field(14, Word, "ListRows"),
    Field(15, Word, "cColumnInfo"),
    Field(16, Byte, "MatchEntry"),
    Field(17, Byte, "ListStyle"),
    Field(18, Byte, "ShowDropButtonWhen"),
    Field(20, Byte, "DropButtonStyle"),
    Field(21, Byte, "MultiSelect"),
    Field(22, Text, "Value"),
    Field(23, Text, "Caption"),
    Field(24, Long, "PicturePosition"),
    Field(25, Long, "BorderColor"),
    Field(26, Long, "SpecialEffect"),
    Field(27, Picture, "MouseIcon"),
    Field(28, Picture, "Picture"),
    Field(29, Word, "Accelerator"),
    Field(32, Text, "GroupName"),
];
/// A bit of that mask that is always set.
pub(super) const MORPH_DATA_ALWAYS: u64 = 1 << 31;

/// 2.2.5.7
pub(super) const COLUMN: &[Field] = &[Field(0, Long, "Width")];

/// 2.2.6.2
pub(super) const MULTI_PAGE: &[Field] = &[Field(1, Long, "PageCount"), Field(2, Long, "ID"), Field(3, Flag, "Flags")];

/// 2.2.6.4.2
pub(super) const PAGE: &[Field] = &[Field(1, Long, "TransitionEffect"), Field(2, Long, "TransitionPeriod")];

/// 2.2.7.2
pub(super) const SCROLL_BAR: &[Field] = &[
    Field(0, Long, "ForeColor"),
    Field(1, Long, "BackColor"),
    Field(2, Long, "VariousPropertyBits"),
    Field(3, Pair, "Size"),
    Field(4, Byte, "MousePointer"),
    Field(5, Long, "Min"),
    Field(6, Long, "Max"),
    Field(7, Long, "Position"),
    Field(9, Long, "PrevEnabled"),
    Field(10, Long, "NextEnabled"),
    Field(11, Long, "SmallChange"),
    Field(12, Long, "LargeChange"),
    Field(13, Long, "Orientation"),
    Field(14, Short, "ProportionalThumb"),
    Field(15, Long, "Delay"),
    Field(16, Picture, "MouseIcon"),
];

/// 2.2.8.2
pub(super) const SPIN_BUTTON: &[Field] = &[
    Field(0, Long, "ForeColor"),
    Field(1, Long, "BackColor"),
    Field(2, Long, "VariousPropertyBits"),
    Field(3, Pair, "Size"),
    Field(5, Long, "Min"),
    Field(6, Long, "Max"),
    Field(7, Long, "Position"),
    Field(8, Long, "PrevEnabled"),
    Field(9, Long, "NextEnabled"),
    Field(10, Long, "SmallChange"),
    Field(11, Long, "Orientation"),
    Field(12, Long, "Delay"),
    Field(13, Picture, "MouseIcon"),
    Field(14, Byte, "MousePointer"),
];

/// 2.2.9.2
pub(super) const TAB_STRIP: &[Field] = &[
    Field(0, Long, "ListIndex"),
    Field(1, Long, "BackColor"),
    Field(2, Long, "ForeColor"),
    Field(4, Pair, "Size"),
    Field(5, Texts, "Items"),
    Field(6, Byte, "MousePointer"),
    Field(8, Long, "TabOrientation"),
    Field(9, Long, "TabStyle"),
    Field(10, Flag, "MultiRow"),
    Field(11, Long, "TabFixedWidth"),
    Field(12, Long, "TabFixedHeight"),
    Field(13, Flag, "Tooltips"),
    Field(15, Texts, "TipStrings"),
    Field(17, Texts, "TabNames"),
    Field(18, Long, "VariousPropertyBits"),
    Field(19, Flag, "NewVersion"),
    Field(20, Long, "TabsAllocated"),
    Field(21, Texts, "Tags"),
    Field(22, Long, "TabData"),
    Field(23, Texts, "Accelerators"),
    Field(24, Picture, "MouseIcon"),
];

/// 2.2.10.2
pub(super) const FORM: &[Field] = &[
    Field(1, Long, "BackColor"),
    Field(2, Long, "ForeColor"),
    Field(3, Long, "NextAvailableID"),
    Field(6, Long, "BooleanProperties"),
    Field(7, Byte, "BorderStyle"),
    Field(8, Byte, "MousePointer"),
    Field(9, Byte, "ScrollBars"),
    Field(10, Pair, "DisplayedSize"),
    Field(11, Pair, "LogicalSize"),
    Field(12, Pair, "ScrollPosition"),
    Field(13, Long, "GroupCnt"),
    Field(15, Picture, "MouseIcon"),
    Field(16, Byte, "Cycle"),
    Field(17, Byte, "SpecialEffect"),
    Field(18, Long, "BorderColor"),
    Field(19, Text, "Caption"),
    Field(20, Font, "Font"),
    Field(21, Picture, "Picture"),
    Field(22, Long, "Zoom"),
    Field(23, Byte, "PictureAlignment"),
    Field(24, Flag, "PictureTiling"),
    Field(25, Byte, "PictureSizeMode"),
    Field(26, Long, "ShapeCookie"),
    Field(27, Long, "DrawBuffer"),
];

/// 2.2.10.10.2
pub(super) const CLASS_INFO: &[Field] = &[
    Field(0, Guid, "ClsID"),
    Field(1, Guid, "DispEvent"),
    Field(3, Guid, "DefaultProg"),
    // Two numbers of two bytes.
    Field(4, Long, "ClassFlags"),
    Field(5, Long, "CountOfMethods"),
    Field(6, Long, "DispidBind"),
    Field(7, Word, "GetBindIndex"),
    Field(8, Word, "PutBindIndex"),
    Field(9, Word, "BindType"),
    Field(10, Word, "GetValueIndex"),
    Field(11, Word, "PutValueIndex"),
    Field(12, Word, "ValueType"),
    Field(13, Long, "DispidRowset"),
    Field(14, Word, "SetRowset"),
];

/// 2.2.10.12.2
pub(super) const SITE: &[Field] = &[
    Field(0, Text, "Name"),
    Field(1, Text, "Tag"),
    Field(2, Long, "ID"),
    Field(3, Long, "HelpContextID"),
    Field(4, Long, "BitFlags"),
    Field(5, Long, "ObjectStreamSize"),
    Field(6, Short, "TabIndex"),
    Field(7, Word, "ClsidCacheIndex"),
    Field(8, Pair, "Position"),
    Field(9, Word, "GroupID"),
    Field(11, Text, "ControlTipText"),
    Field(12, Text, "RuntimeLicKey"),
    Field(13, Text, "ControlSource"),
    Field(14, Text, "RowSource"),
];

/// 2.3.2
pub(super) const TEXT_PROPERTIES: &[Field] = &[
    Field(0, Text, "FontName"),
    Field(1, Long, "FontEffects"),
    Field(2, Long, "FontHeight"),
    Field(4, Byte, "FontCharSet"),
    Field(5, Byte, "FontPitchAndFamily"),
    Field(6, Byte, "ParagraphAlign"),
    Field(7, Word, "FontWeight"),
];

/// The bits of `VariousPropertyBits` (2.5.96.1) with the properties that they are. `Alignment` is
/// written the other way around, and the four bits of `IMEMode` are not here.
pub(super) const VARIOUS: &[(u8, &str)] = &[
    (1, "Enabled"),
    (2, "Locked"),
    (3, "BackStyle"),
    (10, "ColumnHeads"),
    (11, "IntegralHeight"),
    (12, "MatchRequired"),
    (13, "Alignment"),
    (19, "DragBehavior"),
    (20, "EnterKeyBehavior"),
    (21, "EnterFieldBehavior"),
    (22, "TabKeyBehavior"),
    (23, "WordWrap"),
    (26, "SelectionMargin"),
    (27, "AutoWordSelect"),
    (28, "AutoSize"),
    (29, "HideSelection"),
    (30, "AutoTab"),
    (31, "MultiLine"),
];
/// The first of the four bits of `IMEMode`.
pub(super) const INPUT_MODE: u8 = 15;
/// The bit of `Editable`, which `Style` of a combo box gives.
pub(super) const EDITABLE: u8 = 14;
