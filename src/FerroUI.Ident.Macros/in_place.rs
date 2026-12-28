//! [`constructor`](crate::constructor) and [`instantiate!`](crate::instantiate): the value of a class is written to where its object
//! stays, field by field, and not made on the stack and copied from there.
//!
//! Both read the value a constructor ends with, which has one of two forms: the fields of the class, `base` first, whose value is a call
//! of a constructor of the base class, or a call of another constructor. The call of a constructor `name` becomes one of `name_in` with
//! the place as its first argument. Everything else goes through as it is written, twice: once for each of the two ways, of which
//! `ferroui_base::__ferro_in_place!` keeps the one that is wanted.

use crate::{is_punct, Failure};
use proc_macro::{Delimiter, Group, Ident, Span, TokenStream, TokenTree};

/// The tokens of a piece of code. Its brackets are closed.
fn code(text: &str) -> TokenStream {
    text.parse().expect("the code is written here")
}

fn group(delimiter: Delimiter, content: impl IntoIterator<Item = TokenStream>) -> TokenStream {
    TokenTree::Group(Group::new(delimiter, content.into_iter().collect())).into()
}

fn tokens(tokens: &[TokenTree]) -> TokenStream {
    tokens.iter().cloned().collect()
}

/// A call of a constructor: the path of the one that writes to a place, and the arguments that are written.
struct Call {
    path: TokenStream,
    arguments: TokenStream,
}

impl Call {
    /// Reads `a::b::construct(..)`.
    fn read(call: &[TokenTree]) -> Result<Self, Failure> {
        let expected = "a constructor is called here, as in `Control::construct()`";
        match call {
            [path @ .., TokenTree::Ident(name), TokenTree::Group(arguments)]
                if arguments.delimiter() == Delimiter::Parenthesis && is_constructor(name) =>
            {
                let name = TokenTree::Ident(in_place(name));
                Ok(Self { path: path.iter().cloned().chain([name]).collect(), arguments: arguments.stream() })
            }
            [first, ..] => Err(Failure::new(expected, first.span())),
            [] => Err(Failure::new(expected, Span::call_site())),
        }
    }

    /// The call that writes to `place`.
    fn at(self, place: &str) -> TokenStream {
        let arguments = group(Delimiter::Parenthesis, [code(place), code(","), self.arguments]);
        [self.path, arguments].into_iter().collect()
    }
}

/// A field of the class with its attributes and its value.
struct Field {
    attributes: TokenStream,
    name: Ident,
    value: TokenStream,
}

/// What a constructor ends with.
enum Value {
    Fields { class: TokenStream, base: Call, fields: Vec<Field> },
    Call(Call),
}

impl Value {
    fn read(value: &[TokenTree]) -> Result<Self, Failure> {
        match value {
            [class @ .., TokenTree::Group(fields)] if fields.delimiter() == Delimiter::Brace && !class.is_empty() => {
                let mut fields = split_fields(fields)?.into_iter();
                let base = match fields.next() {
                    Some((base, value)) if base.name.to_string() == "base" => Call::read(&value)?,
                    Some((other, _)) => return Err(Failure::new("the first field is `base`", other.name.span())),
                    None => return Err(Failure::new("the class has a field `base`", class[0].span())),
                };
                let fields = fields.map(|(field, _)| field).collect();
                Ok(Self::Fields { class: tokens(class), base, fields })
            }
            _ => Call::read(value).map(Self::Call),
        }
    }

    /// The closure that writes the value to the place it is given.
    fn construct(self) -> TokenStream {
        let class = match &self {
            Self::Fields { class, .. } => [code(": *mut"), class.clone()].into_iter().collect(),
            Self::Call(_) => TokenStream::new(),
        };
        [code("|__place"), class, code("|"), group(Delimiter::Brace, [self.writes()])].into_iter().collect()
    }

