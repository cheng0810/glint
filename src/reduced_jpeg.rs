//! Decodes ordinary JPEGs at a half, a quarter or an eighth of their size, on several cores.
//!
//! Most of the time goes into the compressed data, whose symbols have no fixed length, so only
//! its beginning is a known place to start. A decoder that starts anywhere else reads nonsense at
//! first, but soon falls into step with the real symbols. Each core therefore starts at its own
//! place and notes where every unit begins. Its predecessor then reads on until it arrives at one
//! of those places: from there on both would read the same.
//! Anything unusual gives nothing and is left to the general decoder.

use crate::photo_loader::{set_thread_priority, thread_priority};
use slint::Rgba8Pixel;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Zeros after the data. Longer than any one block, so a block needs no checks while it is read.
const PADDING: usize = 512;
const FAST_BITS: u32 = 10;
/// The least data in bytes worth a thread of its own.
const SHORTEST: usize = 32 * 1024;
/// How many bits a guessed start may move on. Real photos fall into step long before.
const GUESSES: usize = 4096;
/// How many units are read before they are counted.
const COUNTED: usize = 256;

#[rustfmt::skip]
const ZIGZAG: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

struct Huffman {
    /// Length and symbol of every code of up to `FAST_BITS` bits. Zero means a longer one.
    fast: Vec<u16>,
    /// The first value above the codes of each length, left-aligned to 16 bits.
    limits: [u32; 17],
    offsets: [i32; 17],
    symbols: Vec<u8>,
}

impl Huffman {
    fn new(counts: &[u8], symbols: &[u8]) -> Option<Self> {
        let mut fast = vec![0; 1 << FAST_BITS];
        let (mut limits, mut offsets) = ([0; 17], [0; 17]);
        let (mut code, mut index) = (0_u32, 0_usize);
        for length in 1..=16 {
            offsets[length] = index as i32 - code as i32;
            for _ in 0..counts[length - 1] {
                if code >> length != 0 {
                    return None;
                }
                if length as u32 <= FAST_BITS {
                    let shift = FAST_BITS - length as u32;
                    let first = (code << shift) as usize;
                    let entry = (length as u16) << 8 | u16::from(symbols[index]);
                    fast[first..first + (1 << shift)].fill(entry);
                }
                code += 1;
                index += 1;
            }
            limits[length] = code << (16 - length);
            code <<= 1;
        }
        Some(Self {
            fast,
            limits,
            offsets,
            symbols: symbols.to_vec(),
        })
    }

    /// The length of the code at the top of `bits`, and its symbol.
    #[inline(always)]
    fn read(&self, bits: u64) -> Option<(u32, u8)> {
        let entry = self.fast[(bits >> (64 - FAST_BITS)) as usize];
        if entry != 0 {
            return Some((u32::from(entry >> 8), entry as u8));
        }
        let top = (bits >> 48) as u32;
        let length = (FAST_BITS as usize + 1..=16).find(|&length| top < self.limits[length])?;
        let index = (top >> (16 - length)) as i32 + self.offsets[length];
        Some((length as u32, *self.symbols.get(index as usize)?))
    }
}

/// The signed number a symbol's extra bits stand for.
#[inline(always)]
fn extend(bits: u64, size: u32) -> i32 {
    if size == 0 {
        return 0;
    }
    let value = (bits >> (64 - size)) as i32;
    if value < 1 << (size - 1) {
        value - (1 << size) + 1
    } else {
        value
    }
}

struct Component {
    across: usize,
    down: usize,
    table: [f32; 64],
    dc: usize,
    ac: usize,
    /// Pixels along the side of a block at the reduced size.
    side: usize,
}

struct Header {
    width: usize,
    height: usize,
    components: Vec<Component>,
    dc: [Option<Huffman>; 4],
    ac: [Option<Huffman>; 4],
    restart: usize,
    scan: usize,
}

