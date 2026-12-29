use ratatui::prelude::{Color, Line, Span, Style, Stylize};
use std::ops::Range;

use crate::client::Packet;
use crate::plugins::ui::tui::theme::{
    HEADER_FG, HEX_HIGHLIGHT_BG, HEX_HIGHLIGHT_FG, MATCH_BG, MUTED, PANEL_BG, PIN_FG, focus_style,
    match_style,
};

// An array of service commands can be interleaved with other commands on
// the wire. Merge touching children, leaving gaps between unrelated records.
pub fn field_ranges(packet: &Packet, path: &str) -> Vec<Range<usize>> {
    if let Some(bits) = packet.field_bits(path) {
        return vec![bits];
    }
    let prefix = format!("{path}/");
    let mut parts: Vec<_> = packet
        .metadata
        .offsets_info
        .keys()
        .filter(|key| key.starts_with(&prefix))
        .filter_map(|key| packet.field_bits(key))
        .collect();
    parts.sort_unstable_by_key(|r| r.start);
    parts.dedup_by(|next, prev| {
        if next.start > prev.end {
            return false;
        }
        prev.end = prev.end.max(next.end);
        true
    });
    parts
}

// Ranges are sorted. Advance only past fields that ended before this byte.
fn byte_mask(ranges: &mut &[Range<usize>], bit: usize) -> u8 {
    while ranges.first().is_some_and(|r| r.end <= bit) {
        *ranges = &ranges[1..];
    }
    let mut mask = 0;
    for r in ranges.iter().take_while(|r| r.start < bit + 8) {
        let low = r.start.saturating_sub(bit);
        let high = (bit + 8).saturating_sub(r.end);
        if high < 8 {
            mask |= (u8::MAX << low) & (u8::MAX >> high);
        }
    }
    mask
}

#[derive(Default)]
pub struct Highlights<'a> {
    pub selection: &'a [Range<usize>],
    pub filters: &'a [Range<usize>],
    pub event: &'a [Range<usize>],
    pub in_match: bool,
    pub markers: bool,
}

pub fn lines(
    packet: &Packet,
    columns: usize,
    rows: Range<usize>,
    highlights: Highlights<'_>,
) -> Vec<Line<'static>> {
    let Highlights {
        mut selection,
        mut filters,
        mut event,
        in_match,
        markers,
    } = highlights;
    let on_match = in_match
        && matches!(selection, [field] if filters.iter().chain(event).any(|r| r.start <= field.start && field.end <= r.end));
    let selected = if in_match {
        focus_style()
    } else {
        Style::new()
            .fg(HEX_HIGHLIGHT_FG)
            .bg(HEX_HIGHLIGHT_BG)
            .bold()
    };
    // Keep underline exclusively for partial nibbles. Text attributes remain
    // distinct even in terminals where the accent colors look identical.
    let event_style = match_style().italic();
    let filter_style = match_style().not_bold().italic();
    let normal = Style::new().fg(Color::LightCyan);
    let mut lines = Vec::with_capacity(rows.len() * (1 + usize::from(markers)));
    // Keep absolute packet offsets, but only format rows on screen.
    for (line_idx, chunk) in packet
        .content
        .body
        .chunks(columns)
        .enumerate()
        .skip(rows.start)
        .take(rows.len())
    {
        let start = line_idx * columns;
        let mut spans = vec![Span::styled(
            format!("{start:04x}: "),
            Style::new().fg(Color::Gray).bold(),
        )];
        let mut previous = (0, 0);
        let mut labels = if markers {
            " ".repeat(spans[0].width() - 1)
        } else {
            String::new()
        };
        for (i, byte) in chunk.iter().enumerate() {
            let bit = (start + i) * 8;
            let active = byte_mask(&mut selection, bit);
            let source = byte_mask(&mut event, bit);
            let filter = byte_mask(&mut filters, bit);
            // Center one or two reasons under the digits. All three reasons
            // also use the preceding space, without shifting the next byte.
            if markers {
                labels.push_str(match (source != 0, filter != 0, active != 0) {
                    (true, true, true) => "EFS",
                    (true, true, false) => " EF",
                    (true, false, true) => " ES",
                    (false, true, true) => " FS",
                    (true, false, false) => " E ",
                    (false, true, false) => " F ",
                    (false, false, true) => " S ",
                    (false, false, false) => "   ",
                });
            }
            let mut hit = source | filter;
            if on_match {
                hit &= !active;
            }
            if i > 0 {
                let space = if previous.1 & 0x80 != 0 && hit & 1 != 0 {
                    match_style()
                } else if previous.0 & 0x80 != 0 && active & 1 != 0 {
                    selected
                } else {
                    Style::default()
                };
                spans.push(Span::styled(" ", space));
            }
            previous = (active, hit);
            // Each hex digit covers four bits. Underline a digit if only
            // some of its bits belong to the field shown in the footer.
            let digit = |mask: u8| {
                let mask = if packet.metadata.msb_first {
                    mask.reverse_bits()
                } else {
                    mask
                };
                let focus = active & mask;
                let matched = hit & mask;
                // A parent selection keeps its event visible. When adjacent
                // fields share a digit, prefer the cursor over the event.
                let (style, bits) = if focus != 0 && focus & matched == 0 {
                    (selected, focus)
                } else if matched != 0 {
                    (
                        if source & mask != 0 {
                            event_style
                        } else {
                            filter_style
                        },
                        matched,
                    )
                } else {
                    return normal;
                };
                if bits == mask {
                    style
                } else {
                    style.underlined()
                }
            };
            let high = digit(0xf0);
            let low = digit(0x0f);
            if high == low {
                spans.push(Span::styled(format!("{byte:02x}"), high));
            } else {
                spans.push(Span::styled(format!("{:x}", byte >> 4), high));
                spans.push(Span::styled(format!("{:x}", byte & 15), low));
            }
        }
        lines.push(Line::from(spans));
        if markers {
            lines.push(Line::from(labels).fg(PIN_FG).bold());
        }
    }
    lines
}

