use crate::error::{ErrorCode, LauncherError};

pub(crate) const MAX_VDF_DEPTH: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VdfValue {
    Str(String),
    Table(Vec<(String, VdfValue)>),
}

impl Drop for VdfValue {
    fn drop(&mut self) {
        let Self::Table(root_entries) = self else {
            return;
        };
        let mut stack = std::mem::take(root_entries);
        while let Some((_, mut val)) = stack.pop() {
            if let Self::Table(children) = &mut val {
                stack.append(children);
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum VdfToken {
    OpenBrace,
    CloseBrace,
    Atom(String),
}

fn lex_vdf(input: &str) -> Result<Vec<VdfToken>, LauncherError> {
    #[derive(Copy, Clone, PartialEq, Eq)]
    enum State {
        Normal,
        LineComment,
        Quoted { escape: bool },
        Unquoted,
    }

    let mut tokens = Vec::new();
    let mut state = State::Normal;
    let mut buf = String::new();
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        match state {
            State::Normal => match ch {
                c if c.is_whitespace() => {}
                '{' => tokens.push(VdfToken::OpenBrace),
                '}' => tokens.push(VdfToken::CloseBrace),
                '"' => {
                    buf.clear();
                    state = State::Quoted { escape: false };
                }
                '/' if chars.peek() == Some(&'/') => {
                    let _ = chars.next();
                    state = State::LineComment;
                }
                other => {
                    buf.clear();
                    buf.push(other);
                    state = State::Unquoted;
                }
            },
            State::LineComment => {
                if ch == '\n' {
                    state = State::Normal;
                }
            }
            State::Quoted { escape } => {
                if escape {
                    match ch {
                        'n' => buf.push('\n'),
                        't' => buf.push('\t'),
                        'r' => buf.push('\r'),
                        '\\' => buf.push('\\'),
                        '"' => buf.push('"'),
                        other => buf.push(other),
                    }
                    state = State::Quoted { escape: false };
                } else if ch == '\\' {
                    state = State::Quoted { escape: true };
                } else if ch == '"' {
                    tokens.push(VdfToken::Atom(std::mem::take(&mut buf)));
                    state = State::Normal;
                } else {
                    buf.push(ch);
                }
            }
            State::Unquoted => match ch {
                c if c.is_whitespace() => {
                    tokens.push(VdfToken::Atom(std::mem::take(&mut buf)));
                    state = State::Normal;
                }
                '{' => {
                    tokens.push(VdfToken::Atom(std::mem::take(&mut buf)));
                    tokens.push(VdfToken::OpenBrace);
                    state = State::Normal;
                }
                '}' => {
                    tokens.push(VdfToken::Atom(std::mem::take(&mut buf)));
                    tokens.push(VdfToken::CloseBrace);
                    state = State::Normal;
                }
                '"' => {
                    tokens.push(VdfToken::Atom(std::mem::take(&mut buf)));
                    buf.clear();
                    state = State::Quoted { escape: false };
                }
                '/' if chars.peek() == Some(&'/') => {
                    tokens.push(VdfToken::Atom(std::mem::take(&mut buf)));
                    let _ = chars.next();
                    state = State::LineComment;
                }
                other => buf.push(other),
            },
        }
    }

    match state {
        State::Quoted { .. } => Err(LauncherError::new(
            ErrorCode::ConfigParseFailed,
            "Unterminated quoted string in VDF",
        )),
        State::Unquoted => {
            if !buf.is_empty() {
                tokens.push(VdfToken::Atom(buf));
            }
            Ok(tokens)
        }
        State::Normal | State::LineComment => Ok(tokens),
    }
}

pub fn parse_vdf(input: &str) -> Result<Vec<(String, VdfValue)>, LauncherError> {
    let input = input.strip_prefix('\u{FEFF}').unwrap_or(input);
    type VdfFrame = (Option<String>, Vec<(String, VdfValue)>);
    let tokens = lex_vdf(input)?;
    let mut stack: Vec<VdfFrame> = vec![(None, Vec::new())];
    let mut pending_key: Option<String> = None;

    for token in tokens {
        match token {
            VdfToken::Atom(atom) => {
                if let Some(key) = pending_key.take() {
                    if let Some((_, entries)) = stack.last_mut() {
                        entries.push((key, VdfValue::Str(atom)));
                    }
                } else {
                    pending_key = Some(atom);
                }
            }
            VdfToken::OpenBrace => {
                let Some(key) = pending_key.take() else {
                    return Err(LauncherError::new(
                        ErrorCode::ConfigParseFailed,
                        "Unexpected '{' without key in VDF",
                    ));
                };
                if stack.len() > MAX_VDF_DEPTH {
                    return Err(LauncherError::new(
                        ErrorCode::ConfigParseFailed,
                        format!("VDF nesting exceeds maximum depth of {MAX_VDF_DEPTH}"),
                    ));
                }
                stack.push((Some(key), Vec::new()));
            }
            VdfToken::CloseBrace => {
                if pending_key.is_some() {
                    return Err(LauncherError::new(
                        ErrorCode::ConfigParseFailed,
                        "Key without value before '}' in VDF",
                    ));
                }
                if stack.len() <= 1 {
                    return Err(LauncherError::new(
                        ErrorCode::ConfigParseFailed,
                        "Unmatched '}' in VDF",
                    ));
                }
                if let Some((Some(key), entries)) = stack.pop()
                    && let Some((_, parent)) = stack.last_mut()
                {
                    parent.push((key, VdfValue::Table(entries)));
                }
            }
        }
    }

    if pending_key.is_some() {
        return Err(LauncherError::new(
            ErrorCode::ConfigParseFailed,
            "Dangling key at end of VDF",
        ));
    }

    if stack.len() != 1 {
        return Err(LauncherError::new(
            ErrorCode::ConfigParseFailed,
            "Unclosed '{' in VDF",
        ));
    }

    Ok(stack.pop().map(|(_, entries)| entries).unwrap_or_default())
}

pub(crate) fn find_vdf_ci<'a>(
    entries: &'a [(String, VdfValue)],
    key: &str,
) -> Option<&'a VdfValue> {
    entries
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v)
}

