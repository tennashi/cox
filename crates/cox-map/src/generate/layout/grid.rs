//! The cards inside a box are placed on a grid, the one most lines end on
//! in the middle and each near what it is wired to, pulled toward the
//! side of the box that the boxes it is wired to are on; those wired to
//! nothing after them, in name order.

use std::collections::{BTreeMap, BTreeSet};

use super::{CARD_HEIGHT, CARD_WIDTH, int};

/// The grid the cards of a box are placed on.
const COLUMN: i32 = 280;
const ROW: i32 = 110;
/// The room a generated level leaves around its types: at the sides, at
/// the top, under the level's name, and at the bottom.
const SIDE: i32 = 24;
const TOP: i32 = 56;
const BOTTOM: i32 = 28;
const MOST_COLUMNS: usize = 5;
/// The room between the types wired to something and those wired to
/// nothing, beyond a row's.
const APART: i32 = CARD_HEIGHT;
/// What a line between types that is always drawn weighs as the types
/// are placed, against one drawn only while an end is chosen.
const DRAWN: f64 = 3.0;

/// A type, or a function of no type, as its card shows it.
pub(in crate::generate) struct Card<'t> {
    pub id: &'t str,
    pub name: &'t str,
}

/// Places the `cards` of a box sitting at `me`, with `lines` between
/// them and to the boxes `around`, and the `weak` ones, which pull
/// less. Those a line ends on sit together, on a grid sized
/// by their own count. Those wired to nothing
/// follow below, a little apart, in rows as wide as the grid of all the
/// cards would be, in name order, so that they read as a list and leave
/// the others where they are. Gives the level's size, and where each
/// card sits, from its top left.
pub(in crate::generate) fn cards(
    cards: &[Card<'_>],
    lines: &BTreeSet<(String, String)>,
    weak: &BTreeSet<(String, String)>,
    around: &BTreeMap<&str, [i32; 2]>,
    me: [i32; 2],
) -> ([i32; 2], BTreeMap<String, [i32; 2]>) {
    let ends: BTreeSet<&str> = lines
        .iter()
        .chain(weak)
        .flat_map(|(a, b)| [a.as_str(), b.as_str()])
        .collect();
    let (wired, mut loose): (Vec<&Card>, Vec<&Card>) =
        cards.iter().partition(|card| ends.contains(card.id));
    let grid = wired_grid(&wired, [lines, weak], around, me);
    let mut parts: BTreeMap<String, [i32; 2]> = grid
        .iter()
        .map(|(&id, &(column, row))| {
            (
                id.to_owned(),
                [SIDE + int(column) * COLUMN, TOP + int(row) * ROW],
            )
        })
        .collect();
    let below = grid
        .values()
        .map(|&(_, row)| row + 1)
        .max()
        .map_or(TOP, |rows| TOP + int(rows) * ROW + APART);
    let columns = columns(cards.len());
    loose.sort_by(|a, b| a.name.cmp(b.name).then(a.id.cmp(b.id)));
    for (index, card) in loose.iter().enumerate() {
        parts.insert(
            card.id.to_owned(),
            [
                SIDE + int(index % columns) * COLUMN,
                below + int(index / columns) * ROW,
            ],
        );
    }
    let right = parts
        .values()
        .map(|at| at[0] + CARD_WIDTH)
        .max()
        .unwrap_or(0);
    let bottom = parts.values().map(|at| at[1]).max().unwrap_or(0);
    ([right + SIDE, bottom + CARD_HEIGHT + BOTTOM], parts)
}

/// How many columns a grid of `count` cards has.
fn columns(count: usize) -> usize {
    whole((float(count) * 1.3).sqrt().ceil()).clamp(2, MOST_COLUMNS)
}

/// Where each of the `cards` that a line ends on sits, by column and
/// row, on a grid of their own. The one most lines end on takes the
/// middle, and each after it the free cell nearest what it is wired to,
/// those wired most to what is placed first: so the types a type names
/// sit around it, and its lines do not fan from a corner. Another box is
/// where it lies as seen from this one, and pulls what is wired to it
/// toward that side. Two cards then trade cells, or one moves to a free
/// cell, while that shortens the lines. A line always drawn counts as
/// [`DRAWN`] of those drawn only while an end is chosen, to be the
/// shorter.
fn wired_grid<'t>(
    cards: &[&Card<'t>],
    [lines, weak]: [&BTreeSet<(String, String)>; 2],
    around: &BTreeMap<&str, [i32; 2]>,
    me: [i32; 2],
) -> BTreeMap<&'t str, Cell> {
    let count = cards.len();
    let columns = columns(count);
    let rows = count.div_ceil(columns);
    let (width, height) = (
        float(columns) * f64::from(COLUMN),
        float(rows) * f64::from(ROW),
    );
    let pull: BTreeMap<&str, (f64, f64)> = around
        .iter()
        .map(|(&id, &at)| {
            let (dx, dy) = (f64::from(at[0] - me[0]), f64::from(at[1] - me[1]));
            let length = match (dx * dx + dy * dy).sqrt() {
                0.0 => 1.0,
                length => length,
            };
            (
                id,
                (
                    width / 2.0 + dx / length * width,
                    height / 2.0 + dy / length * height,
                ),
            )
        })
        .collect();
    let mut by_name: Vec<&Card<'t>> = cards.to_vec();
    by_name.sort_by(|a, b| a.name.cmp(b.name).then(a.id.cmp(b.id)));
    let index: BTreeMap<&str, usize> = by_name
        .iter()
        .enumerate()
        .map(|(index, card)| (card.id, index))
        .collect();
    let mut wires = Wires {
        cards: vec![Vec::new(); count],
        boxes: vec![Vec::new(); count],
        middle: (
            f64::from(int(columns - 1) * COLUMN + CARD_WIDTH) / 2.0,
            f64::from(int(rows.max(1) - 1) * ROW + CARD_HEIGHT) / 2.0,
        ),
    };
    let weighed = lines
        .iter()
        .map(|line| (line, DRAWN))
        .chain(weak.iter().map(|line| (line, 1.0)));
    for ((a, b), weight) in weighed {
        for (end, other) in [(a, b), (b, a)] {
            let Some(&end) = index.get(end.as_str()) else {
                continue;
            };
            if let Some(&other) = index.get(other.as_str()) {
                wires.cards[end].push((other, weight));
            } else if let Some(&toward) = pull.get(other.as_str()) {
                wires.boxes[end].push((toward, weight));
            }
        }
    }
    // The free cells, row by row.
    let mut free: Vec<Cell> = (0..rows)
        .flat_map(|row| (0..columns).map(move |column| (column, row)))
        .collect();
    let mut at = wires.placed(&mut free);
    wires.trade(&mut at, &mut free, (columns, rows));
    by_name
        .iter()
        .zip(at)
        .filter_map(|(card, at)| Some((card.id, at?)))
        .collect()
}

