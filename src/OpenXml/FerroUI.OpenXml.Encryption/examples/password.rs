//! Opens or writes files with a password:
//!
//! `cargo run -p ferroui-openxml-encryption --example password -- open FROM TO PASSWORD`
//! `cargo run -p ferroui-openxml-encryption --example password -- protect FROM TO PASSWORD [2007]`
//! `cargo run -p ferroui-openxml-encryption --example password -- list FILE`

use ferroui_openxml_encryption::compound::CompoundFile;
use ferroui_openxml_encryption::{decrypt, encrypt_with, Protection};
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match arguments[..] {
        ["list", from] => {
            let bytes = std::fs::read(from)?;
            for (path, size) in CompoundFile::open(&bytes)?.streams() {
                println!("{size:>10}  {}", path.escape_default());
            }
        }
        ["open", from, to, password] => std::fs::write(to, decrypt(&std::fs::read(from)?, password)?)?,
        ["protect", from, to, password, ref rest @ ..] => {
            let protection = match rest {
                ["2007"] => Protection::Standard { key_bits: 128 },
                _ => Protection::default(),
            };
            std::fs::write(to, encrypt_with(&std::fs::read(from)?, password, protection)?)?;
        }
        _ => return Err("open FROM TO PASSWORD, protect FROM TO PASSWORD [2007], or list FILE".into()),
    }
    Ok(())
}
