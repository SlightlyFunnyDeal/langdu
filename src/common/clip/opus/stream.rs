//! The container a clip is carried in: Ogg, which is what an Opus stream
//! is wrapped in wherever it is not inside something else.
//!
//! Apart from the codec above it because it is a different format with
//! different rules - what a page is, and that every position in one is
//! counted at 48kHz however the clip was made.

use std::io::Cursor;

use ogg::writing::{PacketWriteEndInfo, PacketWriter};

use super::{CHANNELS, FRAME, FRAME_MS, PRE_SKIP};
use crate::common::clip::Mark;

/// The packets of a stream, after the two that say what it is.
pub(super) type Packets<'a> = ogg::PacketReader<Cursor<&'a [u8]>>;

/// What a stream says about itself, in the two packets before its audio.
pub(super) struct Head {
    /// The samples the encoder drew on before the first one it was given.
    pub(super) pre_skip: u16,
    /// The rate the clip was made at, and encoded at.
    pub(super) rate: u32,
    /// Where the voice was in its sentence, if the stream says.
    pub(super) marks: Vec<Mark>,
}

/// Opens a stream: what it says about itself, and the packets left to
/// read once the two that say it are past.
///
/// `None` for bytes that are not Ogg, a stream that is not Opus, or one
/// that is not the single channel a voice reads in.
pub(super) fn opened(bytes: &[u8]) -> Option<(Head, Packets<'_>)> {
    let mut packets = ogg::PacketReader::new(Cursor::new(bytes));
    let head = packets.read_packet().ok()??;
    let tags = packets.read_packet().ok()??;
    Some((read_head(&head.data, &tags.data)?, packets))
}

fn read_head(packet: &[u8], tags: &[u8]) -> Option<Head> {
    if packet.get(..HEAD_MAGIC.len())? != HEAD_MAGIC
        || packet.len() < HEAD_LEN
        || packet[CHANNEL_AT] != CHANNELS
    {
        return None;
    }
    Some(Head {
        pre_skip: u16::from_le_bytes([packet[SKIP_AT], packet[SKIP_AT + 1]]),
        rate: u32::from_le_bytes(packet[RATE_AT..RATE_AT + 4].try_into().ok()?),
        marks: read_marks(tags).unwrap_or_default(),
    })
}

/// The marks a stream's comments hold, where one of them is ours and
/// reads whole.
fn read_marks(tags: &[u8]) -> Option<Vec<Mark>> {
    let mut rest = tags.strip_prefix(TAGS_MAGIC)?;
    field(&mut rest)?;
    let (count, mut rest) = rest.split_first_chunk::<4>()?;
    let written = (0..u32::from_le_bytes(*count))
        .find_map(|_| field(&mut rest)?.strip_prefix(MARKS))
        .and_then(|marks| str::from_utf8(marks).ok())?;
    written
        .split(MARK_BREAK)
        .map(|mark| {
            let (byte, millis) = mark.split_once(MARK_AT)?;
            Some(Mark {
                byte: byte.parse().ok()?,
                millis: millis.parse().ok()?,
            })
        })
        .collect()
}

/// The next field of a comment packet, each of which says its own length,
/// leaving `rest` after it.
fn field<'a>(rest: &mut &'a [u8]) -> Option<&'a [u8]> {
    let (length, after) = rest.split_first_chunk::<4>()?;
    let (field, after) = after.split_at_checked(u32::from_le_bytes(*length) as usize)?;
    *rest = after;
    Some(field)
}

/// The packets as one stream: what the clip is, who made it, and the
/// audio, each page saying how much has been decoded by the end of it.
///
/// `spans` is how far the clip reaches in [`super::STREAM_RATE`]
/// positions, which the last page states so that a reader trims both the
/// lead-in the encoder drew on and the silence its final frame was filled
/// out with.
pub(super) fn streamed(
    packets: Vec<Vec<u8>>,
    spans: usize,
    sample_rate: u32,
    marks: &[Mark],
) -> Vec<u8> {
    let mut into = PacketWriter::new(Vec::new());
    let ends = u64::from(PRE_SKIP) + spans as u64;
    let last = packets.len().saturating_sub(1);

    let _ = into.write_packet(
        head_packet(sample_rate),
        SERIAL,
        PacketWriteEndInfo::EndPage,
        0,
    );
    let _ = into.write_packet(tags_packet(marks), SERIAL, PacketWriteEndInfo::EndPage, 0);
    for (index, packet) in packets.into_iter().enumerate() {
        // Whole frames decoded by here, the lead-in among them, so nothing
        // is added for it: the last page alone says where the sound ends.
        let through = ((index + 1) * FRAME) as u64;
        let (end, at) = if index == last {
            (PacketWriteEndInfo::EndStream, ends)
        } else if (index + 1) % PAGE_PACKETS == 0 {
            (PacketWriteEndInfo::EndPage, through.min(ends))
        } else {
            (PacketWriteEndInfo::NormalPacket, through.min(ends))
        };
        let _ = into.write_packet(packet, SERIAL, end, at);
    }
    into.into_inner()
}