/// A cell of the grid: its column and its row.
type Cell = (usize, usize);

/// The middle of a card in the cell `at`, where its lines pull it from.
fn middle_of((column, row): Cell) -> (f64, f64) {
    (
        f64::from(int(column) * COLUMN + CARD_WIDTH / 2),
        f64::from(int(row) * ROW + CARD_HEIGHT / 2),
    )
}

/// What the cards of a grid are wired to, each card being its place in
/// name order.
struct Wires {
    /// For each card, the cards its lines go to, and what each line
    /// weighs.
    cards: Vec<Vec<(usize, f64)>>,
    /// For each card, where the boxes around that its lines go to pull
    /// it toward, and what each line weighs.
    boxes: Vec<Vec<((f64, f64), f64)>>,
    /// The middle of the grid.
    middle: (f64, f64),
}

/// A way to shorten the lines: a card trades cells with another, or
/// moves to a free cell, by its place among the free ones.
#[derive(Clone, Copy)]
enum Trade {
    With(usize),
    To(usize),
}

impl Wires {
    /// How long the lines of `card` are, weighed, with it in the cell
    /// `here` and each other in the cell `at` gives, one not placed yet
    /// counted as in the middle.
    fn length(&self, card: usize, here: Cell, at: impl Fn(usize) -> Option<Cell>) -> f64 {
        let here = middle_of(here);
        let to_cards: f64 = self.cards[card]
            .iter()
            .map(|&(other, weight)| weight * far(here, at(other).map_or(self.middle, middle_of)))
            .sum();
        let to_boxes: f64 = self.boxes[card]
            .iter()
            .map(|&(toward, weight)| weight * far(here, toward))
            .sum();
        to_cards + to_boxes
    }

    /// What the lines of `card` weigh: those to the cards placed `at` a
    /// cell, or, with none given, all of them.
    fn weight(&self, card: usize, at: Option<&[Option<Cell>]>) -> f64 {
        let to_cards = self.cards[card]
            .iter()
            .filter(|(other, _)| at.is_none_or(|at| at[*other].is_some()))
            .map(|&(_, weight)| weight);
        match at {
            Some(_) => to_cards.sum(),
            None => to_cards
                .chain(self.boxes[card].iter().map(|&(_, weight)| weight))
                .sum(),
        }
    }

