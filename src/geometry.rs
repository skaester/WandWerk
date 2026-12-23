//! Lageberechnung – dieselben Funktionen für Vorschau und fertiges Bild, damit beides übereinstimmt.

use crate::model::{Fit, Layer, Monitor};

/// Rechteck (x, y, Breite, Höhe)
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct R {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl R {
    pub fn new(x: f64, y: f64, w: f64, h: f64) -> R {
        R { x, y, w, h }
    }
    pub fn intersect(self, o: R) -> Option<R> {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        let (r, b) = ((self.x + self.w).min(o.x + o.w), (self.y + self.h).min(o.y + o.h));
        (r > x && b > y).then(|| R::new(x, y, r - x, b - y))
    }
    pub fn union(self, o: R) -> R {
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        R::new(x, y, (self.x + self.w).max(o.x + o.w) - x, (self.y + self.h).max(o.y + o.h) - y)
    }
}

/// Wo landet ein Bild der Größe `img` (nach Drehung) im Bereich `area`? Bei „Kacheln“ die erste Kachel.
pub fn place(img: (f64, f64), area: R, l: &Layer) -> R {
    let (sx, sy) = (area.w / img.0, area.h / img.1);
    // „Zentriert“ ignoriert den Zoom und zeigt das Bild immer in Originalpixeln
    let z = if l.fit == Fit::Center { 1.0 } else { l.zoom.clamp(0.05, 20.0) as f64 };
    let (w, h) = match l.fit {
        Fit::Cover => (img.0 * sx.max(sy), img.1 * sx.max(sy)),
        Fit::Contain => (img.0 * sx.min(sy), img.1 * sx.min(sy)),
        Fit::Stretch => (area.w, area.h),
        Fit::Original | Fit::Tile | Fit::Center => img,
    };
    let (w, h) = (w * z, h * z);
    let at = |free: f64, a: f32| free / 2.0 * (1.0 + a.clamp(-1.0, 1.0) as f64);
    R::new(area.x + at(area.w - w, l.align[0]), area.y + at(area.h - h, l.align[1]), w, h)
}

/// Neue Ausrichtung, wenn das Bild um `d` (Pixel) verschoben wird; der Rand bleibt am Rand.
pub fn drag(align: [f32; 2], dst: R, area: R, d: (f64, f64)) -> [f32; 2] {
    let f = |a: f32, free: f64, d: f64| if free.abs() < 0.5 { a } else { (a as f64 + 2.0 * d / free).clamp(-1.0, 1.0) as f32 };
    [f(align[0], area.w - dst.w, d.0), f(align[1], area.h - dst.h, d.1)]
}

pub fn rect(m: &Monitor) -> R {
    R::new(m.x as f64, m.y as f64, m.w as f64, m.h as f64)
}

/// Monitoren neue Größen geben und sie wieder so aneinanderlegen wie vorher: Nachbarn bleiben Nachbarn,
/// Abstände bleiben, und wer oben, unten oder mittig ausgerichtet war, ist es weiterhin.
pub fn relayout(old: &[Monitor], sizes: &[(i32, i32)]) -> Vec<Monitor> {
    // (Lücke, überlappen sich die Strecken?)
    let gap = |a: (i32, i32), b: (i32, i32)| {
        let g = (b.0 - a.0 - a.1).max(a.0 - b.0 - b.1);
        (g.max(0) as f64, g < 0)
    };
    let (sx, sy) = (|m: &Monitor| (m.x, m.w), |m: &Monitor| (m.y, m.h));
    let mut new: Vec<Monitor> = old.iter().zip(sizes).map(|(m, s)| Monitor { w: s.0.max(1), h: s.1.max(1), ..m.clone() }).collect();
    let Some(first) = old.iter().position(|m| m.primary).or((!old.is_empty()).then_some(0)) else { return new };
    let mut done = vec![first];
    while done.len() < old.len() {
        let dist = |&(i, j): &(usize, usize)| gap(sx(&old[i]), sx(&old[j])).0.hypot(gap(sy(&old[i]), sy(&old[j])).0);
        let pairs = done.iter().flat_map(|&i| (0..old.len()).filter(|j| !done.contains(j)).map(move |j| (i, j)));
        let Some((i, j)) = pairs.min_by(|a, b| dist(a).total_cmp(&dist(b))) else { break };
        let axis = |a: (i32, i32), b: (i32, i32), na: (i32, i32), nb: i32| {
            let mid = |s: (i32, i32)| s.0 as f64 + s.1 as f64 / 2.0;
            let (g, overlap) = gap(a, b);
            // Nur oben (links) oder nur unten (rechts) bündig: so lassen
            let (start, end) = (a.0 == b.0, a.0 + a.1 == b.0 + b.1);
            if overlap && start != end {
                return if start { na.0 } else { na.0 + na.1 - nb };
            }
            let side = mid(b) - mid(a);
            let reach = (na.1 + nb) as f64 / 2.0;
            let d = if overlap { side / ((a.1 + b.1) as f64 / 2.0) * reach } else { side.signum() * (reach + g) };
            (mid(na) + d - nb as f64 / 2.0).round() as i32
        };
        let x = axis(sx(&old[i]), sx(&old[j]), sx(&new[i]), new[j].w);
        let y = axis(sy(&old[i]), sy(&old[j]), sy(&new[i]), new[j].h);
        (new[j].x, new[j].y) = (x, y);
        done.push(j);
    }
    for &j in done.iter().skip(1) {
        separate(&mut new, j);
    }
    new
}

/// Verschobenen Monitor `i` an Kanten und Mitten der anderen einrasten (Fangbereich `t` Pixel)
pub fn snap(v: &mut [Monitor], i: usize, t: f64) {
    let r = rect(&v[i]);
    let near = |p: f64, s: f64, edges: &dyn Fn(R) -> (f64, f64)| {
        let mut best = 0.0;
        let mut dist = t;
        for (_, o) in v.iter().enumerate().filter(|(j, _)| *j != i) {
            let (a, b) = edges(rect(o));
            for d in [a - p, a + b - p, a - p - s, a + b - p - s, a + b / 2.0 - p - s / 2.0] {
                if d.abs() < dist {
                    (best, dist) = (d, d.abs());
                }
            }
        }
        best as i32
    };
    let (dx, dy) = (near(r.x, r.w, &|o| (o.x, o.w)), near(r.y, r.h, &|o| (o.y, o.h)));
    v[i].x += dx;
    v[i].y += dy;
}

/// Überlappt Monitor `i` einen anderen, auf den nächsten freien Platz schieben
pub fn separate(v: &mut [Monitor], i: usize) {
    let others: Vec<R> = v.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, m)| rect(m)).collect();
    let r = rect(&v[i]);
    let (mut xs, mut ys) = (vec![r.x], vec![r.y]);
    for o in &others {
        xs.extend([o.x - r.w, o.x + o.w]);
        ys.extend([o.y - r.h, o.y + o.h]);
    }
    let free = |x: f64, y: f64| others.iter().all(|o| R::new(x, y, r.w, r.h).intersect(*o).is_none());
    let best = xs.iter().flat_map(|&x| ys.iter().map(move |&y| (x, y))).filter(|&(x, y)| free(x, y)).min_by(|a, b| {
        let d = |p: &(f64, f64)| (p.0 - r.x).hypot(p.1 - r.y);
        d(a).total_cmp(&d(b))
    });
    if let Some((x, y)) = best {
        (v[i].x, v[i].y) = (x as i32, y as i32);
    }
}

