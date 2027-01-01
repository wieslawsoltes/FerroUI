//! Equations as LaTeX.

use crate::alphabet::{plain, styled};
use crate::model::*;
use crate::operators::{class_of, is_integral, Class};
use crate::symbols::{function, is_upright_greek, latex_name};
use ferroui_openxml::{Element, Ns};

#[derive(Default)]
struct Writer {
    out: String,
    /// The text ends with the name of a command, which a letter would go on.
    ends_name: bool,
    depth: usize,
}

pub(super) fn write(argument: &Argument) -> String {
    let mut writer = Writer::default();
    // One equation with a number is no array in LaTeX.
    if let [Item::Object(object)] = argument.items.as_slice() {
        if let (Kind::EquationArray(_), [row]) = (&object.kind, object.arguments.as_slice()) {
            writer.row(row);
            return writer.out.trim().to_owned();
        }
    }
    writer.argument(argument);
    writer.out.trim().to_owned()
}

/// The text of a run when it is upright mathematics.
fn upright(argument: &Argument) -> Option<&str> {
    match argument.items.as_slice() {
        [Item::Run(run)]
            if run.properties.style == Some(LetterStyle::Plain)
                && run.properties.alphabet.is_none() =>
        {
            Some(run.text.as_str())
        }
        _ => None,
    }
}

/// The name of a function without its scripts.
fn is_known_function(argument: &Argument) -> bool {
    upright(argument).is_some_and(|name| function(name).is_some())
}

/// Whether the argument is one sign, which needs no braces.
fn is_single(argument: &Argument) -> bool {
    match argument.items.as_slice() {
        [Item::Run(run)] => {
            let mut characters = run.text.chars();
            let is_plain = !run.properties.is_normal
                && run.properties.alphabet.is_none()
                && matches!(run.properties.style, None | Some(LetterStyle::Italic));
            is_plain
                && characters.next().is_some_and(char::is_alphanumeric)
                && characters.next().is_none()
        }
        _ => false,
    }
}

/// What an operand is ended by when it stands without braces.
fn is_end(item: Option<&Item>) -> bool {
    match item {
        None => true,
        Some(Item::Run(run)) => {
            let first = run.text.chars().next();
            !run.properties.is_normal
                && first.is_some_and(|first| {
                    matches!(
                        class_of(first),
                        Class::Binary | Class::Relation | Class::Punctuation
                    )
                })
        }
        _ => false,
    }
}

/// Whether an operand is read as a whole without braces: it has no operator of its own.
fn is_plain_operand(argument: &Argument) -> bool {
    let mut depth = 0;
    let is_plain = |character: char| {
        match class_of(character) {
            Class::Open => depth += 1,
            Class::Close if matches!(character, '!' | '?') => {}
            Class::Close => depth -= 1,
            Class::Ordinary => {}
            _ => return depth > 0,
        }
        depth >= 0
    };
    let mut is_plain = is_plain;
    let all = argument.items.iter().all(|item| match item {
        Item::Run(run) => !run.properties.is_normal && run.text.chars().all(&mut is_plain),
        Item::Object(object) => {
            !matches!(object.kind, Kind::Nary(_) | Kind::Function | Kind::Box(_))
        }
        Item::Other(_) => false,
    });
    all && !argument.items.is_empty()
}

impl Writer {
    fn command(&mut self, name: &str) {
        self.out.push('\\');
        self.out.push_str(name);
        self.ends_name = name.ends_with(|letter: char| letter.is_ascii_alphabetic());
    }

    fn push(&mut self, text: &str) {
        if self.ends_name && text.starts_with(|letter: char| letter.is_ascii_alphabetic()) {
            self.out.push(' ');
        }
        self.out.push_str(text);
        self.ends_name = false;
    }

    fn argument(&mut self, argument: &Argument) {
        self.items(&argument.items);
    }

    fn items(&mut self, items: &[Item]) {
        if self.depth > MAX_DEPTH {
            return;
        }
        self.depth += 1;
        for (index, item) in items.iter().enumerate() {
            match item {
                Item::Run(run) => self.run(run),
                Item::Object(object) => self.object(object, is_end(items.get(index + 1))),
                Item::Other(element) => {
                    let texts = element
                        .elements()
                        .filter(|child| child.ns != Ns::M && child.local == "t");
                    let text: String = texts.map(Element::text).collect();
                    if !text.is_empty() {
                        self.run(&Run::normal(text));
                    }
                }
            }
        }
        self.depth -= 1;
    }

