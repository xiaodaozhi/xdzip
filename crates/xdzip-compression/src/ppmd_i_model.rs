//! Adaptive probabilities, context transitions and bounded restoration for PPMd I.
use super::{BINARY_SCALE, Range};
use crate::invalid;
use crate::ppmd::{
    PpmdCapacity, PpmdWork,
    arena::{self, Address, Arena, Context, Link, State, Storage},
};
use crate::stream_io::{Input, resource};
use std::io::{self, Read};

const MAX_FREQUENCY: u8 = 124;
const RESCALED: u8 = 4;
const HIGH_SYMBOL: u8 = 8;
const HIGH_PREFIX: u8 = 16;
const BINARY_SEEDS: [u32; 8] = [
    0x3cdd, 0x1f3f, 0x59bf, 0x48f3, 0x64a1, 0x5abc, 0x6632, 0x6051,
];
const ESCAPES: [u16; 16] = [25, 14, 9, 7, 5, 5, 4, 4, 4, 3, 3, 3, 2, 2, 2, 2];
type Slot = (Address, usize);

struct SymbolChoice {
    index: usize,
    start: u32,
    frequency: u32,
}

const BUCKET: [usize; 258] = {
    let mut table = [0; 258];
    let mut index = 0;
    let mut group = 0;
    while index < table.len() {
        let end = index + if group < 5 { 1 } else { group - 4 };
        while index < end && index < table.len() {
            table[index] = group;
            index += 1;
        }
        group += 1;
    }
    table
};

#[derive(Clone, Copy)]
struct Escape {
    total: u16,
    shift: u8,
    left: u8,
}

impl Escape {
    fn new(total: u16) -> Self {
        Self {
            total,
            shift: 3,
            left: 7,
        }
    }

    fn estimate(&mut self) -> u32 {
        let estimate = self.total >> self.shift;
        self.total -= estimate;
        u32::from(estimate.max(1))
    }

    fn hit(&mut self) {
        if self.shift < 7 {
            self.left -= 1;
            if self.left == 0 {
                self.total <<= 1;
                self.left = 3 << self.shift;
                self.shift += 1;
            }
        }
    }
}

pub(super) struct Model {
    arena: Arena,
    binary: [[u16; 64]; 25],
    escapes: [[Escape; 32]; 24],
    order: u8,
    fall: u8,
    run: i32,
    last_success: bool,
    singleton_escape: u16,
    root: Address,
    current: Address,
    memory: u32,
    cutoff: bool,
    #[cfg(test)]
    pub(super) restorations: u32,
    #[cfg(test)]
    pub(super) cutoffs: u32,
}

impl Model {
    pub fn new<W: PpmdWork>(
        order: u8,
        memory: u32,
        cutoff: bool,
        work: &mut W,
    ) -> io::Result<Self> {
        let mut model = Self {
            arena: Arena::with_work(memory, PpmdCapacity::Zip, work)?,
            binary: [[0; 64]; 25],
            escapes: [[Escape::new(0); 32]; 24],
            order,
            fall: order,
            run: 0,
            last_success: false,
            singleton_escape: 0,
            root: 0,
            current: 0,
            memory,
            cutoff,
            #[cfg(test)]
            restorations: 0,
            #[cfg(test)]
            cutoffs: 0,
        };
        model.restart(work)?;
        Ok(model)
    }

    fn initial_run(&self) -> i32 {
        -i32::from(self.order.min(12)) - 1
    }

    fn restart<W: PpmdWork>(&mut self, work: &mut W) -> io::Result<()> {
        self.arena.reset(work)?;
        for (group, probabilities) in self.binary.iter_mut().enumerate() {
            let endpoint = BUCKET.partition_point(|&bucket| bucket <= group);
            for (column, probability) in probabilities.iter_mut().enumerate() {
                *probability =
                    (BINARY_SCALE - BINARY_SEEDS[column % 8] / (endpoint as u32 + 1)) as u16;
            }
        }
        for (group, escapes) in self.escapes.iter_mut().enumerate() {
            let count = BUCKET[3..].partition_point(|&bucket| bucket <= group + 3);
            escapes.fill(Escape::new((2 * count as u16 + 5) * 8));
        }
        let root = self.arena.context_slot()?.ok_or_else(invalid)?;
        let statistics = self.arena.vector(37)?.ok_or_else(invalid)?;
        self.root = root;
        self.current = root;
        self.arena.set_context(
            root,
            Context {
                suffix: 0,
                count: 256,
                total: 257,
                flags: 0,
                storage: Storage::Multiple {
                    base: statistics,
                    class: 37,
                },
            },
        )?;
        for byte in 0..256 {
            self.arena.set_state(
                root,
                byte,
                State {
                    symbol: byte as u8,
                    frequency: 1,
                    next: Link::Absent,
                },
            )?;
        }
        self.fall = self.order;
        self.run = self.initial_run();
        self.last_success = false;
        Ok(())
    }

