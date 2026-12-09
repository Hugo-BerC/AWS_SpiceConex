//! Connectivity check preset (backlog B2, ADR-0015): validated rows of host and port, one base64
//! data literal, the fixed script and the closed output grammar. No I/O.
//!
//! The only way user text reaches a command is `encode_payload` -> base64 -> one `DATA='...'`
//! line in front of the constant script. Base64 has no quote, backslash, `$`, backtick or space,
//! and `build_command_from_encoded` checks that again before it builds.
use super::remote_exec::{MAX_SCRIPT_BYTES, MAX_SCRIPT_LINES, STDOUT_LIMIT};
use crate::error::AppError;
use sha2::{Digest, Sha256};
use std::sync::OnceLock;

/// Preset id and script version. Changing the script needs a new id and a new pinned hash.
pub const PRESET_ID: &str = "connectivity-linux-v1";
/// SHA-256 (hex) of the script text with LF line ends. Pinned by a test.
pub const SCRIPT_SHA256: &str = "aeeaaf1dc2f5865e46016cadf15a014e9b5599e31ec4ab7847cf4a17f8df6864";
pub const MAX_ROWS: usize = 20;
pub const MAX_HOST_LEN: usize = 253;
/// Base64 length of 20 rows of 253 characters, a space, 5 digits and LF.
pub const MAX_ENCODED_LEN: usize = 6936;
/// Seconds the script waits for one connect.
pub const CONNECT_SECONDS: u32 = 5;
const SCRIPT_RAW: &str = include_str!("../../data/connectivity-linux-v1.sh");

pub const TOOL_MISSING_TEXT: &str =
    "Tool missing: none of nc, ncat or /dev/tcp (with timeout and base64) is usable on this node";
pub const REPORTED_BY_NODE_TEXT: &str = "Reported by the node";
pub const FIXED_SCRIPT_TEXT: &str = "Fixed script. It cannot be edited.";
pub const PRESET_EFFECT_TEXT: &str =
    "Opens outbound TCP connections from the node to the listed hosts and ports. Writes nothing.";

/// The fixed script, LF line ends whatever the checkout did to the file.
pub fn script() -> &'static str {
    static S: OnceLock<String> = OnceLock::new();
    S.get_or_init(|| SCRIPT_RAW.replace("\r\n", "\n"))
}

