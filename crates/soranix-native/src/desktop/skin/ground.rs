//! What lies under the title of the other windows: the piece the skin has drawn for the title of its
//! playlist, without its words, or the bar itself, where lines would run through the words.
use super::picture::{apart, contrast, lum, middle, Pic, Rgb};

/// How many rows of a title bar are seen.
pub const BAR: i32 = 14;
/// From here on a bar is a pattern or a drawing.
pub const WILD: f64 = 26.;

#[derive(Clone, Debug, PartialEq)]
pub struct Ground {
    /// The two ends of the skin's own title piece.
    pub ends: Option<[Pic; 2]>,
    /// The colour behind the words on each row of the bar.
    pub rows: Vec<Rgb>,
    /// How strongly those rows are laid over the bar under the words. (0: it can stay as it is)
    pub veil: f64,
    /// The first row of the words, and how many they have.
    pub top: i32,
    pub high: i32,
}

fn row(d: &Pic, y: i32) -> Vec<Rgb> {
    (0..d.w).map(|x| d.at(x, y)).collect()
}
/// The middle colour of each row.
pub fn middles(d: &Pic) -> Vec<Rgb> {
    (0..d.h).map(|y| middle(&row(d, y))).collect()
}
/// The colour behind words on each row: the one most of the row is close to. `bar`: the rows beside
/// them, which count first (wide letters can fill more of a row than what is behind them).
pub fn behind(d: &Pic, bar: Option<&[Rgb]>) -> Vec<Rgb> {
    let one = |y: i32| {
        let all = row(d, y);
        let near = |c: Rgb| all.iter().copied().filter(|o| apart(*o, c) <= 24).collect::<Vec<_>>();
        if let Some(c) = bar.map(|b| b[y as usize]).filter(|c| near(*c).len() * 4 >= all.len()) {
            return c;
        }
        let most = all.iter().map(|c| near(*c)).max_by_key(Vec::len);
        middle(&most.unwrap_or_default())
    };
    (0..d.h).map(one).collect()
}

/// The skin's own title piece without its words: where its two ends stop and begin, and the rows
/// between them.
pub struct Own {
    pub from: i32,
    pub to: i32,
    pub rows: Vec<Rgb>,
}
/// `None`: it looks like the bar beside it, or it is a drawing that can't be made longer.
pub fn own(d: &Pic, bar: &[Rgb]) -> Option<Own> {
    // (a short one has more of its ends than of its middle: its middle alone then)
    let inner = d.part(d.w / 5, 0, d.w * 3 / 5, d.h);
    between(d, bar, behind(d, None)).or_else(|| between(d, bar, behind(&inner, None)))
}
fn between(d: &Pic, bar: &[Rgb], rows: Vec<Rgb>) -> Option<Own> {
    let other = (1..BAR as usize).filter(|y| apart(rows[*y], bar[*y]) > 24).count();
    if other < 4 {
        return None;
    }
    // (one dot of its grain doesn't count)
    let odd = |x: i32| (1..BAR).filter(|y| apart(d.at(x, *y), rows[*y as usize]) > 32).count();
    let calm: Vec<bool> = (0..d.w).map(|x| odd(x) < 2).collect();
    // (two in a row: a single one can be a gap in a drawing)
    let pair = |x: &i32| calm[*x as usize] && calm[*x as usize + 1];
    let (from, to) = ((0..d.w - 1).find(pair)?, (0..d.w - 1).rev().find(pair)? + 2);
    let plain = calm[from as usize..to as usize].iter().filter(|c| **c).count() as i32;
    // (the words fill most of it, but not all; and without two ends it is only another shade)
    let ends = (1..=d.w * 2 / 5).contains(&from) && (1..=d.w * 2 / 5).contains(&(d.w - to));
    // (ends that aren't alike are parts of a drawing)
    if !ends || (d.w - to - from).abs() > 8 || plain * 8 < to - from {
        return None;
    }
    // A stroke that many letters share can be the commonest colour of its row: what is right beside
    // the ends counts, where both sides are the same.
    let edge = |y: i32| {
        let [a, b] = [from, to - 3].map(|x| middle(&[0, 1, 2].map(|i| d.at(x + i, y))));
        (apart(a, b) <= 32).then_some(a)
    };
    let rows = (0..).zip(rows).map(|(y, c)| edge(y).unwrap_or(c)).collect();
    Some(Own { from, to, rows })
}

/// How much the rows of a bar change along it: a pattern or a drawing.
pub fn wild(bar: &Pic, zone: std::ops::Range<i32>) -> f64 {
    let off: Vec<f64> = zone
        .flat_map(|y| {
            let all = row(bar, y);
            let mid = lum(middle(&all));
            all.into_iter().map(move |c| (lum(c) - mid).powi(2))
        })
        .collect();
    (off.iter().sum::<f64>() / off.len().max(1) as f64).sqrt()
}