fn header(bytes: &[u8]) -> Option<Header> {
    let word =
        |at: usize| Some(usize::from(*bytes.get(at)?) << 8 | usize::from(*bytes.get(at + 1)?));
    let mut tables = [None::<[f32; 64]>; 4];
    let (mut dc, mut ac) = ([const { None }; 4], [const { None }; 4]);
    let mut frame = None;
    let mut restart = 0;
    let mut at = 2;
    loop {
        while *bytes.get(at)? == 0xff && *bytes.get(at + 1)? == 0xff {
            at += 1;
        }
        if bytes[at] != 0xff {
            return None;
        }
        let (marker, length) = (bytes[at + 1], word(at + 2)?);
        let mut part = bytes.get(at + 4..at + 2 + length)?;
        at += 2 + length;
        match marker {
            0xdb => {
                while !part.is_empty() {
                    let wide = part[0] >> 4 != 0;
                    let table = tables.get_mut(usize::from(part[0] & 15))?;
                    let size = if wide { 128 } else { 64 };
                    let values = part.get(1..=size)?;
                    let mut natural = [0.; 64];
                    for (i, &place) in ZIGZAG.iter().enumerate() {
                        natural[usize::from(place)] = if wide {
                            f32::from(u16::from_be_bytes([values[2 * i], values[2 * i + 1]]))
                        } else {
                            f32::from(values[i])
                        };
                    }
                    *table = Some(natural);
                    part = &part[size + 1..];
                }
            }
            0xc4 => {
                while !part.is_empty() {
                    let counts = part.get(1..17)?;
                    let total = counts
                        .iter()
                        .map(|&count| usize::from(count))
                        .sum::<usize>();
                    let symbols = part.get(17..17 + total)?;
                    let group = if part[0] >> 4 == 0 { &mut dc } else { &mut ac };
                    *group.get_mut(usize::from(part[0] & 15))? =
                        Some(Huffman::new(counts, symbols)?);
                    part = &part[17 + total..];
                }
            }
            // Baseline and extended, with 8 bits per sample and three components.
            0xc0 | 0xc1 if part.len() == 15 && part[0] == 8 && part[5] == 3 => frame = Some(part),
            0xc0..=0xcf => return None,
            0xdd => restart = usize::from(*part.first()?) << 8 | usize::from(*part.get(1)?),
            0xda => {
                let frame = frame?;
                if part.len() != 10 || part[0] != 3 || part[7..] != [0, 63, 0] {
                    return None;
                }
                let mut components = Vec::new();
                for i in 0..3 {
                    let (spec, scan) = (&frame[6 + 3 * i..], &part[1 + 2 * i..]);
                    if spec[0] != scan[0] {
                        return None;
                    }
                    components.push(Component {
                        across: usize::from(spec[1] >> 4),
                        down: usize::from(spec[1] & 15),
                        table: tables.get(usize::from(spec[2])).copied()??,
                        dc: usize::from(scan[1] >> 4),
                        ac: usize::from(scan[1] & 15),
                        side: 0,
                    });
                }
                let word = |at: usize| usize::from(frame[at]) << 8 | usize::from(frame[at + 1]);
                let (height, width) = (word(1), word(3));
                let first = &components[0];
                let usual = [1, 2].contains(&first.across)
                    && [1, 2].contains(&first.down)
                    && components[1..].iter().all(|c| (c.across, c.down) == (1, 1));
                if !usual || width == 0 || height == 0 {
                    return None;
                }
                for c in &components {
                    dc.get(c.dc)?.as_ref()?;
                    ac.get(c.ac)?.as_ref()?;
                }
                return Some(Header {
                    width,
                    height,
                    components,
                    dc,
                    ac,
                    restart,
                    scan: at,
                });
            }
            _ => {}
        }
    }
}

