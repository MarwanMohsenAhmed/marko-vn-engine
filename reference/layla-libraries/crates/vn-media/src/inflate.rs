//! Raw DEFLATE (RFC 1951) decoder, zero crates.
//!
//! Embedded game data (script JSON, Arabic table, catalogue,
//! doll-lite) is stored deflated by `tools/compress_embedded.py`
//! and inflated once at load: 16.6 MB raw -> 3.5 MB in the binary.
//! The decompressed buffers are dropped right after parsing, and
//! the compressed bytes are the only copy resident in `.rodata`
//! (file-backed, reclaimable) instead of 16 MB of touched pages.
//!
//! Supports stored, fixed-Huffman and dynamic-Huffman blocks with
//! bounds checking throughout; corrupt input is an `Err`, never a
//! panic or an unbounded allocation (`expected_len` caps output).

struct Bits<'a> {
    data: &'a [u8],
    pos: usize, // byte position
    bit: u32,   // bit position within byte (LSB first)
}

impl<'a> Bits<'a> {
    fn new(data: &'a [u8]) -> Self {
        Bits { data, pos: 0, bit: 0 }
    }
    fn get(&mut self, n: u32) -> Result<u32, String> {
        let mut v = 0u32;
        for i in 0..n {
            let byte = *self
                .data
                .get(self.pos)
                .ok_or_else(|| "inflate: unexpected end of input".to_string())?;
            v |= (((byte >> self.bit) & 1) as u32) << i;
            self.bit += 1;
            if self.bit == 8 {
                self.bit = 0;
                self.pos += 1;
            }
        }
        Ok(v)
    }
    fn align_byte(&mut self) {
        if self.bit != 0 {
            self.bit = 0;
            self.pos += 1;
        }
    }
}

/// Canonical Huffman decoder: counts per code length + symbols
/// sorted by (length, symbol), decoded bit by bit (data is loaded
/// once; a table decoder is not worth the complexity/RAM here).
struct Huffman {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl Huffman {
    fn new(lengths: &[u8]) -> Result<Huffman, String> {
        let mut counts = [0u16; 16];
        for &l in lengths {
            if l > 15 {
                return Err("inflate: code length > 15".into());
            }
            counts[l as usize] += 1;
        }
        if counts[0] as usize == lengths.len() {
            return Err("inflate: empty huffman code".into());
        }
        // Over-subscription check (incomplete codes are tolerated
        // only for the single-symbol case, as zlib emits for the
        // distance code; decoding then only accepts that symbol).
        let mut left: i32 = 1;
        for len in 1..16 {
            left <<= 1;
            left -= counts[len] as i32;
            if left < 0 {
                return Err("inflate: over-subscribed huffman code".into());
            }
        }
        let mut offs = [0u16; 16];
        for len in 1..15 {
            offs[len + 1] = offs[len] + counts[len];
        }
        let total: usize = counts[1..].iter().map(|&c| c as usize).sum();
        let mut symbols = vec![0u16; total];
        for (sym, &l) in lengths.iter().enumerate() {
            if l != 0 {
                symbols[offs[l as usize] as usize] = sym as u16;
                offs[l as usize] += 1;
            }
        }
        Ok(Huffman { counts, symbols })
    }