fn beside(a: &Monitor, b: &Monitor) -> bool {
    a.y < b.y + b.h && b.y < a.y + a.h
}
fn stacked(a: &Monitor, b: &Monitor) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w
}

/// Zwei Monitore tauschen die Plätze. In einer Reihe (oder Spalte) rücken die dazwischen passend auf,
/// auch bei verschiedenen Größen; Abstände bleiben erhalten.
pub fn swap(v: &mut [Monitor], a: usize, b: usize) {
    if a == b {
        return;
    }
    let horizontal = beside(&v[a], &v[b]);
    if horizontal || stacked(&v[a], &v[b]) {
        let pos = |m: &Monitor| if horizontal { (m.x, m.w) } else { (m.y, m.h) };
        let (lo, hi) = (pos(&v[a]).0.min(pos(&v[b]).0), pos(&v[a]).0.max(pos(&v[b]).0));
        let in_line = |m: &Monitor| if horizontal { beside(m, &v[a]) || beside(m, &v[b]) } else { stacked(m, &v[a]) || stacked(m, &v[b]) };
        let mut row: Vec<usize> = (0..v.len()).filter(|&i| i == a || i == b || (pos(&v[i]).0 > lo && pos(&v[i]).0 < hi && in_line(&v[i]))).collect();
        row.sort_by_key(|&i| pos(&v[i]).0);
        let gaps: Vec<i32> = row.windows(2).map(|w| (pos(&v[w[1]]).0 - pos(&v[w[0]]).0 - pos(&v[w[0]]).1).max(0)).collect();
        let last = row.len() - 1;
        row.swap(0, last);
        let mut at = lo;
        for (n, &i) in row.iter().enumerate() {
            let len = pos(&v[i]).1;
            *(if horizontal { &mut v[i].x } else { &mut v[i].y }) = at;
            at += len + gaps.get(n).copied().unwrap_or(0);
        }
    } else {
        let c = |m: &Monitor| (m.x + m.w / 2, m.y + m.h / 2);
        let (ca, cb) = (c(&v[a]), c(&v[b]));
        (v[a].x, v[a].y) = (cb.0 - v[a].w / 2, cb.1 - v[a].h / 2);
        (v[b].x, v[b].y) = (ca.0 - v[b].w / 2, ca.1 - v[b].h / 2);
    }
    separate(v, a);
    separate(v, b);
}