    fn state(&self, slot: Slot) -> io::Result<State> {
        self.arena.state(slot.0, slot.1)
    }

    fn set_state(&mut self, slot: Slot, state: State) -> io::Result<()> {
        self.arena.set_state(slot.0, slot.1, state)
    }

    fn successor(&mut self, slot: Slot, next: Link) -> io::Result<()> {
        let mut state = self.state(slot)?;
        state.next = next;
        self.set_state(slot, state)
    }

    fn prefix_flag(symbol: u8) -> u8 {
        HIGH_PREFIX * u8::from(symbol >= 64)
    }

    fn symbol_flag(symbol: u8) -> u8 {
        HIGH_SYMBOL * u8::from(symbol >= 64)
    }

    fn total(context: Context) -> u32 {
        match context.storage {
            Storage::Multiple { .. } => u32::from(context.total),
            Storage::Single(state) => {
                u32::from(u16::from_le_bytes([state.symbol, state.frequency]))
            }
        }
    }

    fn adjust(&mut self, slot: Slot, amount: u8) -> io::Result<State> {
        let mut state = self.state(slot)?;
        state.frequency = state.frequency.checked_add(amount).ok_or_else(invalid)?;
        let mut context = self.arena.context(slot.0)?;
        if context.count > 1 {
            context.total = context.total.wrapping_add(u16::from(amount));
            self.arena.set_context(slot.0, context)?;
        }
        self.set_state(slot, state)?;
        Ok(state)
    }

    fn swap(&mut self, address: Address, a: usize, b: usize) -> io::Result<()> {
        let first = self.state((address, a))?;
        let second = self.state((address, b))?;
        self.set_state((address, a), second)?;
        self.set_state((address, b), first)
    }

    fn bin_indices(&self, context: Context, state: State) -> io::Result<(usize, usize)> {
        let suffix_count = self.arena.context(context.suffix)?.count;
        let band = match suffix_count {
            1 => 0,
            2 => 2,
            3..=11 => 4,
            _ => 6,
        };
        let sign = ((self.run >> 26) & 32) as usize;
        let col = usize::from(context.flags) + usize::from(self.last_success) + band + sign;
        let row = BUCKET[usize::from(state.frequency.checked_sub(1).ok_or_else(invalid)?)];
        if row >= self.binary.len() || col >= 64 {
            return Err(invalid());
        }
        Ok((row, col))
    }

    fn escape_slot(&self, context: Context, masked: u16) -> io::Result<Option<(usize, usize)>> {
        if context.count == 256 {
            return Ok(None);
        }
        let row = BUCKET[usize::from(context.count) + 1]
            .checked_sub(3)
            .ok_or_else(invalid)?;
        let support = self.arena.context(context.suffix)?.count;
        let col = usize::from(context.flags)
            + usize::from(context.total > 11 * context.count)
            + 2 * usize::from(2 * (context.count - 1) < support + masked - 2);
        if row >= self.escapes.len() || col >= 32 {
            return Err(invalid());
        }
        Ok(Some((row, col)))
    }

    fn sum_and_pick(
        &self,
        address: Address,
        count: u16,
        excluded: &[bool; 256],
        point: u32,
    ) -> io::Result<(u32, Option<SymbolChoice>)> {
        let mut sum = 0;
        let mut hit = None;
        for index in 0..usize::from(count) {
            let state = self.state((address, index))?;
            if !excluded[usize::from(state.symbol)] {
                let next = sum + u32::from(state.frequency);
                if sum <= point && point < next {
                    hit = Some(SymbolChoice {
                        index,
                        start: sum,
                        frequency: u32::from(state.frequency),
                    });
                }
                sum = next;
            }
        }
        Ok((sum, hit))
    }