    fn braced(&mut self, argument: &Argument) {
        self.push("{");
        self.argument(argument);
        self.push("}");
    }

    fn script(&mut self, sign: &str, argument: &Argument) {
        self.push(sign);
        if is_single(argument) {
            self.argument(argument);
        } else {
            self.braced(argument);
        }
    }

    /// Writes what scripts are put at.
    fn base(&mut self, argument: &Argument) {
        match argument.items.as_slice() {
            _ if is_single(argument) => self.argument(argument),
            _ if is_known_function(argument) => self.command(upright(argument).unwrap_or_default()),
            [Item::Object(object)] if matches!(object.kind, Kind::Delimiter(_)) => {
                self.argument(argument)
            }
            [] => self.push("{{}}"),
            _ => self.braced(argument),
        }
    }

    fn operand(&mut self, argument: &Argument, is_last: bool) {
        let is_bracket = matches!(argument.items.as_slice(), [Item::Object(object)] if matches!(object.kind, Kind::Delimiter(_)));
        if is_bracket || is_last && is_plain_operand(argument) {
            if !self.out.ends_with(['}', ' ']) {
                self.push(" ");
            } else if self.out.ends_with('}') {
                self.out.push(' ');
            }
            self.argument(argument);
        } else {
            self.braced(argument);
        }
    }

    fn run(&mut self, run: &Run) {
        if run.properties.is_normal {
            return self.text(&run.text);
        }
        let (alphabet, style) = (
            run.properties
                .alphabet
                .filter(|own| *own != Alphabet::Roman),
            run.properties.style,
        );
        let command = match (alphabet, style) {
            (None, None | Some(LetterStyle::Italic)) => None,
            (None, Some(LetterStyle::Plain)) => Some("mathrm"),
            (None, Some(LetterStyle::Bold)) => Some("mathbf"),
            (None, Some(LetterStyle::BoldItalic)) => Some("boldsymbol"),
            (Some(Alphabet::Script), _) => Some("mathcal"),
            (Some(Alphabet::Fraktur), _) => Some("mathfrak"),
            (Some(Alphabet::DoubleStruck), _) => Some("mathbb"),
            (Some(Alphabet::Monospace), _) => Some("mathtt"),
            (Some(_), _) => Some("mathsf"),
        };
        let mut letters = String::new();
        for character in run.text.chars() {
            let (character, command) = match (command, plain(character)) {
                // A letter of an alphabet that is in the text as it is.
                (None, Some((letter, own_alphabet, own_style))) => {
                    let properties = RunProperties {
                        alphabet: Some(own_alphabet).filter(|own| *own != Alphabet::Roman),
                        style: Some(own_style),
                        ..RunProperties::default()
                    };
                    self.run(&Run {
                        text: letter.into(),
                        properties,
                        ..Run::default()
                    });
                    continue;
                }
                // Upper case Greek letters are upright already.
                (None, None) if is_upright_greek(character) => (character, Some("mathit")),
                (Some("mathrm"), _) if is_upright_greek(character) => (character, None),
                (command, _) => (character, command),
            };
            let changes = command.is_some()
                && (character.is_ascii_digit() && command != Some("mathrm")
                    || character.is_alphabetic() && styled(character, None, None) != character);
            match command.filter(|_| changes) {
                Some("mathit") => {
                    self.command("mathit");
                    self.push("{");
                    self.character(character);
                    self.push("}");
                }
                Some(_) => letters.push(character),
                None => {
                    self.letters(command, &std::mem::take(&mut letters));
                    self.character(character);
                }
            }
        }
        self.letters(command, &letters);
    }

    fn letters(&mut self, command: Option<&str>, letters: &str) {
        let Some(command) = command.filter(|_| !letters.is_empty()) else {
            return;
        };
        self.command(command);
        self.push("{");
        letters.chars().for_each(|letter| self.character(letter));
        self.push("}");
    }

