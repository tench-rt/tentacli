# TEN version 1

All integers are unsigned and little-endian. All sizes and file offsets are in bytes. Checksums use CRC-32 (IEEE). The container treats the tag and data of each record as application-defined values.

| Section | Layout in file order |
| --- | --- |
| Header | ASCII `TEN`, version byte `01`, Unix start time in milliseconds (u64), CRC of the preceding 12 bytes (u32) |
| Block, repeated | ASCII `BLK1`, record count (u32), plain length (u32), compressed length (u32), CRC of the plain data (u32), Zstandard data |
| Index, one entry per block | First and last elapsed milliseconds (two u64), absolute block offset (u64), first zero-based record number (u64) |
| Trailer | Entry count (u32), CRC of all index entries (u32), ASCII `TEND` |

Each block expands independently to consecutive records. A record is elapsed milliseconds (u64), stream ID (u16), tag (u8), payload length (u32), then that many payload bytes. Times are nondecreasing. Equal timestamps preserve insertion order.

The writer closes a block at a 10-second boundary or before exceeding 1 MiB of plain data. A larger record gets its own block. The reader limits plain blocks to 32 MiB, compressed blocks to 33 MiB and the index to 1,048,576 entries.

`blocks_in` selects candidate blocks for a half-open time interval. Inspect individual timestamps at the edges. If the trailer is missing, the reader rebuilds the index from complete blocks and reports `recovered()`. A checksum failure in a complete block is an error.

## Tentacli session payloads

Each connection begins with a stream header. A later connection may reuse the ID after an end record. A snapshot saved during play may end with open streams.

| Tag | Payload |
| --- | --- |
| 1 · Begin | UTF-8 game label, a zero byte, then plugin data |
| 2 · Incoming | Opcode, flags (u8), framing size (u32), UTF-8 packet name prefixed by its byte length (u16), optional reader fields, remaining packet body |
| 3 · Outgoing | UTF-8 JSON of the public display packet, excluding the private serializer buffer |
| 4 · End | Empty |

The opcode begins with a kind byte. Kind 0 is empty, kinds 1–4 carry a u8, u16, u32 or u64 respectively, and kinds 5 and 6 carry UTF-8 text or raw bytes with a u16 byte length.

In an incoming packet, bit 0 marks an already expanded body. Bit 1 adds a u32 byte length and a JSON array containing the reader’s initial JSON string, byte offsets, bit ranges and MSB-first flag.

WoW (`world`) uses empty plugin data. UO (`uo-game`) stores four version bytes followed by the selected character name in UTF-8, if known. OpenArena (`openarena`) stores the protocol number (u16). Its incoming messages are reassembled and independent of the live channel before storage. See [the session module](../mod.rs) for the application codec.