    pub fn symbol<R: Read, W: PpmdWork>(
        &mut self,
        range: &mut Range,
        input: &mut Input<R>,
        work: &mut W,
    ) -> io::Result<Option<u8>> {
        let mut excluded = [false; 256];
        let mut address = self.current;
        let mut context = self.arena.context(address)?;
        if context.count == 1 {
            let state = self.state((address, 0))?;
            let (row, col) = self.bin_indices(context, state)?;
            let probability = &mut self.binary[row][col];
            let hit = range.binary(*probability)?;
            *probability -= (*probability + 32) >> 7;
            if hit {
                *probability += 128;
                range.normalize(input)?;
                self.last_success = true;
                self.run = self.run.wrapping_add(1);
                if state.frequency < 196 {
                    self.adjust((address, 0), 1)?;
                }
                self.advance((address, 0), work)?;
                return Ok(Some(state.symbol));
            }
            self.singleton_escape = ESCAPES[usize::from(*probability >> 10)];
        } else {
            let (point, unit, total) = range.count(u32::from(context.total))?;
            let (mass, hit) = self.sum_and_pick(address, context.count, &excluded, point)?;
            if let Some(SymbolChoice {
                index,
                start,
                frequency,
            }) = hit
            {
                range.select(unit, start, frequency)?;
                range.normalize(input)?;
                self.last_success = index == 0 && frequency * 2 >= u32::from(context.total);
                self.run = self.run.wrapping_add(i32::from(self.last_success));
                return self.promote((address, index), false, work).map(Some);
            }
            range.select(unit, mass, total.checked_sub(mass).ok_or_else(invalid)?)?;
        }

        self.last_success = false;
        loop {
            range.normalize(input)?;
            let masked = context.count;
            for index in 0..usize::from(masked) {
                excluded[usize::from(self.state((address, index))?.symbol)] = true;
            }
            loop {
                self.fall = self.fall.checked_add(1).ok_or_else(invalid)?;
                address = context.suffix;
                if address == 0 {
                    return Ok(None);
                }
                context = self.arena.context(address)?;
                if masked != context.count {
                    break;
                }
            }
            let (mass, _) = self.sum_and_pick(address, context.count, &excluded, u32::MAX)?;
            let slot = self.escape_slot(context, masked)?;
            let escape = slot.map_or(1, |(row, col)| self.escapes[row][col].estimate());
            let (point, unit, total) = range.count(mass + escape)?;
            if point < mass {
                let (_, hit) = self.sum_and_pick(address, context.count, &excluded, point)?;
                let SymbolChoice {
                    index,
                    start,
                    frequency,
                } = hit.ok_or_else(invalid)?;
                range.select(unit, start, frequency)?;
                range.normalize(input)?;
                if let Some((row, col)) = slot {
                    self.escapes[row][col].hit();
                }
                self.run = self.initial_run();
                return self.promote((address, index), true, work).map(Some);
            }
            range.select(unit, mass, total.checked_sub(mass).ok_or_else(invalid)?)?;
            if let Some((row, col)) = slot {
                self.escapes[row][col].total = self.escapes[row][col]
                    .total
                    .wrapping_add((mass + escape) as u16);
            }
        }
    }

    fn promote<W: PpmdWork>(
        &mut self,
        mut slot: Slot,
        escaped: bool,
        work: &mut W,
    ) -> io::Result<u8> {
        let state = self.adjust(slot, 4)?;
        let mut rescale = state.frequency > MAX_FREQUENCY;
        if !escaped && slot.1 != 0 {
            if state.frequency > self.state((slot.0, slot.1 - 1))?.frequency {
                self.swap(slot.0, slot.1, slot.1 - 1)?;
                slot.1 -= 1;
            } else {
                rescale = false;
            }
        }
        if rescale {
            self.rescale(slot)?;
            slot.1 = 0;
        }
        self.advance(slot, work)?;
        Ok(state.symbol)
    }

