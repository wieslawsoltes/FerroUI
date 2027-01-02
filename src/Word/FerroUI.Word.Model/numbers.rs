//! Numbers as text: of pages, notes, lists and fields.

use crate::props::NumberFormat;

/// A number in a format. `custom` is the pattern of [`NumberFormat::Custom`], and `language`
/// chooses the words of the formats that have some.
pub fn format(
    number: i32,
    format: NumberFormat,
    custom: Option<&str>,
    language: Option<&str>,
) -> String {
    use NumberFormat::*;
    let plain = || number.to_string();
    if number < 0 && format != Decimal {
        return plain();
    }
    let value = number.unsigned_abs();
    match format {
        None => String::new(),
        Bullet => String::new(),
        Decimal => plain(),
        DecimalHalfWidth => plain(),
        UpperRoman => roman(value),
        LowerRoman => roman(value).to_lowercase(),
        UpperLetter => repeated(value, 'A'),
        LowerLetter => repeated(value, 'a'),
        Ordinal => ordinal(value, language),
        CardinalText => words(value),
        OrdinalText => ordinal_words(value),
        Hex => format!("{value:X}"),
        Chicago => match value {
            0 => plain(),
            value => ["*", "†", "‡", "§"][(value as usize - 1) % 4].repeat((value as usize - 1) / 4 + 1),
        },
        DecimalZero => format!("{value:02}"),
        NumberInDash => format!("- {value} -"),
        DollarText => format!("{} and 00/100", words(value)),
        DecimalFullWidth | DecimalFullWidth2 => digits(value, "０１２３４５６７８９"),
        IdeographDigital | JapaneseDigitalTenThousand | TaiwaneseDigital => digits(value, "〇一二三四五六七八九"),
        KoreanDigital => digits(value, "영일이삼사오육칠팔구"),
        KoreanDigital2 => digits(value, "零一二三四五六七八九"),
        HindiNumbers => digits(value, "०१२३४५६७८९"),
        ThaiNumbers => digits(value, "๐๑๒๓๔๕๖๗๘๙"),
        JapaneseCounting | TaiwaneseCountingThousand | ChineseCountingThousand | ChineseCounting | TaiwaneseCounting => {
            counting(value, "〇一二三四五六七八九", ["", "十", "百", "千"], ["", "万", "億"], true)
        }
        KoreanCounting => counting(value, "영일이삼사오육칠팔구", ["", "십", "백", "천"], ["", "만", "억"], true),
        JapaneseLegal => counting(value, "零壱弐参四五六七八九", ["", "拾", "百", "阡"], ["", "萬", "億"], false),
        ChineseLegalSimplified => {
            counting(value, "零壹贰叁肆伍陆柒捌玖", ["", "拾", "佰", "仟"], ["", "萬", "億"], false)
        }
        IdeographLegalTraditional => {
            counting(value, "零壹貳參肆伍陸柒捌玖", ["", "拾", "佰", "仟"], ["", "萬", "億"], false)
        }
        KoreanLegal => match value {
            1..=99 => {
                let ones = ["", "하나", "둘", "셋", "넷", "다섯", "여섯", "일곱", "여덟", "아홉"];
                let tens = ["", "열", "스물", "서른", "마흔", "쉰", "예순", "일흔", "여든", "아흔"];
                format!("{}{}", tens[value as usize / 10], ones[value as usize % 10])
            }
            _ => plain(),
        },
        IdeographTraditional => cycle(value, "甲乙丙丁戊己庚辛壬癸").unwrap_or_else(plain),
        IdeographZodiac => cycle(value, "子丑寅卯辰巳午未申酉戌亥").unwrap_or_else(plain),
        IdeographZodiacTraditional => match value {
            1..=60 => {
                let at = value as usize - 1;
                let pick = |text: &str, at: usize| text.chars().nth(at).unwrap_or_default();
                [pick("甲乙丙丁戊己庚辛壬癸", at % 10), pick("子丑寅卯辰巳午未申酉戌亥", at % 12)].iter().collect()
            }
            _ => plain(),
        },
        Aiueo | AiueoFullWidth => {
            cycle(value, "アイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホマミムメモヤユヨラリルレロワヲン")
                .unwrap_or_else(plain)
        }
        Iroha | IrohaFullWidth => {
            cycle(value, "イロハニホヘトチリヌルヲワカヨタレソツネナラムウヰノオクヤマケフコエテアサキユメミシヱヒモセス")
                .unwrap_or_else(plain)
        }
        Ganada => cycle(value, "가나다라마바사아자차카타파하").unwrap_or_else(plain),
        Chosung => cycle(value, "ㄱㄴㄷㄹㅁㅂㅅㅇㅈㅊㅋㅌㅍㅎ").unwrap_or_else(plain),
        DecimalEnclosedCircle | DecimalEnclosedCircleChinese => match value {
            1..=20 => char_at(0x2460, value - 1),
            21..=35 => char_at(0x3251, value - 21),
            36..=50 => char_at(0x32B1, value - 36),
            _ => plain(),
        },
        DecimalEnclosedFullstop => match value {
            1..=20 => char_at(0x2488, value - 1),
            _ => plain(),
        },
        DecimalEnclosedParen => match value {
            1..=20 => char_at(0x2474, value - 1),
            _ => plain(),
        },
        IdeographEnclosedCircle => match value {
            1..=10 => char_at(0x3220, value - 1),
            _ => plain(),
        },
        RussianLower => repeated_of(value, "абвгдежзиклмнопрстуфхцчшщыэюя"),
        RussianUpper => repeated_of(value, "АБВГДЕЖЗИКЛМНОПРСТУФХЦЧШЩЫЭЮЯ"),
        Hebrew1 => hebrew(value).unwrap_or_else(plain),
        Hebrew2 => repeated_of(value, "אבגדהוזחטיכלמנסעפצקרשת"),
        ArabicAlpha => repeated_of(value, "أبتثجحخدذرزسشصضطظعغفقكلمنهوي"),
        ArabicAbjad => repeated_of(value, "أبجدهوزحطيكلمنسعفصقرشتثخذضظغ"),
        HindiVowels => repeated_of(value, "कखगघङचछजझञटठडढणतथदधनपफबभमयरलवशषसह"),
        HindiConsonants => repeated_of(value, "अआइईउऊऋऌऍऎएऐऑऒओऔ"),
        ThaiLetters => repeated_of(value, "กขคงจฉชซฌญฎฏฐฑฒณดตถทธนบปผฝพฟภมยรลวศษสหฬอฮ"),
        VietnameseCounting => match value {
            1..=10 => ["một", "hai", "ba", "bốn", "năm", "sáu", "bảy", "tám", "chín", "mười"][value as usize - 1].into(),
            _ => plain(),
        },
        HindiCounting | ThaiCounting | BahtText => plain(),
        Custom => custom.map_or_else(plain, |pattern| custom_format(value, pattern)),
    }
}