// Keep the full dump intact. For a packed scalar, also show just its bits
// shifted down to bit zero, in the bit order used by the body.
fn extracted(body: &[u8], bits: &Range<usize>, msb_first: bool) -> Option<String> {
    if bits.is_empty()
        || bits.len() > 64
        || (bits.start.is_multiple_of(8) && bits.end.is_multiple_of(8))
    {
        return None;
    }
    let slice = body.get(bits.start / 8..bits.end.div_ceil(8))?;
    let mut buffer = [0; 16];
    let word = if msb_first {
        buffer[16 - slice.len()..].copy_from_slice(slice);
        u128::from_be_bytes(buffer) >> ((8 - bits.end % 8) % 8)
    } else {
        buffer[..slice.len()].copy_from_slice(slice);
        u128::from_le_bytes(buffer) >> (bits.start % 8)
    };
    let value = word & ((1 << bits.len()) - 1);
    let mut bytes = value.to_le_bytes();
    let bytes = &mut bytes[..bits.len().div_ceil(8)];
    if msb_first {
        bytes.reverse();
    }
    let mut hex = String::new();
    for byte in bytes {
        use std::fmt::Write;
        write!(&mut hex, " {byte:02X}").unwrap();
    }
    Some(hex)
}

pub fn range_hint(
    packet: &Packet,
    path: Option<&str>,
    ranges: &[Range<usize>],
    compact: bool,
    width: usize,
) -> Option<Span<'static>> {
    let hint = match ranges {
        [] if width < 20 => Span::raw(" No bytes ").fg(MUTED),
        [] => Span::raw(" No bytes for field ").fg(MUTED),
        [bits] if compact => {
            let field = path.and_then(|p| p.rsplit('/').next()).unwrap_or_default();
            let (start, end) = (bits.start / 8, (bits.end - 1) / 8);
            let address = if start == end {
                format!("{start:04x}")
            } else {
                format!("{start:04x}–{end:04x}")
            };
            let full = Span::raw(format!(" {field} · {address} ")).fg(MATCH_BG);
            if let Some(hex) = extracted(&packet.content.body, bits, packet.metadata.msb_first) {
                let value = Span::raw(format!(" {field} · {address} →{hex} ")).fg(MATCH_BG);
                if value.width() <= width {
                    return Some(value);
                }
                let short = Span::raw(format!(" {address} →{hex} ")).fg(MATCH_BG);
                if short.width() <= width {
                    return Some(short);
                }
            }
            if full.width() <= width {
                full
            } else {
                Span::raw(format!(" {address} ")).fg(MATCH_BG)
            }
        }
        [bits] => {
            let hex = extracted(&packet.content.body, bits, packet.metadata.msb_first)?;
            let label = if width >= 11 + hex.len() {
                " Extracted"
            } else {
                " →"
            };
            Span::raw(format!("{label}{hex} ")).fg(HEADER_FG).bold()
        }
        _ => Span::raw(format!(" {} ranges ", ranges.len())).fg(HEADER_FG),
    };
    (hint.width() <= width).then_some(hint)
}

