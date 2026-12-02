use std::{collections::BTreeSet, env, fs, path::PathBuf, process::Command};

// Cargo content stamp for audited native packages; no runtime compatibility layer.
fn main() {
    println!("cargo::rerun-if-env-changed=FERRORIBBON_BUILD_FINGERPRINT");
    if let Ok(value) = std::env::var("FERRORIBBON_BUILD_FINGERPRINT") {
        assert!(
            value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit()),
            "invalid package source fingerprint"
        );
        println!("cargo::rustc-env=FERRORIBBON_BUILD_FINGERPRINT={value}");
    }
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rustc-check-cfg=cfg(ferroribbon_intl)");
    match env::var("CARGO_CFG_TARGET_OS").as_deref() {
        // The browser uses its own Intl (browser_text.js), or with the `browser-icu` feature
        // the Emscripten ICU port with a subset of its data.
        Ok("emscripten") if env::var_os("CARGO_FEATURE_BROWSER_ICU").is_some() => {
            configure_browser_icu()
        }
        Ok("emscripten") => println!("cargo::rustc-cfg=ferroribbon_intl"),
        Ok("linux") => configure_linux_icu(),
        // macOS and Windows link the system ICU.
        _ => {}
    }
}

fn configure_linux_icu() {
    println!("cargo::rerun-if-changed=linux_icu.c");
    let icu = pkg_config::Config::new()
        .probe("icu-i18n")
        .expect("install the target's ICU development package and pkg-config");
    let mut shim = cc::Build::new();
    shim.includes(icu.include_paths).file("linux_icu.c");
    for (name, value) in &icu.defines {
        shim.define(name, value.as_deref());
    }
    shim.compile("ferroribbon_linux_icu");
}

/// The languages whose data the browser ICU keeps (`FERRORIBBON_BROWSER_ICU_LOCALES`, a comma
/// list of locales; `*` keeps the whole package), by default those the ribbon is translated
/// into. Other locales fall back to the root collation and to the number conventions of the
/// default locale.
const DEFAULT_LOCALES: &str = "en,de,fr,es,pl";

fn configure_browser_icu() {
    println!("cargo::rerun-if-env-changed=EM_CACHE");
    println!("cargo::rerun-if-env-changed=EM_CONFIG");
    println!("cargo::rerun-if-env-changed=EM_PORTS");
    println!("cargo::rerun-if-env-changed=FERRORIBBON_BROWSER_ICU_LOCALES");
    let threads = env::var("CARGO_CFG_TARGET_FEATURE")
        .unwrap_or_default()
        .split(',')
        .any(|feature| feature == "atomics");
    let port = if threads { "icu-mt" } else { "icu" };
    let status = Command::new("embuilder")
        .args(["build", port])
        .status()
        .expect("run embuilder from the pinned Emscripten SDK");
    assert!(status.success(), "build the Emscripten ICU port");

    let cache = Command::new("em-config")
        .arg("CACHE")
        .output()
        .expect("locate the Emscripten cache");
    assert!(cache.status.success(), "read the Emscripten cache location");
    let cache = PathBuf::from(
        String::from_utf8(cache.stdout)
            .expect("Emscripten cache path")
            .trim(),
    );
    let ports = env::var_os("EM_PORTS")
        .map(PathBuf::from)
        .unwrap_or_else(|| cache.join("ports"));
    let source = ports.join("icu/icu");
    let data = source.join("source/data/in/icudt68l.dat");
    let license = source.join("LICENSE");
    assert!(
        data.is_file(),
        "missing ICU 68 common data at {}",
        data.display()
    );
    println!("cargo::rerun-if-changed={}", data.display());
    println!("cargo::rerun-if-changed={}", license.display());

    let locales =
        env::var("FERRORIBBON_BROWSER_ICU_LOCALES").unwrap_or_else(|_| DEFAULT_LOCALES.to_owned());
    let languages = locales
        .split(',')
        .map(|locale| {
            locale
                .trim()
                .split(['-', '_'])
                .next()
                .unwrap()
                .to_ascii_lowercase()
        })
        .filter(|language| !language.is_empty())
        .chain(["en".to_owned()])
        .collect::<BTreeSet<_>>();
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo output"));
    let subset = out.join("icudt68l.dat");
    let image = fs::read(&data).expect("read the ICU common data");
    fs::write(&subset, icu_data::subset(&image, &languages)).expect("write the ICU data subset");
    println!(
        "cargo::rustc-env=FERRORIBBON_BROWSER_ICU_DATA={}",
        subset.display()
    );

    let libs = cache.join("sysroot/lib/wasm32-emscripten");
    let suffix = if threads { "-mt" } else { "" };
    println!("cargo::rustc-link-search=native={}", libs.display());
    for library in ["icu_i18n", "icu_common", "icu_stubdata"] {
        println!("cargo::rustc-link-lib=static:-bundle={library}{suffix}");
    }

    let site = out.join("browser-site");
    fs::create_dir_all(&site).expect("create browser site assets directory");
    fs::copy(license, site.join("ICU-LICENSE.txt")).expect("package the ICU license");
}

