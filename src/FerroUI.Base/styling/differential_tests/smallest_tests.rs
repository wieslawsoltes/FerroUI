//! What a history is made of, what differs between two runs of it, and the smallest history that still shows the same: all choices of a history are
//! noted as numbers, and it is run again without a step, a style, an element or a setter, and with simpler choices, for as long as the same kind of
//! difference stays.

use super::{by_element, Run, World, ANYTHING, PROPERTIES};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// The choices of a history, and the parts of it that a smaller one may do without.
#[derive(Clone, Default)]
pub(super) struct Made {
    /// What was chosen, and the simplest choice there.
    pub choices: Vec<(usize, usize)>,
    /// The first choice of a part, the one after its last, and the choice that says how many there are of it; none for a step.
    parts: Vec<(usize, usize, Option<usize>)>,
}

impl Made {
    pub fn part(made: &Rc<RefCell<Self>>, count: Option<usize>, one: impl FnOnce()) {
        let first = made.borrow().choices.len();
        one();
        let mut made = made.borrow_mut();
        let end = made.choices.len();
        made.parts.push((first, end, count));
    }
}

/// A number generator (xorshift) that gives the same history for the same seed, or the choices that a history is given.
pub(super) struct Chance {
    state: u64,
    given: Option<Vec<usize>>,
    pub made: Rc<RefCell<Made>>,
    /// Whether the log says what is made.
    pub is_told: bool,
}

impl Chance {
    pub fn below(&mut self, count: usize) -> usize {
        self.choose(count, 0)
    }

    /// Once in `count` times.
    pub fn one_in(&mut self, count: usize) -> bool {
        self.choose(count, count - 1) == 0
    }

    fn choose(&mut self, count: usize, simplest: usize) -> usize {
        let at = self.made.borrow().choices.len();
        let chosen = match &self.given {
            Some(given) => given.get(at).map_or(simplest, |chosen| chosen % count),
            None => self.next() % count,
        };
        self.made.borrow_mut().choices.push((chosen, simplest));
        chosen
    }

    fn next(&mut self) -> usize {
        self.state ^= self.state << 13;
        self.state ^= self.state >> 7;
        self.state ^= self.state << 17;
        (self.state.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as usize
    }
}

/// A seed, or what is left of its choices, and the number of its steps.
#[derive(Clone)]
pub(super) struct History {
    seed: u64,
    choices: Option<Vec<usize>>,
    pub steps: usize,
}

impl History {
    pub fn of(seed: u64) -> Self {
        Self { seed, choices: None, steps: 40 }
    }

    pub fn chance(&self, is_told: bool) -> Chance {
        let state = self.seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut chance = Chance { state, given: self.choices.clone(), made: Rc::default(), is_told };
        // The first numbers of a small seed are small.
        (0..4).for_each(|_| { chance.next(); });
        chance
    }

    fn run(&self, what: Run, is_told: bool) -> (Result<Vec<String>, String>, Made) {
        let chance = self.chance(is_told);
        let made = chance.made.clone();
        let log = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| World::run(chance, what, self.steps))).map_err(|error| {
            let text = error.downcast_ref::<String>().cloned().or_else(|| error.downcast_ref::<&str>().map(|text| text.to_string()));
            text.unwrap_or_default()
        });
        (log, made.take())
    }
}

/// What two runs of a history differ in.
pub(super) struct Difference {
    /// What it is about, for the seeds that show the same.
    kind: String,
    pub text: String,
    /// The step it is seen after.
    step: usize,
    made: Made,
}