    /// The statements that write the value to where `__place` points.
    fn writes(self) -> TokenStream {
        let (class, base, fields) = match self {
            Self::Call(call) => return call.at("__place"),
            Self::Fields { class, base, fields } => (class, base, fields),
        };
        // A field without a value does not compile.
        let mut pattern = code("base: _,");
        let mut writes = base.at("::core::ptr::addr_of_mut!((*__place).base)");
        writes.extend(code(";"));
        for Field { attributes, name, value } in fields {
            let name = TokenStream::from(TokenTree::Ident(name));
            pattern.extend([attributes.clone(), name.clone(), code(": _,")]);
            let field = [code("(*__place)."), name];
            let write = [
                code("::core::ptr::addr_of_mut!"),
                group(Delimiter::Parenthesis, field),
                code(".write"),
                group(Delimiter::Parenthesis, [value]),
                code(";"),
            ];
            writes.extend([attributes, group(Delimiter::Brace, write)]);
        }
        let pattern = group(Delimiter::Brace, [pattern]);
        [code("let _ = |"), class.clone(), pattern, code(": &"), class, code("| ();"), writes].into_iter().collect()
    }
}

fn is_word(token: &TokenTree, word: &str) -> bool {
    matches!(token, TokenTree::Ident(ident) if ident.to_string() == word)
}

/// Whether the function of this name gives the value of a class.
fn is_constructor(name: &Ident) -> bool {
    let name = name.to_string();
    name == "construct" || name.starts_with("construct_")
}

/// The name of the constructor that writes to a place, beside the one of this name.
fn in_place(name: &Ident) -> Ident {
    Ident::new(&format!("{name}_in"), name.span())
}

/// Reads the fields of `Class { .. }`, each with the tokens of its value.
fn split_fields(fields: &Group) -> Result<Vec<(Field, Vec<TokenTree>)>, Failure> {
    let content: Vec<TokenTree> = fields.stream().into_iter().collect();
    let mut rest = content.as_slice();
    let mut result = Vec::new();
    while !rest.is_empty() {
        let mut attributes = Vec::new();
        while let [pound, bracket @ TokenTree::Group(_), tail @ ..] = rest {
            if !is_punct(pound, '#') {
                break;
            }
            attributes.extend([pound.clone(), bracket.clone()]);
            rest = tail;
        }
        let Some((TokenTree::Ident(name), tail)) = rest.split_first() else {
            return Err(Failure::new("every field is named here", rest.first().map_or(fields.span(), TokenTree::span)));
        };
        let value = match tail {
            [] => (&rest[..1], tail),
            [comma, ..] if is_punct(comma, ',') => (&rest[..1], tail),
            [colon, value @ ..] if is_punct(colon, ':') => value.split_at(end_of_value(value)),
            [other, ..] => return Err(Failure::new("a value or the next field is expected here", other.span())),
        };
        let field = Field { attributes: tokens(&attributes), name: name.clone(), value: tokens(value.0) };
        result.push((field, value.0.to_vec()));
        rest = value.1.get(1..).unwrap_or_default();
    }
    Ok(result)
}

/// Where the comma behind a value is. The commas between the arguments of a type and between the parameters of a closure belong to it.
fn end_of_value(value: &[TokenTree]) -> usize {
    let mut types = 0_usize;
    let mut in_parameters = false;
    for (index, token) in value.iter().enumerate() {
        let follows = |ch| index > 0 && is_punct(&value[index - 1], ch);
        if is_punct(token, '<') {
            types += 1;
        } else if is_punct(token, '>') && !follows('-') && !follows('=') {
            types = types.saturating_sub(1);
        } else if is_punct(token, '|') && (in_parameters || index == 0 || is_word(&value[index - 1], "move")) {
            in_parameters = !in_parameters;
        } else if is_punct(token, ',') && types == 0 && !in_parameters {
            return index;
        }
    }
    value.len()
}

/// Where the value begins that the statements of a body end with.
fn begin_of_value(body: &[TokenTree]) -> usize {
    let is_of_a_path = |token: &TokenTree| matches!(token, TokenTree::Ident(_)) || is_punct(token, ':');
    let before = body.len().saturating_sub(1);
    before - body[..before].iter().rev().take_while(|token| is_of_a_path(token)).count()
}