    fn character(&mut self, character: char) {
        let text = match character {
            '{' => "\\{",
            '}' => "\\}",
            '#' => "\\#",
            '$' => "\\$",
            '%' => "\\%",
            '&' => "\\&",
            '_' => "\\_",
            '^' => "\\text{\\textasciicircum{}}",
            '~' => return self.command("sim"),
            '\\' => return self.command("backslash"),
            '−' => "-",
            '∗' => "*",
            '′' | '\'' => "'",
            '″' => "''",
            '‴' => "'''",
            ' ' | '\u{A0}' => "\\ ",
            '\u{2009}' | '\u{202F}' => "\\,",
            '\u{205F}' => "\\:",
            '\u{2005}' | '\u{2004}' => "\\;",
            '\u{2002}' => return self.command("enspace"),
            '\u{2003}' => return self.command("quad"),
            '\u{200A}' | '\u{2006}' => "\\,",
            '\u{2061}'..='\u{2064}' | '\u{200B}'..='\u{200F}' => "",
            'ⅆ' => "\\mathrm{d}",
            'ⅅ' => "\\mathrm{D}",
            'ⅇ' => "\\mathrm{e}",
            'ⅈ' => "\\mathrm{i}",
            'ⅉ' => "\\mathrm{j}",
            _ => match latex_name(character) {
                Some(name) => return self.command(name),
                None => return self.push(character.encode_utf8(&mut [0; 4])),
            },
        };
        if !text.is_empty() {
            self.push(text);
        }
    }

    fn text(&mut self, text: &str) {
        self.command("text");
        self.push("{");
        for character in text.chars() {
            match character {
                '\\' => self.out.push_str("\\textbackslash{}"),
                '^' => self.out.push_str("\\textasciicircum{}"),
                '~' => self.out.push_str("\\textasciitilde{}"),
                '{' | '}' | '$' | '%' | '#' | '&' | '_' => self.out.extend(['\\', character]),
                _ => self.out.push(character),
            }
        }
        self.push("}");
    }

    fn with_command(&mut self, name: &str, arguments: &[&Argument]) {
        self.command(name);
        arguments.iter().for_each(|argument| self.braced(argument));
    }