    /// Places the cards, one at a time, each in the cell of `free` that
    /// leaves its lines shortest, and takes the cell from `free`: first
    /// the card wired most to those placed, or else the one most lines
    /// end on.
    fn placed(&self, free: &mut Vec<Cell>) -> Vec<Option<Cell>> {
        let count = self.cards.len();
        let mut at: Vec<Option<Cell>> = vec![None; count];
        for _ in 0..count {
            let mut next: Option<(usize, f64, f64)> = None;
            for card in (0..count).filter(|&card| at[card].is_none()) {
                let (placed, all) = (self.weight(card, Some(&at)), self.weight(card, None));
                if next.is_none_or(|(_, most, of_all)| {
                    placed > most || (placed >= most && all > of_all)
                }) {
                    next = Some((card, placed, all));
                }
            }
            let Some((next, ..)) = next else {
                break;
            };
            let mut best: Option<(f64, usize)> = None;
            for (index, &cell) in free.iter().enumerate() {
                // Of cells as near what it is wired to, the one nearest
                // the middle.
                let cost = self.length(next, cell, |other| at[other])
                    + far(middle_of(cell), self.middle) * 1e-3;
                if best.is_none_or(|(least, _)| cost < least - 1e-6) {
                    best = Some((cost, index));
                }
            }
            let Some((_, index)) = best else {
                break;
            };
            at[next] = Some(free.remove(index));
        }
        at
    }

    /// What the lines get shorter by as the cards `a` and `b`, `at`
    /// their cells, trade them: the line between the two stays as long.
    /// Nothing a trade is chosen for, where one of them has no cell.
    fn trading(&self, a: usize, b: usize, at: &[Option<Cell>]) -> f64 {
        let (Some(here), Some(there)) = (at[a], at[b]) else {
            return f64::NEG_INFINITY;
        };
        let now = |other: usize| at[other];
        let traded = |other: usize| match other {
            other if other == a => at[b],
            other if other == b => at[a],
            other => at[other],
        };
        let before = self.length(a, here, now) + self.length(b, there, now);
        let after = self.length(a, there, traded) + self.length(b, here, traded);
        before - after
    }

    /// Has two cards trade cells, or one move to a cell of `free`, the
    /// trade that shortens the lines most each time, while one does, on
    /// a `grid` of so many columns and rows.
    fn trade(&self, at: &mut [Option<Cell>], free: &mut [Cell], grid: Cell) {
        let count = at.len();
        let mut kept = Kept::new(self, count, grid);
        for _ in 0..count * count {
            kept.work_out(at);
            match kept.best(at, free) {
                Some((a, Trade::With(b))) => {
                    at.swap(a, b);
                    kept.moved(a);
                    kept.moved(b);
                }
                Some((a, Trade::To(index))) => {
                    if let Some(was) = at[a].replace(free[index]) {
                        free[index] = was;
                    }
                    kept.moved(a);
                }
                None => break,
            }
        }
    }
}

/// What [`Wires::trade`] keeps from one trade to the next. A trade moves
/// a card or two, and the lines of a card change only as it moves or a
/// card it is wired to does: what is kept is worked out again for those
/// alone.
struct Kept<'w> {
    wires: &'w Wires,
    /// How many columns the grid has, and how many cells.
    columns: usize,
    cells: usize,
    /// How long the lines of each card are with it in each cell, by the
    /// card and the cell.
    lengths: Vec<f64>,
    /// What the lines get shorter by as two cards trade cells, by the
    /// first of the two and the second.
    gains: Vec<f64>,
    /// For each card, what no trade of it with a card after it gains
    /// more than.
    at_most: Vec<f64>,
    /// The cards whose lines changed since what is kept of them was
    /// worked out, and whether each card is one.
    changed: Vec<usize>,
    is_changed: Vec<bool>,
    /// Whether each card has a line to itself, which is measured to the
    /// cell the card is in: the lengths kept of it do not tell what a
    /// trade of it gains.
    to_itself: Vec<bool>,
    /// Whether each card is wired to the one whose trades are worked
    /// out now.
    wired: Vec<bool>,
}

impl<'w> Kept<'w> {
    /// Nothing worked out yet, of the `count` cards of `wires` on a grid
    /// of so many columns and rows.
    fn new(wires: &'w Wires, count: usize, (columns, rows): Cell) -> Self {
        let cells = columns * rows;
        Self {
            wires,
            columns,
            cells,
            lengths: vec![0.0; count * cells],
            gains: vec![f64::NEG_INFINITY; count * count],
            at_most: vec![f64::INFINITY; count],
            changed: (0..count).collect(),
            is_changed: vec![true; count],
            to_itself: (0..count)
                .map(|card| wires.cards[card].iter().any(|&(other, _)| other == card))
                .collect(),
            wired: vec![false; count],
        }
    }

