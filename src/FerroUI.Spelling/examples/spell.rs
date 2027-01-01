//! Checks the words of a text with a dictionary and prints suggestions for the wrong ones.
//!
//! ```text
//! cargo run -p ferroui-spelling --example spell -- en_US.aff en_US.dic < text.txt
//! ```

use ferroui_spelling::{words, Dictionary};
use std::io::Read;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let [affixes, list] = &arguments[..] else {
        return Err("give the affix file and the file of words".into());
    };
    let dictionary = Dictionary::load(affixes.as_ref(), list.as_ref())?;
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text)?;
    let text: Vec<u16> = text.encode_utf16().collect();
    for word in words(&text) {
        let word = String::from_utf16(&text[word])?;
        if !dictionary.check(&word) {
            println!("{word}: {}", dictionary.suggest(&word).join(", "));
        }
    }
    Ok(())
}
