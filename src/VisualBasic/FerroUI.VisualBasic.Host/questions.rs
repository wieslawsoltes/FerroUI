//! Questions that a function of an application asks before it goes on.

use ferroui_visualbasic_runtime::{Fault, Outcome, Request, Value};
use std::rc::Rc;

/// A message with buttons, such as the one before a worksheet is deleted. A macro asks it with
/// [`Request::Host`], and the function goes on with the button.
pub struct Question {
    pub text: String,
    pub title: String,
    /// The buttons and the icon, as those of `MsgBox`.
    pub buttons: i32,
    finish: Box<dyn Fn(i32) -> Outcome>,
}

impl Question {
    pub fn new(text: impl Into<String>, title: &str, buttons: i32, finish: impl Fn(i32) -> Outcome + 'static) -> Self {
        Self { text: text.into(), title: title.to_owned(), buttons, finish: Box::new(finish) }
    }

    /// Lets the macro wait for the answer.
    pub fn ask(self) -> Fault {
        Fault::ask(Request::Host(Rc::new(self)))
    }

    /// The answer for [`crate::Macros::answer`]: the number of the button as of `MsgBox`, such as 6
    /// for Yes.
    pub fn finish(&self, button: i32) -> Outcome<Value> {
        (self.finish)(button)
    }
}

/// Makes the value of the text that the user types in.
type Finish = dyn Fn(Option<&str>) -> Outcome;

/// A question for a text that has to fit, such as `Application.InputBox` of a spreadsheet. A macro
/// asks it with [`Request::Host`].
pub struct Prompt {
    pub text: String,
    pub title: String,
    pub usual: String,
    /// The user can also select a place in the document, whose name is the text then.
    pub takes_places: bool,
    finish: Box<Finish>,
}

impl Prompt {
    /// A question whose answer is the value that `finish` makes of the text, which is `None` when
    /// the user cancels. An answer that does not fit can ask another question.
    pub fn new(text: impl Into<String>, title: impl Into<String>, finish: impl Fn(Option<&str>) -> Outcome + 'static) -> Self {
        let (text, title) = (text.into(), title.into());
        Self { text, title, usual: String::new(), takes_places: false, finish: Box::new(finish) }
    }

    /// Lets the macro wait for the answer.
    pub fn ask(self) -> Fault {
        Fault::ask(Request::Host(Rc::new(self)))
    }

    /// The answer for [`crate::Macros::answer`].
    pub fn finish(&self, text: Option<&str>) -> Outcome<Value> {
        (self.finish)(text)
    }
}
