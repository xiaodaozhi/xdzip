//! Frame flags, Huffman region bounds and scalefactor control streams.
use super::{
    Granule, Header, invalid, limit,
    model::{Ppm, Range},
};
use std::io::{self, Read};
use xdzip_codec_api::Cancellation;

pub(super) const LONG: [[u16; 23]; 3] = [
    [
        0, 4, 8, 12, 16, 20, 24, 30, 36, 44, 52, 62, 74, 90, 110, 134, 162, 196, 238, 288, 342,
        418, 576,
    ],
    [
        0, 4, 8, 12, 16, 20, 24, 30, 36, 42, 50, 60, 72, 88, 106, 128, 156, 190, 230, 276, 330,
        384, 576,
    ],
    [
        0, 4, 8, 12, 16, 20, 24, 30, 36, 44, 54, 66, 82, 102, 126, 156, 194, 240, 296, 364, 448,
        550, 576,
    ],
];

#[derive(Clone, Copy, Default)]
pub(super) struct FrameFlags {
    pub padding: usize,
    pub middle: usize,
}

pub(super) struct Control {
    pub channel: [Vec<Granule>; 2],
    pub flags: Vec<FrameFlags>,
}

impl Control {
    pub fn read<R: Read>(
        input: &mut Range<R>,
        header: Header,
        control: &Cancellation,
        work: &mut impl FnMut(u64) -> io::Result<()>,
    ) -> io::Result<Self> {
        let mut channel: [Vec<Granule>; 2] = Default::default();
        for target in &mut channel[..header.channels()] {
            target
                .try_reserve_exact(header.frames * 2)
                .map_err(|_| limit())?;
            target.resize(header.frames * 2, Granule::default());
        }
        let mut flags = Vec::new();
        flags
            .try_reserve_exact(header.frames)
            .map_err(|_| limit())?;
        flags.resize(header.frames, FrameFlags::default());
        work(header.frames as u64 * header.channels() as u64 * 1024)?;
        if header.source_flags & 0x80 != 0 {
            let mut runs = Ppm::new(256, 256, 1, 4096);
            run_flags(
                input,
                &mut runs,
                flags.iter_mut().map(|frame| &mut frame.padding),
                control,
            )?;
        }
        let (first, rest) = channel.split_at_mut(1);
        let first = &mut first[0];
        let second = &mut rest[0];
        if header.source_flags & 0x10 != 0 {
            let mut runs = Ppm::new(32, 32, 1, 4096);
            let mut types = Ppm::new(4, 4, 1, 32);
            let independent = header.reservoir_flags & 0x40 != 0;
            switches(input, &mut runs, &mut types, first, control)?;
            if independent && !second.is_empty() {
                switches(input, &mut runs, &mut types, second, control)?;
            } else {
                for (a, b) in first.iter().zip(second.iter_mut()) {
                    b.switched = a.switched;
                    b.window = a.window;
                }
            }
        }
        let mut gain = Ppm::new(256, 0, 0, 1);
        let mut last = 0u8;
        for item in first.iter_mut() {
            poll(control)?;
            last = last.wrapping_add(gain.read(input)? as u8);
            item.gain = last;
        }
        for (a, b) in first.iter().zip(second.iter_mut()) {
            poll(control)?;
            b.gain = a.gain.wrapping_add(gain.read(input)? as u8);
        }
        let channels = &mut channel[..header.channels()];
        let mut scales = Ppm::new(16, 16, 2, 1024);
        for granules in channels.iter_mut() {
            let offset = gain_start(granules);
            let mut previous = 0;
            scales.halve();
            for granule in granules {
                poll(control)?;
                previous = scales.contextual(input, &[gain_group(granule, offset), previous])?;
                granule.scale = previous as u8;
            }
        }
        Regions::new().read(input, header, channels, control)?;
        scalar_controls(input, header, channels, control)?;
        if header.source_flags & 0x40 != 0 {
            let mut counts = [[1; 2]; 16];
            rolling_bits(
                input,
                &mut counts,
                flags.iter_mut().map(|frame| &mut frame.middle),
                control,
            )?;
        }
        Ok(Self { channel, flags })
    }
}

fn gain_start(granules: &[Granule]) -> usize {
    let mut histogram = [0u32; 256];
    for granule in granules {
        histogram[usize::from(granule.gain)] += 1;
    }
    let mut total = 0;
    for count in &mut histogram {
        total += *count;
        *count = total;
    }
    (0..240)
        .max_by_key(|&i| histogram[i + 16] - histogram[i])
        .unwrap()
}

fn gain_group(item: &Granule, offset: usize) -> usize {
    usize::from(item.gain).saturating_sub(offset).min(15)
}

fn switches<R: Read>(
    input: &mut Range<R>,
    runs: &mut Ppm,
    types: &mut Ppm,
    granules: &mut [Granule],
    control: &Cancellation,
) -> io::Result<()> {
    let mut flags = vec![0usize; granules.len()];
    runs.shift(&[0])?;
    run_flags(input, runs, flags.iter_mut(), control)?;
    let mut previous = 3;
    for i in 0..granules.len() {
        if flags[i] == 0 {
            continue;
        }
        granules[i].switched = true;
        let context = if previous == 3 {
            1
        } else if flags.get(i + 1) == Some(&1) {
            2
        } else {
            3
        };
        previous = types.contextual(input, &[context])?;
        granules[i].window = previous as u8;
    }
    Ok(())
}