pub(crate) fn find_vdf_table_ci<'a>(
    entries: &'a [(String, VdfValue)],
    key: &str,
) -> Option<&'a [(String, VdfValue)]> {
    match find_vdf_ci(entries, key) {
        Some(VdfValue::Table(t)) => Some(t.as_slice()),
        _ => None,
    }
}

pub(crate) fn find_vdf_str_ci<'a>(entries: &'a [(String, VdfValue)], key: &str) -> Option<&'a str> {
    match find_vdf_ci(entries, key) {
        Some(VdfValue::Str(s)) => Some(s.as_str()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_vdf_accepts_depth_64_and_rejects_depth_65() {
        let build = |depth: usize| {
            let mut s = String::new();
            for _ in 0..depth {
                s.push_str("\"a\" { ");
            }
            for _ in 0..depth {
                s.push_str("} ");
            }
            s
        };

        assert!(parse_vdf(&build(MAX_VDF_DEPTH)).is_ok());
        let err = parse_vdf(&build(MAX_VDF_DEPTH + 1)).expect_err("depth 65 rejected");
        assert_eq!(err.code, ErrorCode::ConfigParseFailed);
    }

    #[test]
    fn iterative_drop_handles_deep_chain_without_stack_overflow() {
        let mut node = VdfValue::Table(Vec::new());
        // ~25,000 nested levels (~200 KB equivalent VDF payload)
        for _ in 0..25_000 {
            node = VdfValue::Table(vec![("a".to_string(), node)]);
        }
        let handle = std::thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(move || drop(node))
            .expect("spawn thread");
        handle
            .join()
            .expect("iterative Drop must not overflow stack");
    }
}
