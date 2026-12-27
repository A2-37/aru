//! DDC/CI messages, the language a monitor's own settings speak over the
//! cable, for macOS, which only offers the wire (Windows does this itself).
//! Sent to address 0x37; the first byte of each message, 0x51, says who asks
//! and is passed to macOS separately.

/// The monitor's address, and the one the computer writes from.
pub const MONITOR: u32 = 0x37;
pub const HOST: u32 = 0x51;
/// How long a reply about one setting is.
pub const REPLY: usize = 11;

fn sum(start: u8, bytes: &[u8]) -> u8 {
    bytes.iter().fold(start, |a, b| a ^ b)
}

/// "Set this to that."
pub fn set(code: u8, value: u16) -> [u8; 6] {
    let [hi, lo] = value.to_be_bytes();
    let m = [0x84, 0x03, code, hi, lo];
    [m[0], m[1], m[2], m[3], m[4], sum(0x6E ^ HOST as u8, &m)]
}

/// "What is this at?" Some monitors only answer when 0x51 is left out of the
/// checksum (`plain` false), though the standard has it in.
pub fn ask(code: u8, plain: bool) -> [u8; 4] {
    let m = [0x82, 0x01, code];
    [m[0], m[1], m[2], sum(if plain { 0x6E ^ HOST as u8 } else { 0x6E }, &m)]
}

/// (now, most) from a reply about `code`. None when it's garbled, about
/// something else, or the monitor says it has no such setting.
pub fn answer(code: u8, r: &[u8; REPLY]) -> Option<(u32, u32)> {
    let whole = r[1] == 0x88 && r[2] == 0x02 && sum(0x50, &r[..REPLY - 1]) == r[REPLY - 1];
    (whole && r[3] == 0 && r[4] == code).then(|| (u16::from_be_bytes([r[8], r[9]]).into(), u16::from_be_bytes([r[6], r[7]]).into()))
}

/// The monitor's name from the data it introduces itself with (EDID).
pub fn name(edid: &[u8]) -> Option<String> {
    let block = [54, 72, 90, 108].iter().filter_map(|&at| edid.get(at..at + 18)).find(|b| b[..5] == [0, 0, 0, 0xFC, 0])?;
    let text: String = block[5..].iter().take_while(|&&b| b != b'\n').filter(|b| (b' '..=b'~').contains(b)).map(|&b| b as char).collect();
    Some(text.trim().to_string()).filter(|t| !t.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_are_the_standards() {
        // The examples everyone's DDC tools share: brightness, asked and set to 50.
        assert_eq!(ask(0x10, true), [0x82, 0x01, 0x10, 0xAC]);
        assert_eq!(ask(0x10, false), [0x82, 0x01, 0x10, 0xFD]);
        assert_eq!(set(0x10, 50), [0x84, 0x03, 0x10, 0x00, 0x32, 0x9A]);
    }

    #[test]
    fn reads_only_a_whole_answer_to_its_own_question() {
        let mut r = [0x6E, 0x88, 0x02, 0x00, 0x10, 0x00, 0x00, 0x64, 0x00, 0x28, 0];
        r[10] = sum(0x50, &r[..10]);
        assert_eq!(answer(0x10, &r), Some((40, 100)));
        assert_eq!(answer(0x12, &r), None, "an answer about another setting");
        let mut garbled = r;
        garbled[9] = 0x29;
        assert_eq!(answer(0x10, &garbled), None);
        let mut without = r;
        without[3] = 1;
        without[10] = sum(0x50, &without[..10]);
        assert_eq!(answer(0x10, &without), None, "no such setting");
        assert_eq!(answer(0x10, &[0; REPLY]), None, "nobody there");
    }

    #[test]
    fn finds_the_name() {
        let mut edid = vec![0u8; 128];
        assert_eq!(name(&edid), None);
        edid[90..108].copy_from_slice(b"\0\0\0\xFC\0Studio 27\n   ");
        assert_eq!(name(&edid).as_deref(), Some("Studio 27"));
        assert_eq!(name(&edid[..95]), None, "cut short");
    }
}
