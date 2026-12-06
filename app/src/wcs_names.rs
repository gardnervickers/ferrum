//! Names for the nine work coordinate systems ("Vise left", "Fixture
//! plate"). LinuxCNC's parameter file holds only numbers, so the names are
//! Ferrum's own: `G54 = Vise left` lines in the state folder's `wcs-names`
//! (`wcs-names-sim` for the simulator, so trying names there never touches
//! the machine's). The UI reads them from `Live.wcs-names` (one per code,
//! "" when unnamed), so every screen that shows a code can show its name.

use crate::offsets::CODES;
use crate::settings::Settings;
use crate::{Live, MainWindow};
use slint::{ComponentHandle, Model, SharedString, VecModel};
use std::cell::RefCell;
use std::rc::Rc;

/// Longest name: long enough for "Fixture plate left vise", short enough
/// to fit a picker row and the DRO column without much eliding.
pub const MAX_CHARS: usize = 24;

struct Store {
    state: Settings,
    names: [String; 9],
    ui: Option<slint::Weak<MainWindow>>,
}

thread_local! {
    static STORE: RefCell<Option<Store>> = const { RefCell::new(None) };
}

/// Load the names and publish them to the UI.
pub fn wire(ui: &MainWindow, state: Settings) {
    let names = std::array::from_fn(|i| state.get(CODES[i]).map(clean).unwrap_or_default());
    STORE.with(|s| *s.borrow_mut() = Some(Store { state, names, ui: Some(ui.as_weak()) }));
    publish();
}

fn publish() {
    STORE.with(|s| {
        let s = s.borrow();
        let Some(st) = s.as_ref() else { return };
        let Some(ui) = st.ui.as_ref().and_then(|w| w.upgrade()) else { return };
        let live = ui.global::<Live>();
        let names: Vec<SharedString> = st.names.iter().map(|n| n.as_str().into()).collect();
        let cur = live.get_wcs_names();
        if cur.row_count() == names.len() && cur.iter().zip(&names).all(|(a, b)| a == *b) {
            return;
        }
        live.set_wcs_names(Rc::new(VecModel::from(names)).into());
    });
}

/// One line, no padding, at most MAX_CHARS characters.
fn clean(s: &str) -> String {
    s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The name of system `i` (0 = G54), "" when it has none.
pub fn name(i: usize) -> String {
    STORE.with(|s| s.borrow().as_ref().and_then(|st| st.names.get(i).cloned())).unwrap_or_default()
}

/// "G55 (Vise left)", or just "G55" when it has no name. For messages.
pub fn label(i: usize) -> String {
    let code = CODES.get(i).copied().unwrap_or("G54");
    match name(i) {
        n if n.is_empty() => code.to_string(),
        n => format!("{code} ({n})"),
    }
}

/// A JOB line ("T3  ·  8000 RPM  ·  G55") with each named code followed
/// by its name in the line's capitals ("G55 VISE RIGHT").
pub fn annotate(text: &str) -> String {
    text.split(' ')
        .map(|w| match CODES.iter().position(|c| *c == w).map(name) {
            Some(n) if !n.is_empty() => format!("{w} {}", n.to_uppercase()),
            _ => w.to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Name system `i`; an empty name removes it.
pub fn set(i: usize, name: &str) -> Result<(), String> {
    if i >= 9 {
        return Err("No such work offset".into());
    }
    let n = clean(name);
    if n.chars().count() > MAX_CHARS {
        return Err(format!("At most {MAX_CHARS} characters"));
    }
    STORE.with(|s| {
        let mut s = s.borrow_mut();
        let st = s.as_mut().ok_or("Names are not loaded")?;
        if let Some(j) = st.names.iter().position(|o| !n.is_empty() && o.eq_ignore_ascii_case(&n)) {
            if j != i {
                return Err(format!("{} is already called {}", CODES[j], st.names[j]));
            }
        }
        st.names[i] = n.clone();
        let items: Vec<(String, String)> = (0..9).filter(|k| !st.names[*k].is_empty()).map(|k| (CODES[k].to_string(), st.names[k].clone())).collect();
        // Rewrite the file so a removed name goes too.
        for code in CODES {
            st.state.remove(code);
        }
        for (k, v) in items {
            st.state.set(&k, v);
        }
        Ok::<(), String>(())
    })?;
    publish();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh() {
        STORE.with(|s| *s.borrow_mut() = Some(Store { state: Settings::memory(), names: Default::default(), ui: None }));
    }

    #[test]
    fn names_are_tidied_and_labelled() {
        fresh();
        set(1, "  Vise \t left ").unwrap();
        assert_eq!(name(1), "Vise left");
        assert_eq!(label(1), "G55 (Vise left)");
        assert_eq!(label(0), "G54");
        assert_eq!(annotate("SETS G55  ·  STARTS AT X1 G59.1"), "SETS G55 VISE LEFT  ·  STARTS AT X1 G59.1");
        set(1, "").unwrap();
        assert_eq!(label(1), "G55");
    }

    #[test]
    fn duplicates_and_long_names_are_refused() {
        fresh();
        set(0, "Vise").unwrap();
        assert!(set(2, "vise").unwrap_err().contains("G54"));
        set(0, "VISE").unwrap();
        assert!(set(3, &"x".repeat(MAX_CHARS + 1)).is_err());
        assert!(set(9, "x").is_err());
    }
}
