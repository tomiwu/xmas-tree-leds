//! The DNS logic of the captive portal. It is pure: a query goes in, an answer comes out.
//!
//! The hotspot has no internet. The DNS server answers every name with the
//! address of the controller. A phone then finds the "sign in" page.
//!
//! The functions work on byte slices. They do not allocate and they do not panic.

/// The address of the controller in hotspot mode.
pub const HOTSPOT_IP: [u8; 4] = [192, 168, 4, 1];

/// The page address that the redirect gives. It holds `HOTSPOT_IP`.
pub const PORTAL_URL: &str = "http://192.168.4.1/";

/// The largest DNS message over UDP in bytes (RFC 1035).
pub const DNS_MAX: usize = 512;

/// The time in seconds that a phone keeps an answer.
const TTL_SECONDS: u32 = 60;
const HEADER_LEN: usize = 12;
/// The size of the answer record: name pointer, type, class, TTL, length and address.
const ANSWER_LEN: usize = 16;
const TYPE_A: u16 = 1;
const CLASS_IN: u16 = 1;
/// The longest name in bytes (RFC 1035).
const NAME_MAX: usize = 255;
/// The two bytes after the name: type and class.
const QUESTION_TAIL: usize = 4;
/// The bit of the first flag byte that marks a response.
const FLAG_RESPONSE: u8 = 0x80;
/// The bits of the first flag byte that hold the opcode.
const MASK_OPCODE: u8 = 0x78;
/// The bit of the first flag byte that asks for recursion.
const FLAG_RECURSION_DESIRED: u8 = 0x01;
/// Authoritative answer in the first flag byte.
const FLAG_AUTHORITATIVE: u8 = 0x04;
/// Recursion available in the second flag byte.
const FLAG_RECURSION_AVAILABLE: u8 = 0x80;
/// The name pointer to the question name at offset 12.
const NAME_POINTER: [u8; 2] = [0xC0, 0x0C];

/// A reason to give no answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DnsError {
    /// The message is shorter than a header and one question.
    TooShort,
    /// The message is a response, or it is not a standard query.
    NotQuery,
    /// The message does not hold exactly one question.
    BadQuestionCount,
    /// The name of the question is not valid.
    BadName,
    /// The output buffer is too small.
    BufferTooSmall,
}

/// Return the length of the label at `at`. A pointer or a long label is not valid.
fn label_len(message: &[u8], at: usize) -> Result<usize, DnsError> {
    match message.get(at) {
        Some(&label) if label <= 63 => Ok(usize::from(label)),
        _ => Err(DnsError::BadName),
    }
}

/// Return the length of the name that starts at `at`, with the end byte.
fn name_len(message: &[u8], at: usize) -> Result<usize, DnsError> {
    let mut end = at;
    loop {
        let label = label_len(message, end)?;
        if label == 0 {
            return Ok(end + 1 - at);
        }
        end += label + 1;
        if end - at > NAME_MAX {
            return Err(DnsError::BadName);
        }
    }
}

/// Check the header and return the length of the question.
fn question_len(query: &[u8]) -> Result<usize, DnsError> {
    if query.len() < HEADER_LEN + 1 + QUESTION_TAIL {
        return Err(DnsError::TooShort);
    }
    if query[2] & (FLAG_RESPONSE | MASK_OPCODE) != 0 {
        return Err(DnsError::NotQuery);
    }
    if query[4..6] != [0, 1] {
        return Err(DnsError::BadQuestionCount);
    }
    let length = name_len(query, HEADER_LEN)? + QUESTION_TAIL;
    if HEADER_LEN + length > query.len() {
        return Err(DnsError::TooShort);
    }
    Ok(length)
}

fn read_u16(bytes: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([bytes[at], bytes[at + 1]])
}

/// Return true when the question asks for an IPv4 address.
fn asks_for_address(question: &[u8]) -> bool {
    let tail = question.len() - QUESTION_TAIL;
    read_u16(question, tail) == TYPE_A && read_u16(question, tail + 2) == CLASS_IN
}

