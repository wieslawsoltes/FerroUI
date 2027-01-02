//! Equations in LaTeX: the constructs of `amsmath` that an equation of an Office file can have.
//!
//! What is read and not known stays as text. Colours, sizes of brackets and styles are skipped.
//! What is written needs the packages `amsmath` and `amssymb`, and for a few things `cancel` and
//! `xfrac`.

mod parse;
mod pieces;
mod write;

use crate::model::{Argument, Item, Math, Run, MAX_DEPTH};

impl Argument {
    /// Reads LaTeX, with or without the signs around it that begin and end an equation.
    pub fn from_latex(text: &str) -> Self {
        match parse::read(text).filter(|argument| argument.depth() <= MAX_DEPTH) {
            Some(argument) => argument,
            None => Item::from(Run::normal(text)).into(),
        }
    }

    /// The argument in LaTeX, without signs around it.
    pub fn to_latex(&self) -> String {
        write::write(self)
    }
}

impl Math {
    /// Reads LaTeX as one equation.
    pub fn from_latex(text: &str, is_display: bool) -> Self {
        Math::new(Argument::from_latex(text), is_display)
    }

    /// The equations in LaTeX. More than one are lines of `gathered`.
    pub fn to_latex(&self) -> String {
        match self.equations.as_slice() {
            [equation] => equation.to_latex(),
            all => {
                let lines: Vec<String> = all.iter().map(Argument::to_latex).collect();
                format!(
                    "\\begin{{gathered}} {} \\end{{gathered}}",
                    lines.join(" \\\\ ")
                )
            }
        }
    }
}