/// The function `construct` of a class, and `construct_in` beside it.
pub(crate) fn constructor(item: TokenStream) -> Result<TokenStream, Failure> {
    let parts: Vec<TokenTree> = item.clone().into_iter().collect();
    let not_a_constructor = || Failure::new("this is for a function `construct` of a class, `fn construct(..) -> Self { .. }`", Span::call_site());

    let function = parts.iter().position(|token| is_word(token, "fn")).ok_or_else(not_a_constructor)?;
    let (head, tail) = parts.split_at(function);
    let [_, TokenTree::Ident(name), signature @ .., TokenTree::Group(body)] = tail else { return Err(not_a_constructor()) };
    if !is_constructor(name) || body.delimiter() != Delimiter::Brace {
        return Err(not_a_constructor());
    }
    let is_arguments = |token: &TokenTree| matches!(token, TokenTree::Group(group) if group.delimiter() == Delimiter::Parenthesis);
    let arguments = signature.iter().position(is_arguments).ok_or_else(not_a_constructor)?;
    let (generics, TokenTree::Group(arguments), [minus, more, result @ ..]) =
        (&signature[..arguments], &signature[arguments], &signature[arguments + 1..])
    else {
        return Err(not_a_constructor());
    };
    if !is_punct(minus, '-') || !is_punct(more, '>') {
        return Err(not_a_constructor());
    }
    let bounds = result.iter().position(|token| is_word(token, "where")).unwrap_or(result.len());
    let (class, bounds) = result.split_at(bounds);

    // What is said of the function holds for the other one; its documentation does not.
    let mut attributes = TokenStream::new();
    let mut head = head;
    while let [pound, TokenTree::Group(attribute), tail @ ..] = head {
        if !is_punct(pound, '#') {
            break;
        }
        let first = attribute.stream().into_iter().next();
        if first.is_some_and(|word| ["cfg", "inline", "allow", "expect", "cold"].iter().any(|kept| is_word(&word, kept))) {
            attributes.extend(tokens(&head[..2]));
        }
        head = tail;
    }

    let body: Vec<TokenTree> = body.stream().into_iter().collect();
    let (statements, value) = body.split_at(begin_of_value(&body));
    let writes = Value::read(value)?.writes();

    let place = [code("__place: *mut"), tokens(class), code(","), arguments.stream()];
    let in_place = [
        code(
            "/// Writes the class data to where an object stays.\n\
             ///\n\
             /// # Safety\n\
             /// There is room for a value at the place, and nobody reads it before.\n\
             #[doc(hidden)] #[allow(dead_code, unused_unsafe, clippy::missing_safety_doc)]",
        ),
        attributes,
        tokens(head),
        code("unsafe fn"),
        TokenTree::Ident(in_place(name)).into(),
        tokens(generics),
        group(Delimiter::Parenthesis, place),
        tokens(bounds),
        group(Delimiter::Brace, [tokens(statements), code("unsafe"), group(Delimiter::Brace, [writes])]),
    ];
    let ways = [group(Delimiter::Brace, in_place), group(Delimiter::Brace, [])];
    // A class whose objects are all made in place does not call the function itself.
    let made = [code("#[allow(dead_code)]"), item, code("::ferroui_base::__ferro_in_place!"), group(Delimiter::Brace, ways)];
    Ok(made.into_iter().collect())
}

/// The object of a class whose value is written to where the object stays.
pub(crate) fn instantiate(input: TokenStream) -> Result<TokenStream, Failure> {
    let value: Vec<TokenTree> = input.clone().into_iter().collect();
    let construct = Value::read(&value)?.construct();
    let object = [code("::ferroui_base::instantiate_in"), group(Delimiter::Parenthesis, [construct])];
    let there = [
        code("#[allow(unused_unsafe)] let object = unsafe"),
        group(Delimiter::Brace, object),
        code("; object"),
    ];
    let construct = [code("||"), input];
    let copied = [code("::ferroui_base::instantiate_with"), group(Delimiter::Parenthesis, construct)];
    // A block of its own: the macro stands where a value is expected.
    let there = group(Delimiter::Brace, there);
    let ways = [group(Delimiter::Brace, [there]), group(Delimiter::Brace, copied)];
    Ok([code("::ferroui_base::__ferro_in_place!"), group(Delimiter::Brace, ways)].into_iter().collect())
}