    fn object(&mut self, object: &MathObject, is_last: bool) {
        let empty = Argument::default();
        let arguments = object.arguments.as_slice();
        let argument = |index: usize| arguments.get(index).unwrap_or(&empty);
        match &object.kind {
            Kind::Fraction(properties) => match properties.kind.unwrap_or(FractionKind::Bar) {
                FractionKind::Bar => self.with_command("frac", &[argument(0), argument(1)]),
                FractionKind::Skewed => self.with_command("sfrac", &[argument(0), argument(1)]),
                FractionKind::Linear => self.with_command("nicefrac", &[argument(0), argument(1)]),
                FractionKind::NoBar => {
                    self.push("{");
                    self.argument(argument(0));
                    self.command("atop");
                    self.push(" ");
                    self.argument(argument(1));
                    self.push("}");
                }
            },
            Kind::Superscript => {
                self.base(argument(0));
                self.script("^", argument(1));
            }
            Kind::Subscript => {
                self.base(argument(0));
                self.script("_", argument(1));
            }
            Kind::SubSuperscript(_) => {
                self.base(argument(0));
                self.script("_", argument(1));
                self.script("^", argument(2));
            }
            Kind::PreScript => {
                self.push("{}");
                self.script("_", argument(0));
                self.script("^", argument(1));
                self.braced(argument(2));
            }
            Kind::Radical(properties) => {
                self.command("sqrt");
                if properties.hide_degree != Some(true) {
                    self.push("[{");
                    self.argument(argument(0));
                    self.push("}]");
                }
                self.braced(argument(1));
            }
            Kind::Nary(properties) => {
                let Some(sign) = properties.sign() else {
                    return self.argument(argument(2));
                };
                self.character(sign);
                let usual = if is_integral(sign) {
                    LimitPlace::SubSuperscript
                } else {
                    LimitPlace::UnderOver
                };
                match properties.limits.filter(|place| *place != usual) {
                    Some(LimitPlace::UnderOver) => self.command("limits"),
                    Some(LimitPlace::SubSuperscript) => self.command("nolimits"),
                    None => {}
                }
                if properties.hide_lower != Some(true) {
                    self.script("_", argument(0));
                }
                if properties.hide_upper != Some(true) {
                    self.script("^", argument(1));
                }
                self.operand(argument(2), is_last);
            }
            Kind::Function => {
                self.name(argument(0));
                self.operand(argument(1), is_last);
            }
            Kind::LowerLimit | Kind::UpperLimit => {
                let is_lower = object.kind == Kind::LowerLimit;
                let is_brace = match argument(0).items.as_slice() {
                    [Item::Object(base)] => match &base.kind {
                        Kind::GroupCharacter(group) => {
                            latex_group(group.sign()).is_some()
                                && is_lower == (group.side != Some(Side::Top))
                        }
                        _ => false,
                    },
                    _ => false,
                };
                if is_brace {
                    self.argument(argument(0));
                    self.script(if is_lower { "_" } else { "^" }, argument(1));
                } else {
                    self.with_command(
                        if is_lower { "underset" } else { "overset" },
                        &[argument(1), argument(0)],
                    );
                }
            }
            Kind::Delimiter(properties) => self.delimiter(properties, arguments),
            Kind::Matrix(matrix) => self.matrix(matrix, arguments, None),
            Kind::EquationArray(_) => {
                self.command("begin");
                self.push("{aligned} ");
                for (index, row) in arguments.iter().enumerate() {
                    if index > 0 {
                        self.push(" \\\\ ");
                    }
                    self.row(row);
                }
                self.push(" ");
                self.command("end");
                self.push("{aligned}");
            }
            Kind::Accent(properties) => {
                let sign = properties.sign().map(crate::layout::combining);
                let is_wide = !is_single(argument(0));
                let name = match sign {
                    Some('\u{302}') if is_wide => "widehat",
                    Some('\u{302}') => "hat",
                    Some('\u{303}') if is_wide => "widetilde",
                    Some('\u{303}') => "tilde",
                    Some('\u{304}' | '\u{305}') => "bar",
                    Some('\u{306}') => "breve",
                    Some('\u{307}') => "dot",
                    Some('\u{308}') => "ddot",
                    Some('\u{20DB}') => "dddot",
                    Some('\u{20DC}') => "ddddot",
                    Some('\u{30C}') => "check",
                    Some('\u{301}') => "acute",
                    Some('\u{300}') => "grave",
                    Some('\u{30A}') => "mathring",
                    Some('\u{20D7}' | '\u{20D1}') if is_wide => "overrightarrow",
                    Some('\u{20D7}' | '\u{20D1}') => "vec",
                    Some('\u{20D6}' | '\u{20D0}') => "overleftarrow",
                    Some('\u{20E1}') => "overleftrightarrow",
                    _ => return self.braced(argument(0)),
                };
                self.with_command(name, &[argument(0)]);
            }
            Kind::Bar(properties) => {
                let is_over = properties.side == Some(Side::Top);
                self.with_command(
                    if is_over { "overline" } else { "underline" },
                    &[argument(0)],
                );
            }
            Kind::GroupCharacter(properties) => {
                let is_over = properties.side == Some(Side::Top);
                match (latex_group(properties.sign()), properties.sign()) {
                    (Some(name), _) => self.with_command(name, &[argument(0)]),
                    (None, Some(sign)) => {
                        // The arrow is the base, and the text is over or under it.
                        if let Some(name) = latex_arrow(sign).filter(|_| !is_over) {
                            return self.with_command(name, &[argument(0)]);
                        }
                        let sign = Argument::from(Item::from(Run::new(sign)));
                        self.with_command(
                            if is_over { "underset" } else { "overset" },
                            &[argument(0), &sign],
                        );
                    }
                    (None, None) => self.argument(argument(0)),
                }
            }
            Kind::Box(_) | Kind::Container(_) => {
                let is_deletion = matches!(&object.kind, Kind::Container(element)
                    if element.ns == Ns::W && matches!(element.local.as_str(), "del" | "moveFrom"));
                if !is_deletion {
                    self.argument(argument(0));
                }
            }
            Kind::BorderBox(properties) => {
                let is_open = [
                    properties.hide_top,
                    properties.hide_bottom,
                    properties.hide_left,
                    properties.hide_right,
                ]
                .iter()
                .all(|hidden| *hidden == Some(true));
                let name = match (
                    properties.strike_up == Some(true),
                    properties.strike_down == Some(true),
                ) {
                    (true, true) => "xcancel",
                    (true, false) => "cancel",
                    (false, true) => "bcancel",
                    _ => "",
                };
                if !is_open {
                    self.command("boxed");
                    self.push("{");
                }
                if name.is_empty() {
                    self.argument(argument(0));
                } else {
                    self.with_command(name, &[argument(0)]);
                }
                if !is_open {
                    self.push("}");
                }
            }
            Kind::Phantom(properties) => {
                let is_low =
                    properties.zero_ascent == Some(true) || properties.zero_descent == Some(true);
                let name = match (
                    properties.show != Some(false),
                    properties.zero_width == Some(true),
                    is_low,
                ) {
                    (false, false, false) => "phantom",
                    (false, false, true) => "hphantom",
                    (false, true, _) => "vphantom",
                    (true, _, true) => "smash",
                    (true, _, false) => return self.braced(argument(0)),
                };
                self.with_command(name, &[argument(0)]);
            }
        }
    }