/// A subset of an ICU common data package (`.dat`, little-endian): the items the ribbon's
/// collation, string search and number formats read, for some languages.
mod icu_data {
    use super::*;

    /// Items at the root of the package that every locale needs: the resource pool and index,
    /// locale aliases and likely subtags, supplemental data (parent locales, currencies of
    /// regions and their digits), numbering systems, and the Unicode locale keywords with the
    /// time zone types they refer to (an `[import ja-u-co-private-kana]` of a collation reads
    /// them; without them ICU aborts).
    const ROOT: &[&str] = &[
        "pool.res",
        "res_index.res",
        "root.res",
        "likelySubtags.res",
        "metadata.res",
        "supplementalData.res",
        "numberingSystems.res",
        "keyTypeData.res",
        "timezoneTypes.res",
    ];
    /// Per tree: the items kept besides the bundles of the languages. Collation reads the root
    /// collation elements; string search opens a character break iterator; the currency
    /// format reads the currency names.
    const TREES: &[(&str, &[&str])] = &[
        (
            "coll",
            &[
                "ucadata.icu",
                "invuca.icu",
                "res_index.res",
                "root.res",
                "pool.res",
            ],
        ),
        (
            "brkitr",
            &["char.brk", "res_index.res", "root.res", "pool.res"],
        ),
        (
            "curr",
            &[
                "res_index.res",
                "root.res",
                "pool.res",
                "supplementalData.res",
            ],
        ),
    ];

    fn keep(name: &str, languages: &BTreeSet<String>) -> bool {
        if languages.contains("*") {
            return true;
        }
        let language_bundle = |item: &str| {
            item.strip_suffix(".res").is_some_and(|stem| {
                languages
                    .iter()
                    .any(|language| stem == language || stem.starts_with(&format!("{language}_")))
            })
        };
        let Some((_, item)) = name.split_once('/') else {
            return false;
        };
        match item.split_once('/') {
            None => ROOT.contains(&item) || language_bundle(item),
            Some((tree, item)) => TREES.iter().any(|(kept, items)| {
                *kept == tree
                    && (items.contains(&item) || (tree != "brkitr" && language_bundle(item)))
            }),
        }
    }

    fn u16_at(data: &[u8], at: usize) -> usize {
        u16::from_le_bytes([data[at], data[at + 1]]) as usize
    }

    fn u32_at(data: &[u8], at: usize) -> usize {
        u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize
    }

    fn align(value: usize) -> usize {
        (value + 15) & !15
    }

    /// The package with the kept items, in its format: the data header, the table of contents
    /// (count, then name and data offsets from its start, names sorted), the names, then each
    /// item aligned to 16 bytes.
    pub(super) fn subset(image: &[u8], languages: &BTreeSet<String>) -> Vec<u8> {
        let header = u16_at(image, 0);
        assert_eq!((image[2], image[3]), (0xda, 0x27), "ICU data header");
        assert_eq!(image[8], 0, "little-endian ICU data");
        assert_eq!(&image[12..16], b"CmnD", "ICU common data");
        let count = u32_at(image, header);
        let mut items = (0..count)
            .map(|index| {
                let entry = header + 4 + index * 8;
                let name = header + u32_at(image, entry);
                let end = name + image[name..].iter().position(|&b| b == 0).unwrap();
                (
                    std::str::from_utf8(&image[name..end]).unwrap(),
                    header + u32_at(image, entry + 4),
                )
            })
            .collect::<Vec<_>>();
        let mut starts = items.iter().map(|(_, start)| *start).collect::<Vec<_>>();
        starts.sort_unstable();
        let end_of = |start: usize| {
            starts
                .iter()
                .copied()
                .find(|&next| next > start)
                .unwrap_or(image.len())
        };
        items.retain(|(name, _)| keep(name, languages));
        items.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));

        let table = 4 + items.len() * 8;
        let names = items.iter().map(|(name, _)| name.len() + 1).sum::<usize>();
        let mut name_at = table;
        let mut data_at = align(header + table + names) - header;
        let mut out = image[..header].to_vec();
        out.extend((items.len() as u32).to_le_bytes());
        let mut blob = Vec::new();
        for (name, start) in &items {
            out.extend((name_at as u32).to_le_bytes());
            out.extend((data_at as u32).to_le_bytes());
            name_at += name.len() + 1;
            let payload = &image[*start..end_of(*start)];
            blob.extend_from_slice(payload);
            blob.resize(align(blob.len()), 0);
            data_at += align(payload.len());
        }
        for (name, _) in &items {
            out.extend(name.as_bytes());
            out.push(0);
        }
        out.resize(align(out.len()), 0);
        out.extend(blob);
        out
    }
}
