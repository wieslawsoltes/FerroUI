//! Definition-only host size and text controls for the native comparison form.
use super::{Choices, choice, choices, section, selected};
use crate::{
    PreviewStageConfiguration, PreviewStageMatrixSize, PreviewStageSampleContent,
    PreviewStageTarget,
};
use ferroui_base::Ref;
use ferroui_controls::{
    CheckBox, ColumnDefinitions, Control, Grid, StackPanel, TextBox,
    automation::AutomationProperties,
};
use ferroui_designer_core::Document;

#[derive(Default)]
pub(super) struct SampleAxes {
    sizes: Choices<PreviewStageMatrixSize>,
    contents: Choices<PreviewStageSampleContent>,
    custom_size: Option<(Ref<CheckBox>, Ref<TextBox>, Ref<TextBox>)>,
    custom_content: Option<(Ref<CheckBox>, Ref<TextBox>)>,
}

impl SampleAxes {
    pub(super) fn new(
        body: &StackPanel,
        base: &PreviewStageConfiguration,
        document: &Document,
    ) -> Self {
        let PreviewStageTarget::Definition { options, .. } = &base.target else {
            return Self::default();
        };
        let Ok(allowed) = crate::preview_stage_matrix::template_axes(base, document) else {
            return Self::default();
        };
        let mut result = Self::default();
        if allowed.sizes {
            section(body, "Template sample sizes");
            let mut presets = Vec::new();
            for (name, width, height) in [
                ("Current", options.width, options.height),
                ("Compact", 160.0, 72.0),
                ("Wide", 480.0, 180.0),
            ] {
                if presets
                    .iter()
                    .any(|(size, _): &(PreviewStageMatrixSize, String)| {
                        size.width == width && size.height == height
                    })
                {
                    continue;
                }
                presets.push((
                    PreviewStageMatrixSize {
                        name: name.into(),
                        width,
                        height,
                    },
                    format!("{name} · {width} × {height}"),
                ));
            }
            let labels = presets
                .iter()
                .map(|(value, label)| (value.clone(), label.as_str()))
                .collect::<Vec<_>>();
            result.sizes = choices(body, "MatrixSampleSize", &labels);
            let select = choice("Custom size", "MatrixSampleSizeCustom");
            let width = field(
                "MatrixSampleWidth",
                "Sample width",
                &options.width.to_string(),
            );
            let height = field(
                "MatrixSampleHeight",
                "Sample height",
                &options.height.to_string(),
            );
            let row = grid("*,76,76");
            add(&row, 0, select.clone().upcast());
            add(&row, 1, width.clone().upcast());
            add(&row, 2, height.clone().upcast());
            body.children().add(row.upcast::<Control>());
            result.custom_size = Some((select, width, height));
        }
        if allowed.contents {
            section(body, "Template sample content");
            let mut values = Vec::new();
            for (name, content) in [
                ("Configured text", options.sample_content.as_str()),
                ("Empty", ""),
                (
                    "Long text",
                    "Review updates to your workspace settings and confirm the changes for your team.",
                ),
            ] {
                if values
                    .iter()
                    .any(|(item, _): &(PreviewStageSampleContent, &str)| item.content == content)
                {
                    continue;
                }
                values.push((
                    PreviewStageSampleContent {
                        name: name.into(),
                        content: content.into(),
                    },
                    name,
                ));
            }
            result.contents = choices(body, "MatrixSampleContent", &values);
            let select = choice("Custom text", "MatrixSampleContentCustom");
            let content = field("MatrixSampleText", "Sample content", "");
            let row = grid("Auto,*");
            add(&row, 0, select.clone().upcast());
            add(&row, 1, content.clone().upcast());
            body.children().add(row.upcast::<Control>());
            result.custom_content = Some((select, content));
        }
        result
    }

    pub(super) fn sizes(&self) -> Vec<PreviewStageMatrixSize> {
        let mut sizes = selected(&self.sizes);
        if let Some((check, width, height)) = &self.custom_size {
            if check.is_checked() == Some(true) {
                let number = |input: &TextBox| {
                    input
                        .text()
                        .unwrap_or_default()
                        .trim()
                        .parse()
                        .unwrap_or(f64::NAN)
                };
                sizes.push(PreviewStageMatrixSize {
                    name: "Custom".into(),
                    width: number(width),
                    height: number(height),
                });
            }
        }
        sizes
    }

    pub(super) fn contents(&self) -> Vec<PreviewStageSampleContent> {
        let mut contents = selected(&self.contents);
        if let Some((check, content)) = &self.custom_content {
            if check.is_checked() == Some(true) {
                contents.push(PreviewStageSampleContent {
                    name: "Custom".into(),
                    content: content.text().unwrap_or_default(),
                });
            }
        }
        contents
    }

    pub(super) fn checks(&self) -> impl Iterator<Item = &Ref<CheckBox>> {
        self.sizes
            .iter()
            .map(|(_, control)| control)
            .chain(self.contents.iter().map(|(_, control)| control))
            .chain(self.custom_size.iter().map(|(control, _, _)| control))
            .chain(self.custom_content.iter().map(|(control, _)| control))
    }

    pub(super) fn fields(&self) -> impl Iterator<Item = &Ref<TextBox>> {
        self.custom_size
            .iter()
            .flat_map(|(_, width, height)| [width, height])
            .chain(self.custom_content.iter().map(|(_, content)| content))
    }
}

fn field(name: &str, label: &str, value: &str) -> Ref<TextBox> {
    let field = TextBox::new();
    field.set_name(Some(name.into()));
    field.set_text(Some(value));
    field.set_placeholder_text(Some(label));
    AutomationProperties::set_name(&field, Some(label));
    field
}

fn grid(columns: &str) -> Ref<Grid> {
    let grid = Grid::new();
    grid.set_column_definitions(ColumnDefinitions::parse(columns).expect("matrix sample columns"));
    grid.set_column_spacing(6.0);
    grid
}

fn add(row: &Grid, column: i32, control: Ref<Control>) {
    Grid::set_column(&control, column);
    row.children().add(control);
}