/// How much the rows that `high` letters at `top` lie on, and the two that touch them, differ from
/// their middle one. (a bar that is only shaded has no lines)
fn unrest(rows: &[Rgb], top: i32, high: i32) -> f64 {
    let part = &rows[top as usize..(top + high) as usize];
    let mid = lum(middle(part));
    let off = |c: &Rgb| ((lum(*c) - mid).abs() - 40.).max(0.);
    let beside = [top - 1, top + high].map(|y| rows.get(y as usize).map_or(0., off));
    part.iter().map(off).chain(beside).sum()
}
/// The row nearest `want` where the letters clear the lines in both bars. A title piece has
/// its own edges to preserve, so placement on a plain bar has more freedom.
pub fn place(bars: &[Vec<Rgb>; 2], high: i32, want: i32, plain_bar: bool) -> i32 {
    let most = if plain_bar { 35. } else { 1. };
    let free = |top: &i32| bars.iter().all(|rows| unrest(rows, *top, high) < most);
    let near = [0, -1, 1, -2, 2, -3].map(|by| want + by);
    let top = near.into_iter().filter(|top| (2..BAR - high).contains(top)).find(free).unwrap_or(want);
    if !plain_bar || high != 5 {
        return top;
    }
    let range = |rows: &[Rgb]| {
        let (low, high) = rows.iter().map(|rgb| lum(*rgb))
            .fold((255.0_f64, 0.0_f64), |(a, b), n| (a.min(n), b.max(n)));
        high - low
    };
    // A thin line can stop beside the title without pushing the letters against the lower edge.
    if top > want && top + high >= BAR - 2
        && bars.iter().any(|rows| {
            let quiet = calm(rows);
            range(&quiet[want as usize..(want + high) as usize]) < 20. && lines(rows, &quiet, want, high)
        })
    {
        return want;
    }
    if top > 2 && top < want && free(&(top - 1)) && bars.iter().any(|rows| {
        let edge = (top + high + 1) as usize;
        lum(rows[edge]) - lum(rows[edge - 1]) > 65.
    }) {
        return top - 1;
    }
    // A sharp change of colour can divide the letters even when the two sides have similar light.
    let even = |top: &i32| bars.iter().all(|r| !colour_edge(r, *top, high));
    if !even(&top) && bars.iter().all(|rows| range(rows) > 60.) && even(&1) && !even(&2) {
        return 1;
    }
    top
}
/// The rows without thin lines: each takes the middle one of those round it. A bar with an upper and
/// a lower half keeps both.
pub fn calm(rows: &[Rgb]) -> Vec<Rgb> {
    let one = |y: usize| {
        let mut near = rows[y.saturating_sub(3).max(1)..(y + 4).min(rows.len())].to_vec();
        near.sort_by(|a, b| lum(*a).total_cmp(&lum(*b)));
        near[near.len() / 2]
    };
    (0..rows.len()).map(one).collect()
}
/// Do lines run through letters at `top`? `quiet`: the rows without any.
fn lines(rows: &[Rgb], quiet: &[Rgb], top: i32, high: i32) -> bool {
    (top as usize..(top + high) as usize).any(|y| (lum(rows[y]) - lum(quiet[y])).abs() > 30.)
}

fn colour_edge(rows: &[Rgb], top: i32, high: i32) -> bool {
    rows[top as usize..(top + high) as usize].windows(2).any(|r| apart(r[0], r[1]) > 90)
}

impl Ground {
    /// `bar`: the plain piece of the bar. `piece`: the playlist's title piece, when the bar is the
    /// playlist's. The letters are `high`, and begin at `top` on the bar and at `want` on a piece of
    /// their own.
    pub fn of(bar: &Pic, piece: Option<&Pic>, (want, top, high): (i32, i32, i32)) -> Self {
        let rows = middles(bar);
        if let Some((d, own)) = piece.and_then(|d| Some((d, own(d, &rows)?))) {
            let ends = [d.part(0, 0, own.from, BAR), d.part(own.to, 0, d.w - own.to, BAR)];
            // (a line across the piece ends beside the words)
            let (mut rows, quiet) = (own.rows.clone(), calm(&own.rows));
            if lines(&rows, &quiet, want, high) {
                let zone = (want as usize - 1).max(2)..(want + high) as usize + 1;
                rows[zone.clone()].copy_from_slice(&quiet[zone])
            }
            return Self { ends: Some(ends), rows, veil: 0., top: want, high };
        }
        let mut quiet = calm(&rows);
        let busy = wild(bar, top..top + high);
        let faint_line = busy < 12. && (top..top + high).any(|y| {
            let [a, b, c] = [y - 1, y, y + 1].map(|i| lum(rows[i as usize]));
            a.min(c) - b > 22. || b - a.max(c) > 22.
        });
        let veil = if top > 1 && (lines(&rows, &quiet, top, high) || faint_line) {
            1.
        } else if busy > WILD {
            0.88
        } else {
            0.
        };
        // (no colour can be read on light and dark rows: one for all of them)
        let part = &mut quiet[top as usize - 1..(top + high) as usize + 1];
        let light = |c: &Rgb| lum(*c);
        let (low, most) = (part.iter().map(light).fold(255., f64::min), part.iter().map(light).fold(0., f64::max));
        if most - low > 60. {
            let one = middle(&part[1..part.len() - 1]);
            part.fill(one)
        }
        let rows = if veil > 0. { quiet } else { rows };
        Self { ends: None, rows, veil, top, high }
    }
    /// The rows the letters lie on.
    pub fn under(&self) -> &[Rgb] {
        &self.rows[self.top as usize..(self.top + self.high) as usize]
    }
    /// How well one colour for each row of the letters can be read here.
    pub fn reads(&self, ink: &[Rgb]) -> f64 {
        let all = ink.iter().zip(self.under()).map(|(a, b)| contrast(*a, *b));
        all.sum::<f64>() / ink.len().max(1) as f64
    }
}