/// What a clip says about itself: one channel, what the encoder drew on
/// before it, and the rate it was made at - which is what tells a reader
/// coming the other way what to ask the decoder for.
fn head_packet(sample_rate: u32) -> Vec<u8> {
    let mut packet = Vec::with_capacity(HEAD_LEN);
    packet.extend_from_slice(HEAD_MAGIC);
    packet.push(HEAD_VERSION);
    packet.push(CHANNELS);
    packet.extend_from_slice(&PRE_SKIP.to_le_bytes());
    packet.extend_from_slice(&sample_rate.to_le_bytes());
    packet.extend_from_slice(&0i16.to_le_bytes());
    packet.push(MAPPING_FAMILY);
    packet
}

/// Who made it, which the format requires, and one comment of where the
/// voice was in its sentence, if `marks` says.
fn tags_packet(marks: &[Mark]) -> Vec<u8> {
    let mut packet = Vec::with_capacity(TAGS_MAGIC.len() + VENDOR.len() + TAGS_COUNTS);
    packet.extend_from_slice(TAGS_MAGIC);
    packet.extend_from_slice(&(VENDOR.len() as u32).to_le_bytes());
    packet.extend_from_slice(VENDOR);
    packet.extend_from_slice(&u32::from(!marks.is_empty()).to_le_bytes());
    if !marks.is_empty() {
        let written: Vec<String> = marks
            .iter()
            .map(|mark| format!("{}{MARK_AT}{}", mark.byte, mark.millis))
            .collect();
        let written = written.join(&MARK_BREAK.to_string());
        packet.extend_from_slice(&((MARKS.len() + written.len()) as u32).to_le_bytes());
        packet.extend_from_slice(MARKS);
        packet.extend_from_slice(written.as_bytes());
    }
    packet
}

/// Where the last page of a stream says the decoding ends, out of however
/// much of its end is in hand.
///
/// Read off the pages themselves rather than through a reader, which
/// would want the stream from its beginning. A page begins with a mark
/// its own contents may repeat, so the last one that is a page is taken.
pub(super) fn last_granule(tail: &[u8]) -> Option<u64> {
    let mut found = None;
    for at in 0..tail.len().saturating_sub(PAGE_HEADER) {
        if tail[at..].starts_with(PAGE_MAGIC) && tail[at + PAGE_MAGIC.len()] == PAGE_VERSION {
            found = Some(u64::from_le_bytes(
                tail[at + GRANULE_AT..at + GRANULE_AT + 8].try_into().ok()?,
            ));
        }
    }
    found
}

/// How far the reach for that last page has to be: a page is at most this
/// many bytes, and one of ours is a fraction of it, so a read of this much
/// of either end holds the page there whatever a clip is.
pub const PAGE: u64 = 65_536;

/// The most packets a page carries: a second of sound, as the reference
/// tools page a stream, so a player seeking by pages reads no more than a
/// second of it to reach any point. The container would otherwise fill a
/// page to 255 packets, five seconds.
const PAGE_PACKETS: usize = 1000 / FRAME_MS;

/// What names this stream among any it might be muxed with, which for one
/// clip in a file of its own is only ever itself.
const SERIAL: u32 = 0x6c61_6e67;

const HEAD_MAGIC: &[u8] = b"OpusHead";
const TAGS_MAGIC: &[u8] = b"OpusTags";
const VENDOR: &[u8] = b"langdu";
/// The comment the marks are written in: each a byte of the sentence and
/// the millisecond the voice left it.
const MARKS: &[u8] = b"LANGDU_MARKS=";
const MARK_AT: char = ':';
const MARK_BREAK: char = ' ';
const HEAD_VERSION: u8 = 1;
const HEAD_LEN: usize = 19;
const CHANNEL_AT: usize = 9;
const SKIP_AT: usize = 10;
const RATE_AT: usize = 12;
const MAPPING_FAMILY: u8 = 0;
const TAGS_COUNTS: usize = 8;
const PAGE_MAGIC: &[u8] = b"OggS";
const PAGE_VERSION: u8 = 0;
const PAGE_HEADER: usize = 27;
const GRANULE_AT: usize = 6;

#[cfg(test)]
mod tests {
    use super::{FRAME, PAGE_PACKETS, opened, streamed};

    /// A page holds a second of sound and states how much has been decoded
    /// by its end, counted from the stream's first sample, so a player
    /// taking a stream's length from its last two pages is told the length
    /// the clip has.
    #[test]
    fn a_page_before_the_last_holds_a_second_counted_from_the_stream_s_start() {
        let packets = vec![vec![0]; 300];
        let bytes = streamed(packets, 300 * FRAME, 24_000, &[]);
        let (_, mut packets) = opened(&bytes).expect("a stream");

        let first = packets.read_packet().ok().flatten().expect("a packet");

        assert_eq!(first.absgp_page(), (PAGE_PACKETS * FRAME) as u64);
    }
}
