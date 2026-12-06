//! Virtual work offsets: a stash of named offsets kept by Ferrum, as many
//! as you like ("Vise corner", "4th axis"). Probe a fixture into one of
//! LinuxCNC's nine slots, STASH it here under a name, and LOAD it back into
//! any slot later. A stash is a copy: nothing links it to a slot afterwards.
//!
//! LOAD writes the values with G10 L2 (so it is on the TIMELINE and can be
//! put back) and gives the slot the virtual's name. Kept in the state
//! folder's `virtual-wcs` (`virtual-wcs-sim` for the simulator) as
//! `v000 = name|x|y|z|a|r` lines, values in machine units.

use crate::offsets::{self, Offsets, CODES};
use crate::settings::Settings;
use crate::{Actions, Live, MainWindow, VwcsRow};
use slint::{ComponentHandle, Model};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Debug, PartialEq)]
pub struct Virtual {
    pub name: String,
    /// X Y Z A and the XY rotation, in machine units.
    pub vals: [f64; 5],
}

impl Virtual {
    fn encode(&self) -> String {
        let v: Vec<String> = self.vals.iter().map(|v| format!("{v}")).collect();
        format!("{}|{}", self.name, v.join("|"))
    }

    fn decode(line: &str) -> Option<Self> {
        let p: Vec<&str> = line.split('|').collect();
        if p.len() != 6 || p[0].trim().is_empty() {
            return None;
        }
        let mut vals = [0.0; 5];
        for (i, v) in p[1..].iter().enumerate() {
            vals[i] = v.trim().parse().ok().filter(|v: &f64| v.is_finite())?;
        }
        Some(Self { name: p[0].trim().to_string(), vals })
    }
}

/// What the open picker is for.
#[derive(Clone, Copy)]
enum Pick {
    StashFrom,
    LoadInto,
}

pub struct Store {
    list: Vec<Virtual>,
    selected: usize,
    state: Settings,
    picking: Option<Pick>,
}

const COLS: [&str; 5] = ["X", "Y", "Z", "A", "R"];