    fn rescale(&mut self, slot: Slot) -> io::Result<()> {
        let address = slot.0;
        let mut context = self.arena.context(address)?;
        let Storage::Multiple { base, class } = context.storage else {
            return Err(invalid());
        };
        let count = usize::from(context.count);
        let round = u8::from(self.fall != 0);
        let mut entries = [State::EMPTY; 256];
        let selected = self.state(slot)?;
        let mut escape = u32::from(context.total);
        escape = escape
            .checked_sub(u32::from(selected.frequency))
            .ok_or_else(invalid)?;
        entries[0] = State {
            frequency: (selected.frequency + 4 + round) / 2,
            ..selected
        };
        let mut used = 1;
        let mut removed = 0;
        for index in (0..count).filter(|&index| index != slot.1) {
            let mut state = self.state((address, index))?;
            escape = escape
                .checked_sub(u32::from(state.frequency))
                .ok_or_else(invalid)?;
            state.frequency = (state.frequency + round) / 2;
            if state.frequency == 0 {
                removed += 1;
                continue;
            }
            let position =
                entries[..used].partition_point(|entry| entry.frequency >= state.frequency);
            entries.copy_within(position..used, position + 1);
            entries[position] = state;
            used += 1;
        }
        escape += removed;
        context.count = used as u16;
        if used == 1 {
            let mut state = entries[0];
            let frequency = (2 * u32::from(state.frequency)).div_ceil(escape.max(1));
            state.frequency = frequency.min(u32::from(MAX_FREQUENCY / 3)) as u8;
            context.flags = context.flags & HIGH_PREFIX | Self::symbol_flag(state.symbol);
            context.storage = Storage::Single(state);
            self.arena.release(base, class)?;
            return self.arena.set_context(address, context);
        }
        let grade = arena::class(used.div_ceil(2))?;
        let base = self.arena.shrink(base, class, grade)?;
        let total = entries[..used]
            .iter()
            .map(|state| u32::from(state.frequency))
            .sum::<u32>();
        context.total = (total + escape.div_ceil(2)) as u16;
        context.flags |= RESCALED;
        context.storage = Storage::Multiple { base, class: grade };
        self.arena.set_context(address, context)?;
        for (index, state) in entries[..used].iter().enumerate() {
            self.set_state((address, index), *state)?;
        }
        Ok(())
    }

    fn advance<W: PpmdWork>(&mut self, slot: Slot, work: &mut W) -> io::Result<()> {
        if self.fall == 0
            && let Link::Context(next) = self.state(slot)?.next
        {
            self.current = next;
            return Ok(());
        }
        self.grow(slot, work)
    }

    fn learn_suffix(
        &mut self,
        context: Address,
        symbol: u8,
        binary_limit: u8,
        increment: u8,
        reorder: bool,
    ) -> io::Result<Slot> {
        let data = self.arena.context(context)?;
        let mut index = self.arena.find(context, symbol)?;
        let state = self.state((context, index))?;
        if data.count == 1 {
            if state.frequency < binary_limit {
                self.adjust((context, index), 1)?;
            }
        } else {
            if reorder
                && index > 0
                && state.frequency >= self.state((context, index - 1))?.frequency
            {
                self.swap(context, index, index - 1)?;
                index -= 1;
            }
            if state.frequency < MAX_FREQUENCY - 9 {
                self.adjust((context, index), increment)?;
            }
        }
        Ok((context, index))
    }

    fn materialize(
        &mut self,
        known: Slot,
        mut trained_suffix: Option<Slot>,
        skip_known: bool,
    ) -> io::Result<Option<Address>> {
        let state = self.state(known)?;
        let Link::Raw(raw) = state.next else {
            return Err(invalid());
        };
        let mut chain = [(0, 0); 17];
        let mut length = usize::from(!skip_known);
        chain[0] = known;
        let mut base = known.0;
        loop {
            let suffix = self.arena.context(base)?.suffix;
            if suffix == 0 {
                break;
            }
            let slot = if let Some(slot) = trained_suffix.take() {
                slot
            } else {
                let data = self.arena.context(suffix)?;
                let binary_limit = if data.count == 1 && self.arena.context(data.suffix)?.count == 1
                {
                    24
                } else {
                    0
                };
                self.learn_suffix(suffix, state.symbol, binary_limit, 1, false)?
            };
            base = suffix;
            match self.state(slot)?.next {
                Link::Raw(next) if next == raw => {
                    *chain.get_mut(length).ok_or_else(invalid)? = slot;
                    length += 1;
                }
                Link::Context(next) => {
                    base = next;
                    break;
                }
                _ => return Err(invalid()),
            }
        }
        if length == 0 {
            return Ok(Some(base));
        }
        let symbol = self.arena.history(raw)?;
        let context = self.arena.context(base)?;
        let next = self.state((base, self.arena.find(base, symbol)?))?;
        let frequency = if context.count == 1 {
            next.frequency
        } else {
            let weight = u32::from(next.frequency.checked_sub(1).ok_or_else(invalid)?);
            let remaining = u32::from(context.total)
                .checked_sub(u32::from(context.count - 1) + weight)
                .ok_or_else(invalid)?;
            if remaining == 0 {
                return Err(invalid());
            }
            let extra = if 2 * weight <= remaining {
                u32::from(5 * weight > remaining)
            } else {
                (weight + 2 * remaining - 3) / remaining
            };
            u8::try_from(1 + extra).map_err(|_| invalid())?
        };
        for &slot in chain[..length].iter().rev() {
            let Some(child) = self.arena.context_slot()? else {
                return Ok(None);
            };
            self.arena.set_context(
                child,
                Context {
                    suffix: base,
                    count: 1,
                    total: 0,
                    flags: Self::prefix_flag(state.symbol) | Self::symbol_flag(symbol),
                    storage: Storage::Single(State {
                        symbol,
                        frequency,
                        next: Link::Raw(raw + 1),
                    }),
                },
            )?;
            self.successor(slot, Link::Context(child))?;
            base = child;
        }
        Ok(Some(base))
    }