/// A pattern such as `001, 002, 003, ...`: the first number shows how many digits there are.
fn custom_format(value: u32, pattern: &str) -> String {
    let first = pattern.split(',').next().unwrap_or_default().trim();
    let digits = first.chars().filter(char::is_ascii_digit).count();
    if digits == 0 {
        return value.to_string();
    }
    let start = first.find(|char: char| char.is_ascii_digit()).unwrap_or(0);
    let end = first
        .rfind(|char: char| char.is_ascii_digit())
        .map_or(0, |end| end + 1);
    format!("{}{value:0digits$}{}", &first[..start], &first[end..])
}

pub fn roman(mut value: u32) -> String {
    const PARTS: [(u32, &str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    if value > 32_767 {
        return value.to_string();
    }
    let mut text = String::new();
    for (part, letters) in PARTS {
        while value >= part {
            text.push_str(letters);
            value -= part;
        }
    }
    text
}

/// a to z, then aa to zz, then aaa.
fn repeated(value: u32, first: char) -> String {
    if value == 0 || value > 780 {
        return value.to_string();
    }
    let letter = char::from_u32(first as u32 + (value - 1) % 26).unwrap_or(first);
    std::iter::repeat_n(letter, ((value - 1) / 26 + 1) as usize).collect()
}

fn repeated_of(value: u32, letters: &str) -> String {
    let count = letters.chars().count() as u32;
    if value == 0 || value > count * 30 {
        return value.to_string();
    }
    let letter = letters
        .chars()
        .nth(((value - 1) % count) as usize)
        .unwrap_or_default();
    std::iter::repeat_n(letter, ((value - 1) / count + 1) as usize).collect()
}

fn cycle(value: u32, letters: &str) -> Option<String> {
    let index = (value as usize).checked_sub(1)?;
    letters.chars().nth(index).map(String::from)
}

fn char_at(first: u32, offset: u32) -> String {
    char::from_u32(first + offset)
        .map(String::from)
        .unwrap_or_default()
}

fn digits(value: u32, digits: &str) -> String {
    let digits: Vec<char> = digits.chars().collect();
    value
        .to_string()
        .bytes()
        .map(|digit| digits[usize::from(digit - b'0')])
        .collect()
}

/// The numbers of East Asia: digits with the names of the powers of ten. `bare` leaves out the
/// one before ten.
fn counting(value: u32, digits: &str, powers: [&str; 4], groups: [&str; 3], bare: bool) -> String {
    let digits: Vec<char> = digits.chars().collect();
    if value == 0 {
        return digits[0].into();
    }
    let mut text = String::new();
    let mut gap = false;
    for (index, name) in groups.iter().enumerate().rev() {
        let group = value / 10_000u32.pow(index as u32) % 10_000;
        if group == 0 {
            gap = !text.is_empty();
            continue;
        }
        for place in (0..4).rev() {
            let digit = group / 10u32.pow(place) % 10;
            if digit == 0 {
                gap = !text.is_empty();
                continue;
            }
            if std::mem::take(&mut gap) {
                text.push(digits[0]);
            }
            if !(bare && digit == 1 && place == 1 && text.is_empty()) {
                text.push(digits[digit as usize]);
            }
            text.push_str(powers[place as usize]);
        }
        text.push_str(name);
    }
    text
}

fn hebrew(mut value: u32) -> Option<String> {
    if value == 0 || value > 392 {
        return None;
    }
    const PARTS: [(u32, char); 22] = [
        (400, 'ת'),
        (300, 'ש'),
        (200, 'ר'),
        (100, 'ק'),
        (90, 'צ'),
        (80, 'פ'),
        (70, 'ע'),
        (60, 'ס'),
        (50, 'נ'),
        (40, 'מ'),
        (30, 'ל'),
        (20, 'כ'),
        (10, 'י'),
        (9, 'ט'),
        (8, 'ח'),
        (7, 'ז'),
        (6, 'ו'),
        (5, 'ה'),
        (4, 'ד'),
        (3, 'ג'),
        (2, 'ב'),
        (1, 'א'),
    ];
    let mut text = String::new();
    while value > 0 {
        // Fifteen and sixteen avoid letters of the name of God.
        if value == 15 || value == 16 {
            text.push_str(if value == 15 { "טו" } else { "טז" });
            break;
        }
        let (part, letter) = PARTS.iter().find(|(part, _)| *part <= value)?;
        text.push(*letter);
        value -= part;
    }
    Some(text)
}

fn ordinal(value: u32, language: Option<&str>) -> String {
    let language = language
        .and_then(|language| language.split('-').next())
        .unwrap_or("en");
    match language {
        "de" | "da" | "nb" | "nn" | "no" | "pl" | "cs" | "sk" | "fi" | "hu" | "hr" | "sl"
        | "sr" | "tr" | "et" | "lv" => {
            format!("{value}.")
        }
        "fr" => format!("{value}{}", if value == 1 { "er" } else { "e" }),
        "es" | "pt" | "it" | "gl" => format!("{value}º"),
        "nl" => format!("{value}e"),
        "sv" => {
            let low = matches!(value % 10, 1 | 2) && !matches!(value % 100, 11 | 12);
            format!("{value}:{}", if low { "a" } else { "e" })
        }
        "ru" => format!("{value}-й"),
        _ => {
            let suffix = match (value % 10, value % 100) {
                (_, 11..=13) => "th",
                (1, _) => "st",
                (2, _) => "nd",
                (3, _) => "rd",
                _ => "th",
            };
            format!("{value}{suffix}")
        }
    }
}

const ONES: [&str; 20] = [
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];
const TENS: [&str; 10] = [
    "", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];

/// The number in English words.
pub fn words(value: u32) -> String {
    match value {
        0..20 => ONES[value as usize].into(),
        20..100 => {
            let tens = TENS[value as usize / 10];
            if value.is_multiple_of(10) {
                tens.into()
            } else {
                format!("{tens}-{}", ONES[value as usize % 10])
            }
        }
        100..1000 => joined(value, 100, "hundred"),
        1000..1_000_000 => joined(value, 1000, "thousand"),
        1_000_000..1_000_000_000 => joined(value, 1_000_000, "million"),
        _ => joined(value, 1_000_000_000, "billion"),
    }
}

fn joined(value: u32, size: u32, name: &str) -> String {
    let head = format!("{} {name}", words(value / size));
    if value.is_multiple_of(size) {
        head
    } else {
        format!("{head} {}", words(value % size))
    }
}

fn ordinal_words(value: u32) -> String {
    let text = words(value);
    let split = text.rfind([' ', '-']).map_or(0, |at| at + 1);
    let (head, last) = text.split_at(split);
    let last = match last {
        "one" => "first".into(),
        "two" => "second".into(),
        "three" => "third".into(),
        "five" => "fifth".into(),
        "eight" => "eighth".into(),
        "nine" => "ninth".into(),
        "twelve" => "twelfth".into(),
        last => match last.strip_suffix('y') {
            Some(stem) => format!("{stem}ieth"),
            None => format!("{last}th"),
        },
    };
    format!("{head}{last}")
}
