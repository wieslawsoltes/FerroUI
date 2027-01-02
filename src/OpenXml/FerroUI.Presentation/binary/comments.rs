//! Comments of PowerPoint 2002 and 2003.

use super::record::{i32_at, kind, u16_at, Record};
use crate::model::{Comment, Presentation};

const EMU_PER_UNIT: f64 = 1_587.5;

/// What someone wrote about a slide.
pub(super) struct OldComment {
    author: String,
    initials: String,
    text: String,
    created: String,
    position: (i64, i64),
}

/// The comments about the slide of a record.
pub(super) fn read(slide: Record<'_>) -> Vec<OldComment> {
    let records = slide.extension("___PPT10").into_iter().flatten();
    let comment = |record: Record<'_>| {
        let atom = record.child(kind::COMMENT_ATOM)?.data;
        let [year, month, _, day, hour, minute, second, part] =
            [4, 6, 8, 10, 12, 14, 16, 18].map(|at| u16_at(atom, at));
        let place = |at: usize| (f64::from(i32_at(atom, at)) * EMU_PER_UNIT) as i64;
        Some(OldComment {
            author: record.string(0).unwrap_or_default(),
            initials: record.string(2).unwrap_or_default(),
            text: record.string(1).unwrap_or_default().replace("\r\n", "\n").replace('\r', "\n"),
            created: format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{part:03}"),
            position: (place(20), place(24)),
        })
    };
    records.filter(|record| record.kind == kind::COMMENT).filter_map(comment).collect()
}

/// Puts the comments on their slides.
pub(super) fn add(presentation: &mut Presentation, comments: Vec<Vec<OldComment>>) {
    for (slide, comments) in comments.into_iter().enumerate().filter(|(_, comments)| !comments.is_empty()) {
        let mut all = Vec::new();
        for old in comments {
            let author = presentation.comment_author(&old.author, &old.initials);
            let id = presentation.new_comment_id(&author);
            let mut comment = Comment::new(&id, &author, &old.created, &old.text);
            comment.position = Some(old.position);
            all.push(comment);
        }
        presentation.set_comments(slide, &all);
    }
}