/// The compressed data without its escape bytes, and where each restart interval begins in it.
fn unescape(bytes: &[u8]) -> (Vec<u8>, Vec<usize>) {
    let mut data = Vec::with_capacity(bytes.len() + PADDING);
    let mut starts = vec![0];
    let mut from = 0;
    while let Some(found) = memchr(bytes, from) {
        match bytes.get(found + 1) {
            Some(0) => {
                data.extend_from_slice(&bytes[from..=found]);
                from = found + 2;
            }
            Some(0xd0..=0xd7) => {
                data.extend_from_slice(&bytes[from..found]);
                starts.push(data.len());
                from = found + 2;
            }
            _ => {
                data.extend_from_slice(&bytes[from..found]);
                from = bytes.len();
            }
        }
    }
    data.extend_from_slice(&bytes[from..]);
    data.resize(data.len() + PADDING, 0);
    (data, starts)
}
fn memchr(bytes: &[u8], from: usize) -> Option<usize> {
    let mut at = from;
    for chunk in bytes[from..].chunks(16) {
        if chunk.iter().fold(false, |any, &b| any | (b == 0xff)) {
            return Some(at + chunk.iter().position(|&b| b == 0xff).unwrap());
        }
        at += chunk.len();
    }
    None
}

/// `[k][n]`: how much frequency k adds to pixel n along a side of a reduced block.
type Waves = [[f32; 8]; 8];
fn waves(side: usize) -> Waves {
    std::array::from_fn(|k| {
        std::array::from_fn(|n| {
            if n >= side || k >= side {
                0.
            } else if k == 0 {
                1.
            } else {
                let angle =
                    (2 * n + 1) as f32 * k as f32 * std::f32::consts::PI / (2 * side) as f32;
                std::f32::consts::SQRT_2 * angle.cos()
            }
        })
    })
}

struct Reader<'a> {
    header: &'a Header,
    data: &'a [u8],
    waves: [Waves; 9],
    /// Values one unit takes in `Run::samples`.
    unit: usize,
    /// How many more units all threads together may read. Damaged data may hold far more than the
    /// photo has, and every one takes memory.
    allowed: AtomicUsize,
    stop: &'a AtomicBool,
}

/// Units read one after another. Brightness is relative, because it is stored as differences.
#[derive(Default)]
struct Run {
    /// The bit at which each unit starts, and the last DC values before it.
    starts: Vec<(usize, [i16; 3])>,
    samples: Vec<i16>,
    end: usize,
    last: [i16; 3],
}