    fn backoff(
        &mut self,
        slot: Slot,
        mut trained_suffix: Option<Slot>,
        history: u32,
    ) -> io::Result<Option<Address>> {
        self.successor(slot, Link::Raw(history))?;
        self.fall = self.fall.checked_add(1).ok_or_else(invalid)?;
        let symbol = self.state(slot)?.symbol;
        let mut address = slot.0;
        let result = loop {
            let suffix = self.arena.context(address)?.suffix;
            if suffix == 0 {
                return Ok(Some(address));
            }
            address = suffix;
            let state_slot = match trained_suffix.take() {
                Some(trained) => trained,
                None => self.learn_suffix(address, symbol, 32, 2, false)?,
            };
            match self.state(state_slot)?.next {
                Link::Absent => {
                    self.successor(state_slot, Link::Raw(history))?;
                    self.fall = self.fall.checked_add(1).ok_or_else(invalid)?;
                }
                Link::Context(context) => break Some(context),
                Link::Raw(previous) if previous <= history => {
                    let created = self.materialize(state_slot, None, false)?;
                    self.successor(state_slot, created.map_or(Link::Absent, Link::Context))?;
                    break created;
                }
                Link::Raw(_) => return Err(invalid()),
            }
        };
        if self.fall == 1 && slot.0 == self.current {
            self.successor(slot, result.map_or(Link::Absent, Link::Context))?;
            self.arena.undo_history()?;
        }
        Ok(result)
    }

    fn append_state(
        &mut self,
        address: Address,
        minimum: Context,
        state: State,
        next: Link,
    ) -> io::Result<bool> {
        let mut context = self.arena.context(address)?;
        let old_count = usize::from(context.count);
        let (statistics, grade, previous_mass) = match context.storage {
            Storage::Single(initial) => {
                let Some(base) = self.arena.vector(0)? else {
                    return Ok(false);
                };
                let frequency = if initial.frequency < MAX_FREQUENCY / 4 - 1 {
                    initial.frequency * 2
                } else {
                    MAX_FREQUENCY - 4
                };
                let previous_mass = u32::from(frequency)
                    + u32::from(self.singleton_escape)
                    + u32::from(minimum.count > 3);
                context.storage = Storage::Multiple { base, class: 0 };
                self.arena.set_context(address, context)?;
                self.set_state(
                    (address, 0),
                    State {
                        frequency,
                        ..initial
                    },
                )?;
                (base, 0, previous_mass)
            }
            Storage::Multiple { base, class } => {
                let grade = arena::class((old_count + 1).div_ceil(2))?;
                let Some(base) = self.arena.expand(base, class, grade)? else {
                    return Ok(false);
                };
                let prior = u32::from(context.total)
                    + u32::from(3 * (context.count - 1) + 1 < minimum.count - 1);
                (base, grade, prior)
            }
        };
        let minimum_mass = Self::total(minimum)
            .checked_sub(u32::from(minimum.count - 1) + u32::from(state.frequency))
            .ok_or_else(invalid)?;
        let numerator = 2 * (previous_mass + 6) * u32::from(state.frequency);
        let denominator = minimum_mass + previous_mass;
        let (frequency, growth) = if numerator < 6 * denominator {
            (
                1 + u8::from(numerator > denominator) + u8::from(numerator >= 4 * denominator),
                4,
            )
        } else {
            let frequency = 4 + [9, 12, 15]
                .into_iter()
                .filter(|factor| numerator > factor * denominator)
                .count() as u8;
            (frequency, u32::from(frequency))
        };
        context.flags |= Self::symbol_flag(state.symbol);
        context.count = context
            .count
            .checked_add(1)
            .filter(|&count| count <= 256)
            .ok_or_else(invalid)?;
        context.total = (previous_mass + growth) as u16;
        context.storage = Storage::Multiple {
            base: statistics,
            class: grade,
        };
        self.arena.set_context(address, context)?;
        self.set_state(
            (address, old_count),
            State {
                symbol: state.symbol,
                frequency,
                next,
            },
        )?;
        Ok(true)
    }