    /// The name of a function with its scripts and limits.
    fn name(&mut self, name: &Argument) {
        if let Some(text) = upright(name) {
            if function(text).is_some() {
                return self.command(text);
            }
            self.command("operatorname");
            return self.push(&format!("{{{text}}}"));
        }
        if let [Item::Object(object)] = name.items.as_slice() {
            let scripts: &[(&str, usize)] = match &object.kind {
                Kind::LowerLimit => &[("_", 1)],
                Kind::Subscript => &[("_", 1)],
                Kind::Superscript => &[("^", 1)],
                Kind::SubSuperscript(_) => &[("_", 1), ("^", 2)],
                _ => &[],
            };
            if let Some(base) = object.arguments.first().filter(|_| !scripts.is_empty()) {
                let has_limits = upright(base).and_then(function) == Some(true);
                match upright(base) {
                    // The limit of a function that has none usually.
                    Some(text) if object.kind == Kind::LowerLimit && !has_limits => {
                        self.command("operatorname");
                        self.push(&format!("*{{{text}}}"));
                    }
                    _ => self.name(base),
                }
                for (sign, script) in scripts {
                    if let Some(script) = object.arguments.get(*script) {
                        self.script(sign, script);
                    }
                }
                return;
            }
        }
        self.command("operatorname");
        self.braced(name);
    }

    fn delimiter(&mut self, properties: &DelimiterProperties, parts: &[Argument]) {
        let signs = (properties.open_sign(), properties.close_sign());
        if let [part] = parts {
            if let [Item::Object(object)] = part.items.as_slice() {
                match (&object.kind, signs) {
                    (Kind::Fraction(own), (Some('('), Some(')')))
                        if own.kind == Some(FractionKind::NoBar) =>
                    {
                        let arguments: Vec<&Argument> = object.arguments.iter().collect();
                        return self.with_command("binom", &arguments);
                    }
                    (Kind::Matrix(matrix), _) => {
                        let is_centered = matrix
                            .alignments(matrix.width())
                            .iter()
                            .all(|own| *own == ColumnAlignment::Center);
                        let is_left = matrix
                            .alignments(matrix.width())
                            .iter()
                            .all(|own| *own == ColumnAlignment::Left);
                        let name = match signs {
                            (Some('('), Some(')')) if is_centered => Some("pmatrix"),
                            (Some('['), Some(']')) if is_centered => Some("bmatrix"),
                            (Some('{'), Some('}')) if is_centered => Some("Bmatrix"),
                            (Some('|'), Some('|')) if is_centered => Some("vmatrix"),
                            (Some('‖'), Some('‖')) if is_centered => Some("Vmatrix"),
                            (Some('{'), None) if is_left => Some("cases"),
                            _ => None,
                        };
                        if name.is_some() {
                            return self.matrix(matrix, &object.arguments, name);
                        }
                    }
                    _ => {}
                }
            }
        }
        self.command("left");
        self.bracket(signs.0);
        for (index, part) in parts.iter().enumerate() {
            if index > 0 {
                self.command("middle");
                self.bracket(properties.separator_sign());
            }
            self.argument(part);
        }
        self.command("right");
        self.bracket(signs.1);
    }

