//! Metadata only. The caller supplies a verified, size-limited entry. No codec,
//! paths, URLs, artwork or free-form tags are loaded from the container.
use serde_json::{Value, json};
use xdzip_codec_api::Cancellation;

fn field<const N: usize>(b: &[u8], pos: usize) -> Option<[u8; N]> {
    b.get(pos..)?.get(..N)?.try_into().ok()
}
fn be(b: &[u8], pos: usize) -> Option<u32> {
    Some(u32::from_be_bytes(field(b, pos)?))
}
fn le(b: &[u8], pos: usize) -> Option<u32> {
    Some(u32::from_le_bytes(field(b, pos)?))
}
fn le16(b: &[u8], pos: usize) -> Option<u16> {
    Some(u16::from_le_bytes(field(b, pos)?))
}
fn be16(b: &[u8], pos: usize) -> Option<u16> {
    Some(u16::from_be_bytes(field(b, pos)?))
}
fn duration(units: u64, scale: u32) -> Option<u64> {
    let ms = units.checked_mul(1000)?.checked_div(u64::from(scale))?;
    (ms > 0 && ms <= i32::MAX as u64 * 1000).then_some(ms)
}
fn audio(codec: &str, rate: u32, channels: u16, bitrate: Option<u64>) -> Value {
    json!({"type":"audio","codec":codec,"rate":(1..=1_536_000).contains(&rate).then_some(rate),
        "channels":(1..=256).contains(&channels).then_some(channels),"bitrate":bitrate.filter(|n|*n>0)})
}
fn report(container: &str, ms: Option<u64>, tracks: Vec<Value>) -> Option<Value> {
    (!tracks.is_empty()).then(|| json!({"format":container,"ms":ms,"tracks":tracks}))
}

fn wave(bytes: &[u8]) -> Option<Value> {
    if bytes.get(8..12)? != b"WAVE" {
        return None;
    }
    let mut chunks = bytes.get(8..)?.get(..le(bytes, 4)? as usize)?.get(4..)?;
    let mut config = None;
    let mut data = None;
    for _ in 0..1024 {
        if chunks.is_empty() {
            break;
        }
        let size = le(chunks, 4)? as usize;
        let body = chunks.get(8..)?.get(..size)?;
        match chunks.get(..4)? {
            b"fmt " => config = Some(body),
            b"data" => data = Some(size as u64),
            _ => {}
        }
        if config.is_some() && data.is_some() {
            break;
        }
        chunks = chunks.get(8..)?.get(size + (size % 2)..)?;
    }
    let fmt = config?;
    let codec = match le16(fmt, 0)? {
        1 => "PCM",
        3 => "IEEE Float",
        6 => "G.711 A-law",
        7 => "G.711 μ-law",
        0xfffe => "WAVE Extensible",
        _ => "",
    };
    let rate = le(fmt, 4)?;
    let speed = le(fmt, 8)?;
    let track = audio(codec, rate, le16(fmt, 2)?, Some(u64::from(speed) * 8));
    report("WAV", duration(data?, speed), vec![track])
}
fn flac(bytes: &[u8]) -> Option<Value> {
    if bytes.len() < 42 || be(bytes, 4)? & 0x7fff_ffff != 34 {
        return None;
    }
    let packed = u64::from_be_bytes(field(bytes, 18)?);
    let rate = (packed >> 44) as u32;
    let channels = ((packed >> 41) & 7) as u16 + 1;
    report(
        "FLAC",
        duration(packed & 0xf_ffff_ffff, rate),
        vec![audio("FLAC", rate, channels, None)],
    )
}
fn mp3(mut bytes: &[u8], control: &Cancellation) -> Option<Value> {
    if bytes.starts_with(b"ID3") {
        let mut size = 0usize;
        for byte in bytes.get(6..10)? {
            if *byte >= 128 {
                return None;
            }
            size = (size << 7) + usize::from(*byte);
        }
        bytes = bytes.get(10 + size..)?;
    }
    if bytes.len() >= 128 && bytes[bytes.len() - 128..].starts_with(b"TAG") {
        bytes = &bytes[..bytes.len() - 128];
    }
    let size = bytes.len() as u64;
    let mut samples = 0u64;
    let mut parameters = None;
    let mut frames = 0;
    while !bytes.is_empty() {
        if frames % 256 == 0 {
            control.check().ok()?;
        }
        let header = be(bytes, 0)?;
        if header & 0xffe6_0000 != 0xffe2_0000 {
            return None;
        }
        let shift = match (header >> 19) & 3 {
            3 => 0,
            2 => 1,
            0 => 2,
            _ => return None,
        };
        let rate = [44100, 48000, 32000].get(((header >> 10) & 3) as usize)? >> shift;
        let channels = if (header >> 6) & 3 == 3 { 1 } else { 2 };
        if parameters
            .replace((rate, channels))
            .is_some_and(|p| p != (rate, channels))
        {
            return None;
        }
        let table = if shift == 0 {
            [
                0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
            ]
        } else {
            [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160]
        };
        let kbps = *table.get(((header >> 12) & 15) as usize)?;
        if kbps == 0 {
            return None;
        }
        let n = if shift == 0 { 1152 } else { 576 };
        let length = n * 125 * kbps / rate + ((header >> 9) & 1);
        bytes = bytes.get(length as usize..)?;
        samples += u64::from(n);
        frames += 1;
    }
    let (rate, channels) = parameters?;
    let bitrate = size
        .checked_mul(8 * u64::from(rate))?
        .checked_div(samples)?;
    report(
        "MP3",
        duration(samples, rate),
        vec![audio("MP3", rate, channels, Some(bitrate))],
    )
}

