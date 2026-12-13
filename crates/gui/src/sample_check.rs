//! Startup's check of everything saved for built-in instruments without their
//! samples: the last session, every scene and every scene's draft (an update
//! can add samples to an instrument, and samples can be deleted by hand). Each
//! missing sample set comes once, with what uses it.

use live_keys_builtin::MissingSamples;

use crate::scenes;
use crate::session;

/// A sample set something saved needs, and what does.
pub struct Needed<T> {
    pub samples: T,
    /// Whether the last session uses it.
    pub session: bool,
    /// The names of the scenes that do (their saved version or their draft).
    pub scenes: Vec<String>,
}

impl<T> Needed<T> {
    /// Needed by no saved setup: a picked instrument.
    pub fn alone(samples: T) -> Self {
        Self { samples, session: false, scenes: Vec::new() }
    }

    /// "Used by the last session and the scenes Piano, Ballad"; "" if nothing
    /// saved uses it.
    pub fn used_by(&self) -> String {
        const SHOWN: usize = 3;
        let scenes = match self.scenes.len() {
            0 => String::new(),
            1 => format!("the scene {}", self.scenes[0]),
            n if n <= SHOWN => format!("the scenes {}", self.scenes.join(", ")),
            n => format!("the scenes {} and {} more", self.scenes[..SHOWN].join(", "), n - SHOWN),
        };
        match (self.session, scenes.is_empty()) {
            (false, true) => String::new(),
            (true, true) => "Used by the last session".to_string(),
            (false, false) => format!("Used by {scenes}"),
            (true, false) => format!("Used by the last session and {scenes}"),
        }
    }
}

/// The sets everything saved needs and doesn't have, in the order first used
/// (the session first).
pub fn missing() -> Vec<Needed<MissingSamples>> {
    let session: Vec<String> = session::load()
        .map(|(_, chains)| {
            chains
                .into_iter()
                .filter_map(|(_, chain)| Some(chain.ok()?.preset.instrument?.id))
                .collect()
        })
        .unwrap_or_default();
    let scenes: Vec<(String, Vec<String>)> = scenes::list()
        .into_iter()
        .map(|stored| {
            let mut ids = restored_instruments(&stored);
            if let Some(Ok(draft)) = scenes::draft(&stored) {
                ids.extend(restored_instruments(&draft));
            }
            (stored.scene.name, ids)
        })
        .collect();
    collect(&session, &scenes, live_keys_builtin::missing_samples)
}

/// The sets loading `stored` (a scene or its draft) needs and doesn't have,
/// each used by the scene `name`.
pub fn scene_missing(stored: &scenes::Stored, name: &str) -> Vec<Needed<MissingSamples>> {
    collect(&[], &[(name.to_string(), restored_instruments(stored))], live_keys_builtin::missing_samples)
}

/// The instruments loading `stored` loads: those of its slots in Restore mode.
fn restored_instruments(stored: &scenes::Stored) -> Vec<String> {
    (0..live_keys_engine::SLOT_COUNT)
        .filter(|&slot| stored.scene.mode(slot) == scenes::SlotMode::Restore)
        .filter_map(|slot| Some(stored.saved(slot)?.1.ok()?.preset.instrument?.id))
        .collect()
}

/// Every instrument id of `session` and `scenes` (a scene's name, its ids)
/// that `missing` finds samples missing for, once each, with what uses it.
fn collect<T>(session: &[String], scenes: &[(String, Vec<String>)], missing: impl Fn(&str) -> Option<T>) -> Vec<Needed<T>> {
    // Every id once, with its set if it has one missing.
    let mut checked: Vec<(String, Option<Needed<T>>)> = Vec::new();
    fn entry<'a, T>(
        checked: &'a mut Vec<(String, Option<Needed<T>>)>,
        id: &str,
        missing: &impl Fn(&str) -> Option<T>,
    ) -> Option<&'a mut Needed<T>> {
        let index = checked.iter().position(|(checked_id, _)| checked_id == id).unwrap_or_else(|| {
            checked.push((id.to_string(), missing(id).map(Needed::alone)));
            checked.len() - 1
        });
        checked[index].1.as_mut()
    }
    for id in session {
        if let Some(needed) = entry(&mut checked, id, &missing) {
            needed.session = true;
        }
    }
    for (name, ids) in scenes {
        for id in ids {
            if let Some(needed) = entry(&mut checked, id, &missing)
                && needed.scenes.last() != Some(name)
            {
                needed.scenes.push(name.clone());
            }
        }
    }
    checked.into_iter().filter_map(|(_, needed)| needed).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|id| id.to_string()).collect()
    }

    #[test]
    fn each_set_comes_once_with_what_uses_it() {
        let session = ids(&["piano", "epiano", "piano"]);
        let scenes = vec![
            // Its saved version and its draft both use the bass.
            ("Groove".to_string(), ids(&["bass", "epiano", "bass"])),
            ("Ballad".to_string(), ids(&["piano"])),
            ("Empty".to_string(), ids(&[])),
        ];
        let asked = std::cell::RefCell::new(Vec::new());
        let needed = collect(&session, &scenes, |id| {
            asked.borrow_mut().push(id.to_string());
            (id != "epiano").then(|| id.to_string())
        });
        assert_eq!(*asked.borrow(), ids(&["piano", "epiano", "bass"]));
        let summary: Vec<_> = needed.iter().map(|n| (n.samples.as_str(), n.session, n.scenes.clone())).collect();
        assert_eq!(summary, [("piano", true, ids(&["Ballad"])), ("bass", false, ids(&["Groove"]))]);
    }

    #[test]
    fn used_by_names_three_scenes_at_most() {
        let mut needed = Needed::alone(());
        assert_eq!(needed.used_by(), "");
        needed.session = true;
        assert_eq!(needed.used_by(), "Used by the last session");
        needed.scenes = ids(&["A", "B", "C"]);
        assert_eq!(needed.used_by(), "Used by the last session and the scenes A, B, C");
        needed.session = false;
        needed.scenes.push("D".into());
        needed.scenes.push("E".into());
        assert_eq!(needed.used_by(), "Used by the scenes A, B, C and 2 more");
    }
}
