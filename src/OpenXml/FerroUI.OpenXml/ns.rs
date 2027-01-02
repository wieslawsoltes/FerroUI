use crate::SmallStr;
use std::fmt;
use std::sync::{OnceLock, RwLock};

#[path = "namespaces.rs"]
mod table;

/// An XML namespace as a small number: comparing two is comparing integers. The namespaces of
/// Office have constants (`Ns::W`, `Ns::A`); any other one gets a number when it is first read.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Ns(u16);

/// The prefix and the URI of the namespaces that have no constant, in the order they were met.
static OTHERS: RwLock<Vec<(SmallStr, SmallStr)>> = RwLock::new(Vec::new());

/// A document that declares more namespaces than this gets [`Ns::NONE`] for the rest: the table
/// is never emptied.
const MAX_OTHERS: usize = 16 * 1024;

const STRICT_PREFIX: &str = "http://purl.oclc.org/ooxml/";

fn known() -> &'static rustc_hash::FxHashMap<&'static str, Ns> {
    static KNOWN: OnceLock<rustc_hash::FxHashMap<&'static str, Ns>> = OnceLock::new();
    KNOWN.get_or_init(|| {
        table::KNOWN
            .iter()
            .enumerate()
            .map(|(index, (_, uri))| (*uri, Ns(index as u16)))
            .collect()
    })
}

impl Ns {
    /// The namespace of `uri`. `prefix` is the one it is written with when it has no usual one.
    pub fn intern(uri: &str, prefix: &str) -> Self {
        if let Some(ns) = Self::known(uri) {
            return ns;
        }
        let first = table::KNOWN.len();
        let find = |others: &[(SmallStr, SmallStr)]| {
            others
                .iter()
                .position(|(_, other)| other == uri)
                .map(|index| Self((first + index) as u16))
        };
        if let Some(ns) = find(
            &OTHERS
                .read()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        ) {
            return ns;
        }
        let mut others = OTHERS
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        find(&others).unwrap_or_else(|| {
            if others.len() == MAX_OTHERS {
                return Self::NONE;
            }
            others.push((prefix.into(), uri.into()));
            Self((first + others.len() - 1) as u16)
        })
    }

    /// The namespace of `uri` when it has a constant. A namespace of ISO/IEC 29500 Strict is the
    /// Transitional one it stands for.
    pub fn known(uri: &str) -> Option<Self> {
        if let Some(rest) = uri.strip_prefix(STRICT_PREFIX) {
            return table::STRICT
                .iter()
                .find(|(strict, _)| *strict == rest)
                .map(|(_, ns)| *ns);
        }
        known().get(uri).copied()
    }

    /// The namespace with a constant that is usually written with `prefix`.
    pub fn of_prefix(prefix: &str) -> Option<Self> {
        table::KNOWN
            .iter()
            .position(|(known, _)| *known == prefix)
            .map(|index| Self(index as u16))
    }

    pub fn uri(self) -> SmallStr {
        self.entry(|(_, uri)| SmallStr::new(uri), |(_, uri)| uri.clone())
    }

    /// The name of the namespace in files of the Strict form, when it has another one there.
    pub fn strict_uri(self) -> Option<String> {
        let mut names = table::STRICT.iter();
        let (name, _) = names.find(|(_, ns)| *ns == self)?;
        Some(format!("{STRICT_PREFIX}{name}"))
    }

    /// The prefix the namespace is usually written with.
    pub fn prefix(self) -> SmallStr {
        self.entry(
            |(prefix, _)| SmallStr::new(prefix),
            |(prefix, _)| prefix.clone(),
        )
    }

    fn entry(
        self,
        known: impl FnOnce(&(&'static str, &'static str)) -> SmallStr,
        other: impl FnOnce(&(SmallStr, SmallStr)) -> SmallStr,
    ) -> SmallStr {
        let index = usize::from(self.0);
        match table::KNOWN.get(index) {
            Some(entry) => known(entry),
            None => {
                let others = OTHERS
                    .read()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                others
                    .get(index - table::KNOWN.len())
                    .map(other)
                    .unwrap_or_default()
            }
        }
    }
}

impl Default for Ns {
    fn default() -> Self {
        Self::NONE
    }
}

impl fmt::Debug for Ns {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Ns({})", self.prefix())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_and_other_namespaces_keep_their_identity() {
        assert_eq!(Ns::intern(&Ns::W14.uri(), "other"), Ns::W14);
        assert_eq!(Ns::W14.prefix(), *"w14");
        let other = Ns::intern("urn:ns-test", "nt");
        assert_eq!(other, Ns::intern("urn:ns-test", "ignored"));
        assert_eq!(
            (other.uri(), other.prefix()),
            ("urn:ns-test".into(), "nt".into())
        );
        assert_eq!(
            Ns::known("http://purl.oclc.org/ooxml/drawingml/main"),
            Some(Ns::A)
        );
        assert_eq!(Ns::known("urn:nobody"), None);
    }
}