/// One line, no `|`.
fn clean(s: &str) -> String {
    s.chars().map(|c| if c.is_control() || c == '|' { ' ' } else { c }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Store {
    fn new(state: Settings) -> Self {
        let list = state.list("v").into_iter().filter_map(Virtual::decode).collect();
        Self { list, selected: 0, state, picking: None }
    }

    fn save(&mut self) {
        let items: Vec<String> = self.list.iter().map(Virtual::encode).collect();
        self.state.set_list("v", items);
    }

    fn check_name(&self, name: &str, except: Option<usize>) -> Result<String, String> {
        let n = clean(name);
        if n.is_empty() {
            return Err("Give it a name".into());
        }
        if n.chars().count() > crate::wcs_names::MAX_CHARS {
            return Err(format!("At most {} characters", crate::wcs_names::MAX_CHARS));
        }
        if self.list.iter().enumerate().any(|(i, v)| Some(i) != except && v.name.eq_ignore_ascii_case(&n)) {
            return Err(format!("There is already a virtual WCS called {n}"));
        }
        Ok(n)
    }

    /// A name for a new stash: the slot's own name when free, else "From G55".
    fn fresh_name(&self, slot: usize) -> String {
        let taken = |n: &str| self.list.iter().any(|v| v.name.eq_ignore_ascii_case(n));
        let own = crate::wcs_names::name(slot);
        if !own.is_empty() && !taken(&own) {
            return own;
        }
        let base = format!("From {}", CODES[slot]);
        std::iter::once(base.clone()).chain((2..).map(|i| format!("{base} ({i})"))).find(|n| !taken(n)).unwrap_or(base)
    }
}

thread_local! {
    static STORE: RefCell<Option<Rc<RefCell<Store>>>> = const { RefCell::new(None) };
}

fn store() -> Option<Rc<RefCell<Store>>> {
    STORE.with(|s| s.borrow().clone())
}

fn show(ui: &MainWindow, st: &Store) {
    let live = ui.global::<Live>();
    let u = crate::machine_info::get().units;
    let rows: Vec<VwcsRow> = st
        .list
        .iter()
        .map(|v| VwcsRow {
            name: v.name.clone().into(),
            x: u.fmt(v.vals[0]).into(),
            y: u.fmt(v.vals[1]).into(),
            z: u.fmt(v.vals[2]).into(),
            a: u.fmt(v.vals[3]).into(),
            rot: u.fmt(v.vals[4]).into(),
        })
        .collect();
    crate::models::sync(live.get_vwcs(), rows, |m| live.set_vwcs(m));
    live.set_vwcs_selected(if st.list.is_empty() { -1 } else { st.selected as i32 });
}

fn refresh(ui: &slint::Weak<MainWindow>) {
    if let (Some(ui), Some(st)) = (ui.upgrade(), store()) {
        show(&ui, &st.borrow());
    }
}

fn say(ui: &slint::Weak<MainWindow>, text: String, error: bool) {
    if let Some(ui) = ui.upgrade() {
        let live = ui.global::<Live>();
        live.set_message(text.into());
        live.set_message_error(error);
    }
}

/// Slot labels for the pickers: "G55 · Vise right".
fn slot_items() -> Vec<String> {
    (0..9)
        .map(|i| {
            let n = crate::wcs_names::name(i);
            if n.is_empty() { CODES[i].to_string() } else { format!("{} · {n}", CODES[i]) }
        })
        .collect()
}

/// Keypad "vw-x" .. "vw-r" and text "vwcs-name" for the selected virtual.
struct Keys(slint::Weak<MainWindow>);

fn col(what: &str) -> Option<usize> {
    let c = what.strip_prefix("vw-")?;
    COLS.iter().position(|x| x.eq_ignore_ascii_case(c))
}

impl crate::manual::KeypadTarget for Keys {
    fn label(&self, what: &str) -> Option<String> {
        let c = col(what)?;
        let st = store()?;
        let st = st.borrow();
        let v = st.list.get(st.selected)?;
        Some(format!("{} {}", v.name.to_uppercase(), if c == 4 { "ROTATION" } else { COLS[c] }))
    }
    fn current(&self, what: &str) -> Option<f64> {
        let c = col(what)?;
        let st = store()?;
        let st = st.borrow();
        st.list.get(st.selected).map(|v| v.vals[c])
    }
    fn apply(&self, what: &str, val: f64) -> Option<Result<(), String>> {
        let c = col(what)?;
        let st = store()?;
        {
            let mut s = st.borrow_mut();
            let sel = s.selected;
            s.list.get_mut(sel)?.vals[c] = val;
            s.save();
        }
        refresh(&self.0);
        Some(Ok(()))
    }
}

impl crate::textentry::TextTarget for Keys {
    fn label(&self, what: &str) -> Option<String> {
        (what == "vwcs-name").then(|| "VIRTUAL WCS NAME".to_string())
    }
    fn current(&self, what: &str) -> Option<String> {
        if what != "vwcs-name" {
            return None;
        }
        let st = store()?;
        let st = st.borrow();
        Some(st.list.get(st.selected).map(|v| v.name.clone()).unwrap_or_default())
    }
    fn apply(&self, what: &str, v: &str) -> Option<Result<(), String>> {
        if what != "vwcs-name" {
            return None;
        }
        let st = store()?;
        let r = (|| {
            let mut s = st.borrow_mut();
            let sel = s.selected;
            if sel >= s.list.len() {
                return Err("Nothing selected".to_string());
            }
            let n = s.check_name(v, Some(sel))?;
            s.list[sel].name = n;
            s.save();
            Ok(())
        })();
        refresh(&self.0);
        Some(r)
    }
}

pub fn wire(ui: &MainWindow, o: &Rc<RefCell<Offsets>>, state: Settings) {
    let st = Rc::new(RefCell::new(Store::new(state)));
    STORE.with(|s| *s.borrow_mut() = Some(st.clone()));
    let keys = Rc::new(Keys(ui.as_weak()));
    crate::manual::add_keypad_target(keys.clone());
    crate::textentry::add_target(keys);
    let actions = ui.global::<Actions>();

    let weak = ui.as_weak();
    actions.on_vwcs_select(move |i| {
        if let Some(st) = store() {
            let mut s = st.borrow_mut();
            s.selected = (i.max(0) as usize).min(s.list.len().saturating_sub(1));
        }
        refresh(&weak);
    });

    let (weak, offs) = (ui.as_weak(), o.clone());
    actions.on_vwcs_stash(move || {
        let Some(ui) = weak.upgrade() else { return };
        if let Some(st) = store() {
            st.borrow_mut().picking = Some(Pick::StashFrom);
        }
        crate::picker::open(&ui, "vwcs", "STASH WHICH OFFSET", slot_items(), Some(offsets::selected(&offs)));
    });

    let weak = ui.as_weak();
    actions.on_vwcs_load(move || {
        let Some(ui) = weak.upgrade() else { return };
        let Some(st) = store() else { return };
        let name = {
            let mut s = st.borrow_mut();
            let Some(v) = s.list.get(s.selected) else { return };
            let n = v.name.to_uppercase();
            s.picking = Some(Pick::LoadInto);
            n
        };
        let cur = ui.global::<Live>().get_offsets().iter().position(|r| r.active);
        crate::picker::open(&ui, "vwcs", &format!("LOAD {name} INTO"), slot_items(), cur);
    });

    let weak = ui.as_weak();
    actions.on_vwcs_delete(move || {
        let Some(st) = store() else { return };
        {
            let mut s = st.borrow_mut();
            let sel = s.selected;
            if sel >= s.list.len() {
                return;
            }
            let v = s.list.remove(sel);
            s.selected = sel.min(s.list.len().saturating_sub(1));
            s.save();
            say(&weak, format!("Deleted virtual WCS {}", v.name), false);
        }
        refresh(&weak);
    });

    let (weak, offs) = (ui.as_weak(), o.clone());
    crate::picker::on_pick("vwcs", move |i| {
        let Some(st) = store() else { return };
        let pick = st.borrow_mut().picking.take();
        if i >= 9 {
            return;
        }
        match pick {
            Some(Pick::StashFrom) => {
                {
                    let mut s = st.borrow_mut();
                    let vals = offsets::row(&offs, i);
                    let name = s.fresh_name(i);
                    s.list.push(Virtual { name, vals });
                    s.selected = s.list.len() - 1;
                    s.save();
                }
                refresh(&weak);
                say(&weak, format!("Copied {} into the virtual WCS list ({} itself is unchanged)", CODES[i], CODES[i]), false);
                // Straight on to its name.
                if let Some(ui) = weak.upgrade() {
                    ui.global::<Actions>().invoke_text_edit("vwcs-name".into());
                }
            }
            Some(Pick::LoadInto) => {
                let Some(v) = st.borrow().list.get(st.borrow().selected).cloned() else { return };
                let vals: Vec<(usize, f64)> = v.vals.iter().copied().enumerate().collect();
                match offsets::restore(&offs, i, &vals, &format!("Loaded virtual WCS {}", v.name)) {
                    Ok(()) => {
                        let _ = crate::wcs_names::set(i, &v.name);
                        say(&weak, format!("{} loaded into {} · undo on OFFSETS › TIMELINE", v.name, CODES[i]), false);
                    }
                    Err(e) => say(&weak, e, true),
                }
            }
            None => {}
        }
    });
    show(ui, &st.borrow());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_round_trip() {
        let v = Virtual { name: "Vise corner".into(), vals: [120.5, -95.0, -212.4, 0.0, 1.25] };
        assert_eq!(Virtual::decode(&v.encode()), Some(v));
        assert_eq!(Virtual::decode("bad|line"), None);
        assert_eq!(Virtual::decode("x|1|2|3|4|nan"), None);
        assert_eq!(clean(" a|b\tc "), "a b c");
    }

    #[test]
    fn names_must_be_unique() {
        let mut s = Store::new(Settings::memory());
        s.list.push(Virtual { name: "Vise".into(), vals: [0.0; 5] });
        assert!(s.check_name("vise", None).is_err());
        assert_eq!(s.check_name("vise", Some(0)).unwrap(), "vise");
        assert!(s.check_name("  ", None).is_err());
        assert_eq!(s.fresh_name(1), "From G55");
        s.list.push(Virtual { name: "From G55".into(), vals: [0.0; 5] });
        assert_eq!(s.fresh_name(1), "From G55 (2)");
    }
}