fn run_flags<'a, R: Read>(
    input: &mut Range<R>,
    runs: &mut Ppm,
    output: impl Iterator<Item = &'a mut usize>,
    control: &Cancellation,
) -> io::Result<()> {
    let mut run = runs.read(input)?;
    runs.shift(&[run])?;
    let mut bit = 0;
    for value in output {
        poll(control)?;
        let mut attempts = 0;
        while run == 0 {
            attempts += 1;
            if attempts > 64 {
                return Err(invalid());
            }
            bit ^= 1;
            run = runs.read(input)?;
            runs.shift(&[run])?;
        }
        *value = bit;
        run -= 1;
    }
    Ok(())
}

fn rolling_bits<'a, R: Read>(
    input: &mut Range<R>,
    counts: &mut [[u16; 2]; 16],
    output: impl Iterator<Item = &'a mut usize>,
    control: &Cancellation,
) -> io::Result<()> {
    let mut last = 0;
    for value in output {
        poll(control)?;
        *value = input.bit(&mut counts[last], 511, true)?;
        last = ((last << 1) | *value) & 15;
    }
    Ok(())
}

fn scalar_controls<R: Read>(
    input: &mut Range<R>,
    header: Header,
    channels: &mut [Vec<Granule>],
    control: &Cancellation,
) -> io::Result<()> {
    if header.source_flags & 4 != 0 {
        let mut sharing = Ppm::new(16, 16, 3, 4096);
        for channel in channels.iter_mut() {
            let mut last = 0;
            sharing.halve();
            for [first, second] in channel.as_chunks_mut::<2>().0 {
                poll(control)?;
                last = sharing.contextual(
                    input,
                    &[last, usize::from(first.scale), usize::from(second.scale)],
                )?;
                first.share = last as u8;
            }
        }
    }
    for (flag, pre) in [(2, true), (1, false)] {
        if header.source_flags & flag == 0 {
            continue;
        }
        let mut counts = [[1u16; 2]; 16];
        for channel in channels.iter_mut() {
            for pair in &mut counts {
                *pair = pair.map(|n| (n / 2).max(1));
            }
            let mut last = 0;
            for item in channel {
                poll(control)?;
                let next = input.bit(&mut counts[last], 511, true)?;
                if pre {
                    item.pre = next as u8;
                } else {
                    item.coarse = next as u8;
                }
                last = ((last << 1) | next) & 15;
            }
        }
    }
    if header.source_flags & 8 != 0 {
        let mut subgain = Ppm::new(8, 8, 1, 32);
        for item in channels.iter_mut().flatten().filter(|item| item.switched) {
            poll(control)?;
            for gain in &mut item.subgain {
                *gain = subgain.read(input)? as u8;
                subgain.shift(&[usize::from(*gain)])?;
            }
        }
    }
    Ok(())
}

struct Regions {
    tables: [Ppm; 3],
    region: [Ppm; 2],
    pairs: Ppm,
    quad: [[u16; 2]; 16],
}

impl Regions {
    fn new() -> Self {
        Self {
            tables: std::array::from_fn(|_| Ppm::new(32, 32, 2, 1200)),
            region: [Ppm::new(16, 23, 2, 560), Ppm::new(8, 23, 2, 560)],
            pairs: Ppm::new(289, 2, 1, 4),
            quad: [[1; 2]; 16],
        }
    }

    fn read<R: Read>(
        &mut self,
        input: &mut Range<R>,
        header: Header,
        channels: &mut [Vec<Granule>],
        control: &Cancellation,
    ) -> io::Result<()> {
        let edges = &LONG[header.rate];
        for channel in channels {
            let mut last_table = 0;
            let mut last_region = 0;
            let mut last_quad = 0;
            let offset = gain_start(channel);
            self.pairs.halve();
            self.region.iter_mut().for_each(Ppm::halve);
            for item in channel {
                poll(control)?;
                let short = item.switched && item.window == 2;
                item.big_pairs = self.pairs.contextual(input, &[usize::from(short)])? as u16;
                let end = 2 * item.big_pairs;
                let (a, b) = if item.switched {
                    last_region = 0;
                    (36, end)
                } else {
                    let band = edges[1..].partition_point(|&edge| edge <= end);
                    let r0 = self.region[0].contextual(input, &[last_region, band])?;
                    let r1 = self.region[1].contextual(input, &[r0, band])?;
                    item.region = [r0 as u8, r1 as u8];
                    last_region = r0 + 1;
                    (edges[r0 + 1], *edges.get(r0 + r1 + 2).ok_or_else(invalid)?)
                };
                item.boundaries = [a.min(end), b.min(end), end];
                let first =
                    self.tables[0].contextual(input, &[gain_group(item, offset), last_table])?;
                let second = self.tables[1].contextual(input, &[first, last_region])?;
                let third = if item.switched {
                    0
                } else {
                    self.tables[2].contextual(input, &[first, second])?
                };
                item.tables = [first as u8, second as u8, third as u8];
                last_table = first;
                let quad = input.bit(&mut self.quad[last_quad], 511, true)?;
                item.quad_table = quad as u8;
                last_quad = ((last_quad << 1) | quad) & 15;
            }
        }
        Ok(())
    }
}

pub(super) fn poll(control: &Cancellation) -> io::Result<()> {
    control.check().map_err(io::Error::other)
}