impl Reader<'_> {
    /// Reads one block and adds its pixels, eight times too bright to keep the fractions.
    fn block<const SIDE: usize>(
        &self,
        at: &mut usize,
        component: &Component,
        last: &mut i16,
        out: &mut [i16],
    ) -> Option<()> {
        let peek = |at: usize| {
            let bytes = &self.data[at >> 3..(at >> 3) + 8];
            u64::from_be_bytes(bytes.try_into().unwrap()) << (at & 7)
        };
        let (dc, ac) = (
            self.header.dc[component.dc].as_ref()?,
            self.header.ac[component.ac].as_ref()?,
        );
        let bits = peek(*at);
        let (length, size) = dc.read(bits)?;
        let size = u32::from(size);
        if size > 11 {
            return None;
        }
        *last = last.wrapping_add(extend(bits << length, size) as i16);
        *at += (length + size) as usize;
        let mut values = [[0_f32; SIDE]; SIDE];
        let mut rows = 0_u32;
        let mut k = 1;
        while k < 64 {
            let bits = peek(*at);
            let (length, symbol) = ac.read(bits)?;
            let (run, size) = (usize::from(symbol >> 4), u32::from(symbol & 15));
            *at += (length + size) as usize;
            if size == 0 {
                if run != 15 {
                    break;
                }
                k += 16;
                continue;
            }
            k += run;
            if k > 63 {
                return None;
            }
            let place = usize::from(ZIGZAG[k]);
            let (u, v) = (place & 7, place >> 3);
            if u < SIDE && v < SIDE {
                values[v][u] = extend(bits << length, size) as f32 * component.table[place];
                rows |= 1 << v;
            }
            k += 1;
        }
        let dc = (i32::from(*last) * component.table[0] as i32) as i16;
        if rows == 0 {
            out.fill(dc);
            return Some(());
        }
        let waves = &self.waves[SIDE];
        // Every row of frequencies into pixels, then every column.
        let mut sums = [[0_f32; SIDE]; SIDE];
        for v in (0..SIDE).filter(|v| rows >> v & 1 != 0) {
            let mut half = [0_f32; SIDE];
            for (u, &value) in values[v].iter().enumerate() {
                for n in 0..SIDE {
                    half[n] += waves[u][n] * value;
                }
            }
            for (y, sums) in sums.iter_mut().enumerate() {
                let wave = waves[v][y];
                for x in 0..SIDE {
                    sums[x] += wave * half[x];
                }
            }
        }
        for (out, sum) in out.iter_mut().zip(sums.as_flattened()) {
            *out = dc.wrapping_add(*sum as i32 as i16);
        }
        Some(())
    }

    fn unit(
        &self,
        at: &mut usize,
        last: &mut [i16; 3],
        mut out: &mut [i16],
        end: usize,
    ) -> Option<()> {
        for (component, last) in self.header.components.iter().zip(last) {
            let size = component.side * component.side;
            for _ in 0..component.across * component.down {
                if *at >= end {
                    return None;
                }
                let (block, rest) = out.split_at_mut(size);
                match component.side {
                    8 => self.block::<8>(at, component, last, block),
                    4 => self.block::<4>(at, component, last, block),
                    2 => self.block::<2>(at, component, last, block),
                    _ => self.block::<1>(at, component, last, block),
                }?;
                out = rest;
            }
        }
        Some(())
    }

    /// Whether `COUNTED` more units may be kept.
    fn allow(&self) -> bool {
        let less = |allowed: usize| allowed.checked_sub(COUNTED);
        self.allowed
            .try_update(Ordering::Relaxed, Ordering::Relaxed, less)
            .is_ok()
    }

    /// Reads units from a bit until `done`, or the end of the data. A start that is not one, which
    /// shows up as something that cannot be read, is given up for the next bit if `guess` is set.
    fn read(
        &self,
        at: usize,
        last: [i16; 3],
        end: usize,
        guess: bool,
        room: usize,
        done: impl Fn(usize, usize) -> bool,
    ) -> Run {
        let mut run = Run {
            end: at,
            last,
            starts: Vec::with_capacity(room),
            samples: Vec::with_capacity(room * self.unit),
        };
        let mut guesses = if guess { GUESSES } else { 0 };
        while !done(run.end, run.starts.len()) && !self.stop.load(Ordering::Relaxed) {
            let (mut at, mut last) = (run.end, run.last);
            let filled = run.samples.len();
            run.samples.resize(filled + self.unit, 0);
            if self
                .unit(&mut at, &mut last, &mut run.samples[filled..], end)
                .is_some()
            {
                run.starts.push((run.end, run.last));
                (run.end, run.last) = (at, last);
                if run.starts.len() % COUNTED == 0 && !self.allow() {
                    break;
                }
            } else if guesses > 0 && run.end + 8 < end {
                guesses -= 1;
                run.samples.clear();
                run.starts.clear();
                run.end += 1;
            } else {
                run.samples.truncate(filled);
                break;
            }
        }
        run
    }
}

/// Units of one run that follow each other in the photo.
struct Piece {
    run: usize,
    /// Its first unit, in the run and in the photo.
    from: usize,
    first: usize,
    /// What its brightness is relative to.
    offset: [i16; 3],
}

/// Runs a piece of work on each thread, at the priority of this one.
fn share_out<T: Send>(count: usize, work: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let priority = thread_priority();
    let work = &work;
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..count)
            .map(|i| {
                scope.spawn(move || {
                    set_thread_priority(priority);
                    work(i)
                })
            })
            .collect();
        let results = workers.into_iter().map(|worker| worker.join().unwrap());
        results.collect()
    })
}

/// A photo whose compressed data has been read, ready to be drawn.
pub(crate) struct Reduced {
    header: Header,
    reduction: usize,
    threads: usize,
    unit: usize,
    runs: Vec<Run>,
    pieces: Vec<Piece>,
}

