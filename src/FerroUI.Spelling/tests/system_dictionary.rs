//! Measures the crate with the English dictionary of the system. Run it with
//!
//! ```text
//! DICPATH=/usr/share/hunspell cargo test --release -p ferroui-spelling --test system_dictionary -- --ignored --nocapture
//! ```

use ferroui_spelling::{Dictionary, DictionaryChecker};
use ferroui_windowing_contracts::platform::ISpellChecker;
use std::hint::black_box;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Common words, with names and forms of verbs and nouns.
const RIGHT: &str = "the be to of and a in that have I it for not on with he as you do at this but his \
    by from they we say her she or an will my one all would there their what so up out if about who \
    get which go me when make can like time no just him know take people into year your good some \
    could them see other than then now look only come its over think also back after use two how our \
    work first well way even new want because any these give day most us is are was were been has had \
    did said got made went taken seen known thought found gave told felt became left put meant kept \
    began seemed helped showed heard played moved lived believed brought happened written provided \
    lost paid met included continued learned changed led understood watched followed stopped created \
    spoken read allowed added spent grown opened walked offered remembered loved considered appeared \
    bought waited served died sent expected built stayed fallen cut reached killed remained \
    government company number group problem fact children women countries weeks cities companies \
    systems questions governments places cases points houses issues sides heads areas money stories \
    lots months rights studies books eyes jobs words businesses friends hours games members families \
    don't can't won't isn't didn't it's that's they're we've I'm you'll children's today's America \
    London Monday December English Europe Michael accommodate necessary separate definitely occurred \
    embarrassed conscience rhythm weird receive believe achieve neighbor color organize beautiful \
    quickly carefully unfortunately immediately approximately responsibility unbelievable";

/// Usual mistakes and what was meant.
const WRONG: &str = "teh the recieve receive definately definitely seperate separate occured occurred \
    untill until wich which acommodate accommodate wierd weird goverment government neccessary \
    necessary tommorow tomorrow beleive believe thsi this adn and becuase because enviroment \
    environment embarass embarrass knwo know dont don't Wendsday Wednesday publically publicly rythm \
    rhythm accross across acheive achieve writting writing jsut just cheif chief mispelled misspelled \
    langage language speling spelling adress address arguement argument begining beginning buisness \
    business collegue colleague comming coming commitee committee concious conscious curiousity \
    curiosity dissapear disappear dilemna dilemma existance existence familar familiar finaly finally \
    foriegn foreign freind friend gaurd guard grammer grammar harrass harass humourous humorous \
    immediatly immediately independant independent interupt interrupt knowlege knowledge liason \
    liaison libary library maintainance maintenance millenium millennium neice niece noticable \
    noticeable occassion occasion parliment parliament peice piece persistant persistent posession \
    possession prefered preferred probaly probably pronounciation pronunciation reccomend recommend \
    religous religious resistence resistance succesful successful supercede supersede suprise surprise \
    threshhold threshold tounge tongue truely truly unforseen unforeseen usefull useful whta what yuo \
    you litle little completly completely intresting interesting diffrent different experiance \
    experience explaination explanation medecine medicine managment management developement \
    development proffesional professional exagerate exaggerate apparant apparent basicly basically \
    cemetary cemetery somthing something taht that thier their peopel people lenght length doesnt \
    doesn't youre you're isnt isn't ive I've";

fn median(mut times: Vec<Duration>) -> Duration {
    times.sort_unstable();
    times[times.len() / 2]
}

/// The memory of the process in bytes, or 0 where it is not known.
fn memory() -> usize {
    let status = std::fs::read_to_string("/proc/self/statm").unwrap_or_default();
    let pages = status
        .split(' ')
        .nth(1)
        .and_then(|pages| pages.parse().ok());
    pages.unwrap_or(0_usize) * 4096
}

#[test]
#[ignore = "needs a system with the dictionary en_US, and measures time"]
fn the_english_dictionary_of_the_system() {
    let checker = DictionaryChecker::new();
    let before = memory();
    let start = Instant::now();
    let dictionary: std::sync::Arc<Dictionary> = checker
        .dictionary(Some("en-US"))
        .expect("the system has a dictionary en_US");
    println!(
        "first use: {:?}, {} words, {} KB",
        start.elapsed(),
        dictionary.word_count(),
        memory().saturating_sub(before) / 1024
    );

    let right: Vec<&str> = RIGHT.split_whitespace().collect();
    let refused: Vec<&&str> = right
        .iter()
        .filter(|word| !dictionary.check(word))
        .collect();
    let wrong: Vec<&str> = WRONG.split_whitespace().collect();
    let (pairs, _) = wrong.as_chunks::<2>();
    let accepted: Vec<&str> = pairs
        .iter()
        .map(|[word, _]| *word)
        .filter(|word| dictionary.check(word))
        .collect();
    println!("{} right words, refused: {refused:?}", right.len());
    println!("{} wrong words, accepted: {accepted:?}", pairs.len());

    let (mut first, mut three, mut found) = (0, 0, 0);
    let mut times = Vec::new();
    for [word, meant] in pairs {
        let start = Instant::now();
        let suggestions = dictionary.suggest(word);
        times.push(start.elapsed());
        let place = suggestions
            .iter()
            .position(|suggestion| suggestion == meant);
        first += usize::from(place == Some(0));
        three += usize::from(place.is_some_and(|place| place < 3));
        found += usize::from(place.is_some());
    }
    println!("suggested first: {first}, among three: {three}, at all: {found}");
    println!(
        "suggestions: median {:?}, longest {:?}",
        median(times.clone()),
        times.iter().max().unwrap()
    );

    let rounds = 200;
    for (name, words) in [
        ("right", &right),
        (
            "wrong",
            &pairs.iter().map(|pair| pair[0]).collect::<Vec<_>>(),
        ),
    ] {
        let start = Instant::now();
        for _ in 0..rounds {
            for word in words {
                black_box(dictionary.check(black_box(word)));
            }
        }
        let count = (rounds * words.len()) as u32;
        println!("check of a {name} word: {:?}", start.elapsed() / count);
    }

    let text: Rc<[u16]> = format!("{RIGHT} ").repeat(100).encode_utf16().collect();
    for name in ["first", "second"] {
        let start = Instant::now();
        let length = text.len();
        checker.check_spelling(
            text.clone(),
            Some("en-US"),
            Box::new(move |errors| {
                println!(
                    "{name} check of a text of {length} units: {:?}, {} errors",
                    start.elapsed(),
                    errors.len()
                );
            }),
        );
    }

    assert!(refused.len() * 100 <= right.len(), "{refused:?}");
    assert!(accepted.len() * 50 <= pairs.len(), "{accepted:?}");
    assert!(first * 10 >= pairs.len() * 7 && found * 20 >= pairs.len() * 19);
}
