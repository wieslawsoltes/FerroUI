//! The words that have a meaning in the language.

use rustc_hash::FxHashMap;
use std::sync::OnceLock;

macro_rules! keywords {
    ($($name:ident $text:literal $class:ident;)*) => {
        /// A word with a meaning in the language. Some of them are names as well, where the
        /// language does not expect the word.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Keyword { $($name),* }

        impl Keyword {
            pub const ALL: &'static [Self] = &[$(Self::$name),*];

            /// The word as the editor writes it.
            pub fn text(self) -> &'static str {
                match self { $(Self::$name => $text),* }
            }

            fn class(self) -> Class {
                match self { $(Self::$name => Class::$class),* }
            }
        }
    };
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    /// It is never a name, but after a dot.
    Reserved,
    /// A type, a value or a function that no variable can be called like.
    Word,
    /// A name everywhere but in its statement.
    Name,
}

keywords! {
    AddressOf "AddressOf" Reserved; And "And" Reserved; As "As" Reserved; ByRef "ByRef" Reserved; ByVal "ByVal" Reserved;
    Call "Call" Reserved; Case "Case" Reserved; Close "Close" Reserved; Const "Const" Reserved; Declare "Declare" Reserved;
    DefBool "DefBool" Reserved; DefByte "DefByte" Reserved; DefCur "DefCur" Reserved; DefDate "DefDate" Reserved;
    DefDbl "DefDbl" Reserved; DefInt "DefInt" Reserved; DefLng "DefLng" Reserved; DefLngLng "DefLngLng" Reserved;
    DefLngPtr "DefLngPtr" Reserved; DefObj "DefObj" Reserved; DefSng "DefSng" Reserved; DefStr "DefStr" Reserved;
    DefVar "DefVar" Reserved; Dim "Dim" Reserved; Do "Do" Reserved; Each "Each" Reserved; Else "Else" Reserved;
    ElseIf "ElseIf" Reserved; End "End" Reserved; EndIf "EndIf" Reserved; Enum "Enum" Reserved; Eqv "Eqv" Reserved;
    Erase "Erase" Reserved; Event "Event" Reserved; Exit "Exit" Reserved; For "For" Reserved; Friend "Friend" Reserved;
    Function "Function" Reserved; Get "Get" Reserved; Global "Global" Reserved; GoSub "GoSub" Reserved; GoTo "GoTo" Reserved;
    If "If" Reserved; Imp "Imp" Reserved; Implements "Implements" Reserved; In "In" Reserved; Input "Input" Reserved;
    Is "Is" Reserved; Let "Let" Reserved; Like "Like" Reserved; Lock "Lock" Reserved; Loop "Loop" Reserved; LSet "LSet" Reserved;
    Mod "Mod" Reserved; New "New" Reserved; Next "Next" Reserved; Not "Not" Reserved; On "On" Reserved; Open "Open" Reserved;
    Option "Option" Reserved; Optional "Optional" Reserved; Or "Or" Reserved; ParamArray "ParamArray" Reserved;
    Preserve "Preserve" Reserved; Print "Print" Reserved; Private "Private" Reserved; Public "Public" Reserved;
    Put "Put" Reserved; RaiseEvent "RaiseEvent" Reserved; ReDim "ReDim" Reserved; Rem "Rem" Reserved;
    Resume "Resume" Reserved; Return "Return" Reserved; RSet "RSet" Reserved; Seek "Seek" Reserved; Select "Select" Reserved;
    Set "Set" Reserved; Shared "Shared" Reserved; Static "Static" Reserved; Stop "Stop" Reserved; Sub "Sub" Reserved;
    Then "Then" Reserved; To "To" Reserved; Type "Type" Reserved; TypeOf "TypeOf" Reserved; Unlock "Unlock" Reserved;
    Until "Until" Reserved; Wend "Wend" Reserved; While "While" Reserved; With "With" Reserved;
    WithEvents "WithEvents" Reserved; Write "Write" Reserved; Xor "Xor" Reserved;

    Any "Any" Word; Boolean "Boolean" Word; Byte "Byte" Word; Currency "Currency" Word; Date "Date" Word; Double "Double" Word;
    Empty "Empty" Word; False "False" Word; Integer "Integer" Word; Long "Long" Word; LongLong "LongLong" Word;
    LongPtr "LongPtr" Word; Me "Me" Word; Nothing "Nothing" Word; Null "Null" Word; Single "Single" Word; String "String" Word;
    True "True" Word; Variant "Variant" Word;

    Access "Access" Name; Alias "Alias" Name; Append "Append" Name; Attribute "Attribute" Name; Base "Base" Name;
    Binary "Binary" Name; Compare "Compare" Name; Database "Database" Name; Error "Error" Name; Explicit "Explicit" Name;
    Len "Len" Name; Lib "Lib" Name; Line "Line" Name; Mid "Mid" Name; MidB "MidB" Name; Module "Module" Name; Name "Name" Name;
    Object "Object" Name; Output "Output" Name; Property "Property" Name; PtrSafe "PtrSafe" Name; Random "Random" Name;
    Read "Read" Name; Reset "Reset" Name; Spc "Spc" Name; Step "Step" Name; Tab "Tab" Name; Text "Text" Name;
    Width "Width" Name; CDecl "CDecl" Name; Decimal "Decimal" Name;
}

impl Keyword {
    /// The keyword that a word is, in any case.
    pub fn of(word: &str) -> Option<Self> {
        static WORDS: OnceLock<FxHashMap<String, Keyword>> = OnceLock::new();
        if word.len() > 10 || !word.is_ascii() {
            return None;
        }
        let words = WORDS.get_or_init(|| Self::ALL.iter().map(|word| (word.text().to_ascii_lowercase(), *word)).collect());
        words.get(&word.to_ascii_lowercase()).copied()
    }

    /// Whether the word can be the name of something that a module declares.
    pub fn is_name(self) -> bool {
        self.class() == Class::Name
    }

    /// Whether an expression can begin with the word as with a name. `Date` and `String` are
    /// functions, and `Input` and `Seek` are too.
    pub fn is_value(self) -> bool {
        self.class() == Class::Name || matches!(self, Self::Date | Self::String | Self::Input | Self::Seek | Self::Me)
    }

    /// Whether the editor colors the word wherever it is.
    pub fn is_always_colored(self) -> bool {
        self.class() != Class::Name
    }
}