/// Compares what the elements have after each step and, where it `tells`, what is told on the way there. A handler answers what is told, so what the
/// elements have is compared alone only in a history without one.
pub(super) fn difference(history: &History, tells: bool, names: [&str; 2], runs: [Run; 2]) -> Option<Difference> {
    let has_handlers = !World::new(history.chance(false), runs[0].1, runs[0].2).reactions.is_empty();
    if has_handlers && !tells {
        return None;
    }
    let [(old, made), (new, _)] = runs.map(|what| history.run(what, false));
    let (old, new) = match (old, new) {
        (Ok(old), Ok(new)) => (old, new),
        (Err(old), Err(new)) if old == new && !old.contains("looks the resource up") => return None,
        (old, new) => {
            let text = format!("{} {:?}, {} {:?}", names[0], old.err(), names[1], new.err());
            return Some(Difference { kind: "ends by a panic".to_string(), text, step: history.steps, made });
        }
    };
    let is_told = |line: &String| line.starts_with("  ");
    let without_told = |log: &[String]| log.iter().filter(|line| !is_told(line)).cloned().collect::<Vec<_>>();
    let first = |old: &[String], new: &[String]| (0..old.len().max(new.len())).find(|at| old.get(*at) != new.get(*at));
    // Between a control and the parts of its template frames tell in an order of their own.
    let (old, new) = if runs[0].0 && runs[1].0 { (old, new) } else { (by_element(old), by_element(new)) };
    let (old_values, new_values) = (without_told(&old), without_told(&new));
    let of_values = first(&old_values, &new_values);
    let of_told = if tells { first(&old, &new) } else { None };
    if of_values.is_none() && of_told.is_none() {
        return None;
    }
    let line = |log: &[String], at: usize| log.get(at).cloned().unwrap_or_default();
    let mut kind = match (of_values, of_told) {
        (Some(at), _) => kind_of_values(&line(&old_values, at), &line(&new_values, at)),
        (_, at) => kind_of_told(&old, &new, at.unwrap_or(0)),
    };
    if has_handlers {
        kind.push_str(", with handlers");
    }
    // The step of what is seen first, which is told where that is compared.
    let (old, new, at) = match of_told {
        Some(at) => (old, new, at),
        None => (old_values, new_values, of_values.unwrap_or(0)),
    };
    let is_step = |line: &String| !line.starts_with(' ') && line.contains(" at ") && line.as_bytes()[0].is_ascii_digit();
    let from = (0..=at.min(old.len().saturating_sub(1))).rev().find(|line| !old[*line].starts_with(' ')).unwrap_or(0);
    let step = old.iter().take(at + 1).filter(|line| is_step(line)).count();
    let shown = |log: &[String]| {
        let lines = log.iter().take(at + 3).skip(from).enumerate();
        lines.filter(|(index, line)| *index == 0 || is_told(line) || from + index == at).map(|(_, line)| line.clone()).collect::<Vec<_>>().join("\n")
    };
    let text = format!("line {at}, {kind}\n{}:\n{}\n{}:\n{}", names[0], shown(&old), names[1], shown(&new));
    Some(Difference { kind, text, step, made })
}

/// The property, priority and state of the first value that differs in two lines of what an element has.
fn kind_of_values(old: &str, new: &str) -> String {
    let split = |line: &str| -> Option<(Vec<String>, Vec<String>)> {
        let (values, states) = line.split_once(" = ")?.1.split_once(" | ")?;
        let words = |text: &str| text.split(' ').map(str::to_string).collect();
        Some((words(values), words(states)))
    };
    let (Some(old), Some(new)) = (split(old), split(new)) else { return "what is asked".to_string() };
    let Some(at) = (0..=ANYTHING).find(|at| old.0.get(*at) != new.0.get(*at) || old.1.get(*at) != new.1.get(*at)) else { return "what is asked".to_string() };
    let state = |states: &[String]| {
        let of: Vec<&str> = states.get(at).map_or(Vec::new(), |state| state.split('/').collect());
        let is = |index: usize| of.get(index) == Some(&"true");
        format!("{}{}{}", of.first().copied().unwrap_or("nothing"), if is(3) { " current" } else { "" }, if is(2) { "" } else { " unset" })
    };
    let (is, was) = (state(&new.1), state(&old.1));
    let same = if is == was { if old.0.get(at) == new.0.get(at) { ", the base value" } else { ", another value" } } else { "" };
    format!("values: {}, {was} against {is}{same}", ["plain", "plain", "inherited", "coerced", "plain", "any"][at.min(PROPERTIES)])
}