    /// How long the lines of `card` are with it in the cell `here`, as
    /// kept.
    fn length(&self, card: usize, (column, row): Cell) -> f64 {
        self.lengths[card * self.cells + row * self.columns + column]
    }

    /// What the lines get shorter by as the cards `a` and `b`, which no
    /// line joins and which have none to themselves, trade the cells
    /// they are `at`: what [`Wires::trading`] gives, of the lengths
    /// kept, as neither card's lines go to a card the trade moves.
    fn trading(&self, a: usize, b: usize, at: &[Option<Cell>]) -> f64 {
        let (Some(here), Some(there)) = (at[a], at[b]) else {
            return f64::NEG_INFINITY;
        };
        let before = self.length(a, here) + self.length(b, there);
        let after = self.length(a, there) + self.length(b, here);
        before - after
    }

    /// A trade moved `card`: its lines changed, and those of the cards
    /// wired to it.
    fn moved(&mut self, card: usize) {
        let wires = self.wires;
        let to = wires.cards[card].iter().map(|&(other, _)| other);
        for card in std::iter::once(card).chain(to) {
            if !std::mem::replace(&mut self.is_changed[card], true) {
                self.changed.push(card);
            }
        }
    }

    /// Works out what is kept of the cards whose lines changed, the
    /// cards being `at` their cells.
    fn work_out(&mut self, at: &[Option<Cell>]) {
        let (wires, count) = (self.wires, at.len());
        let changed = std::mem::take(&mut self.changed);
        for &card in &changed {
            for cell in 0..self.cells {
                let here = (cell % self.columns, cell / self.columns);
                self.lengths[card * self.cells + cell] =
                    wires.length(card, here, |other| at[other]);
            }
        }
        for &a in &changed {
            for &(other, _) in &wires.cards[a] {
                self.wired[other] = true;
            }
            for b in 0..count {
                // Two whose lines both changed are worked out once.
                if b == a || (self.is_changed[b] && b < a) {
                    continue;
                }
                let (first, second) = (a.min(b), a.max(b));
                let gain = if self.wired[b] || self.to_itself[a] || self.to_itself[b] {
                    wires.trading(first, second, at)
                } else {
                    self.trading(first, second, at)
                };
                self.gains[first * count + second] = gain;
                self.at_most[first] = self.at_most[first].max(gain);
            }
            for &(other, _) in &wires.cards[a] {
                self.wired[other] = false;
            }
        }
        for card in changed {
            self.is_changed[card] = false;
        }
    }

    /// The trade that shortens the lines most, if one does, of the cards
    /// `at` their cells with each other and to the cells of `free`: the
    /// card, and what it trades with. Of trades that gain as much, the
    /// first, by the card and then by what it trades with, a card
    /// before a free cell.
    fn best(&mut self, at: &[Option<Cell>], free: &[Cell]) -> Option<(usize, Trade)> {
        let count = at.len();
        let mut best: Option<(f64, usize, Trade)> = None;
        // What a trade has to gain more than to be chosen: nothing, or
        // what the one chosen so far gains.
        let least = |best: Option<(f64, usize, Trade)>| best.map_or(0.0, |(most, ..)| most) + 1e-6;
        for a in 0..count {
            let Some(here) = at[a] else {
                continue;
            };
            if self.at_most[a] > least(best) {
                let mut most = f64::NEG_INFINITY;
                for b in a + 1..count {
                    let gain = self.gains[a * count + b];
                    most = most.max(gain);
                    if gain > least(best) {
                        best = Some((gain, a, Trade::With(b)));
                    }
                }
                self.at_most[a] = most;
            }
            for (index, &cell) in free.iter().enumerate() {
                let gain = self.length(a, here) - self.length(a, cell);
                if gain > least(best) {
                    best = Some((gain, a, Trade::To(index)));
                }
            }
        }
        best.map(|(_, card, trade)| (card, trade))
    }
}

/// How far two points are apart.
fn far(a: (f64, f64), b: (f64, f64)) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

#[expect(
    clippy::cast_precision_loss,
    reason = "counts of the code's things, far below 2^52"
)]
fn float(count: usize) -> f64 {
    count as f64
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a whole number of columns or pixels, small and not negative"
)]
fn whole(value: f64) -> usize {
    value as usize
}