impl Reduced {
    /// `size` is that of the whole photo, and `reduction` is 2, 4 or 8. Gives nothing once `stop`
    /// is set.
    pub(crate) fn read(
        bytes: &[u8],
        size: (u32, u32),
        reduction: usize,
        threads: usize,
        stop: &AtomicBool,
    ) -> Option<Self> {
        let mut header = header(bytes)?;
        if (header.width as u32, header.height as u32) != size {
            return None;
        }
        let (across, down) = (header.components[0].across, header.components[0].down);
        // Color is often stored at half the size, which needs less or no reduction.
        header.components[0].side = 8 / reduction;
        for component in &mut header.components[1..] {
            component.side = 8 / reduction * across.max(down);
        }
        let blocks = header.components.iter();
        let unit = blocks
            .map(|c| c.across * c.down * c.side * c.side)
            .sum::<usize>();
        let total = header.width.div_ceil(8 * across) * header.height.div_ceil(8 * down);
        let (data, starts) = unescape(&bytes[header.scan..]);
        let reader = Reader {
            header: &header,
            data: &data,
            waves: std::array::from_fn(waves),
            unit,
            allowed: AtomicUsize::new(2 * total + 64 * COUNTED),
            stop,
        };
        let (runs, pieces) = if header.restart > 0 {
            reader.intervals(&starts, total, threads)?
        } else {
            reader.guessed(total, threads)?
        };
        Some(Self {
            header,
            reduction,
            threads,
            unit,
            runs,
            pieces,
        })
    }

    pub(crate) fn size(&self) -> (u32, u32) {
        let reduced = |side: usize| side.div_ceil(self.reduction) as u32;
        (reduced(self.header.width), reduced(self.header.height))
    }

    pub(crate) fn rgb(&self) -> image::RgbImage {
        let (width, height) = self.size();
        let mut pixels = vec![Rgba8Pixel::default(); width as usize * height as usize];
        self.draw(&mut pixels);
        let mut image = image::RgbImage::new(width, height);
        for (to, from) in image.pixels_mut().zip(pixels) {
            *to = image::Rgb([from.r, from.g, from.b]);
        }
        image
    }

    /// Fills a picture of `size`.
    pub(crate) fn draw(&self, out: &mut [Rgba8Pixel]) {
        let first = &self.header.components[0];
        let columns = self.header.width.div_ceil(8 * first.across);
        let (width, height) = self.size();
        let width = width as usize;
        let rows = 8 / self.reduction * first.down;
        let share = (height as usize).div_ceil(rows).div_ceil(self.threads);
        let priority = thread_priority();
        std::thread::scope(|scope| {
            for (part, out) in out.chunks_mut(share * rows * width).enumerate() {
                scope.spawn(move || {
                    set_thread_priority(priority);
                    for (row, out) in out.chunks_mut(rows * width).enumerate() {
                        self.draw_row((part * share + row) * columns, columns, width, out);
                    }
                });
            }
        });
    }

    fn draw_row(&self, start: usize, columns: usize, width: usize, out: &mut [Rgba8Pixel]) {
        let components = &self.header.components;
        let step = 8 / self.reduction * components[0].across;
        let mut piece = self.pieces.partition_point(|piece| piece.first <= start) - 1;
        for column in 0..columns {
            let index = start + column;
            while self
                .pieces
                .get(piece + 1)
                .is_some_and(|next| next.first <= index)
            {
                piece += 1;
            }
            let Piece {
                run,
                from,
                first,
                offset,
            } = &self.pieces[piece];
            let samples = &self.runs[*run].samples[(from + index - first) * self.unit..];
            let offset = std::array::from_fn(|c| {
                (i32::from(offset[c]) * components[c].table[0] as i32) as i16
            });
            colors(
                &self.header,
                &samples[..self.unit],
                offset,
                column * step,
                width,
                out,
            );
        }
    }
}