/// How the changes of one element that are told in a step differ.
fn kind_of_told(old: &[String], new: &[String], at: usize) -> String {
    let of_step = |log: &[String]| {
        let from = (0..=at.min(log.len().saturating_sub(1))).rev().find(|line| !log[*line].starts_with("  ")).map_or(0, |line| line + 1);
        log.iter().skip(from).take_while(|line| line.starts_with("  ")).cloned().collect::<Vec<_>>()
    };
    let (old, new) = (of_step(old), of_step(new));
    let changes = |lines: &[String]| lines.iter().map(|line| line.split(" sees ").next().unwrap_or("").to_string()).collect::<Vec<_>>();
    let sorted = |mut lines: Vec<String>| { lines.sort(); lines };
    let (old, new) = (changes(&old), changes(&new));
    let how = if old == new {
        "what is seen while it is told"
    } else if sorted(old.clone()) == sorted(new.clone()) {
        "the order"
    } else if old.len() < new.len() {
        "more changes"
    } else if old.len() > new.len() {
        "fewer changes"
    } else {
        "other changes"
    };
    format!("told: {how}")
}

/// The smallest history that shows the same kind of difference.
fn smallest(history: &History, tells: bool, names: [&str; 2], runs: [Run; 2]) -> Option<(History, Difference)> {
    let found = difference(history, tells, names, runs)?;
    let kind = found.kind.clone();
    let (mut tries, mut small) = (0, history.clone());
    small.choices = Some(found.made.choices.iter().map(|(chosen, _)| *chosen).collect());
    small.steps = found.step.min(history.steps);
    let mut last = found;
    let mut shows = |candidate: &History| {
        tries += 1;
        if tries > 6000 { None } else { difference(candidate, tells, names, runs).filter(|found| found.kind == kind) }
    };
    match shows(&small) {
        Some(found) => last = found,
        None => small.steps = history.steps,
    }
    loop {
        let mut is_smaller = false;
        // Without a part, the last one first.
        let mut index = last.made.parts.len();
        while index > 0 {
            index = (index - 1).min(last.made.parts.len().saturating_sub(1));
            let Some((first, end, count)) = last.made.parts.get(index).copied() else { break };
            let mut candidate = small.clone();
            let mut choices: Vec<usize> = last.made.choices.iter().map(|(chosen, _)| *chosen).collect();
            choices.drain(first..end);
            match count {
                None => candidate.steps -= 1,
                Some(count) if choices[count] > 0 => choices[count] -= 1,
                Some(_) => continue,
            }
            candidate.choices = Some(choices);
            if let Some(found) = shows(&candidate) {
                (small, last, is_smaller) = (candidate, found, true);
            }
        }
        // With a simpler choice, or without a few.
        let mut at = 0;
        while at < last.made.choices.len() {
            let choices: Vec<usize> = last.made.choices.iter().map(|(chosen, _)| *chosen).collect();
            let (chosen, simplest) = last.made.choices[at];
            let mut candidates = Vec::new();
            if chosen != simplest {
                let simpler = [simplest, 1, chosen / 2, chosen - usize::from(simplest == 0)];
                let is_simpler = |other: usize| if simplest == 0 { other < chosen } else { other == simplest };
                for other in simpler.into_iter().filter(|other| is_simpler(*other)) {
                    let mut choices = choices.clone();
                    choices[at] = other;
                    candidates.push(choices);
                }
            }
            for length in [4, 2, 1] {
                let mut choices = choices.clone();
                choices.drain(at..(at + length).min(choices.len()));
                candidates.push(choices);
            }
            let better = candidates.into_iter().find_map(|choices| {
                let candidate = History { choices: Some(choices), ..small.clone() };
                let found = shows(&candidate)?;
                // The choices that a history makes after those it was given are the simplest.
                (weight(&found.made) < weight(&last.made)).then_some((candidate, found))
            });
            match better {
                Some((candidate, found)) => (small, last, is_smaller) = (candidate, found, true),
                None => at += 1,
            }
        }
        if !is_smaller {
            return Some((small, last));
        }
    }
}

/// How large a history is: the number of its choices, and how far they are from the simplest.
fn weight(made: &Made) -> (usize, usize) {
    let far = |(chosen, simplest): &(usize, usize)| if *simplest == 0 { *chosen } else { usize::from(chosen != simplest) };
    (made.choices.len(), made.choices.iter().map(far).sum())
}

