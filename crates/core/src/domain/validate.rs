//! Input validators for sessions and tunnels (docs/10 section 6). Used at the trust boundary
//! and again in the domain constructors.
use crate::error::AppError;

pub const MAX_NODES_PER_REQUEST: usize = 20;
pub const MAX_REMOTE_HOST_LEN: usize = 253;
pub const MAX_REASON_LEN: usize = 256;
pub const MAX_FAVOURITE_NAME_LEN: usize = 64;
pub const MAX_FAVOURITES: usize = 200;
/// Local ports below this value usually need elevated rights on Unix.
pub const PRIVILEGED_PORT_LIMIT: u16 = 1024;

fn word(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

/// `^(i-\w{8}|i-\w{17}|mi-\w{17})$`.
pub fn validate_node_id(id: &str) -> Result<(), AppError> {
    let ok = if let Some(rest) = id.strip_prefix("mi-") {
        rest.len() == 17 && word(rest)
    } else if let Some(rest) = id.strip_prefix("i-") {
        (rest.len() == 8 || rest.len() == 17) && word(rest)
    } else {
        false
    };
    if ok {
        Ok(())
    } else {
        Err(AppError::validation("Invalid node ID"))
    }
}

/// 1 to 20 valid node IDs.
pub fn validate_node_ids(ids: &[String]) -> Result<(), AppError> {
    if ids.is_empty() || ids.len() > MAX_NODES_PER_REQUEST {
        return Err(AppError::validation("Select between 1 and 20 nodes"));
    }
    ids.iter().try_for_each(|i| validate_node_id(i))
}

/// Hostname or IP literal: 1 to 253 characters, no whitespace or control characters.
pub fn validate_remote_host(host: &str) -> Result<(), AppError> {
    let ok = !host.is_empty()
        && host.len() <= MAX_REMOTE_HOST_LEN
        && host.chars().all(|c| !c.is_whitespace() && !c.is_control());
    if ok {
        Ok(())
    } else {
        Err(AppError::validation("Invalid remote host"))
    }
}

/// A port from 1 to 65535. Port 0 and values above 65535 are rejected.
pub fn validate_port(port: u32) -> Result<u16, AppError> {
    match u16::try_from(port) {
        Ok(p) if p != 0 => Ok(p),
        _ => Err(AppError::validation("Port must be between 1 and 65535")),
    }
}

/// Optional user reason: 1 to 256 characters, no control characters.
pub fn validate_reason(reason: &str) -> Result<(), AppError> {
    let n = reason.chars().count();
    if n == 0 || n > MAX_REASON_LEN || reason.chars().any(char::is_control) {
        return Err(AppError::validation("Invalid reason"));
    }
    Ok(())
}

/// Favourite name: trimmed, 1 to 64 characters, no control characters. Returns the trimmed name.
pub fn validate_favourite_name(name: &str) -> Result<String, AppError> {
    let t = name.trim();
    let n = t.chars().count();
    if n == 0 || n > MAX_FAVOURITE_NAME_LEN || t.chars().any(char::is_control) {
        return Err(AppError::validation("Invalid favourite name"));
    }
    Ok(t.to_owned())
}

/// Reject adding a favourite when the list is already full.
pub fn check_favourite_capacity(current: usize) -> Result<(), AppError> {
    if current >= MAX_FAVOURITES {
        return Err(AppError::validation("Too many favourites (200 maximum)"));
    }
    Ok(())
}

/// Warning for local ports below 1024. Never an elevation request.
pub fn privileged_port_warning(port: u16) -> Option<String> {
    (port < PRIVILEGED_PORT_LIMIT).then(|| {
        format!(
            "Port {port} is below 1024 and may need elevated rights. SpiceConex never elevates."
        )
    })
}

/// Reason sent to `StartSession`: `SpiceConex <version>; <user text>`, at most 256 characters.
pub fn session_reason(version: &str, user: Option<&str>) -> String {
    let full = format!("SpiceConex {version}; {}", user.unwrap_or(""));
    full.chars().take(MAX_REASON_LEN).collect()
}

fn shell_safe(s: &str) -> String {
    let plain = !s.is_empty()
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b'-' | b'@' | b'/'));
    if plain {
        s.to_owned()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

/// Equivalent AWS CLI command for the user to copy. Contains no token.
pub fn copy_cli_command(node_id: &str, profile: &str, region: &str) -> Result<String, AppError> {
    validate_node_id(node_id)?;
    Ok(format!(
        "aws ssm start-session --target {node_id} --profile {} --region {}",
        shell_safe(profile),
        shell_safe(region)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn node_ids() {
        for ok in ["i-12345678", "i-0123456789abcdef0", "mi-0123456789abcdef0"] {
            assert!(validate_node_id(ok).is_ok(), "{ok}");
        }
        for bad in [
            "",
            "i-",
            "i-1234567",
            "i-123456789",
            "mi-12345678",
            "x-12345678",
            "i-1234567!",
            "i-0123456789abcdef0 ",
            "I-12345678",
        ] {
            assert!(validate_node_id(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn node_id_count_bounds() {
        let one = vec!["i-12345678".to_owned()];
        assert!(validate_node_ids(&one).is_ok());
        assert!(validate_node_ids(&[]).is_err());
        assert!(validate_node_ids(&vec!["i-12345678".to_owned(); 20]).is_ok());
        assert!(validate_node_ids(&vec!["i-12345678".to_owned(); 21]).is_err());
        assert!(validate_node_ids(&["bad".to_owned()]).is_err());
    }

    #[test]
    fn port_zero_rejected() {
        assert!(validate_port(0).is_err());
    }

    #[test]
    fn port_65536_rejected() {
        assert!(validate_port(65_536).is_err());
        assert_eq!(validate_port(65_535).ok(), Some(65_535));
        assert_eq!(validate_port(1).ok(), Some(1));
    }

    #[test]
    fn remote_host_rules() {
        assert!(validate_remote_host("db.internal").is_ok());
        assert!(validate_remote_host("10.0.0.5").is_ok());
        assert!(validate_remote_host(&"a".repeat(253)).is_ok());
        assert!(validate_remote_host(&"a".repeat(254)).is_err());
        assert!(validate_remote_host("").is_err());
        assert!(validate_remote_host("a b").is_err());
        assert!(validate_remote_host("a\tb").is_err());
        assert!(validate_remote_host("a\u{7}b").is_err());
        assert!(validate_remote_host("a\nb").is_err());
    }

    #[test]
    fn reason_rules() {
        assert!(validate_reason("deploy fix").is_ok());
        assert!(validate_reason("").is_err());
        assert!(validate_reason(&"a".repeat(256)).is_ok());
        assert!(validate_reason(&"a".repeat(257)).is_err());
        assert!(validate_reason("a\nb").is_err());
    }

    #[test]
    fn reason_prefix_and_truncation() {
        assert_eq!(
            session_reason("0.1.0", Some("fix")),
            "SpiceConex 0.1.0; fix"
        );
        let long = "x".repeat(400);
        let r = session_reason("0.1.0", Some(&long));
        assert_eq!(r.chars().count(), 256);
        assert!(r.starts_with("SpiceConex 0.1.0; "));
    }

    #[test]
    fn favourite_names() {
        assert_eq!(
            validate_favourite_name("  db  ").ok().as_deref(),
            Some("db")
        );
        assert!(validate_favourite_name("   ").is_err());
        assert!(validate_favourite_name(&"a".repeat(64)).is_ok());
        assert!(validate_favourite_name(&"a".repeat(65)).is_err());
        assert!(check_favourite_capacity(199).is_ok());
        assert!(check_favourite_capacity(200).is_err());
    }

    #[test]
    fn privileged_ports_warn() {
        assert!(privileged_port_warning(22).is_some());
        assert!(privileged_port_warning(1023).is_some());
        assert!(privileged_port_warning(1024).is_none());
    }

    #[test]
    fn cli_command_has_no_token_and_quotes() {
        let c = copy_cli_command("i-12345678", "dev", "us-east-1").unwrap_or_default();
        assert_eq!(
            c,
            "aws ssm start-session --target i-12345678 --profile dev --region us-east-1"
        );
        let q = copy_cli_command("i-12345678", "my prof; rm", "us-east-1").unwrap_or_default();
        assert!(q.contains("'my prof; rm'"));
        assert!(copy_cli_command("bad", "dev", "us-east-1").is_err());
    }
}
