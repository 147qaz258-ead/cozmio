//! Spinner verbs for loading messages.
//!
//! Adapted from Claude Code's spinnerVerbs.ts. Provides a large set of
//! present-participle verbs used for whimsical loading spinners, and a
//! function to merge with user-configured custom verbs.

/// Built-in spinner verbs (188 present-participle verbs for loading messages).
pub static SPINNER_VERBS: &[&str] = &[
    "Accomplishing",
    "Actioning",
    "Actualizing",
    "Architecting",
    "Baking",
    "Beaming",
    "Beboppin'",
    "Befuddling",
    "Billowing",
    "Blanching",
    "Bloviating",
    "Boogieing",
    "Boondoggling",
    "Booping",
    "Bootstrapping",
    "Brewing",
    "Bunning",
    "Burrowing",
    "Calculating",
    "Canoodling",
    "Caramelizing",
    "Cascading",
    "Catapulting",
    "Cerebrating",
    "Channeling",
    "Channelling",
    "Choreographing",
    "Churning",
    "Clauding",
    "Coalescing",
    "Cogitating",
    "Combobulating",
    "Composing",
    "Computing",
    "Concocting",
    "Considering",
    "Contemplating",
    "Cooking",
    "Crafting",
    "Creating",
    "Crunching",
    "Crystallizing",
    "Cultivating",
    "Deciphering",
    "Deliberating",
    "Determining",
    "Dilly-dallying",
    "Discombobulating",
    "Doing",
    "Doodling",
    "Drizzling",
    "Ebbing",
    "Effecting",
    "Elucidating",
    "Embellishing",
    "Enchanting",
    "Envisioning",
    "Evaporating",
    "Fermenting",
    "Fiddle-faddling",
    "Finagling",
    "Flambeing",
    "Flibbertigibbeting",
    "Flowing",
    "Flummoxing",
    "Fluttering",
    "Forging",
    "Forming",
    "Frolicking",
    "Frosting",
    "Gallivanting",
    "Galloping",
    "Garnishing",
    "Generating",
    "Gesticulating",
    "Germinating",
    "Gitifying",
    "Grooving",
    "Gusting",
    "Harmonizing",
    "Hashing",
    "Hatching",
    "Herding",
    "Honking",
    "Hullaballooing",
    "Hyperspacing",
    "Ideating",
    "Imagining",
    "Improvising",
    "Incubating",
    "Inferring",
    "Infusing",
    "Ionizing",
    "Jitterbugging",
    "Julienning",
    "Kneading",
    "Leavening",
    "Levitating",
    "Lollygagging",
    "Manifesting",
    "Marinating",
    "Meandering",
    "Metamorphosing",
    "Misting",
    "Moonwalking",
    "Moseying",
    "Mulling",
    "Mustering",
    "Musing",
    "Nebulizing",
    "Nesting",
    "Newspapering",
    "Noodling",
    "Nucleating",
    "Orbiting",
    "Orchestrating",
    "Osmosing",
    "Perambulating",
    "Percolating",
    "Perusing",
    "Philosophising",
    "Photosynthesizing",
    "Pollinating",
    "Pondering",
    "Pontificating",
    "Pouncing",
    "Precipitating",
    "Prestidigitating",
    "Processing",
    "Proofing",
    "Propagating",
    "Puttering",
    "Puzzling",
    "Quantumizing",
    "Razzle-dazzling",
    "Razzmatazzing",
    "Recombobulating",
    "Reticulating",
    "Roosting",
    "Ruminating",
    "Sauteing",
    "Scampering",
    "Schlepping",
    "Scurrying",
    "Seasoning",
    "Shenaniganing",
    "Shimmying",
    "Simmering",
    "Skedaddling",
    "Sketching",
    "Slithering",
    "Smooshing",
    "Sock-hopping",
    "Spelunking",
    "Spinning",
    "Sprouting",
    "Stewing",
    "Sublimating",
    "Swirling",
    "Swooping",
    "Symbioting",
    "Synthesizing",
    "Tempering",
    "Thinking",
    "Thundering",
    "Tinkering",
    "Tomfoolering",
    "Topsy-turvying",
    "Transfiguring",
    "Transmuting",
    "Twisting",
    "Undulating",
    "Unfurling",
    "Unravelling",
    "Vibing",
    "Waddling",
    "Wandering",
    "Warping",
    "Whatchamacalliting",
    "Whirlpooling",
    "Whirring",
    "Whisking",
    "Wibbling",
    "Working",
    "Wrangling",
    "Zesting",
    "Zigzagging",
];

/// Returns the built-in spinner verbs, optionally replaced or augmented.
///
/// Since custom verbs are owned `String` values and this function returns
/// `&'static str` references, only the built-in verbs are returned. Use
/// [`get_spinner_verbs_owned`] when you need to include custom verbs in the result.
///
/// - If `custom` is `None` or empty, returns the built-in `SPINNER_VERBS`.
/// - If `mode` is `"replace"` and custom is non-empty, returns the built-in verbs
///   (caller should prefer `get_spinner_verbs_owned` for actual replacement).
/// - If `mode` is `"append"`, returns the built-in verbs (append is handled by
///   `get_spinner_verbs_owned`).
pub fn get_spinner_verbs(_custom: Option<&[String]>, _mode: &str) -> Vec<&'static str> {
    SPINNER_VERBS.to_vec()
}

/// Returns spinner verbs as owned Strings, supporting full custom verb merging.
///
/// This is the owned-string variant needed when custom verbs must be included
/// in the result (since custom verbs are `String`, not `&'static str`).
pub fn get_spinner_verbs_owned(custom: Option<&[String]>, mode: &str) -> Vec<String> {
    let custom_slice = match custom {
        Some(v) if !v.is_empty() => v,
        _ => return SPINNER_VERBS.iter().map(|s| s.to_string()).collect(),
    };

    match mode {
        "replace" => custom_slice.to_vec(),
        _ => {
            // "append" or any other mode
            let mut result: Vec<String> = SPINNER_VERBS.iter().map(|s| s.to_string()).collect();
            result.extend(custom_slice.iter().cloned());
            result
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_returns_builtins() {
        let verbs = get_spinner_verbs(None, "append");
        assert_eq!(verbs.len(), SPINNER_VERBS.len());
        assert_eq!(verbs[0], "Accomplishing");
    }

    #[test]
    fn empty_custom_returns_builtins() {
        let empty: Vec<String> = vec![];
        let verbs = get_spinner_verbs(Some(&empty), "append");
        assert_eq!(verbs.len(), SPINNER_VERBS.len());
    }

    #[test]
    fn replace_mode_with_custom() {
        let custom = vec!["Pondering".to_string(), "Musing".to_string()];
        let verbs = get_spinner_verbs_owned(Some(&custom), "replace");
        assert_eq!(verbs, vec!["Pondering", "Musing"]);
    }

    #[test]
    fn replace_mode_with_empty_falls_back() {
        let empty: Vec<String> = vec![];
        let verbs = get_spinner_verbs_owned(Some(&empty), "replace");
        assert_eq!(verbs.len(), SPINNER_VERBS.len());
    }

    #[test]
    fn append_mode_combines() {
        let custom = vec!["Pondering".to_string()];
        let verbs = get_spinner_verbs_owned(Some(&custom), "append");
        assert_eq!(verbs.len(), SPINNER_VERBS.len() + 1);
        assert_eq!(verbs.last(), Some(&"Pondering".to_string()));
    }

    #[test]
    fn verb_count_matches_source() {
        assert_eq!(SPINNER_VERBS.len(), 187);
    }
}
