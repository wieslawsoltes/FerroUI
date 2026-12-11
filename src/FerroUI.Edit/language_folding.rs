#[cfg(test)]
use ferroui_edit_core::document::TextSnapshot;
use ferroui_edit_core::document::{
    DocumentChangeEventArgs, ILineTracker, LiveDocumentLine, TextDocument,
};
use ferroui_edit_core::folding::NewFolding;
use ferroui_textmate::{FoldMarker, FoldingRules};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

const FOLDING_LIMIT: usize = 5000;

struct Boundary {
    depth: Depth,
    end_above: usize,
}

enum Depth {
    Root,
    Indent(usize),
    MarkerEnd(usize),
}

/// What the folding pass needs of a line: its indentation (none for a blank line) and the
/// folding marker it holds. Reading it is the costly part of the pass (the text of the line and
/// the marker patterns), so the editor keeps it per line ([`FoldingLineCache`]).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LineClass {
    indent: Option<usize>,
    marker: Option<MarkerClass>,
}

#[derive(Clone, Debug, PartialEq)]
enum MarkerClass {
    /// A start marker, with the title after it.
    Start(Option<String>),
    End,
}

fn classify(
    text: &[u16],
    rules: &FoldingRules,
    tab_size: usize,
) -> Result<LineClass, Box<dyn std::error::Error>> {
    let Some(indent) = indentation(text, tab_size) else {
        return Ok(LineClass {
            indent: None,
            marker: None,
        });
    };
    let marker = match rules.marker(text)? {
        Some(FoldMarker::Start { end }) => {
            let title = String::from_utf16_lossy(&text[end..]);
            let title = title.trim();
            Some(MarkerClass::Start(
                (!title.is_empty()).then(|| title.to_owned()),
            ))
        }
        Some(FoldMarker::End) => Some(MarkerClass::End),
        None => None,
    };
    Ok(LineClass {
        indent: Some(indent),
        marker,
    })
}

/// Computes indentation and marker folds in a bottom-up pass, so region
/// markers and off-side blank lines can delimit ordinary indentation folds.
#[cfg(test)]
pub(crate) fn compute_foldings(
    snapshot: &TextSnapshot,
    rules: &FoldingRules,
    tab_size: usize,
) -> Result<Vec<NewFolding>, Box<dyn std::error::Error>> {
    let tab_size = tab_size.max(1);
    fold_lines(
        snapshot.line_count(),
        rules.off_side,
        |number| {
            let line = snapshot.get_line_by_number(number)?;
            let text = snapshot.get_text_utf16(line.offset, line.length)?;
            classify(&text, rules, tab_size)
        },
        |number| Ok(snapshot.get_line_by_number(number)?.end_offset()),
    )
}