// Show the boundary bytes as conventional binary, most significant bit on
// the left. The stream can consume bits in the opposite order within a byte.
pub fn bit_hint(packet: &Packet, bits: &Range<usize>, width: u16) -> Option<Line<'static>> {
    let body = &packet.content.body;
    if bits.is_empty() || bits.end.div_ceil(8) > body.len() || width < 10 {
        return None;
    }
    let first = bits.start / 8;
    let last = (bits.end - 1) / 8;
    let unit = if bits.len() == 1 { "bit" } else { "bits" };
    let mut line = Line::from(
        Span::raw(format!(" {} {unit} ", bits.len()))
            .fg(PIN_FG)
            .bold(),
    );
    let byte = |index: usize| {
        let value = body[index];
        let mut spans = vec![Span::raw(format!(" {value:02X} ")).fg(HEADER_FG)];
        for bit in (0..8).rev() {
            let digit = Span::raw(if (value >> bit) & 1 == 1 { "1" } else { "0" });
            let offset = if packet.metadata.msb_first {
                7 - bit
            } else {
                bit
            };
            spans.push(if bits.contains(&(index * 8 + offset)) {
                digit.fg(PANEL_BG).bg(PIN_FG).bold()
            } else {
                digit.fg(MUTED)
            });
        }
        spans
    };
    let mut bytes = byte(first);
    if last != first {
        if last > first + 1 {
            bytes.push(Span::raw(" …").fg(MUTED));
        }
        bytes.extend(byte(last));
    }
    let room = (width as usize).saturating_sub(line.width() + 3);
    // On narrow terminals keep the shared byte before a fully covered one.
    if first != last && bytes.iter().map(Span::width).sum::<usize>() > room {
        if bits.start.is_multiple_of(8) {
            bytes = byte(last);
        } else if bits.end.is_multiple_of(8) {
            bytes = byte(first);
        }
    }
    if bytes.iter().map(Span::width).sum::<usize>() <= room {
        line.spans.extend(bytes);
    } else {
        let range = format!("{}–{}", bits.start, bits.end - 1);
        if range.chars().count() <= room {
            line.spans.push(Span::raw(range).fg(HEADER_FG));
        }
    }
    line.spans.push(Span::raw(" "));
    (line.width() + 2 <= width as usize).then(|| line.centered())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::MetadataValue;

    #[test]
    fn settings_hex_markers_keep_every_reason_in_packed_and_overlapping_bytes() {
        let mut packet = Packet::default();
        packet.set_body(vec![0x11, 0x22, 0xab, 0xcd, 0xef, 0x42, 0x34, 0x56]);
        let selection = [32..40, 42..45];
        let filters = [24..32, 40..43];
        let event = [16..24, 44..48];
        let view = lines(
            &packet,
            4,
            0..2,
            Highlights {
                selection: &selection,
                filters: &filters,
                event: &event,
                markers: true,
                in_match: false,
            },
        );
        assert_eq!(view[0].to_string(), "0000: 11 22 ab cd");
        assert_eq!(
            view[1].to_string(),
            ["     ", "   ", "   ", " E ", " F "].concat()
        );
        assert_eq!(view[2].to_string(), "0004: ef 42 34 56");
        assert_eq!(
            view[3].to_string(),
            ["     ", " S ", "EFS", "   ", "   "].concat()
        );
        let style = |line: usize, byte: &str| {
            let span = view[line]
                .spans
                .iter()
                .find(|span| span.content == byte)
                .unwrap();
            span.style.add_modifier
        };
        assert_ne!(style(0, "ab"), style(0, "cd"));
        assert_ne!(style(0, "ab"), style(2, "ef"));
        assert_ne!(style(0, "cd"), style(2, "ef"));
    }

    #[test]
    fn settings_hex_marker_rows_follow_wide_packet_offsets() {
        let mut packet = Packet::default();
        packet.set_body(vec![0x42; 0x10001]);
        let start = 0x10000 * 8;
        let field = start..start + 8;
        let view = lines(
            &packet,
            16,
            0x1000..0x1001,
            Highlights {
                selection: std::slice::from_ref(&field),
                markers: true,
                ..Default::default()
            },
        );
        assert_eq!(view[0].to_string(), "10000: 42");
        assert_eq!(view[1].to_string(), "       S ");
    }

    #[test]
    fn extracted_fields_exclude_adjacent_bits_at_every_alignment() {
        let body = [0x04, 0x60, 0x2f, 0x5a, 0x55, 0xd3, 0x88, 0x73, 0x91];
        assert_eq!(extracted(&body, &(2..12), false).as_deref(), Some(" 01 00"));
        assert_eq!(extracted(&body, &(18..25), false).as_deref(), Some(" 0B"));
        assert_eq!(extracted(&body, &(25..26), false).as_deref(), Some(" 01"));
        for start in 0..8 {
            for width in 1..=64 {
                let bits = start..start + width;
                if start == 0 && width % 8 == 0 {
                    assert!(extracted(&body, &bits, false).is_none());
                    assert!(extracted(&body, &bits, true).is_none());
                    continue;
                }
                for msb_first in [false, true] {
                    let mut expected = vec![0u8; width.div_ceil(8)];
                    for (i, bit) in bits.clone().enumerate() {
                        let source = if msb_first { 7 - bit % 8 } else { bit % 8 };
                        let dest = if msb_first { width - 1 - i } else { i };
                        expected[dest / 8] |= ((body[bit / 8] >> source) & 1) << (dest % 8);
                    }
                    if msb_first {
                        expected.reverse();
                    }
                    let expected: String = expected.iter().map(|b| format!(" {b:02X}")).collect();
                    assert_eq!(extracted(&body, &bits, msb_first), Some(expected));
                }
            }
        }
        assert!(extracted(&body, &(0..65), false).is_none());
        assert!(extracted(&body, &(71..73), false).is_none());
    }

    #[test]
    fn big_endian_keywords_share_a_byte_without_sharing_a_digit() {
        let mut packet = Packet::default();
        packet.set_body(vec![0x12, 0x34, 0x56]);
        packet.metadata.msb_first = true;
        for (bits, hex, digits) in [(0..12, " 01 23", "123"), (12..24, " 04 56", "456")] {
            assert_eq!(
                extracted(&packet.content.body, &bits, true).as_deref(),
                Some(hex)
            );
            let rendered = lines(
                &packet,
                16,
                0..1,
                Highlights {
                    selection: std::slice::from_ref(&bits),
                    ..Default::default()
                },
            );
            let selected: String = rendered[0]
                .spans
                .iter()
                .filter(|s| s.style.bg == Some(HEX_HIGHLIGHT_BG))
                .map(|s| s.content.trim())
                .collect();
            assert_eq!(selected, digits);
            let footer = bit_hint(&packet, &bits, 58).unwrap();
            let binary: String = footer
                .spans
                .iter()
                .filter(|s| s.style.bg == Some(PIN_FG))
                .map(|s| s.content.as_ref())
                .collect();
            assert_eq!(
                u16::from_str_radix(&binary, 2),
                u16::from_str_radix(digits, 16)
            );
        }
    }

    #[test]
    fn narrow_footer_preserves_the_shared_boundary_byte() {
        let mut packet = Packet::default();
        packet.set_body(vec![0x5b, 0xfd, 0xdf]);
        for bits in [0..11, 11..24] {
            let hint = bit_hint(&packet, &bits, 24).unwrap();
            assert!(hint.to_string().contains("FD 11111101"));
            assert!(hint.width() <= 22);
        }
    }

    #[test]
    fn interleaved_services_keep_the_other_commands_out_of_the_selection() {
        let mut packet = Packet::default();
        packet.set_body(vec![0xab, 0xcd, 0xef]);
        for (path, bits) in [
            ("no_ops/0", 0usize..5),
            ("voice/0", 5..12),
            ("no_ops/1", 12..17),
            ("no_ops/2", 17..22),
        ] {
            let offset = bits.start / 8;
            packet.metadata.offsets_info.insert(
                path.into(),
                MetadataValue {
                    offset,
                    size: bits.end.div_ceil(8) - offset,
                },
            );
            packet.metadata.bit_ranges.insert(path.into(), bits);
        }
        let parts = field_ranges(&packet, "no_ops");
        assert_eq!(parts, [0..5, 12..22]);
        let mut ranges = parts.as_slice();
        assert_eq!(byte_mask(&mut ranges, 0), 0x1f);
        assert_eq!(byte_mask(&mut ranges, 8), 0xf0);
        assert_eq!(byte_mask(&mut ranges, 16), 0x3f);
    }

    #[test]
    fn adjacent_packed_fields_partition_every_byte() {
        for split in 1..24 {
            let parts = [0..split, split..24];
            let (mut a, mut b) = parts.split_at(1);
            for bit in [0, 8, 16] {
                assert_eq!(byte_mask(&mut a, bit), !byte_mask(&mut b, bit));
            }
        }
    }
}