/// Direkter Nachbar in Richtung (−1/0/1, −1/0/1)
pub fn neighbour(v: &[Monitor], i: usize, dir: (i32, i32)) -> Option<usize> {
    let mid = |m: &Monitor| (2 * m.x + m.w) * dir.0 + (2 * m.y + m.h) * dir.1;
    (0..v.len()).filter(|&j| j != i && mid(&v[j]) > mid(&v[i]) && if dir.0 != 0 { beside(&v[i], &v[j]) } else { stacked(&v[i], &v[j]) }).min_by_key(|&j| mid(&v[j]))
}

/// Lage der Monitore im Gesamtbild: Zwischen Nachbarn liegt `bezel` Pixel, die „hinter dem Rahmen“ verschwinden.
pub fn span_rects(mons: &[&Monitor], bezel: u32) -> Vec<R> {
    fn depth(i: usize, m: &[&Monitor], horizontal: bool, budget: usize) -> u32 {
        if budget == 0 {
            return 0;
        }
        let a = m[i];
        (0..m.len())
            .filter(|&j| {
                let b = m[j];
                j != i
                    && if horizontal { b.x + b.w <= a.x && b.y < a.y + a.h && a.y < b.y + b.h } else { b.y + b.h <= a.y && b.x < a.x + a.w && a.x < b.x + b.w }
            })
            .map(|j| 1 + depth(j, m, horizontal, budget - 1))
            .max()
            .unwrap_or(0)
    }
    (0..mons.len())
        .map(|i| {
            let m = mons[i];
            let off = |h| (depth(i, mons, h, 8) * bezel) as f64;
            R::new(m.x as f64 + off(true), m.y as f64 + off(false), m.w as f64, m.h as f64)
        })
        .collect()
}