/// The folding pass over the classes of the lines (`class_of` and `end_offset_of` take a line
/// number from 1).
fn fold_lines(
    line_count: usize,
    off_side: bool,
    mut class_of: impl FnMut(usize) -> Result<LineClass, Box<dyn std::error::Error>>,
    mut end_offset_of: impl FnMut(usize) -> Result<usize, Box<dyn std::error::Error>>,
) -> Result<Vec<NewFolding>, Box<dyn std::error::Error>> {
    let mut boundaries = vec![Boundary {
        depth: Depth::Root,
        end_above: line_count + 1,
    }];
    let mut marker_indices: Vec<usize> = Vec::new();
    let mut folds = Vec::new();
    for number in (1..=line_count).rev() {
        let class = class_of(number)?;
        let Some(indent) = class.indent else {
            if off_side {
                boundaries.last_mut().unwrap().end_above = number;
            }
            continue;
        };
        match class.marker {
            Some(MarkerClass::Start(title)) if !marker_indices.is_empty() => {
                let index = marker_indices.pop().expect("a closing marker");
                let Depth::MarkerEnd(closing_offset) = boundaries[index].depth else {
                    unreachable!("marker index points to a closing marker");
                };
                let mut fold = NewFolding::new(end_offset_of(number)?, closing_offset);
                fold.name = title;
                fold.is_definition = true;
                folds.push((indent, fold));
                boundaries.truncate(index);
                boundaries.push(Boundary {
                    depth: Depth::Indent(indent),
                    end_above: number,
                });
                continue;
            }
            Some(MarkerClass::End) => {
                marker_indices.push(boundaries.len());
                boundaries.push(Boundary {
                    depth: Depth::MarkerEnd(end_offset_of(number)?),
                    end_above: number,
                });
                continue;
            }
            _ => {}
        }
        if matches!(boundaries.last().unwrap().depth, Depth::Indent(current) if current > indent) {
            while matches!(boundaries.last().unwrap().depth, Depth::Indent(current) if current > indent)
            {
                boundaries.pop();
            }
            let end = boundaries.last().unwrap().end_above - 1;
            if end > number {
                folds.push((
                    indent,
                    NewFolding::new(end_offset_of(number)?, end_offset_of(end)?),
                ));
            }
        }
        let next = boundaries.last_mut().unwrap();
        if matches!(next.depth, Depth::Indent(current) if current == indent) {
            next.end_above = number;
        } else {
            boundaries.push(Boundary {
                depth: Depth::Indent(indent),
                end_above: number,
            });
        }
    }
    if folds.len() > FOLDING_LIMIT {
        folds.select_nth_unstable_by_key(FOLDING_LIMIT, |(indent, fold)| {
            (*indent, fold.start_offset)
        });
        folds.truncate(FOLDING_LIMIT);
        folds.sort_unstable_by_key(|(_, fold)| fold.start_offset);
    } else {
        folds.reverse();
    }
    Ok(folds.into_iter().map(|(_, fold)| fold).collect())
}

/// The classes of the lines of a document, kept between folding updates (#1495): a line tracker
/// forgets the class of a line whose text changes, and of a removed line, so an update reads the
/// text and runs the marker patterns of the changed lines only. The folding pass still walks
/// every line, from the kept classes.
///
/// The classes depend on the folding rules and the tab size: [`Self::compute`] starts over when
/// either differs from the last update, and the editor starts a new cache for another document or
/// another language configuration.
pub(crate) struct FoldingLineCache {
    classes: RefCell<HashMap<LiveDocumentLine, LineClass>>,
    /// The address of the rules and the tab size of the kept classes.
    key: Cell<Option<(usize, usize)>>,
}

impl FoldingLineCache {
    pub(crate) fn new() -> Self {
        Self {
            classes: RefCell::new(HashMap::new()),
            key: Cell::new(None),
        }
    }

    /// The number of lines whose class is kept.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.classes.borrow().len()
    }

    /// `compute_foldings` of the current text of `document`, from the kept classes.
    pub(crate) fn compute(
        &self,
        document: &TextDocument,
        rules: &FoldingRules,
        tab_size: usize,
    ) -> Result<Vec<NewFolding>, Box<dyn std::error::Error>> {
        let tab_size = tab_size.max(1);
        let key = (rules as *const FoldingRules as usize, tab_size);
        if self.key.replace(Some(key)) != Some(key) {
            self.classes.borrow_mut().clear();
        }
        let snapshot = document.create_snapshot();
        let lines = document.live_lines();
        let result = fold_lines(
            lines.len(),
            rules.off_side,
            |number| {
                let line = &lines[number - 1];
                if let Some(class) = self.classes.borrow().get(line) {
                    return Ok(class.clone());
                }
                let text = snapshot.get_text_utf16(line.offset()?, line.length())?;
                let class = classify(&text, rules, tab_size)?;
                self.classes
                    .borrow_mut()
                    .insert(line.clone(), class.clone());
                Ok(class)
            },
            |number| Ok(lines[number - 1].end_offset()?),
        );
        if result.is_err() {
            self.classes.borrow_mut().clear();
        }
        result
    }
}