/// The seeds of `FERROUI_STYLE_SEEDS`, ranges and single ones with a comma between them, or 400.
fn seeds() -> Vec<u64> {
    let Ok(seeds) = std::env::var("FERROUI_STYLE_SEEDS") else { return (1..400).collect() };
    let number = |seed: &str| seed.trim().parse::<u64>().unwrap_or_else(|_| panic!("FERROUI_STYLE_SEEDS has {seed}, which is no seed"));
    let of = |part: &str| part.split_once("..").map_or_else(|| number(part)..number(part) + 1, |(first, last)| number(first)..number(last));
    seeds.split(',').flat_map(of).collect()
}

/// Runs every seed both ways, and tells the seeds that differ.
pub(super) fn assert_no_seed_differs(tells: bool, names: [&str; 2], runs: impl Fn(u64) -> [Run; 2] + Send) {
    let shown = std::env::var("FERROUI_STYLE_SMALLEST").ok().and_then(|count| count.parse::<usize>().ok());
    // Values that depend on each other are told within each other, which takes more than the stack of a test.
    let all = move || {
        let wrong: Vec<(u64, Difference)> = seeds().into_iter().filter_map(|seed| Some((seed, difference(&History::of(seed), tells, names, runs(seed))?))).collect();
        let Some(shown) = shown else {
            let texts: Vec<String> = wrong.iter().take(8).map(|(seed, wrong)| format!("seed {seed}, {}", wrong.text)).collect();
            return (wrong.len(), texts.join("\n\n"));
        };
        let mut kinds: BTreeMap<String, Vec<u64>> = BTreeMap::new();
        wrong.iter().for_each(|(seed, wrong)| kinds.entry(wrong.kind.clone()).or_default().push(*seed));
        let mut text = String::new();
        for (kind, seeds) in &kinds {
            text.push_str(&format!("\nKIND {} seeds, {kind}: {}\n", seeds.len(), seeds.iter().map(u64::to_string).collect::<Vec<_>>().join(" ")));
        }
        for (kind, seeds) in &kinds {
            for seed in seeds.iter().take(shown) {
                let runs = runs(*seed);
                let Some((small, found)) = smallest(&History::of(*seed), tells, names, runs) else { continue };
                let logs = runs.map(|what| small.run(what, true).0.map_or_else(|panic| vec![panic], by_element));
                text.push_str(&format!("\nSMALLEST of {seed}, {} steps, {kind}\n{}\n{}\nEND\n", small.steps, side_by_side(names, &logs), found.text));
            }
        }
        (wrong.len(), text)
    };
    let (count, text) = std::thread::scope(|scope| {
        let thread = std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(scope, all).expect("a thread");
        thread.join().unwrap_or_else(|error| std::panic::resume_unwind(error))
    });
    assert!(count == 0, "{count} seeds differ:\n{text}");
}

/// The lines of both logs: what is the same once, and what differs under the name of each.
fn side_by_side(names: [&str; 2], logs: &[Vec<String>; 2]) -> String {
    let [old, new] = logs;
    let mut text = Vec::new();
    let mut at = [0, 0];
    while at[0] < old.len() || at[1] < new.len() {
        if old.get(at[0]) == new.get(at[1]) {
            text.push(old[at[0]].clone());
            at = [at[0] + 1, at[1] + 1];
            continue;
        }
        // Up to the next line that is in both.
        let next = (0..40).flat_map(|sum| (0..=sum).map(move |first| (first, sum - first))).find(|(first, second)| {
            let (one, other) = (old.get(at[0] + first), new.get(at[1] + second));
            one.is_some() && one == other
        });
        let (first, second) = next.unwrap_or((old.len() - at[0], new.len() - at[1]));
        text.extend(old[at[0]..at[0] + first].iter().map(|line| format!("{:>12}|{line}", names[0])));
        text.extend(new[at[1]..at[1] + second].iter().map(|line| format!("{:>12}|{line}", names[1])));
        at = [at[0] + first, at[1] + second];
    }
    text.join("\n")
}
