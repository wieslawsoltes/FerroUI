//! What the office sample applications share.
//!
//! An application says with [`Host`] what its editor can do, and writes its ribbon as a table of
//! [tabs](ribbon::Tab). This crate makes the controls of
//! [FerroRibbon](https://github.com/wieslawsoltes/FerroUI/tree/main/components/FerroRibbon) from
//! the table, shows what the editor says about what is selected, and has the page for files, the
//! bar at the bottom and the window around it all.

pub mod backstage;
mod host;
pub mod ribbon;
mod shell;
mod status_bar;
pub mod theme;

pub use host::{About, Choices, File, GalleryForm, Host, NumberForm, State};
pub use shell::{settings_folder, Shell};
pub use status_bar::{StatusBar, StatusText};
