//! Indexed compiled resource rows, with the development capture path preserved.

use super::*;

pub(super) trait Row: 'static {
    fn info(&self) -> (&'static str, i32, i32);
    fn build(&self, place: &Place, document: &DocumentInfo) -> Result<MarkupValue, XamlLoadError>;
}

macro_rules! row {
    ($type:ty, $build:ident) => {
        impl Row for $type {
            fn info(&self) -> (&'static str, i32, i32) { (self.key, self.line, self.position) }
            fn build(&self, place: &Place, document: &DocumentInfo) -> Result<MarkupValue, XamlLoadError> {
                $build(place, document, self)
            }
        }
    };
}
row!(ResourceAliasRow, build_resource_alias);
row!(LiteralBrushRow, build_literal_brush);
row!(DynamicBrushRow, build_dynamic_brush);
row!(StaticBrushRow, build_static_brush);

/// Where the rows of a table come from: a slice of rows, or a packed table (#855) whose records
/// are decoded when a row is read. A row that cannot be read is the error of the table.
pub(super) trait RowSource: Copy + 'static {
    type Row: Row + Copy;
    fn len(&self) -> usize;
    fn row(&self, index: usize) -> Result<Self::Row, XamlLoadError>;
}

impl<R: Row + Copy> RowSource for &'static [R] {
    type Row = R;
    fn len(&self) -> usize { <[R]>::len(self) }
    fn row(&self, index: usize) -> Result<R, XamlLoadError> {
        self.get(index).copied().ok_or_else(|| super::packed::out_of_range(index))
    }
}

#[cfg(any(feature = "source-overlays", all(feature = "hot-reload", debug_assertions)))]
pub(super) fn add_rows<S: RowSource>(
    dictionary: &Ref<ResourceDictionary>, context: &Rc<XamlIlContext>, document: &'static DocumentInfo,
    rows: S,
) -> Result<(), XamlLoadError> {
    for index in 0..rows.len() {
        let row = rows.row(index)?;
        let builder = DeferredContentBuilder::try_new(move |provider| row.build(&Place::Provider(provider), document));
        let (key, line, position) = row.info();
        add_deferred_row(dictionary, key, context, builder, line, position)?;
    }
    Ok(())
}

#[cfg(not(any(feature = "source-overlays", all(feature = "hot-reload", debug_assertions))))]
mod indexed {
    use super::*;
    use std::cell::RefCell;
    use ferroui_base::controls::{DeferredContentFailed, DeferredResourceGroup, IDeferredResourceGroup, ResourceKey};

    struct Rows<S: RowSource> {
        rows: S,
        document: &'static DocumentInfo,
        /// The captures of the rows (#1519), each with the first row that takes it: a row takes
        /// the capture of the last entry that starts at or before it. Rows are added in order,
        /// so the entries are ordered; a table added under unchanged parents has one.
        captures: RefCell<Vec<(usize, DeferredCapture)>>,
    }

    impl<S: RowSource> Rows<S> {
        fn capture(&self, index: usize) -> DeferredCapture {
            let captures = self.captures.borrow();
            let at = captures.partition_point(|(first, _)| *first <= index);
            captures[at.checked_sub(1).expect("an indexed row has a compact capture")].1.clone()
        }
    }

    // `release` keeps the default: the captures hold no value of their own (rows whose capture
    // owns one are added as ordinary deferred content), and they are shared by many rows.
    impl<S: RowSource> IDeferredResourceGroup for Rows<S> {
        fn try_build(
            &self, index: usize, provider: Option<&Rc<dyn IServiceProvider>>,
        ) -> Result<MarkupValue, DeferredContentFailed> {
            // Release the borrow before application code runs: a resource build
            // can reenter registration/lookup on the same dictionary.
            let capture = self.capture(index);
            // The dictionary that holds a row is the only one that builds it (`DeferredResourceGroup`),
            // and gives no services: a row sees what is around its declaration, and nothing else.
            debug_assert!(provider.is_none(), "a row is built with services");
            let built = self.rows.row(index).and_then(|row| row.build(&Place::Declaration(&capture), self.document));
            match built {
                Ok(value) => Ok(value),
                Err(error) => {
                    crate::xaml_error_scope::report_or_raise(error);
                    Err(DeferredContentFailed)
                }
            }
        }
    }

    pub(in super::super) fn add_rows<S: RowSource>(
        dictionary: &Ref<ResourceDictionary>, context: &Rc<XamlIlContext>, document: &'static DocumentInfo,
        rows: S,
    ) -> Result<(), XamlLoadError> {
        if rows.len() == 0 { return Ok(()); }
        let source = Rc::new(Rows { rows, document, captures: RefCell::new(Vec::new()) });
        let group = DeferredResourceGroup::new(source.clone());
        // The capture of the previous row, the generation of `context` it was taken at, whether
        // it owns a value, and whether it is in `captures` yet.
        let mut current: Option<(u64, DeferredCapture, bool, bool)> = None;
        for index in 0..rows.len() {
            let row = rows.row(index)?;
            let (key, line, position) = row.info();
            // A notification of a preceding insertion may have changed the parent stack of the
            // declaration: the capture is taken again when the generation of the context moved.
            let generation = context.capture_generation();
            if current.as_ref().is_none_or(|(taken_at, ..)| *taken_at != generation) {
                let captured = context.deferred_capture()
                    .map_err(|error| super::super::super::compiled::at("InvalidOperationException", error.message(), line, position))?;
                let owned = captured.has_owned_values();
                current = Some((generation, captured, owned, false));
            }
            let (_, captured, owned, recorded) = current.as_mut().expect("the capture of the row");
            let key = ResourceKey::from(key);
            if dictionary.contains_key(&key) {
                return invoked(Err::<(), _>(format!("An item with the same key has already been added. Key: {key}")), line, position);
            }
            if *owned {
                let content = captured.clone().into_deferred(super::super::super::DeferredContentBuilder::try_new(
                    move |provider| row.build(&Place::Provider(provider), document),
                ));
                dictionary.add_deferred(key, content);
            } else {
                if !*recorded {
                    source.captures.borrow_mut().push((index, captured.clone()));
                    *recorded = true;
                }
                dictionary.add_indexed_deferred(key, group.clone(), index);
            }
        }
        Ok(())
    }
}

#[cfg(not(any(feature = "source-overlays", all(feature = "hot-reload", debug_assertions))))]
pub(super) use indexed::add_rows;