    fn bracket(&mut self, sign: Option<char>) {
        match sign {
            None => self.push("."),
            Some('‖') => self.command("|"),
            Some(sign) => self.character(sign),
        }
    }

    fn matrix(&mut self, matrix: &Matrix, cells: &[Argument], name: Option<&str>) {
        let alignments = matrix.alignments(matrix.width());
        let is_centered = alignments.iter().all(|own| *own == ColumnAlignment::Center);
        let name = name.unwrap_or(if is_centered { "matrix" } else { "array" });
        self.command("begin");
        self.push(&format!("{{{name}}}"));
        if name == "array" {
            let letter = |alignment: &ColumnAlignment| match alignment {
                ColumnAlignment::Left => 'l',
                ColumnAlignment::Center => 'c',
                ColumnAlignment::Right => 'r',
            };
            let columns: String = alignments.iter().map(letter).collect();
            self.push(&format!("{{{columns}}}"));
        }
        self.push(" ");
        let mut cells = cells.iter();
        for (row, count) in matrix.rows.iter().enumerate() {
            if row > 0 {
                self.push(" \\\\ ");
            }
            for column in 0..*count {
                if column > 0 {
                    self.push(" & ");
                }
                if let Some(cell) = cells.next() {
                    self.argument(cell);
                }
            }
        }
        self.push(" ");
        self.command("end");
        self.push(&format!("{{{name}}}"));
    }

    /// A row of an equation array, with its signs for alignment and its number.
    fn row(&mut self, row: &Argument) {
        // The number is behind a sign.
        let sign = row.items.iter().position(|item| {
            matches!(item, Item::Run(run) if !run.properties.is_literal && !run.properties.is_normal && run.text.contains('#'))
        });
        let (items, number) = match sign {
            None => (row.items.clone(), None),
            Some(index) => {
                let mut items = row.items.clone();
                let mut rest = items.split_off(index);
                if let Some(Item::Run(run)) = rest.first_mut() {
                    let (before, behind) = run
                        .text
                        .split_once('#')
                        .map(|(one, other)| (one.to_owned(), other.to_owned()))
                        .unwrap_or_default();
                    items.push(
                        Run {
                            text: before,
                            ..run.clone()
                        }
                        .into(),
                    );
                    run.text = behind;
                }
                (items, Some(Argument::from(rest)))
            }
        };
        let mut plain = Vec::new();
        for item in items {
            match item {
                Item::Run(run)
                    if !run.properties.is_literal
                        && !run.properties.is_normal
                        && run.text.contains('&') =>
                {
                    let mut is_first = true;
                    for piece in run.text.split('&') {
                        if !is_first {
                            self.items(&std::mem::take(&mut plain));
                            self.push(" & ");
                        }
                        is_first = false;
                        if !piece.is_empty() {
                            plain.push(
                                Run {
                                    text: piece.into(),
                                    ..run.clone()
                                }
                                .into(),
                            );
                        }
                    }
                }
                item => plain.push(item),
            }
        }
        self.items(&plain);
        if let Some(number) = number {
            self.push(" ");
            self.command("tag");
            // LaTeX writes the brackets itself.
            match number.items.as_slice() {
                [Item::Object(object)]
                    if matches!(object.kind, Kind::Delimiter(_)) && object.arguments.len() == 1 =>
                {
                    self.braced(&object.arguments[0]);
                }
                _ => self.braced(&number),
            }
        }
    }
}

fn latex_group(sign: Option<char>) -> Option<&'static str> {
    Some(match sign? {
        '⏞' => "overbrace",
        '⏟' => "underbrace",
        '⎴' => "overbracket",
        '⎵' => "underbracket",
        '⏜' => "overparen",
        '⏝' => "underparen",
        _ => return None,
    })
}

fn latex_arrow(sign: char) -> Option<&'static str> {
    Some(match sign {
        '→' => "xrightarrow",
        '←' => "xleftarrow",
        '↔' => "xleftrightarrow",
        '⇒' => "xRightarrow",
        '⇐' => "xLeftarrow",
        '⇔' => "xLeftrightarrow",
        '↦' => "xmapsto",
        '↪' => "xhookrightarrow",
        '↩' => "xhookleftarrow",
        '⇌' => "xrightleftharpoons",
        _ => return None,
    })
}