// Only descend the fixed movie / track / media / sample-table hierarchy.
// The shared box budget also bounds repeated scans over sibling boxes.
struct Boxes<'a> {
    left: usize,
    control: &'a Cancellation,
}
impl Boxes<'_> {
    fn next<'a>(&mut self, rest: &mut &'a [u8]) -> Option<([u8; 4], &'a [u8])> {
        self.left = self.left.checked_sub(1)?;
        self.control.check().ok()?;
        let tag = field(rest, 4)?;
        let (size, start) = match be(rest, 0)? {
            0 => (rest.len(), 8),
            1 => (
                usize::try_from(u64::from_be_bytes(field(rest, 8)?)).ok()?,
                16,
            ),
            n => (n as usize, 8),
        };
        let data = rest.get(start..size)?;
        *rest = rest.get(size..)?;
        Some((tag, data))
    }
    fn find<'a>(&mut self, mut rest: &'a [u8], want: &[u8; 4]) -> Option<&'a [u8]> {
        while !rest.is_empty() {
            let (tag, data) = self.next(&mut rest)?;
            if tag == *want {
                return Some(data);
            }
        }
        None
    }
    fn mp4(&mut self, bytes: &[u8]) -> Option<Value> {
        let mut movie = self.find(bytes, b"moov")?;
        let mut tracks = Vec::new();
        let mut ms = None;
        while !movie.is_empty() {
            let (tag, data) = self.next(&mut movie)?;
            match &tag {
                b"mvhd" => ms = media_time(data).and_then(|(ticks, scale)| duration(ticks, scale)),
                b"trak" => {
                    if tracks.len() >= 32 {
                        return None;
                    }
                    if let Some(track) = self.track(data) {
                        tracks.push(track);
                    }
                }
                _ => {}
            }
        }
        let container = match bytes.get(8..12) {
            Some(b"qt  ") => "MOV",
            Some(b"M4A ") => "M4A",
            _ => "MP4",
        };
        report(container, ms, tracks)
    }
    fn track(&mut self, trak: &[u8]) -> Option<Value> {
        let media = self.find(trak, b"mdia")?;
        let kind = self.find(media, b"hdlr")?.get(8..12)?;
        let times = self.find(media, b"mdhd").and_then(media_time);
        let info = self.find(media, b"minf")?;
        let samples = self.find(info, b"stbl")?;
        let stsd = self.find(samples, b"stsd")?;
        if be(stsd, 4)? == 0 {
            return None;
        }
        let (tag, entry) = self.next(&mut stsd.get(8..)?)?;
        let codec = match &tag {
            b"avc1" | b"avc3" => "H.264",
            b"hev1" | b"hvc1" => "H.265",
            b"av01" => "AV1",
            b"vp09" => "VP9",
            b"mp4v" => "MPEG-4",
            b"ac-3" => "AC-3",
            b"ec-3" => "E-AC-3",
            b"alac" => "ALAC",
            b"Opus" => "Opus",
            b"tx3g" => "Timed Text",
            b"wvtt" => "WebVTT",
            _ if tag.iter().all(u8::is_ascii_graphic) => std::str::from_utf8(&tag).ok()?,
            _ => "",
        };
        match kind {
            b"vide" => {
                let width = be16(entry, 24)?;
                let height = be16(entry, 26)?;
                let fps = times.and_then(|(ticks, scale)| {
                    let count = be(self.find(samples, b"stsz")?, 8)?;
                    let n = f64::from(count) * f64::from(scale) / ticks as f64;
                    (n > 0.0 && n <= 1000.0).then_some((n * 100.0).round() / 100.0)
                });
                Some(json!({"type":"video","codec":codec,"width":width,"height":height,"fps":fps}))
            }
            b"soun" => {
                let mut rate = be16(entry, 24)? as u32;
                let mut channels = be16(entry, 16)?;
                let mut name = codec;
                if &tag == b"mp4a"
                    && let Some(config) = self.find(entry.get(28..)?, b"esds").and_then(aac_config)
                {
                    (rate, channels) = config;
                    name = "AAC";
                }
                Some(audio(name, rate, channels, None))
            }
            b"text" | b"sbtl" | b"subt" | b"clcp" => Some(json!({"type":"subtitle","codec":codec})),
            _ => None,
        }
    }
}
fn media_time(header: &[u8]) -> Option<(u64, u32)> {
    match header.first()? {
        0 => {
            let n = be(header, 16)?;
            (n != u32::MAX).then_some((u64::from(n), be(header, 12)?))
        }
        1 => {
            let n = u64::from_be_bytes(field(header, 24)?);
            (n != u64::MAX).then_some((n, be(header, 20)?))
        }
        _ => None,
    }
}
fn descriptor(data: &[u8], tag: u8) -> Option<&[u8]> {
    if *data.first()? != tag {
        return None;
    }
    let mut size = 0;
    for i in 1..=4 {
        let b = *data.get(i)?;
        size = size * 128 + usize::from(b & 127);
        if b < 128 {
            return data.get(i + 1..)?.get(..size);
        }
    }
    None
}
fn aac_config(esds: &[u8]) -> Option<(u32, u16)> {
    let desc = descriptor(esds.get(4..)?, 3)?;
    if desc.get(2)? & 0xe0 != 0 {
        return None;
    }
    let decoder = descriptor(desc.get(3..)?, 4)?;
    if decoder.first() != Some(&0x40) {
        return None;
    }
    let config = be16(descriptor(decoder.get(13..)?, 5)?, 0)?;
    if !(1..=4).contains(&(config >> 11)) {
        return None;
    }
    let rate = [
        96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350,
    ]
    .get(usize::from(config >> 7 & 15))?;
    let channels = [0, 1, 2, 3, 4, 5, 6, 8].get(usize::from(config >> 3 & 15))?;
    Some((*rate, *channels))
}
pub(super) fn inspect(bytes: &[u8], control: &Cancellation) -> Result<Vec<u8>, &'static str> {
    let value = match bytes.get(..4) {
        Some(b"RIFF") => wave(bytes),
        Some(b"fLaC") => flac(bytes),
        _ if matches!(
            bytes.get(4..8),
            Some(b"ftyp" | b"moov" | b"mdat" | b"wide" | b"free")
        ) =>
        {
            Boxes {
                left: 8192,
                control,
            }
            .mp4(bytes)
        }
        _ => mp3(bytes, control),
    };
    control.check().map_err(|_| "cancelled")?;
    serde_json::to_vec(&value.ok_or("preview_unsupported")?).map_err(|_| "preview_unsupported")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn atom(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
        [&((8 + data.len()) as u32).to_be_bytes()[..], name, data].concat()
    }
    fn track(kind: &[u8; 4], codec: &[u8; 4], entry: &[u8]) -> Vec<u8> {
        let hdlr = atom(b"hdlr", &[&[0u8; 8][..], kind].concat());
        let mut time = vec![0; 20];
        time[12..16].copy_from_slice(&1000u32.to_be_bytes());
        time[16..].copy_from_slice(&2000u32.to_be_bytes());
        let mut desc = vec![0, 0, 0, 0, 0, 0, 0, 1];
        desc.extend(atom(codec, entry));
        let stbl = atom(
            b"stbl",
            &[
                atom(b"stsd", &desc),
                atom(b"stsz", &[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 60]),
            ]
            .concat(),
        );
        atom(
            b"trak",
            &atom(
                b"mdia",
                &[hdlr, atom(b"mdhd", &time), atom(b"minf", &stbl)].concat(),
            ),
        )
    }

    #[test]
    fn mp4_tracks_timing_and_limits() {
        let mut video = vec![0; 24];
        video.extend([7, 128, 4, 56]);
        let mut sound = vec![0; 28];
        sound[17] = 2;
        sound[24..26].copy_from_slice(&48000u16.to_be_bytes());
        let subtitle = track(b"subt", b"wvtt", &[]);
        let file = atom(
            b"moov",
            &[
                track(b"vide", b"avc1", &video),
                track(b"soun", b"mp4a", &sound),
                subtitle.clone(),
            ]
            .concat(),
        );
        let control = Cancellation::default();
        let value: Value = serde_json::from_slice(&inspect(&file, &control).unwrap()).unwrap();
        assert!(value["ms"].is_null());
        let tracks = value["tracks"].as_array().unwrap();
        assert_eq!(tracks.len(), 3);
        assert_eq!(tracks[0]["codec"], "H.264");
        assert_eq!(tracks[0]["width"], 1920);
        assert_eq!(tracks[0]["height"], 1080);
        assert_eq!(tracks[0]["fps"], 30.0);
        assert_eq!(tracks[1]["rate"], 48000);
        assert_eq!(tracks[1]["channels"], 2);
        assert_eq!(tracks[2]["type"], "subtitle");
        for i in 0..file.len() {
            assert!(inspect(&file[..i], &control).is_err());
        }
        assert!(inspect(&atom(b"moov", &subtitle.repeat(33)), &control).is_err());
        assert!(
            inspect(
                &[
                    0, 0, 0, 1, b'm', b'o', b'o', b'v', 255, 255, 255, 255, 255, 255, 255, 255
                ],
                &control
            )
            .is_err()
        );
        control.cancel();
        assert_eq!(inspect(&file, &control).unwrap_err(), "cancelled");
    }
    #[test]
    fn audio_headers_and_dispatch() {
        let mut file = vec![0; 42];
        file[..8].copy_from_slice(b"fLaC\x80\0\0\x22");
        file[18..26].copy_from_slice(&((44100u64 << 44) | (1 << 41) | 88200).to_be_bytes());
        let fl = flac(&file).unwrap();
        assert_eq!(fl["ms"], 2000);
        assert_eq!(fl["tracks"][0]["channels"], 2);
        let mut frame = vec![0; 417];
        frame[..4].copy_from_slice(&[255, 251, 144, 0]);
        let m = mp3(&frame.repeat(100), &Cancellation::default()).unwrap();
        assert_eq!(m["ms"], 2612);
        assert_eq!(m["tracks"][0]["rate"], 44100);
        let mut es = vec![0, 0, 0, 0, 3, 22, 0, 0, 0, 4, 17, 64];
        es.extend([0; 12]);
        es.extend([5, 2, 0x12, 0x08]);
        assert_eq!(aac_config(&es), Some((44100, 1)));
        for name in [
            "a.TTF", "a.otf", "b.m4a", "b.m4v", "b.MOV", "a.mp4", "a.flac", "b.mp3", "b.wav",
        ] {
            assert!(super::super::inspector_kind(name) > 12);
            assert_eq!(super::super::viewer_image_kind(name), 0);
            assert!(!super::super::supports_name(name));
        }
    }
}