pub fn script_sha256() -> String {
    let mut h = Sha256::new();
    h.update(script().as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

// ---------------------------------------------------------------- validation

/// Host rule of criterion 1.1: an ASCII host name or IPv4 literal (labels of letters, digits, `_`\n/// and `-` separated by `.`), or an IPv6 literal that `std::net::Ipv6Addr` accepts (hex digits,\n/// `:` and `.`, no zone, at most 45 characters). The script on the node checks a looser subset\n/// of the same characters as a second line of defence. This function is the authority.
pub fn is_valid_host(s: &str) -> bool {
    let b = s.as_bytes();
    if b.is_empty() || b.len() > MAX_HOST_LEN || !s.is_ascii() {
        return false;
    }
    if b.contains(&b':') {
        // Hex digits, `:` and `.` only (no zone), and a real IPv6 address.
        return (2..=45).contains(&b.len())
            && b.iter()
                .all(|c| c.is_ascii_hexdigit() || *c == b':' || *c == b'.')
            && s.parse::<std::net::Ipv6Addr>().is_ok();
    }
    // Labels of letters, digits, `_` and `-` separated by `.`: no empty label, and no label
    // that starts or ends with `-`. An IPv4 literal is four such labels.
    s.split('.').all(|label| {
        let l = label.as_bytes();
        !l.is_empty()
            && l.iter()
                .all(|c| c.is_ascii_alphanumeric() || matches!(*c, b'_' | b'-'))
            && l[0] != b'-'
            && l[l.len() - 1] != b'-'
    })
}

/// Port rule of criterion 1.3, as text (the script re-checks the same rule).
pub fn is_valid_port_text(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 5
        && !s.starts_with('0')
        && s.bytes().all(|c| c.is_ascii_digit())
        && s.parse::<u32>().is_ok_and(|n| n <= 65_535)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectivityHost(String);

impl ConnectivityHost {
    pub fn new(s: &str) -> Result<Self, AppError> {
        if is_valid_host(s) {
            Ok(Self(s.to_owned()))
        } else {
            Err(AppError::validation(
                "The host is not a valid host name or IP address",
            ))
        }
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConnectivityPort(u16);

impl ConnectivityPort {
    pub fn new(p: u16) -> Result<Self, AppError> {
        if p == 0 {
            Err(AppError::validation("The port must be from 1 to 65535"))
        } else {
            Ok(Self(p))
        }
    }
    pub fn get(self) -> u16 {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectivityRow {
    pub host: ConnectivityHost,
    pub port: ConnectivityPort,
}

/// 1 to 20 validated rows. The row position is the only key between script output and rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectivityRows(Vec<ConnectivityRow>);

impl ConnectivityRows {
    /// Validate every row. The error names the row number and the rule, never the text.
    pub fn new(rows: &[(String, u16)]) -> Result<Self, AppError> {
        if rows.is_empty() || rows.len() > MAX_ROWS {
            return Err(AppError::validation("Enter from 1 to 20 rows"));
        }
        let mut out = Vec::with_capacity(rows.len());
        for (i, (host, port)) in rows.iter().enumerate() {
            let host = ConnectivityHost::new(host)
                .map_err(|_| AppError::validation(&format!("Row {}: invalid host", i + 1)))?;
            let port = ConnectivityPort::new(*port)
                .map_err(|_| AppError::validation(&format!("Row {}: invalid port", i + 1)))?;
            out.push(ConnectivityRow { host, port });
        }
        Ok(Self(out))
    }
    pub fn rows(&self) -> &[ConnectivityRow] {
        &self.0
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn encoded(&self) -> String {
        encode_payload(self.0.iter().map(|r| (r.host.as_str(), r.port.get())))
    }
    /// The command text: the data line, then the fixed script.
    pub fn command_text(&self) -> Result<String, AppError> {
        build_command_from_encoded(&self.encoded())
    }
}

// ---------------------------------------------------------------- encoding

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard base64 with padding and no line breaks.
pub fn base64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |acc, (i, b)| acc | (u32::from(*b) << (16 - 8 * i)));
        for i in 0..4 {
            if i <= chunk.len() {
                let idx = usize::try_from((n >> (18 - 6 * i)) & 63).unwrap_or(0);
                out.push(char::from(B64[idx]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Inverse of `base64_encode`. `None` for any text that is not canonical standard base64.
pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let b = text.as_bytes();
    if !b.len().is_multiple_of(4) {
        return None;
    }
    let value = |c: u8| B64.iter().position(|x| *x == c).map(|p| p as u32);
    let mut out = Vec::with_capacity(b.len() / 4 * 3);
    for (ci, chunk) in b.chunks(4).enumerate() {
        let last = ci + 1 == b.len() / 4;
        let pad = chunk.iter().rev().take_while(|c| **c == b'=').count();
        if pad > 2 || (pad > 0 && !last) {
            return None;
        }
        let mut n = 0u32;
        for (i, c) in chunk.iter().enumerate() {
            let v = if i >= 4 - pad { 0 } else { value(*c)? };
            n |= v << (18 - 6 * i);
        }
        let bytes = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
        out.extend_from_slice(&bytes[..3 - pad]);
    }
    Some(out)
}

/// Rows as `host<space>port<LF>` lines, base64. Does not validate: tests force hostile rows
/// through it. Production code reaches it only through `ConnectivityRows::encoded`.
pub fn encode_payload<'a>(rows: impl IntoIterator<Item = (&'a str, u16)>) -> String {
    let mut text = String::new();
    for (host, port) in rows {
        text.push_str(host);
        text.push(' ');
        text.push_str(&port.to_string());
        text.push('\n');
    }
    base64_encode(text.as_bytes())
}

/// Decode a payload back to rows (round-trip tests and the demo fake).
pub fn decode_payload(encoded: &str) -> Option<Vec<(String, u16)>> {
    let text = String::from_utf8(base64_decode(encoded)?).ok()?;
    text.lines()
        .map(|l| {
            let (h, p) = l.split_once(' ')?;
            Some((h.to_owned(), p.parse().ok()?))
        })
        .collect()
}

/// The rows a command text carries: decoded from its first line, `DATA='<base64>'`, and from
/// nothing else. The review shows these, so it shows what the node will decode.
pub fn rows_from_command(lines: &[String]) -> Option<Vec<(String, u16)>> {
    let data = lines.first()?.strip_prefix("DATA='")?.strip_suffix('\'')?;
    decode_payload(data)
}

/// Data line plus script. Refuses anything that is not base64 or is too long.
pub fn build_command_from_encoded(encoded: &str) -> Result<String, AppError> {
    let shape_ok = encoded.len() <= MAX_ENCODED_LEN
        && encoded
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/' | b'='))
        && encoded.trim_end_matches('=').len() + 2 >= encoded.len()
        && !encoded.trim_end_matches('=').contains('=');
    if !shape_ok {
        return Err(AppError::internal("The encoded rows are not valid base64"));
    }
    let text = format!("DATA='{encoded}'\n{}", script());
    if text.len() > MAX_SCRIPT_BYTES || text.lines().count() > MAX_SCRIPT_LINES {
        return Err(AppError::internal("The command is larger than the limits"));
    }
    Ok(text)
}

// ---------------------------------------------------------------- results

/// Text from a node as it is shown: control characters other than LF and TAB (ESC, CR, NUL, ...)
/// and Unicode bidirectional controls are removed, so a node cannot move the cursor, hide text
/// or reorder what the screen shows. The characters that remain are shown as text only.
pub fn strip_display_controls(s: &str) -> String {
    s.chars()
        .filter(|c| {
            !(c.is_control() && *c != '\n' && *c != '\t')
                && !matches!(*c as u32, 0x061c | 0x200e | 0x200f | 0x202a..=0x202e | 0x2066..=0x2069)
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ConnectivityKind {
    Ok,
    Timeout,
    Refused,
    Unreachable,
    NoResult,
    Unknown,
}

impl ConnectivityKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ok => "OK",
            Self::Timeout => "TIMEOUT",
            Self::Refused => "REFUSED",
            Self::Unreachable => "UNREACHABLE",
            Self::NoResult => "NO_RESULT",
            Self::Unknown => "UNKNOWN",
        }
    }
    /// Fixed text of what the result says. It claims no more than the node reported.
    pub fn meaning(self) -> &'static str {
        match self {
            Self::Ok => "TCP connect succeeded from the node at that time",
            Self::Timeout => "No answer within 5 seconds (filtered, dropped or slow)",
            Self::Refused => {
                "The target answered with a reset (nothing listening, or a firewall that rejects)"
            }
            Self::Unreachable => "No route, network not reachable, or the name did not resolve",
            Self::NoResult => "The node reported nothing for this row",
            Self::Unknown => "The node reported something that could not be classified",
        }
    }
    fn from_node_token(t: &str) -> Self {
        match t {
            "OK" => Self::Ok,
            "TIMEOUT" => Self::Timeout,
            "REFUSED" => Self::Refused,
            "UNREACHABLE" => Self::Unreachable,
            _ => Self::Unknown,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectivityResult {
    pub index: usize,
    pub kind: ConnectivityKind,
    /// `^[a-z0-9_]{1,16}$` or none.
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedConnectivity {
    /// Exactly one entry per row, in row order.
    pub results: Vec<ConnectivityResult>,
    /// `nc`, `ncat` or `devtcp`, when the node said so.
    pub tool: Option<String>,
    pub tool_missing: bool,
    pub truncated: bool,
}

fn detail_ok(d: &str) -> bool {
    (1..=16).contains(&d.len())
        && d.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}

fn kind_token_ok(t: &str) -> bool {
    (1..=16).contains(&t.len()) && t.bytes().all(|c| c.is_ascii_uppercase() || c == b'_')
}

/// Parse the output of one node into one result per row. The grammar is closed: a line that does
/// not match is ignored, a kind outside the set is `UNKNOWN`, a row without a line is `NO_RESULT`.
pub fn parse_connectivity_output(row_count: usize, output: &str) -> ParsedConnectivity {
    let truncated = output.chars().count() >= STDOUT_LIMIT;
    let text = if truncated {
        // The last line may be cut in the middle: it does not count.
        output.rfind('\n').map_or("", |i| &output[..=i])
    } else {
        output
    };
    let mut tool: Option<String> = None;
    let mut tool_missing = false;
    let mut seen: Vec<Option<(ConnectivityKind, Option<String>)>> = vec![None; row_count];
    let mut conflict = vec![false; row_count];
    for line in text.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let parts: Vec<&str> = line.split('|').collect();
        if !(3..=4).contains(&parts.len()) || parts[0] != "SCX1" {
            continue;
        }
        if parts[1] == "TOOL" {
            if parts.len() == 3 {
                match parts[2] {
                    "none" => tool_missing = true,
                    t @ ("nc" | "ncat" | "devtcp") if tool.is_none() => tool = Some(t.to_owned()),
                    _ => {}
                }
            }
            continue;
        }
        let Some(index) = (!parts[1].is_empty()
            && parts[1].len() <= 6
            && parts[1].bytes().all(|c| c.is_ascii_digit()))
        .then(|| parts[1].parse::<usize>().ok())
        .flatten()
        .filter(|i| *i < row_count) else {
            continue;
        };
        if !kind_token_ok(parts[2]) {
            continue;
        }
        let kind = ConnectivityKind::from_node_token(parts[2]);
        let detail = parts
            .get(3)
            .copied()
            .filter(|d| detail_ok(d))
            .map(str::to_owned);
        match &seen[index] {
            None => seen[index] = Some((kind, detail)),
            Some(prev) if *prev == (kind, detail.clone()) => {}
            Some(_) => conflict[index] = true,
        }
    }
    let results = (0..row_count)
        .map(|index| {
            let (kind, detail) = if tool_missing {
                (ConnectivityKind::NoResult, Some("tool_missing".to_owned()))
            } else if conflict[index] {
                (ConnectivityKind::Unknown, Some("conflict".to_owned()))
            } else {
                seen[index]
                    .clone()
                    .unwrap_or((ConnectivityKind::NoResult, None))
            };
            ConnectivityResult {
                index,
                kind,
                detail,
            }
        })
        .collect();
    ParsedConnectivity {
        results,
        tool,
        tool_missing,
        truncated,
    }
}

// ---------------------------------------------------------------- plan data and registry

/// What a stored plan keeps of a preset: the id, the pinned hash and the validated rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresetPlan {
    pub id: &'static str,
    pub script_sha256: String,
    pub rows: ConnectivityRows,
}

/// One input field of a preset and its validator.
pub struct InputField {
    pub name: &'static str,
    pub validate: fn(&str) -> bool,
}

/// A preset registry entry (ADR-0015 decision 1 to 4 and 7).
pub struct PresetEntry {
    pub id: &'static str,
    pub script_sha256: &'static str,
    pub platform: &'static str,
    pub fields: &'static [InputField],
    pub has_free_text: bool,
    pub parse: fn(usize, &str) -> ParsedConnectivity,
}

pub static PRESETS: [PresetEntry; 1] = [PresetEntry {
    id: PRESET_ID,
    script_sha256: SCRIPT_SHA256,
    platform: "Linux",
    fields: &[
        InputField {
            name: "host",
            validate: is_valid_host,
        },
        InputField {
            name: "port",
            validate: is_valid_port_text,
        },
    ],
    has_free_text: false,
    parse: parse_connectivity_output,
}];
