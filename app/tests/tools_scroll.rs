//! Letting go of the TOOLS table while it is still moving leaves it where
//! the finger was, as letting go after a pause does. Slint's fling read the
//! finger speed from when the touch events were handled, and a busy screen
//! handles them in bursts: the table used to fly to the end (scroll.rs).

use std::path::PathBuf;
use std::process::Command;

/// A HOME whose simulator tool table has 30 tools, so the table scrolls.
fn home() -> PathBuf {
    let home = std::env::temp_dir().join(format!("ferrum-tools-scroll-{}", std::process::id()));
    let dir = home.join(".cache/ferrum");
    std::fs::create_dir_all(&dir).unwrap();
    let table: String = (1..=30).map(|t| format!("T{t} P{t} Z{:.3} D{:.3} ;tool {t}\n", 50.0 + 1.5 * t as f64, 1.0 + 0.5 * t as f64)).collect();
    std::fs::write(dir.join("sim-tool.tbl"), table).unwrap();
    home
}

/// The TOOLS screen after `show` (none: as it opens), as PNG bytes.
fn tools_after(home: &PathBuf, show: Option<String>) -> Vec<u8> {
    let out = home.join(format!("shot-{}.png", show.as_deref().map_or(0, |s| s.len())));
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ferrum"));
    cmd.env("HOME", home).args(["--sim", "--screen", "tools"]);
    if let Some(s) = show {
        cmd.arg("--show").arg(s);
    }
    let o = cmd.arg("--screenshot").arg(&out).output().expect("run ferrum");
    assert!(o.status.success(), "ferrum failed:\n{}", String::from_utf8_lossy(&o.stderr));
    std::fs::read(&out).expect("screenshot")
}

#[test]
fn table_stays_where_the_finger_lets_go() {
    let home = home();
    // Finger up 300 px over the rows, in bursts as on the Pi.
    let path: Vec<String> = (0..25).map(|i| format!("1000,{:.0}", 650.0 - 12.5 * i as f64)).collect();
    let path = path.join(";");
    let still = tools_after(&home, None);
    let moving = tools_after(&home, Some(format!("touch:{path}")));
    let paused = tools_after(&home, Some(format!("touch:{path};hold")));
    let _ = std::fs::remove_dir_all(&home);
    assert!(moving != still, "the drag did not scroll the table");
    assert!(moving == paused, "letting go while moving left the table somewhere else than letting go after a pause");
}