    fn grow<W: PpmdWork>(&mut self, slot: Slot, work: &mut W) -> io::Result<()> {
        let state = self.state(slot)?;
        let minimum = self.arena.context(slot.0)?;
        let trained = if state.frequency < MAX_FREQUENCY / 4 && minimum.suffix != 0 {
            Some(self.learn_suffix(minimum.suffix, state.symbol, 32, 2, true)?)
        } else {
            None
        };
        if self.fall == 0 && matches!(state.next, Link::Raw(_)) {
            if let Some(next) = self.materialize(slot, trained, true)? {
                self.successor(slot, Link::Context(next))?;
                self.current = next;
                return Ok(());
            }
            self.successor(slot, Link::Absent)?;
            return self.restore(self.current, slot.0, work);
        }
        let Some(history) = self.arena.push_history(state.symbol)? else {
            return self.restore(self.current, slot.0, work);
        };
        let next = match state.next {
            Link::Raw(_) => self.materialize(slot, trained, false)?,
            Link::Context(context) => Some(context),
            Link::Absent => self.backoff(slot, trained, history)?,
        };
        let Some(next) = next else {
            return self.restore(self.current, slot.0, work);
        };
        self.fall = self.fall.checked_sub(1).ok_or_else(invalid)?;
        let suffix_link = if self.fall == 0 {
            if self.current != slot.0 {
                self.arena.undo_history()?;
            }
            Link::Context(next)
        } else {
            Link::Raw(history)
        };
        let mut address = self.current;
        for _ in 0..=self.order {
            if address == slot.0 {
                self.current = next;
                return Ok(());
            }
            if !self.append_state(address, minimum, state, suffix_link)? {
                return self.restore(address, slot.0, work);
            }
            address = self.arena.context(address)?.suffix;
        }
        Err(invalid())
    }

    fn refresh(
        &mut self,
        address: Address,
        mut context: Context,
        shrink: bool,
        scale: bool,
    ) -> io::Result<()> {
        let Storage::Multiple { base, class } = context.storage else {
            return Err(invalid());
        };
        let scale = u8::from(scale || context.total >= 1 << 15);
        if shrink {
            let grade = arena::class(usize::from(context.count).div_ceil(2))?;
            let base = self.arena.shrink(base, class, grade)?;
            context.storage = Storage::Multiple { base, class: grade };
        }
        let mut remainder = u32::from(context.total);
        let mut sum = 0;
        let mut flags = context.flags & (HIGH_PREFIX | (RESCALED * scale));
        self.arena.set_context(address, context)?;
        for index in 0..usize::from(context.count) {
            let slot = (address, index);
            let mut state = self.state(slot)?;
            remainder = remainder
                .checked_sub(u32::from(state.frequency))
                .ok_or_else(invalid)?;
            state.frequency = (state.frequency + scale) >> scale;
            sum += u32::from(state.frequency);
            flags |= Self::symbol_flag(state.symbol);
            self.set_state(slot, state)?;
        }
        context.total = (sum + ((remainder + u32::from(scale)) >> scale)) as u16;
        context.flags = flags;
        self.arena.set_context(address, context)
    }

    fn make_single(
        &mut self,
        address: Address,
        mut context: Context,
        release_to_history: bool,
    ) -> io::Result<()> {
        let Storage::Multiple { base, class } = context.storage else {
            return Err(invalid());
        };
        let mut state = self.state((address, 0))?;
        state.frequency = ((u16::from(state.frequency) + 11) >> 3) as u8;
        context.count = 1;
        context.flags = context.flags & HIGH_PREFIX | Self::symbol_flag(state.symbol);
        context.storage = Storage::Single(state);
        if release_to_history {
            self.arena.release_to_history(base, class)?;
        } else {
            self.arena.release(base, class)?;
        }
        self.arena.set_context(address, context)
    }

