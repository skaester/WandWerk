//! Zusammenspiel mit den Microsoft PowerToys (https://github.com/microsoft/PowerToys).
//!
//! - FancyZones: gespeicherte Zonen lesen, anzeigen und als Ablageflächen anbieten
//! - Light Switch: schaltet das Windows-Design um; Profile können daran gebunden sein (siehe `model::When`)
//! - PowerToys Run / Befehlspalette: Startmenü-Einträge je Profil (siehe `desktop::sync_shortcuts`)
//! - Keyboard Manager / Workspaces: Befehlszeile und `wandwerk:`-Adressen
//!
//! Die Dateien der PowerToys werden nur gelesen, nie geschrieben.
//! Rechenwege wie in FancyZonesLib/LayoutConfigurator.cpp.

use crate::model::Monitor;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// Ordner mit den Einstellungen der PowerToys (None = nicht installiert)
pub fn dir() -> Option<PathBuf> {
    let d = match std::env::var_os("WANDWERK_POWERTOYS") {
        Some(p) => PathBuf::from(p),
        None => dirs::data_local_dir()?.join("Microsoft").join("PowerToys"),
    };
    d.join("settings.json").exists().then_some(d)
}

fn json(p: &Path) -> Option<Value> {
    let t = std::fs::read_to_string(p).ok()?;
    serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Status {
    pub installed: bool,
    pub version: String,
    pub enabled: Vec<String>,
}

impl Status {
    pub fn on(&self, module: &str) -> bool {
        self.enabled.iter().any(|m| m == module)
    }
}

pub fn status() -> Status {
    let Some(d) = dir() else { return Status::default() };
    let v = json(&d.join("settings.json")).unwrap_or(Value::Null);
    let enabled = v["enabled"].as_object().map(|o| o.iter().filter(|(_, on)| on.as_bool() == Some(true)).map(|(k, _)| k.clone()).collect()).unwrap_or_default();
    Status { installed: true, version: v["powertoys_version"].as_str().unwrap_or_default().trim_start_matches('v').to_string(), enabled }
}

/// Zone als Anteil des ganzen Monitors (x, y, w, h)
pub type Zone = [f32; 4];

/// Zonen je Monitor (gleiche Reihenfolge wie `mons`)
pub fn zones(mons: &[Monitor], desktop: Option<&str>) -> Vec<Vec<Zone>> {
    let Some(d) = dir().map(|d| d.join("FancyZones")) else { return vec![vec![]; mons.len()] };
    let applied = json(&d.join("applied-layouts.json")).unwrap_or(Value::Null);
    let custom = json(&d.join("custom-layouts.json")).unwrap_or(Value::Null);
    mons.iter().map(|m| monitor_zones(m, &applied, &custom, desktop)).collect()
}

fn same(a: &Value, b: &str) -> bool {
    a.as_str().is_some_and(|a| a.eq_ignore_ascii_case(b))
}

fn monitor_zones(m: &Monitor, applied: &Value, custom: &Value, desktop: Option<&str>) -> Vec<Zone> {
    // Bester Eintrag: Modell muss stimmen; Anschluss, Seriennummer und virtueller Desktop entscheiden
    let best = applied["applied-layouts"].as_array().into_iter().flatten().filter_map(|e| {
        let dev = &e["device"];
        if m.model.is_empty() || !same(&dev["monitor"], &m.model) {
            return None;
        }
        let inst = same(&dev["monitor-instance"], &m.instance);
        let serial = !m.serial.is_empty() && same(&dev["serial-number"], &m.serial);
        let desk = desktop.is_some_and(|d| same(&dev["virtual-desktop"], d));
        Some(((inst, serial, desk), &e["applied-layout"]))
    });
    let Some((_, l)) = best.max_by_key(|x| x.0) else { return vec![] };
    let [wx, wy, ww, wh] = m.work;
    if ww <= 0 || wh <= 0 {
        return vec![];
    }
    let spacing = if l["show-spacing"].as_bool() == Some(true) { l["spacing"].as_i64().unwrap_or(0) } else { 0 };
    let n = l["zone-count"].as_i64().unwrap_or(0).clamp(0, 128);
    let (w, h) = (ww as i64, wh as i64);
    let px = match l["type"].as_str().unwrap_or_default() {
        "columns" => strips(n, w, h, spacing, true),
        "rows" => strips(n, w, h, spacing, false),
        "grid" => auto_grid(n, w, h, spacing),
        "priority-grid" => priority(n, w, h, spacing),
        "focus" => (0..n).map(|i| [100 + 50 * i, 100 + 50 * i, w * 2 / 5, h * 2 / 5]).collect(),
        "custom" => custom["custom-layouts"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|c| l["uuid"].as_str().is_some_and(|u| same(&c["uuid"], u)))
            .map(|c| custom_zones(c, w, h, spacing))
            .unwrap_or_default(),
        _ => vec![],
    };
    px.into_iter()
        .filter(|z| z[2] > 0 && z[3] > 0)
        .filter_map(|z| {
            // relativ zum Arbeitsbereich → Anteil am ganzen Monitor, auf den Monitor begrenzt
            let x0 = ((z[0] + (wx - m.x) as i64) as f32 / m.w as f32).clamp(0.0, 1.0);
            let y0 = ((z[1] + (wy - m.y) as i64) as f32 / m.h as f32).clamp(0.0, 1.0);
            let x1 = ((z[0] + z[2] + (wx - m.x) as i64) as f32 / m.w as f32).clamp(0.0, 1.0);
            let y1 = ((z[1] + z[3] + (wy - m.y) as i64) as f32 / m.h as f32).clamp(0.0, 1.0);
            (x1 > x0 && y1 > y0).then_some([x0, y0, x1 - x0, y1 - y0])
        })
        .collect()
}

type Px = [i64; 4];

fn strips(n: i64, w: i64, h: i64, sp: i64, columns: bool) -> Vec<Px> {
    let (len, across) = if columns { (w, h) } else { (h, w) };
    let total = len - sp * (n + 1);
    let mut pos = sp;
    (0..n)
        .map(|i| {
            let size = (i + 1) * total / n - i * total / n;
            let z = if columns { [pos, sp, size, across - 2 * sp] } else { [sp, pos, across - 2 * sp, size] };
            pos += size + sp;
            z
        })
        .collect()
}

fn grid(rows: &[i64], cols: &[i64], map: &[Vec<i64>], w: i64, h: i64, sp: i64) -> Vec<Px> {
    if map.len() != rows.len() || map.iter().any(|r| r.len() != cols.len()) {
        return vec![];
    }
    let edges = |p: &[i64], total: i64| -> Vec<(i64, i64)> {
        let mut sum = 0;
        p.iter()
            .map(|v| {
                let a = sum * total / 10000;
                sum += v;
                (a, sum * total / 10000)
            })
            .collect()
    };
    let (ri, ci) = (edges(rows, h), edges(cols, w));
    let mut out: Vec<(i64, Px)> = vec![];
    for r in 0..rows.len() {
        for c in 0..cols.len() {
            let i = map[r][c];
            if (r > 0 && map[r - 1][c] == i) || (c > 0 && map[r][c - 1] == i) || out.iter().any(|o| o.0 == i) {
                continue;
            }
            let r1 = (r..rows.len()).take_while(|&k| map[k][c] == i).last().unwrap_or(r);
            let c1 = (c..cols.len()).take_while(|&k| map[r][k] == i).last().unwrap_or(c);
            let gap = |outer: bool| if outer { sp } else { sp / 2 };
            let (x0, y0) = (ci[c].0 + gap(c == 0), ri[r].0 + gap(r == 0));
            let (x1, y1) = (ci[c1].1 - gap(c1 + 1 == cols.len()), ri[r1].1 - gap(r1 + 1 == rows.len()));
            out.push((i, [x0, y0, x1 - x0, y1 - y0]));
        }
    }
    out.sort_by_key(|o| o.0);
    out.into_iter().map(|o| o.1).collect()
}

fn auto_grid(n: i64, w: i64, h: i64, sp: i64) -> Vec<Px> {
    if n <= 0 {
        return vec![];
    }
    let mut rows = 1;
    while n / rows >= rows {
        rows += 1;
    }
    rows -= 1;
    let cols = n / rows + (n % rows != 0) as i64;
    let split = |k: i64| -> Vec<i64> { (0..k).map(|i| 10000 * (i + 1) / k - 10000 * i / k).collect() };
    let map: Vec<Vec<i64>> = (0..rows).map(|r| (0..cols).map(|c| (r * cols + c).min(n - 1)).collect()).collect();
    grid(&split(rows), &split(cols), &map, w, h, sp)
}

fn priority(n: i64, w: i64, h: i64, sp: i64) -> Vec<Px> {
    let (r2, r3): (&[i64], &[i64]) = (&[5000, 5000], &[3333, 3334, 3333]);
    let (c3, c4): (&[i64], &[i64]) = (&[2500, 5000, 2500], &[2500, 2500, 2500, 2500]);
    let (rows, cols, map): (&[i64], &[i64], &[&[i64]]) = match n {
        1 => (&[10000], &[10000], &[&[0]]),
        2 => (&[10000], &[6667, 3333], &[&[0, 1]]),
        3 => (&[10000], c3, &[&[0, 1, 2]]),
        4 => (r2, c3, &[&[0, 1, 2], &[0, 1, 3]]),
        5 => (r2, c3, &[&[0, 1, 2], &[3, 1, 4]]),
        6 => (r3, c3, &[&[0, 1, 2], &[0, 1, 3], &[4, 1, 5]]),
        7 => (r3, c3, &[&[0, 1, 2], &[3, 1, 4], &[5, 1, 6]]),
        8 => (r3, c4, &[&[0, 1, 2, 3], &[4, 1, 2, 5], &[6, 1, 2, 7]]),
        9 => (r3, c4, &[&[0, 1, 2, 3], &[4, 1, 2, 5], &[6, 1, 7, 8]]),
        10 => (r3, c4, &[&[0, 1, 2, 3], &[4, 1, 5, 6], &[7, 1, 8, 9]]),
        11 => (r3, c4, &[&[0, 1, 2, 3], &[4, 1, 5, 6], &[7, 8, 9, 10]]),
        _ => return auto_grid(n, w, h, sp),
    };
    let map: Vec<Vec<i64>> = map.iter().map(|r| r.to_vec()).collect();
    grid(rows, cols, &map, w, h, sp)
}

fn custom_zones(c: &Value, w: i64, h: i64, sp: i64) -> Vec<Px> {
    let info = &c["info"];
    let ints = |v: &Value| -> Vec<i64> { v.as_array().into_iter().flatten().filter_map(Value::as_i64).collect() };
    match c["type"].as_str() {
        Some("grid") => {
            let map: Vec<Vec<i64>> = info["cell-child-map"].as_array().into_iter().flatten().map(ints).collect();
            grid(&ints(&info["rows-percentage"]), &ints(&info["columns-percentage"]), &map, w, h, sp)
        }
        Some("canvas") => {
            let (rw, rh) = (info["ref-width"].as_f64().unwrap_or(0.0), info["ref-height"].as_f64().unwrap_or(0.0));
            if rw <= 0.0 || rh <= 0.0 {
                return vec![];
            }
            let (kx, ky) = (w as f64 / rw, h as f64 / rh);
            let zone = |z: &Value| Some([(z["X"].as_f64()? * kx) as i64, (z["Y"].as_f64()? * ky) as i64, (z["width"].as_f64()? * kx) as i64, (z["height"].as_f64()? * ky) as i64]);
            info["zones"].as_array().into_iter().flatten().filter_map(zone).collect()
        }
        _ => vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::mon;
    use serde_json::json;

    fn applied(ty: &str, n: i64, sp: i64) -> Value {
        json!({"applied-layouts": [
            {"device": {"monitor": "ANDER", "monitor-instance": "x", "serial-number": "", "monitor-number": 1, "virtual-desktop": "{1}"},
             "applied-layout": {"uuid": "{0}", "type": "rows", "show-spacing": false, "spacing": 0, "zone-count": 9, "sensitivity-radius": 20}},
            {"device": {"monitor": "dela026", "monitor-instance": "5&1&0&UID0", "serial-number": "7", "monitor-number": 1, "virtual-desktop": "{1}"},
             "applied-layout": {"uuid": "{AB}", "type": ty, "show-spacing": sp > 0, "spacing": sp, "zone-count": n, "sensitivity-radius": 20}},
            {"device": {"monitor": "DELA026", "monitor-instance": "5&1&0&UID0", "serial-number": "7", "monitor-number": 1, "virtual-desktop": "{2}"},
             "applied-layout": {"uuid": "{0}", "type": "blank", "show-spacing": false, "spacing": 0, "zone-count": 0, "sensitivity-radius": 20}}
        ]})
    }
    fn z(ty: &str, n: i64, sp: i64, custom: Value) -> Vec<Zone> {
        // 1000×1040 mit 40 px Taskleiste unten → Arbeitsbereich 1000×1000
        monitor_zones(&mon("DELA026", "7", 0, 1000, 1040), &applied(ty, n, sp), &custom, Some("{1}"))
    }
    fn px(z: &Zone) -> [i32; 4] {
        [(z[0] * 1000.0).round() as i32, (z[1] * 1040.0).round() as i32, (z[2] * 1000.0).round() as i32, (z[3] * 1040.0).round() as i32]
    }

    #[test]
    fn templates() {
        let v = z("columns", 3, 10, Value::Null);
        assert_eq!(v.iter().map(px).collect::<Vec<_>>(), [[10, 10, 320, 980], [340, 10, 320, 980], [670, 10, 320, 980]]);
        let v = z("priority-grid", 3, 16, Value::Null);
        assert_eq!(v.iter().map(px).collect::<Vec<_>>(), [[16, 16, 226, 968], [258, 16, 484, 968], [758, 16, 226, 968]]);
        for n in 1..=14 {
            for t in ["priority-grid", "grid", "rows", "columns", "focus"] {
                assert_eq!(z(t, n, 8, Value::Null).len() as i64, n, "{t} {n}");
            }
        }
        assert!(z("grid", 0, 8, Value::Null).is_empty());
    }

    #[test]
    fn virtual_desktop_and_unknown_monitor() {
        let m = mon("DELA026", "7", 0, 1000, 1040);
        assert!(monitor_zones(&m, &applied("rows", 2, 0), &Value::Null, Some("{2}")).is_empty());
        assert!(monitor_zones(&mon("XYZ", "", 0, 10, 10), &applied("rows", 2, 0), &Value::Null, None).is_empty());
        assert!(monitor_zones(&m, &Value::Null, &Value::Null, None).is_empty());
    }

    #[test]
    fn custom_layouts() {
        let g = json!({"custom-layouts": [{"uuid": "{ab}", "name": "Mein", "type": "grid", "info": {"rows": 2, "columns": 2,
            "rows-percentage": [5000, 5000], "columns-percentage": [3000, 7000], "cell-child-map": [[0, 1], [0, 2]], "show-spacing": false, "spacing": 0}}]});
        assert_eq!(z("custom", 3, 0, g).iter().map(px).collect::<Vec<_>>(), [[0, 0, 300, 1000], [300, 0, 700, 500], [300, 500, 700, 500]]);
        let c = json!({"custom-layouts": [{"uuid": "{AB}", "name": "Frei", "type": "canvas", "info": {"ref-width": 500, "ref-height": 500,
            "zones": [{"X": 50, "Y": 100, "width": 200, "height": 100}]}}]});
        assert_eq!(z("custom", 1, 0, c).iter().map(px).collect::<Vec<_>>(), [[100, 200, 400, 200]]);
        let broken = json!({"custom-layouts": [{"uuid": "{AB}", "type": "grid", "info": {"rows-percentage": [10000], "columns-percentage": [10000], "cell-child-map": []}}]});
        assert!(z("custom", 1, 0, broken).is_empty());
    }
}