impl Reader<'_> {
    fn end(&self) -> usize {
        (self.data.len() - PADDING) * 8
    }

    /// Reads a photo whose data says where to start again.
    fn intervals(
        &self,
        starts: &[usize],
        total: usize,
        threads: usize,
    ) -> Option<(Vec<Run>, Vec<Piece>)> {
        let restart = self.header.restart;
        if starts.len() != total.div_ceil(restart) {
            return None;
        }
        let share = starts.len().div_ceil(threads);
        let units = |i: usize| restart.min(total - i * restart);
        let runs = share_out(starts.len().div_ceil(share), |part| {
            (part * share..((part + 1) * share).min(starts.len()))
                .map(|i| {
                    let end = starts.get(i + 1).map_or(self.end(), |next| next * 8);
                    self.read(starts[i] * 8, [0; 3], end, false, units(i), |_, read| {
                        read == units(i)
                    })
                })
                .collect::<Vec<_>>()
        });
        let runs: Vec<_> = runs.into_iter().flatten().collect();
        let complete = runs
            .iter()
            .enumerate()
            .all(|(i, run)| run.starts.len() == units(i));
        let piece = |run| Piece {
            run,
            from: 0,
            first: run * restart,
            offset: [0; 3],
        };
        complete.then(|| {
            let pieces = (0..runs.len()).map(piece).collect();
            (runs, pieces)
        })
    }

    /// Reads a photo from several places that may not be the start of a unit.
    fn guessed(&self, total: usize, threads: usize) -> Option<(Vec<Run>, Vec<Piece>)> {
        let end = self.end();
        // Short pieces could end before they fall into step.
        let threads = threads.min(end / 8 / SHORTEST).max(1);
        let place = |i: usize| end / 8 * i / threads * 8;
        let room = total / threads * 5 / 4;
        let mut runs = share_out(threads, |i| {
            self.read(place(i), [0; 3], end, i > 0, room, |at, _| {
                at >= place(i + 1)
            })
        });
        let bridges = share_out(threads - 1, |i| {
            let next = &runs[i + 1].starts;
            let joined = |at| next.binary_search_by_key(&at, |start| start.0);
            let run = &runs[i];
            let run = self.read(run.end, run.last, end, false, 0, |at, _| {
                joined(at).is_ok() || at >= place(i + 2)
            });
            joined(run.end).ok().map(|unit| (run, unit))
        });
        let mut pieces = Vec::new();
        let (mut from, mut first, mut offset) = (0, 0, [0_i16; 3]);
        for (i, bridge) in bridges.into_iter().enumerate() {
            let (bridge, joined) = bridge?;
            pieces.push(Piece {
                run: i,
                from,
                first,
                offset,
            });
            first += runs[i].starts.len() - from;
            pieces.push(Piece {
                run: runs.len(),
                from: 0,
                first,
                offset,
            });
            first += bridge.starts.len();
            let theirs = runs[i + 1].starts[joined].1;
            offset = std::array::from_fn(|c| {
                offset[c]
                    .wrapping_add(bridge.last[c])
                    .wrapping_sub(theirs[c])
            });
            from = joined;
            runs.push(bridge);
        }
        pieces.push(Piece {
            run: threads - 1,
            from,
            first,
            offset,
        });
        (first + runs[threads - 1].starts.len() - from >= total).then_some((runs, pieces))
    }
}