/// Bereich, den die Ebene auf Monitor `m` füllt – in echten Pixeln ab dessen linker oberer Ecke.
/// Beim Gesamtbild ragt er über den Monitor hinaus. `all` sind die virtuell angeordneten Monitore;
/// ihre Größe darf von der Pixelgröße abweichen (`Profile::arranged`).
pub fn layer_area(l: &Layer, m: &Monitor, all: &[Monitor], bezel: u32) -> Option<R> {
    if !l.covers(&m.key) {
        return None;
    }
    if !l.is_span() {
        let a = l.area.map(|v| v as f64);
        let (w, h) = (m.w as f64, m.h as f64);
        // auf ganze Pixel runden, damit benachbarte Zonen nahtlos anschließen
        let (x0, y0) = ((a[0] * w).round(), (a[1] * h).round());
        let (x1, y1) = (((a[0] + a[2]) * w).round(), ((a[1] + a[3]) * h).round());
        return Some(R::new(x0, y0, (x1 - x0).max(1.0), (y1 - y0).max(1.0)));
    }
    let part: Vec<&Monitor> = all.iter().filter(|o| l.covers(&o.key)).collect();
    let rects = span_rects(&part, bezel);
    let own = rects[part.iter().position(|o| o.key == m.key)?];
    let u = rects.iter().copied().reduce(R::union)?;
    let f = m.w as f64 / own.w;
    Some(R::new((u.x - own.x) * f, (u.y - own.y) * f, u.w * f, u.h * f))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::mon;

    fn l(fit: Fit, zoom: f32, align: [f32; 2]) -> Layer {
        Layer { fit, zoom, align, monitor: "x".into(), ..Default::default() }
    }

    #[test]
    fn fits() {
        let a = R::new(0.0, 0.0, 200.0, 100.0);
        assert_eq!(place((100.0, 100.0), a, &l(Fit::Cover, 1.0, [0.0; 2])), R::new(0.0, -50.0, 200.0, 200.0));
        assert_eq!(place((100.0, 100.0), a, &l(Fit::Cover, 1.0, [0.0, -1.0])).y, 0.0);
        assert_eq!(place((100.0, 100.0), a, &l(Fit::Cover, 1.0, [0.0, 1.0])).y, -100.0);
        assert_eq!(place((100.0, 100.0), a, &l(Fit::Contain, 1.0, [1.0, 0.0])), R::new(100.0, 0.0, 100.0, 100.0));
        assert_eq!(place((10.0, 10.0), a, &l(Fit::Stretch, 1.0, [0.0; 2])), a);
        assert_eq!(place((10.0, 10.0), a, &l(Fit::Original, 2.0, [-1.0; 2])), R::new(0.0, 0.0, 20.0, 20.0));
        // „Zentriert“: Originalpixel, mittig, Zoom wird ignoriert
        let a2 = R::new(0.0, 0.0, 200.0, 200.0);
        assert_eq!(place((100.0, 100.0), a2, &l(Fit::Center, 3.0, [0.0; 2])), R::new(50.0, 50.0, 100.0, 100.0));
    }

    #[test]
    fn dragging_follows_the_mouse() {
        let a = R::new(0.0, 0.0, 200.0, 100.0);
        for (fit, zoom) in [(Fit::Cover, 1.5), (Fit::Contain, 0.5)] {
            let mut y = l(fit, zoom, [0.0; 2]);
            let before = place((100.0, 100.0), a, &y);
            y.align = drag(y.align, before, a, (7.0, -5.0));
            let after = place((100.0, 100.0), a, &y);
            assert!((after.x - before.x - 7.0).abs() < 0.01 && (after.y - before.y + 5.0).abs() < 0.01);
            y.align = drag(y.align, after, a, (1e6, 1e6));
            assert!(y.align[0].abs() == 1.0 && y.align[1].abs() == 1.0);
        }
    }

    #[test]
    fn span_with_bezel() {
        let ms = [mon("A", "1", 0, 1920, 1080), mon("B", "2", 1920, 1920, 1080), mon("C", "3", 3840, 1920, 1080)];
        let y = Layer::default();
        assert_eq!(layer_area(&y, &ms[2], &ms, 0), Some(R::new(-3840.0, 0.0, 5760.0, 1080.0)));
        assert_eq!(layer_area(&y, &ms[2], &ms, 50), Some(R::new(-3940.0, 0.0, 5860.0, 1080.0)));
        let two = Layer { members: vec!["B:2".into(), "C:3".into()], ..Default::default() };
        assert_eq!(layer_area(&two, &ms[0], &ms, 0), None);
        assert_eq!(layer_area(&two, &ms[2], &ms, 0), Some(R::new(-1920.0, 0.0, 3840.0, 1080.0)));
        // Nebenmonitor links vom Hauptmonitor: negative Koordinaten
        let neg = [mon("A", "1", 0, 1920, 1080), mon("B", "2", -1280, 1280, 1024)];
        assert_eq!(layer_area(&y, &neg[0], &neg, 0), Some(R::new(-1280.0, 0.0, 3200.0, 1080.0)));
    }

    #[test]
    fn relayout_keeps_neighbours() {
        let mut v = vec![mon("A", "1", 0, 2000, 1000), mon("B", "2", 2000, 1000, 1000), mon("C", "3", -1100, 1000, 1000)];
        v[1].y = 500;
        // B halb so groß, C doppelt so groß (mit 100 px Lücke)
        let n = relayout(&v, &[(2000, 1000), (500, 500), (2000, 2000)]);
        assert_eq!((n[1].x, n[1].y + 250), (2000, 500 + 375));
        assert_eq!((n[2].x, n[2].y), (-2100, -500));
        assert_eq!(relayout(&v, &[(2000, 1000), (1000, 1000), (1000, 1000)]), v);
        assert!(relayout(&[], &[]).is_empty());
        // Ausschnitt in echten Pixeln: 1000 px breiter Monitor, virtuell 500 breit → Faktor 2
        assert_eq!(layer_area(&Layer { members: vec!["A:1".into(), "B:2".into()], ..Default::default() }, &v[1], &n, 0), Some(R::new(-4000.0, -1250.0, 5000.0, 2250.0)));
    }

    #[test]
    fn swapping_keeps_the_row_closed() {
        let mut v = [mon("A", "1", 0, 1920, 1080), mon("B", "2", 1920, 2560, 1440), mon("C", "3", 4480, 1080, 1920)];
        let xs = |v: &[Monitor]| v.iter().map(|m| m.x).collect::<Vec<_>>();
        swap(&mut v, 0, 1);
        assert_eq!(xs(&v), [2560, 0, 4480]);
        swap(&mut v, 0, 1);
        assert_eq!(xs(&v), [0, 1920, 4480]);
        swap(&mut v, 2, 0);
        assert_eq!(xs(&v), [3640, 1080, 0]);
        assert_eq!(neighbour(&v, 1, (-1, 0)), Some(2));
        assert_eq!(neighbour(&v, 1, (1, 0)), Some(0));
        assert_eq!(neighbour(&v, 1, (0, 1)), None);
        // übereinander
        let mut s = [mon("A", "1", 0, 1920, 1080), Monitor { y: 1080, ..mon("B", "2", 0, 2560, 1440) }];
        swap(&mut s, 0, 1);
        assert_eq!((s[0].y, s[1].y), (1440, 0));
        assert_eq!(neighbour(&s, 0, (0, -1)), Some(1));
    }

    #[test]
    fn moving_snaps_and_never_overlaps() {
        let mut v = [mon("A", "1", 0, 1920, 1080), mon("B", "2", 1950, 1920, 1080)];
        v[1].y = 12;
        snap(&mut v, 1, 40.0);
        assert_eq!((v[1].x, v[1].y), (1920, 0));
        (v[1].x, v[1].y) = (1700, 300);
        separate(&mut v, 1);
        assert_eq!((v[1].x, v[1].y), (1920, 300));
        // größerer Abstand ist erlaubt
        v[1].x = 2400;
        snap(&mut v, 1, 40.0);
        separate(&mut v, 1);
        assert_eq!(v[1].x, 2400);
        // die eigene Anordnung bestimmt den Bildausschnitt
        assert_eq!(layer_area(&Layer::default(), &v[1], &v, 0), Some(R::new(-2400.0, -300.0, 4320.0, 1380.0)));
    }

    #[test]
    fn zones_join_seamlessly() {
        let m = mon("A", "1", 0, 1921, 1080);
        let on = |x: f32, w: f32| layer_area(&Layer { monitor: "A:1".into(), area: [x, 0.0, w, 1.0], ..Default::default() }, &m, &[], 0).unwrap();
        let (a, b) = (on(0.0, 0.3333), on(0.3333, 0.6667));
        assert_eq!(a.x + a.w, b.x);
        assert_eq!(b.x + b.w, 1921.0);
    }
}