impl ILineTracker for FoldingLineCache {
    fn before_remove_line(&self, line: &LiveDocumentLine) {
        self.classes.borrow_mut().remove(line);
    }
    fn set_line_length(&self, line: &LiveDocumentLine, _new_total_length: usize) {
        self.classes.borrow_mut().remove(line);
    }
    fn line_inserted(&self, insertion_position: &LiveDocumentLine, new_line: &LiveDocumentLine) {
        let mut classes = self.classes.borrow_mut();
        classes.remove(insertion_position);
        classes.remove(new_line);
    }
    fn rebuild_document(&self) {
        self.classes.borrow_mut().clear();
    }
    fn change_complete(&self, _change: &DocumentChangeEventArgs) {}
}

fn indentation(text: &[u16], tab_size: usize) -> Option<usize> {
    let mut columns = 0usize;
    for unit in text {
        match *unit {
            0x20 => columns = columns.saturating_add(1),
            0x09 => columns = columns.saturating_add(tab_size - columns % tab_size),
            _ => return Some(columns),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TextEditor;
    use ferroui_base::threading::Dispatcher;
    use ferroui_edit_core::document::TextDocument;
    use ferroui_textmate::{LanguageConfiguration, Registry, Theme};
    use std::rc::Rc;

    const CONFIG: &str = r#"{
        "folding":{"markers":{"start":{"pattern":"^\\s*// #region\\b","flags":"i"},"end":"^\\s*// #endregion\\b"}}
    }"#;

    #[test]
    fn indentation_and_markers_share_ranges_with_utf16_offsets() {
        let source = "// #REGION 😀\r\nfn x {\r\n  // #region inner\r\n   body\r\n  // #endregion\r\n}\r\n// #endregion\r\n// #region pending\r\nnext";
        let snapshot = TextSnapshot::from_text(source);
        let configuration = LanguageConfiguration::from_json(CONFIG).unwrap();
        let ranges =
            compute_foldings(&snapshot, &configuration.folding_rules().unwrap(), 4).unwrap();
        let offsets: Vec<_> = ranges
            .iter()
            .map(|range| (range.start_offset, range.end_offset, range.name.as_deref()))
            .collect();
        let end = |line| snapshot.get_line_by_number(line).unwrap().end_offset();
        assert_eq!(
            offsets,
            vec![
                (end(1), end(7), Some("😀")),
                (end(2), end(5), None),
                (end(3), end(5), Some("inner")),
            ]
        );
        assert!(ranges[0].is_definition);
    }

    #[test]
    fn off_side_folds_exclude_trailing_blank_lines_and_expand_tabs() {
        let source = TextSnapshot::from_text("start\n\tchild\n    sibling\n\nnext");
        let config = LanguageConfiguration::from_json(r#"{"folding":{"offSide":true}}"#).unwrap();
        let ranges = compute_foldings(&source, &config.folding_rules().unwrap(), 4).unwrap();
        let end = |line| source.get_line_by_number(line).unwrap().end_offset();
        assert_eq!(ranges, vec![NewFolding::new(end(1), end(3))]);
        let ranges = compute_foldings(&source, &FoldingRules::default(), 4).unwrap();
        assert_eq!(ranges, vec![NewFolding::new(end(1), end(4))]);
    }

    #[test]
    fn automatic_folding_tracks_edits_configuration_and_document_replacement() {
        let _scope = crate::tests::test_scope();
        let editor = TextEditor::new();
        let mut registry = Registry::new();
        registry
            .add_grammar_json(r#"{"scopeName":"source.fold","patterns":[]}"#)
            .unwrap();
        let installation = editor.install_textmate(
            registry.load_grammar("source.fold").unwrap(),
            Theme::default(),
        );
        editor
            .set_text("// #region title\n  body\n// #endregion")
            .unwrap();
        let manager = editor.install_language_folding();
        let configuration = LanguageConfiguration::from_json(CONFIG).unwrap();
        installation
            .set_language_configuration(Some(&configuration))
            .unwrap();
        Dispatcher::ui_thread().run_jobs(None);
        let folds = manager.all_foldings();
        assert_eq!(folds.len(), 1);
        assert_eq!(folds[0].title().as_deref(), Some("title"));
        let start = folds[0].start_offset();
        folds[0].set_is_folded(true);
        editor.document().insert(0, "\n").unwrap();
        Dispatcher::ui_thread().run_jobs(None);
        let updated = manager.all_foldings();
        assert_eq!(updated[0].start_offset(), start + 1);
        assert!(updated[0].is_folded());

        editor.set_document(TextDocument::from_text("root\n  child\n"));
        Dispatcher::ui_thread().run_jobs(None);
        let replacement = editor.folding_manager().unwrap();
        assert!(!Rc::ptr_eq(&manager, &replacement));
        let folds = replacement.all_foldings();
        assert_eq!(folds.len(), 1);
        assert!(!folds[0].is_folded());

        editor.document().insert(0, "new ").unwrap();
        editor.uninstall_folding();
        let manual = editor.install_folding();
        manual.create_folding(0, 1).unwrap();
        Dispatcher::ui_thread().run_jobs(None);
        assert_eq!(manual.all_foldings()[0].start_offset(), 0);
    }

    /// The kept classes give the folds of a fresh pass after every kind of edit, and an update
    /// reads only the lines the edit touched (#1495).
    #[test]
    fn cached_line_classes_follow_edits_and_read_only_changed_lines() {
        let document = TextDocument::from_text(
            "// #region one\nfn a {\n  body\n}\n// #endregion\nfn b {\n  x\n  y\n}\n",
        );
        let configuration = LanguageConfiguration::from_json(CONFIG).unwrap();
        let rules = configuration.folding_rules().unwrap();
        let cache = Rc::new(FoldingLineCache::new());
        let tracker: Rc<dyn ILineTracker> = cache.clone();
        let _registration = document.add_line_tracker(tracker);
        let fresh = |document: &TextDocument| {
            compute_foldings(&document.create_snapshot(), &rules, 4).unwrap()
        };
        assert_eq!(
            cache.compute(&document, &rules, 4).unwrap(),
            fresh(&document)
        );
        let lines = document.line_count();
        assert_eq!(cache.len(), lines);

        // A change inside a line forgets that line only.
        let offset = document.get_line_by_number(3).unwrap().offset;
        document.insert(offset, "  ").unwrap();
        assert_eq!(cache.len(), lines - 1);
        assert_eq!(
            cache.compute(&document, &rules, 4).unwrap(),
            fresh(&document)
        );
        assert_eq!(cache.len(), lines);

        // New lines, removed lines and a marker typed into a line.
        let offset = document.get_line_by_number(7).unwrap().offset;
        document.insert(offset, "  new\n  lines\n").unwrap();
        assert_eq!(
            cache.compute(&document, &rules, 4).unwrap(),
            fresh(&document)
        );
        let second = document.get_line_by_number(2).unwrap();
        let fourth = document.get_line_by_number(4).unwrap();
        document
            .remove(
                second.offset,
                fourth.offset + fourth.total_length() - second.offset,
            )
            .unwrap();
        assert_eq!(
            cache.compute(&document, &rules, 4).unwrap(),
            fresh(&document)
        );
        let last = document.get_line_by_number(document.line_count()).unwrap();
        document
            .insert(last.offset, "// #region tail\nz\n// #endregion")
            .unwrap();
        assert_eq!(
            cache.compute(&document, &rules, 4).unwrap(),
            fresh(&document)
        );
        assert_eq!(cache.len(), document.line_count());

        // Other rules or another tab size start over; a replaced text forgets every line.
        let defaults = FoldingRules::default();
        let expected = compute_foldings(&document.create_snapshot(), &defaults, 2).unwrap();
        assert_eq!(cache.compute(&document, &defaults, 2).unwrap(), expected);
        document
            .replace(0, document.text_length(), "a\n  b\n")
            .unwrap();
        assert_eq!(cache.len(), 0);
        let expected = compute_foldings(&document.create_snapshot(), &defaults, 2).unwrap();
        assert_eq!(cache.compute(&document, &defaults, 2).unwrap(), expected);
    }
}