/// Turns one unit into pixels of the photo, starting at column `left`.
#[inline(always)]
fn colors(
    header: &Header,
    samples: &[i16],
    offset: [i16; 3],
    left: usize,
    width: usize,
    out: &mut [Rgba8Pixel],
) {
    let (across, down) = (header.components[0].across, header.components[0].down);
    let side = header.components[0].side;
    let color_side = header.components[1].side;
    let (luma, color) = samples.split_at(side * side * across * down);
    let (blue, red) = color.split_at(color_side * color_side);
    // Without color at half the size in both directions, color has more pixels than needed.
    let (step_x, step_y) = (color_side / (side * across), color_side / (side * down));
    let visible = (side * across).min(width - left);
    for (y, row) in out.chunks_exact_mut(width).enumerate() {
        let (mut l, mut b, mut r) = ([0_i16; 16], [0_i16; 16], [0_i16; 16]);
        for block in 0..across {
            let from = (y / side * across + block) * side * side + y % side * side;
            l[block * side..][..side].copy_from_slice(&luma[from..][..side]);
        }
        for (plane, line) in [(blue, &mut b), (red, &mut r)] {
            if step_x == 1 && step_y == 1 {
                line[..color_side].copy_from_slice(&plane[y * color_side..][..color_side]);
            } else {
                for x in 0..side * across {
                    let mut sum = 0;
                    for v in 0..step_y {
                        for u in 0..step_x {
                            sum += i32::from(plane[(y * step_y + v) * color_side + x * step_x + u]);
                        }
                    }
                    line[x] = (sum / (step_x * step_y) as i32) as i16;
                }
            }
        }
        let mut pixels = [Rgba8Pixel::default(); 16];
        for x in 0..16 {
            // 14 bits of fraction, on top of the three of the samples.
            let l = (i32::from(l[x].wrapping_add(offset[0])) + 1028) << 14;
            let b = i32::from(b[x].wrapping_add(offset[1]));
            let r = i32::from(r[x].wrapping_add(offset[2]));
            let byte = |value: i32| (value >> 17).clamp(0, 255) as u8;
            pixels[x] = Rgba8Pixel {
                r: byte(l + 22970 * r),
                g: byte(l - 5638 * b - 11700 * r),
                b: byte(l + 29032 * b),
                a: 255,
            };
        }
        row[left..left + visible].copy_from_slice(&pixels[..visible]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ExtendedColorType, codecs::jpeg::JpegEncoder};

    fn photo(width: u32, height: u32) -> image::RgbImage {
        image::RgbImage::from_fn(width, height, |x, y| {
            // Detail everywhere, so that the data is long enough to be shared out.
            let noise =
                (x.wrapping_mul(7919) ^ y.wrapping_mul(104_729)).wrapping_mul(2_654_435_761) >> 27;
            let wave = |by: f32| (110. + 90. * (by / 90.).sin()) as u32;
            let color = [wave(x as f32), wave(y as f32), wave((x + y) as f32)];
            image::Rgb(color.map(|value| (value + noise) as u8))
        })
    }

    fn encoded(photo: &image::RgbImage) -> Vec<u8> {
        let mut bytes = Vec::new();
        JpegEncoder::new_with_quality(&mut bytes, 92)
            .encode(
                photo,
                photo.width(),
                photo.height(),
                ExtendedColorType::Rgb8,
            )
            .unwrap();
        bytes
    }

    fn drawn(
        bytes: &[u8],
        reduction: usize,
        threads: usize,
    ) -> Option<((u32, u32), Vec<Rgba8Pixel>)> {
        let size = image::ImageReader::new(std::io::Cursor::new(bytes))
            .with_guessed_format()
            .ok()?
            .into_dimensions()
            .ok()?;
        let reduced = Reduced::read(bytes, size, reduction, threads, &AtomicBool::new(false))?;
        let (width, height) = reduced.size();
        let mut out = vec![Rgba8Pixel::default(); (width * height) as usize];
        reduced.draw(&mut out);
        Some(((width, height), out))
    }

    #[test]
    fn threads_that_start_in_the_middle_change_nothing() {
        let bytes = encoded(&photo(1203, 1001));
        assert!(bytes.len() > 8 * SHORTEST);
        let alone = drawn(&bytes, 2, 1).unwrap();
        for threads in [2, 3, 5, 8] {
            assert!(
                drawn(&bytes, 2, threads).unwrap() == alone,
                "{threads} threads"
            );
        }
    }

    #[test]
    fn a_reduced_photo_looks_like_the_whole_one_made_smaller() {
        let photo = photo(1203, 1001);
        let bytes = encoded(&photo);
        for reduction in [2_u32, 4, 8] {
            let ((width, height), pixels) = drawn(&bytes, reduction as usize, 4).unwrap();
            assert_eq!(
                (width, height),
                (1203_u32.div_ceil(reduction), 1001_u32.div_ceil(reduction))
            );
            let mut apart = 0;
            for y in 0..height - 1 {
                for x in 0..width - 1 {
                    let mut sum = [0; 3];
                    for v in 0..reduction {
                        for u in 0..reduction {
                            let pixel = photo.get_pixel(x * reduction + u, y * reduction + v);
                            (0..3).for_each(|c| sum[c] += u32::from(pixel[c]));
                        }
                    }
                    let ours = pixels[(y * width + x) as usize];
                    let average = sum.map(|sum| (sum / reduction.pow(2)) as u8);
                    let ours = [ours.r, ours.g, ours.b];
                    apart += (0..3)
                        .map(|c| u32::from(ours[c].abs_diff(average[c])))
                        .sum::<u32>();
                }
            }
            let apart = apart as f32 / (3 * width * height) as f32;
            assert!(apart < 4., "1/{reduction}: {apart}");
        }
    }

    #[test]
    fn damaged_data_ends_without_a_picture_or_with_one_of_the_right_size() {
        let bytes = encoded(&photo(640, 480));
        for cut in [3, 200, 700, bytes.len() / 2, bytes.len() - 40] {
            assert!(drawn(&bytes[..cut], 2, 4).is_none(), "cut at {cut}");
        }
        // A fixed sequence, so a failure can be repeated.
        let mut random = 1_u64;
        for _ in 0..300 {
            let mut bytes = bytes.clone();
            for _ in 0..3 {
                random = random
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                let at = (random >> 33) as usize;
                // Half of them in the headers, where they do the most harm.
                let at = if at % 2 == 0 {
                    at / 2 % 700
                } else {
                    at / 2 % bytes.len()
                };
                bytes[at] = (random >> 20) as u8;
            }
            let _ = drawn(&bytes, 4, 3);
        }
    }

    /// A 6000 x 4000 photo with one code per table, followed by data of its own.
    fn crafted(color_dc: u8, ac: u8, length: usize) -> Vec<u8> {
        let mut bytes = vec![0xff, 0xd8, 0xff, 0xdb, 0, 67, 0];
        bytes.extend([1; 64]);
        bytes.extend([0xff, 0xc0, 0, 17, 8, 0x0f, 0xa0, 0x17, 0x70, 3]);
        bytes.extend([1, 0x22, 0, 2, 0x11, 0, 3, 0x11, 0]);
        for (table, symbol) in [(0, 0), (1, color_dc), (0x10, ac)] {
            bytes.extend([0xff, 0xc4, 0, 20, table, 1]);
            bytes.extend([0; 15]);
            bytes.push(symbol);
        }
        bytes.extend([0xff, 0xda, 0, 12, 3, 1, 0, 2, 0, 3, 0x10, 0, 63, 0]);
        bytes.resize(bytes.len() + length, 0);
        bytes
    }

    #[test]
    fn crafted_data_cannot_take_much_time_or_memory() {
        let stop = AtomicBool::new(false);
        let read = |bytes: &[u8]| {
            let start = std::time::Instant::now();
            let nothing = Reduced::read(bytes, (6000, 4000), 2, 6, &stop).is_none();
            (nothing, start.elapsed())
        };
        // Units of 12 bits, far more of them than the photo has.
        let (nothing, took) = read(&crafted(0, 0, 40 << 20));
        assert!(nothing && took.as_secs() < 2, "{took:?}");
        // Almost a whole unit can be read from every bit before it fails.
        let (nothing, took) = read(&crafted(15, 1, 12 << 20));
        assert!(nothing && took.as_secs() < 2, "{took:?}");
    }

    #[test]
    fn a_stopped_read_gives_nothing() {
        let bytes = encoded(&photo(640, 480));
        assert!(Reduced::read(&bytes, (640, 480), 2, 4, &AtomicBool::new(true)).is_none());
    }
}