/// Write the answer record after the question.
fn write_answer(out: &mut [u8], ip: [u8; 4]) {
    out[..2].copy_from_slice(&NAME_POINTER);
    out[2..4].copy_from_slice(&TYPE_A.to_be_bytes());
    out[4..6].copy_from_slice(&CLASS_IN.to_be_bytes());
    out[6..10].copy_from_slice(&TTL_SECONDS.to_be_bytes());
    out[10..12].copy_from_slice(&4u16.to_be_bytes());
    out[12..16].copy_from_slice(&ip);
}

/// Make the answer to `query`. Every name gets `ip`.
///
/// A question for an IPv4 address gets one answer record. Any other question
/// (for example IPv6) gets an empty answer, so the phone does not wait.
/// Return the number of bytes written to `out`.
pub fn answer(query: &[u8], ip: [u8; 4], out: &mut [u8]) -> Result<usize, DnsError> {
    let question = question_len(query)?;
    let with_answer = asks_for_address(&query[HEADER_LEN..HEADER_LEN + question]);
    let total = HEADER_LEN + question + if with_answer { ANSWER_LEN } else { 0 };
    let out = out.get_mut(..total).ok_or(DnsError::BufferTooSmall)?;
    out[..HEADER_LEN + question].copy_from_slice(&query[..HEADER_LEN + question]);
    out[2] = FLAG_RESPONSE | FLAG_AUTHORITATIVE | (query[2] & FLAG_RECURSION_DESIRED);
    out[3] = FLAG_RECURSION_AVAILABLE;
    out[6..12].fill(0);
    if with_answer {
        out[7] = 1;
        write_answer(&mut out[HEADER_LEN + question..], ip);
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A query for `example.com` with the type and class that the test gives.
    fn query(kind: u16, class: u16) -> std::vec::Vec<u8> {
        let mut bytes = std::vec![0x12, 0x34, 0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 0];
        bytes.extend_from_slice(b"\x07example\x03com\x00");
        bytes.extend_from_slice(&kind.to_be_bytes());
        bytes.extend_from_slice(&class.to_be_bytes());
        bytes
    }

    fn reply(query: &[u8]) -> Result<std::vec::Vec<u8>, DnsError> {
        let mut out = [0u8; DNS_MAX];
        answer(query, HOTSPOT_IP, &mut out).map(|n| out[..n].to_vec())
    }

    #[test]
    fn a_query_gets_the_hotspot_address() {
        let query = query(1, 1);
        let out = reply(&query).unwrap();
        assert_eq!(out.len(), query.len() + ANSWER_LEN);
        assert_eq!(&out[..2], &[0x12, 0x34], "the id is the same");
        assert_eq!(out[2], 0x85, "response, authoritative, recursion desired");
        assert_eq!(out[3], 0x80, "recursion available, no error");
        assert_eq!(&out[4..12], &[0, 1, 0, 1, 0, 0, 0, 0]);
        assert_eq!(
            &out[12..query.len()],
            &query[12..],
            "the question is the same"
        );
        let record = &out[query.len()..];
        assert_eq!(&record[..2], &[0xC0, 0x0C]);
        assert_eq!(&record[2..6], &[0, 1, 0, 1], "type A, class IN");
        assert_eq!(&record[6..10], &60u32.to_be_bytes());
        assert_eq!(&record[10..], &[0, 4, 192, 168, 4, 1]);
    }

    #[test]
    fn the_portal_address_holds_the_hotspot_address() {
        let [a, b, c, d] = HOTSPOT_IP;
        assert_eq!(PORTAL_URL, std::format!("http://{a}.{b}.{c}.{d}/"));
    }

    #[test]
    fn an_aaaa_query_gets_an_empty_answer() {
        let query = query(28, 1);
        let out = reply(&query).unwrap();
        assert_eq!(out.len(), query.len());
        assert_eq!(&out[6..8], &[0, 0], "no answer record");
        assert_eq!(out[2] & FLAG_RESPONSE, FLAG_RESPONSE);
        assert_eq!(out[3] & 0x0F, 0, "no error");
    }

    #[test]
    fn a_query_of_another_class_gets_an_empty_answer() {
        assert_eq!(reply(&query(1, 3)).unwrap().len(), query(1, 3).len());
    }

    #[test]
    fn the_flag_for_recursion_follows_the_query() {
        let mut query = query(1, 1);
        query[2] = 0;
        assert_eq!(reply(&query).unwrap()[2], 0x84);
    }

    #[test]
    fn extra_records_after_the_question_are_not_copied() {
        let mut query = query(1, 1);
        let plain = query.len();
        query[11] = 1;
        query.extend_from_slice(&[0, 0, 41, 16, 0, 0, 0, 0, 0, 0, 0]);
        let out = reply(&query).unwrap();
        assert_eq!(out.len(), plain + ANSWER_LEN);
        assert_eq!(&out[10..12], &[0, 0], "no additional record");
    }

    #[test]
    fn a_short_message_gives_no_answer() {
        assert_eq!(reply(&[]), Err(DnsError::TooShort));
        assert_eq!(reply(&query(1, 1)[..16]), Err(DnsError::TooShort));
        assert_eq!(reply(&query(1, 1)[..17]), Err(DnsError::BadName));
    }

    #[test]
    fn a_response_gives_no_answer() {
        let mut query = query(1, 1);
        query[2] |= 0x80;
        assert_eq!(reply(&query), Err(DnsError::NotQuery));
    }

    #[test]
    fn another_opcode_gives_no_answer() {
        let mut query = query(1, 1);
        query[2] |= 0x10;
        assert_eq!(reply(&query), Err(DnsError::NotQuery));
    }

    #[test]
    fn a_wrong_question_count_gives_no_answer() {
        for count in [0u8, 2] {
            let mut query = query(1, 1);
            query[5] = count;
            assert_eq!(reply(&query), Err(DnsError::BadQuestionCount));
        }
    }

    #[test]
    fn a_name_without_an_end_gives_no_answer() {
        let mut query = query(1, 1);
        query.truncate(query.len() - QUESTION_TAIL - 1);
        assert_eq!(reply(&query), Err(DnsError::BadName));
    }

    #[test]
    fn a_question_without_type_and_class_gives_no_answer() {
        let mut query = query(1, 1);
        query.truncate(query.len() - 2);
        assert_eq!(reply(&query), Err(DnsError::TooShort));
    }

    #[test]
    fn a_label_that_is_too_long_gives_no_answer() {
        let mut query = query(1, 1);
        query[12] = 64;
        assert_eq!(reply(&query), Err(DnsError::BadName));
    }

    #[test]
    fn a_name_that_is_too_long_gives_no_answer() {
        let mut query = std::vec![0, 0, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        for _ in 0..9 {
            query.push(32);
            query.extend_from_slice(&[b'a'; 32]);
        }
        query.extend_from_slice(&[0, 0, 1, 0, 1]);
        assert_eq!(reply(&query), Err(DnsError::BadName));
    }

    #[test]
    fn a_small_buffer_gives_an_error() {
        let query = query(1, 1);
        let mut out = [0u8; 20];
        assert_eq!(
            answer(&query, HOTSPOT_IP, &mut out),
            Err(DnsError::BufferTooSmall)
        );
    }

    #[test]
    fn random_bytes_never_panic() {
        let mut state = 0x2545_F491u32;
        let mut out = [0u8; DNS_MAX];
        for length in 0..80 {
            let mut bytes = std::vec![0u8; length];
            for byte in &mut bytes {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                *byte = (state >> 24) as u8 & if state & 1 == 0 { 0x07 } else { 0xFF };
            }
            let _ = answer(&bytes, HOTSPOT_IP, &mut out);
        }
    }
}
