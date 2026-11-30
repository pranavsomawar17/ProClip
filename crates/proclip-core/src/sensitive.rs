//! Lightweight, zero-dependency sensitive content heuristics for clipboard privacy.
//! Prevents common secrets, private keys, and password-manager payloads from being stored.

const PASSWORD_MANAGER_MIMES: &[&str] = &[
    "x-kde-passwordmanagerhint",
    "application/x-keepass",
    "application/x-bitwarden",
];

const SECRET_PREFIXES: &[&str] = &[
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "ghr_",
    "github_pat_",
    "glpat-",
    "sk-",
    "sk_live_",
    "rk_live_",
    "AKIA",
    "ASIA",
    "xoxb-",
    "xoxp-",
    "AIza",
];

pub fn has_sensitive_mime(mime_types: &[String]) -> bool {
    mime_types.iter().any(|mime| {
        let lower = mime.to_ascii_lowercase();
        PASSWORD_MANAGER_MIMES.iter().any(|hint| lower.contains(hint))
    })
}

pub fn looks_sensitive_text(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }

    // PEM private keys
    if trimmed.contains("-----BEGIN ") && trimmed.contains("PRIVATE KEY-----") {
        return true;
    }

    // Well-known token prefixes (single-token or whitespace-delimited)
    for token in trimmed.split_whitespace() {
        let cleaned = token.trim_matches(|c: char| matches!(c, '"' | '\'' | ',' | ';' | '=' | '`'));
        if cleaned.len() >= 16 && SECRET_PREFIXES.iter().any(|p| cleaned.starts_with(p)) {
            return true;
        }
    }

    // JWT (3 base64url segments starting with eyJ)
    if !trimmed.contains(char::is_whitespace) && trimmed.starts_with("eyJ") {
        let parts: Vec<&str> = trimmed.split('.').collect();
        if parts.len() == 3 && parts.iter().all(|p| p.len() >= 10) {
            return true;
        }
    }

    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_password_manager_mime() {
        let mimes = vec![
            "text/plain;charset=utf-8".to_string(),
            "x-kde-passwordManagerHint".to_string(),
        ];
        assert!(has_sensitive_mime(&mimes));
    }

    #[test]
    fn detects_tokens_and_private_keys() {
        assert!(looks_sensitive_text("ghp_1234567890abcdefghijklmnop"));
        assert!(looks_sensitive_text("-----BEGIN OPENSSH PRIVATE KEY-----\nabc\n-----END OPENSSH PRIVATE KEY-----"));
        assert!(!looks_sensitive_text("https://github.com/pranav/proclip"));
        assert!(!looks_sensitive_text("normal clipboard text"));
    }
}
