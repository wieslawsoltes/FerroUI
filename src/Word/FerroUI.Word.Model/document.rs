use crate::content::*;
use crate::props::*;
use crate::resources::{Resource, Resources};
use crate::{Numbering, Settings, Str, Styles, Theme};
use ferroui_openxml::properties::{CoreProperties, CustomProperties, ExtendedProperties};
use ferroui_openxml::{rel, Element, Package};
use std::sync::Arc;

/// A footnote or an endnote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    /// The number of the note in the file.
    pub id: i32,
    /// The kind of a line over the notes (`separator`, `continuationSeparator`,
    /// `continuationNotice`); absent for a note.
    pub separator: Option<Str>,
    pub story: StoryId,
}

/// A comment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comment {
    pub id: u32,
    pub author: Author,
    pub initials: Option<Str>,
    pub story: StoryId,
    /// The comment this one answers.
    pub parent: Option<u32>,
    pub done: bool,
    /// The identifier that stays when the file is edited together.
    pub durable_id: Option<u32>,
}

/// A word processing document.
///
/// Everything in it is shared, so a copy is cheap: one thread can lay out or save a document
/// while it is edited.
#[derive(Clone, Debug)]
pub struct Document {
    pub(crate) stories: Vec<Arc<Story>>,
    /// The properties of the last section; the others are on the last paragraph of each.
    pub section: Arc<SectionProps>,
    pub styles: Arc<Styles>,
    pub numbering: Arc<Numbering>,
    pub settings: Arc<Settings>,
    pub theme: Arc<Theme>,
    pub footnotes: Arc<Vec<Note>>,
    pub endnotes: Arc<Vec<Note>>,
    pub comments: Arc<Vec<Comment>>,
    pub resources: Arc<Resources>,
    /// The colour or picture behind the pages on the screen.
    pub background: Option<Arc<Element>>,
    pub core: CoreProperties,
    pub extended: ExtendedProperties,
    pub custom: CustomProperties,
    /// Whether the file has the Strict form of ISO/IEC 29500.
    pub strict: bool,
    /// The custom XML parts.
    pub(crate) data: Arc<Vec<crate::DataPart>>,
    /// The parts of the file, with those the model does not know.
    pub(crate) package: Arc<Package>,
    /// What was read, so that parts nobody changed are written back as they were.
    pub(crate) source: Option<Arc<crate::docx::Source>>,
}

impl Default for Document {
    /// An empty document: one paragraph on letter paper.
    fn default() -> Self {
        Self {
            stories: vec![Arc::new(Story::empty(StoryKind::Body))],
            section: Arc::new(SectionProps::letter()),
            styles: Arc::default(),
            numbering: Arc::default(),
            settings: Arc::default(),
            theme: Arc::default(),
            footnotes: Arc::default(),
            endnotes: Arc::default(),
            comments: Arc::default(),
            resources: Arc::default(),
            background: None,
            core: CoreProperties::default(),
            extended: ExtendedProperties::default(),
            custom: CustomProperties::default(),
            strict: false,
            data: Arc::default(),
            package: Arc::default(),
            source: None,
        }
    }
}

impl Document {
    pub fn body(&self) -> &Arc<Story> {
        &self.stories[0]
    }

    pub fn story(&self, id: StoryId) -> Option<&Arc<Story>> {
        self.stories.get(id.0 as usize)
    }

    pub fn stories(&self) -> impl Iterator<Item = (StoryId, &Arc<Story>)> {
        self.stories
            .iter()
            .enumerate()
            .map(|(index, story)| (StoryId(index as u32), story))
    }

    pub fn set_story(&mut self, id: StoryId, story: Arc<Story>) {
        if let Some(slot) = self.stories.get_mut(id.0 as usize) {
            *slot = story;
        }
    }

    /// Adds a story and returns its name. Stories are never removed: one that nothing refers to
    /// is not written.
    pub fn add_story(&mut self, story: Story) -> StoryId {
        self.stories.push(Arc::new(story));
        StoryId(self.stories.len() as u32 - 1)
    }

    pub fn notes(&self, endnotes: bool) -> &Arc<Vec<Note>> {
        if endnotes {
            &self.endnotes
        } else {
            &self.footnotes
        }
    }

    pub fn comment(&self, id: u32) -> Option<&Comment> {
        self.comments.iter().find(|comment| comment.id == id)
    }

    /// Adds a picture, a font or another part that the text refers to.
    pub fn add_part(
        &mut self,
        relationship: &str,
        stem: &str,
        extension: &str,
        content_type: &str,
        data: impl Into<Arc<[u8]>>,
    ) -> u32 {
        let data = data.into();
        // The same picture twice is one part.
        let known = self.resources.iter().position(|resource| {
            resource.relationship == *relationship
                && !resource.external
                && self.package.part(&resource.target).is_some_and(|part| {
                    part.size() == data.len() as u64
                        && part.data().is_ok_and(|known| *known == *data)
                })
        });
        if let Some(index) = known {
            return index as u32;
        }
        let package = Arc::make_mut(&mut self.package);
        let uri = package.free_uri(stem, extension);
        package.add_part(&uri, content_type, data);
        self.add_resource(Resource {
            relationship: relationship.into(),
            target: uri.into(),
            external: false,
        })
    }

    pub fn add_resource(&mut self, resource: Resource) -> u32 {
        Arc::make_mut(&mut self.resources).add(resource)
    }

    /// Adds a picture and returns the index of its resource.
    pub fn add_picture(&mut self, content_type: &str, data: impl Into<Arc<[u8]>>) -> u32 {
        let extension = match content_type {
            "image/png" => "png",
            "image/jpeg" => "jpeg",
            "image/gif" => "gif",
            "image/bmp" => "bmp",
            "image/tiff" => "tiff",
            "image/svg+xml" => "svg",
            "image/x-emf" => "emf",
            "image/x-wmf" => "wmf",
            _ => "bin",
        };
        self.add_part(
            rel::IMAGE,
            "/word/media/image",
            extension,
            content_type,
            data,
        )
    }

    /// The data and the content type of a resource that is a part of the file.
    pub fn resource_data(&self, index: u32) -> Option<(Arc<[u8]>, &str)> {
        let resource = self
            .resources
            .get(index)
            .filter(|resource| !resource.external)?;
        let part = self.package.part(&resource.target)?;
        Some((part.data().ok()?, part.content_type()))
    }

    /// The parts of the file, for what the model does not read itself: the data of charts,
    /// embedded fonts, custom markup.
    pub fn package(&self) -> &Package {
        &self.package
    }

    /// The parts of the file, to change them.
    pub fn package_mut(&mut self) -> &mut Package {
        Arc::make_mut(&mut self.package)
    }

    /// The sections of the body in their order, each with the index of the top-level block it
    /// ends with. The last one has the index of the last block.
    pub fn sections(&self) -> Vec<(usize, Arc<SectionProps>)> {
        let blocks = &self.body().blocks;
        let mut sections: Vec<_> = blocks
            .iter()
            .enumerate()
            .filter_map(|(index, block)| Some((index, block.paragraph()?.section.clone()?)))
            .collect();
        sections.push((blocks.len().saturating_sub(1), self.section.clone()));
        sections
    }

    /// The properties of the section that a top-level block of the body is in.
    pub fn section_at(&self, block: usize) -> Arc<SectionProps> {
        self.body()
            .blocks
            .get(block..)
            .and_then(|blocks| {
                blocks
                    .iter()
                    .find_map(|block| block.paragraph()?.section.clone())
            })
            .unwrap_or_else(|| self.section.clone())
    }
}
