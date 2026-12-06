//! Translate one supported sizing choice into an alias-preserving source plan.
use super::{Edit, SizeAxis, SizingEdit, SizingLimit, SizingMode, Support, Target};

impl Target<'_> {
    pub(super) fn plan(&self, axis: SizeAxis, edit: SizingEdit) -> Result<Vec<Edit>, String> {
        let model = self.model(axis);
        let properties = axis.properties();
        let mut attributes = Vec::new();
        match edit {
            SizingEdit::SetMode {
                mode: SizingMode::Fixed,
                value: Some(value),
            } => {
                allow(model.supports.fixed)?;
                valid_dimension(value)?;
                if model.effective.size != Some(value) {
                    attributes.push((properties.size, value.to_string()));
                }
            }
            SizingEdit::SetMode {
                mode: mode @ (SizingMode::FitContent | SizingMode::Fill),
                value: None,
            } => {
                let fill = mode == SizingMode::Fill;
                allow(if fill {
                    model.supports.fill
                } else {
                    model.supports.fit_content
                })?;
                if model.effective.size.is_some() {
                    attributes.push((properties.size, "NaN".into()));
                }
                let alignment = if fill { "Stretch" } else { properties.leading };
                let needs_alignment = if fill {
                    model.effective.alignment != "Stretch"
                } else {
                    model.effective.alignment == "Stretch" && !model.behavior.content_sized()
                };
                if needs_alignment {
                    attributes.push((properties.alignment, alignment.into()));
                }
            }
            SizingEdit::SetMode { .. } => {
                return Err(
                    "Supply a size for Fixed, or choose Fit Content or Fill without a size".into(),
                );
            }
            SizingEdit::SetLimit { limit, value } => {
                let (property, current, support) = match limit {
                    SizingLimit::Min => (
                        properties.min,
                        Some(model.effective.min),
                        model.supports.min,
                    ),
                    SizingLimit::Max => (properties.max, model.effective.max, model.supports.max),
                };
                allow(support)?;
                let Some(value) = value else {
                    return Ok(self
                        .writable_attribute(property)?
                        .map(|attribute| Edit::RemoveAttribute {
                            node: self.node,
                            name: attribute.name.clone(),
                        })
                        .into_iter()
                        .collect());
                };
                valid_dimension(value)?;
                if matches!(limit, SizingLimit::Min)
                    && model.effective.max.is_some_and(|max| value > max)
                    || matches!(limit, SizingLimit::Max) && value < model.effective.min
                {
                    return Err("Minimum size must be no greater than maximum size".into());
                }
                if current != Some(value) {
                    attributes.push((property, value.to_string()));
                }
            }
        }
        let mut edits = Vec::new();
        let mut missing = Vec::new();
        for (property, value) in attributes {
            if let Some(attribute) = self.writable_attribute(property)? {
                if attribute.value != value {
                    edits.push(Edit::SetAttribute {
                        node: self.node,
                        name: attribute.name.clone(),
                        value,
                    });
                }
            } else {
                missing.push((property.name().into(), value));
            }
        }
        if !missing.is_empty() {
            edits.extend(
                ferroui_designer_tools::plan_layout_attributes(
                    self.session.document(),
                    self.node,
                    &missing,
                )
                .map_err(|error| error.to_string())?,
            );
        }
        Ok(edits)
    }
}

fn valid_dimension(value: f64) -> Result<(), String> {
    if value.is_finite() && value >= 0.0 {
        Ok(())
    } else {
        Err("Enter a finite nonnegative dimension".into())
    }
}

fn allow(support: Support) -> Result<(), String> {
    support.disabled_reason.map_or(Ok(()), Err)
}