    fn prune<W: PpmdWork>(
        &mut self,
        address: Address,
        order: u8,
        work: &mut W,
    ) -> io::Result<bool> {
        work.checkpoint()?;
        let mut context = self.arena.context(address)?;
        let limit = order == self.order;
        match context.storage {
            Storage::Single(mut state) => {
                if let Link::Context(next) = state.next {
                    if limit || !self.prune(next, order + 1, work)? {
                        state.next = Link::Absent;
                    }
                    if state.next != Link::Absent || order <= 9 {
                        return self.set_state((address, 0), state).map(|()| true);
                    }
                }
                self.arena.release_to_history(address, 0)?;
                return Ok(false);
            }
            Storage::Multiple { base, class } => {
                let base = self.arena.move_zip_statistics(base, class)?;
                context.storage = Storage::Multiple { base, class };
                self.arena.set_context(address, context)?;
            }
        }
        let mut retained = usize::from(context.count);
        for index in (0..retained).rev() {
            let slot = (address, index);
            match self.state(slot)?.next {
                Link::Context(next) => {
                    if limit || !self.prune(next, order + 1, work)? {
                        self.successor(slot, Link::Absent)?;
                    }
                }
                Link::Raw(_) | Link::Absent => {
                    retained -= 1;
                    if order == 0 {
                        self.swap(address, index, retained)?;
                        self.successor((address, retained), Link::Absent)?;
                    } else if index != retained {
                        self.set_state(slot, self.state((address, retained))?)?;
                    }
                }
            }
        }
        if order != 0 && retained != usize::from(context.count) {
            match retained {
                0 => {
                    let Storage::Multiple { base, class } = context.storage else {
                        return Err(invalid());
                    };
                    self.arena.release(base, class)?;
                    self.arena.release_to_history(address, 0)?;
                    return Ok(false);
                }
                1 => self.make_single(address, context, false)?,
                _ => {
                    context.count = retained as u16;
                    self.refresh(
                        address,
                        context,
                        true,
                        context.total > 16 * (context.count - 1),
                    )?;
                }
            }
        }
        Ok(true)
    }

    fn restore<W: PpmdWork>(
        &mut self,
        at: Address,
        minimum: Address,
        work: &mut W,
    ) -> io::Result<()> {
        #[cfg(test)]
        {
            self.restorations += 1;
        }
        self.arena.reset_zip_history();
        if !self.cutoff {
            return self.restart(work);
        }
        let mut address = self.current;
        for _ in 0..=self.order {
            if address == at {
                break;
            }
            let mut context = self.arena.context(address)?;
            if context.count == 2 {
                self.make_single(address, context, true)?;
            } else {
                context.count = context
                    .count
                    .checked_sub(1)
                    .filter(|&count| count > 1)
                    .ok_or_else(invalid)?;
                self.refresh(address, context, true, false)?;
            }
            address = context.suffix;
        }
        if address != at {
            return Err(invalid());
        }
        for _ in 0..=self.order {
            if address == minimum {
                break;
            }
            let mut context = self.arena.context(address)?;
            if context.count == 1 {
                let mut state = self.state((address, 0))?;
                state.frequency = state.frequency.div_ceil(2);
                self.set_state((address, 0), state)?;
            } else {
                context.total = context.total.wrapping_add(4);
                if context.total > 128 + 4 * (context.count - 1) {
                    self.refresh(address, context, false, true)?;
                } else {
                    self.arena.set_context(address, context)?;
                }
            }
            address = context.suffix;
        }
        if address != minimum {
            return Err(invalid());
        }

        work.reserve_initialization(u64::from(self.memory))?;
        let mut used = self.arena.used_zip_memory(work)?;
        if used < self.memory / 2 {
            return self.restart(work);
        }
        #[cfg(test)]
        {
            self.cutoffs += 1;
        }
        loop {
            self.prune(self.root, 0, work)?;
            self.arena.expand_zip_history(work)?;
            let retained = self.arena.used_zip_memory(work)?;
            if retained <= 3 * (self.memory / 4) {
                break;
            }
            if retained >= used {
                return Err(resource());
            }
            used = retained;
            work.reserve_initialization(u64::from(self.memory))?;
        }
        self.current = self.root;
        self.fall = self.order;
        Ok(())
    }
}