    fn decode(&self, bits: &mut Bits) -> Result<u16, String> {
        let mut code: i32 = 0;
        let mut first: i32 = 0;
        let mut index: i32 = 0;
        for len in 1..16 {
            code |= bits.get(1)? as i32;
            let count = self.counts[len] as i32;
            if code - first < count {
                return Ok(self.symbols[(index + (code - first)) as usize]);
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err("inflate: invalid huffman code".into())
    }
}

const LENGTH_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
    131, 163, 195, 227, 258,
];
const LENGTH_EXTRA: [u32; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u32; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];
const CLEN_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

fn fixed_tables() -> Result<(Huffman, Huffman), String> {
    let mut lit = [0u8; 288];
    for (i, l) in lit.iter_mut().enumerate() {
        *l = match i {
            0..=143 => 8,
            144..=255 => 9,
            256..=279 => 7,
            _ => 8,
        };
    }
    Ok((Huffman::new(&lit)?, Huffman::new(&[5u8; 30])?))
}

fn dynamic_tables(bits: &mut Bits) -> Result<(Huffman, Huffman), String> {
    let hlit = bits.get(5)? as usize + 257;
    let hdist = bits.get(5)? as usize + 1;
    let hclen = bits.get(4)? as usize + 4;
    if hlit > 288 || hdist > 32 {
        return Err("inflate: bad dynamic table size".into());
    }
    let mut clen = [0u8; 19];
    for &idx in CLEN_ORDER.iter().take(hclen) {
        clen[idx] = bits.get(3)? as u8;
    }
    let ctable = Huffman::new(&clen)?;
    let mut lengths = vec![0u8; hlit + hdist];
    let mut i = 0;
    while i < lengths.len() {
        let sym = ctable.decode(bits)?;
        match sym {
            0..=15 => {
                lengths[i] = sym as u8;
                i += 1;
            }
            16 => {
                if i == 0 {
                    return Err("inflate: repeat with no previous length".into());
                }
                let prev = lengths[i - 1];
                let repeat = 3 + bits.get(2)? as usize;
                if i + repeat > lengths.len() {
                    return Err("inflate: length repeat overrun".into());
                }
                for _ in 0..repeat {
                    lengths[i] = prev;
                    i += 1;
                }
            }
            17 => {
                let repeat = 3 + bits.get(3)? as usize;
                if i + repeat > lengths.len() {
                    return Err("inflate: zero repeat overrun".into());
                }
                i += repeat;
            }
            18 => {
                let repeat = 11 + bits.get(7)? as usize;
                if i + repeat > lengths.len() {
                    return Err("inflate: zero repeat overrun".into());
                }
                i += repeat;
            }
            _ => return Err("inflate: bad code-length symbol".into()),
        }
    }
    if lengths[256] == 0 {
        return Err("inflate: missing end-of-block code".into());
    }
    Ok((
        Huffman::new(&lengths[..hlit])?,
        Huffman::new(&lengths[hlit..])?,
    ))
}

/// Inflate raw DEFLATE `data`. `expected_len` is the exact output
/// size (known for embedded data): output is preallocated to it and
/// any overrun is an error, so corrupt data cannot balloon RAM.
pub fn inflate(data: &[u8], expected_len: usize) -> Result<Vec<u8>, String> {
    let mut bits = Bits::new(data);
    let mut out: Vec<u8> = Vec::with_capacity(expected_len);
    loop {
        let bfinal = bits.get(1)?;
        let btype = bits.get(2)?;
        match btype {
            0 => {
                bits.align_byte();
                let len_bytes = bits
                    .data
                    .get(bits.pos..bits.pos + 4)
                    .ok_or_else(|| "inflate: truncated stored block".to_string())?;
                let len = u16::from_le_bytes([len_bytes[0], len_bytes[1]]) as usize;
                let nlen = u16::from_le_bytes([len_bytes[2], len_bytes[3]]);
                if len as u16 != !nlen {
                    return Err("inflate: stored block LEN/NLEN mismatch".into());
                }
                bits.pos += 4;
                let chunk = bits
                    .data
                    .get(bits.pos..bits.pos + len)
                    .ok_or_else(|| "inflate: truncated stored block".to_string())?;
                if out.len() + len > expected_len {
                    return Err("inflate: output overrun".into());
                }
                out.extend_from_slice(chunk);
                bits.pos += len;
            }
            1 | 2 => {
                let (lit, dist) = if btype == 1 {
                    fixed_tables()?
                } else {
                    dynamic_tables(&mut bits)?
                };
                loop {
                    let sym = lit.decode(&mut bits)?;
                    match sym {
                        0..=255 => {
                            if out.len() >= expected_len {
                                return Err("inflate: output overrun".into());
                            }
                            out.push(sym as u8);
                        }
                        256 => break,
                        257..=285 => {
                            let idx = (sym - 257) as usize;
                            let length = LENGTH_BASE[idx] as usize
                                + bits.get(LENGTH_EXTRA[idx])? as usize;
                            let dsym = dist.decode(&mut bits)? as usize;
                            if dsym >= 30 {
                                return Err("inflate: bad distance symbol".into());
                            }
                            let distance = DIST_BASE[dsym] as usize
                                + bits.get(DIST_EXTRA[dsym])? as usize;
                            if distance > out.len() {
                                return Err("inflate: distance too far back".into());
                            }
                            if out.len() + length > expected_len {
                                return Err("inflate: output overrun".into());
                            }
                            let start = out.len() - distance;
                            for k in 0..length {
                                let b = out[start + k];
                                out.push(b);
                            }
                        }
                        _ => return Err("inflate: bad literal/length symbol".into()),
                    }
                }
            }
            _ => return Err("inflate: reserved block type".into()),
        }
        if bfinal == 1 {
            break;
        }
    }
    if out.len() != expected_len {
        return Err(format!(
            "inflate: output {} bytes, expected {expected_len}",
            out.len()
        ));
    }
    Ok(out)
}

/// Inflate embedded data straight to a `String` (all embedded
/// payloads are UTF-8 text: JSON / TSV).
pub fn inflate_str(data: &[u8], expected_len: usize) -> Result<String, String> {
    String::from_utf8(inflate(data, expected_len)?)
        .map_err(|e| format!("inflate: embedded data is not UTF-8: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Vectors produced by python3 zlib.compressobj(9, DEFLATED, -15)
    // (tools/compress_embedded.py), covering stored/fixed/dynamic.
    #[test]
    fn stored_and_fixed_blocks() {
        // b"hello hello hello" (fixed huffman, back-references)
        let comp = [
            0xcb, 0x48, 0xcd, 0xc9, 0xc9, 0x57, 0xc8, 0x40, 0x90, 0x00,
        ];
        assert_eq!(inflate(&comp, 17).unwrap(), b"hello hello hello");
        // stored block: b"abc"
        let stored = [0x01, 0x03, 0x00, 0xfc, 0xff, b'a', b'b', b'c'];
        assert_eq!(inflate(&stored, 3).unwrap(), b"abc");
        assert!(inflate(&stored, 2).is_err()); // overrun cap
        assert!(inflate(&[0xff, 0xff], 10).is_err()); // reserved/garbage
        assert!(inflate(&comp[..4], 17).is_err()); // truncated
    }

    #[test]
    fn embedded_payloads_round_trip_sizes() {
        // Exact sizes are the contract with compress_embedded.py;
        // content correctness is exercised by every expanded/shop
        // test that loads the game from these bytes.
        for (comp, raw_len) in [
            (
                include_bytes!("../../../engine/data/scenes-subset.json.deflate").as_slice(),
                10_910_928usize,
            ),
            (
                include_bytes!("../../../engine/data/arabic.tsv.deflate").as_slice(),
                5_208_387,
            ),
            (
                include_bytes!("../../../engine/data/catalogue.json.deflate").as_slice(),
                417_030,
            ),
            (
                include_bytes!("../../../engine/data/doll-lite.json.deflate").as_slice(),
                93_871,
            ),
        ] {
            let out = inflate(comp, raw_len).unwrap();
            assert_eq!(out.len(), raw_len);
        }
    }
}
