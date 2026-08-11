pub fn next_attribute<'a>(
    source: &'a str,
    name: &str,
    start: usize,
) -> Option<(usize, usize, &'a str)> {
    let mut cursor = start;
    while let Some(offset) = source[cursor..].find("[[") {
        let at = cursor + offset;
        let end = source[at + 2..].find("]]")? + at + 2;
        let contents = &source[at + 2..end];
        if contents.contains(name) {
            return Some((at, end + 2, contents));
        }
        cursor = end + 2;
    }
    None
}

pub fn matching(source: &str, open: usize, left: char, right: char) -> Option<usize> {
    let mut depth = 0i32;
    let mut quoted = false;
    let mut escaped = false;
    for (offset, ch) in source[open..].char_indices() {
        if quoted {
            if ch == '"' && !escaped {
                quoted = false;
            }
            escaped = ch == '\\' && !escaped;
            continue;
        }
        if ch == '"' {
            quoted = true;
            continue;
        }
        if ch == left {
            depth += 1;
        }
        if ch == right {
            depth -= 1;
            if depth == 0 {
                return Some(open + offset);
            }
        }
    }
    None
}

pub fn next_identifier(source: &str, start: usize) -> Option<(usize, usize, &str)> {
    let begin = source[start..]
        .char_indices()
        .find(|(_, ch)| ch.is_ascii_alphabetic() || *ch == '_')?
        .0
        + start;
    let end = source[begin..]
        .char_indices()
        .find(|(_, ch)| !ch.is_ascii_alphanumeric() && *ch != '_')
        .map(|(offset, _)| begin + offset)
        .unwrap_or(source.len());
    Some((begin, end, &source[begin..end]))
}

pub fn last_identifier(source: &str) -> Option<(usize, usize, &str)> {
    let mut cursor = 0;
    let mut last = None;
    while let Some(value) = next_identifier(source, cursor) {
        cursor = value.1;
        last = Some(value);
    }
    last
}

pub fn first_quoted(source: &str) -> Option<String> {
    let start = source.find('"')? + 1;
    let end = source[start..].find('"')? + start;
    Some(source[start..end].to_string())
}

pub fn contains_identifier(source: &str, needle: &str) -> bool {
    let mut cursor = 0;
    while let Some((_, end, value)) = next_identifier(source, cursor) {
        if value == needle {
            return true;
        }
        cursor = end;
    }
    false
}

pub fn replace_macro(source: &str, needle: &str, replacement: &str) -> String {
    let mut output = String::with_capacity(source.len());
    let mut cursor = 0;
    while let Some((start, end, value)) = next_identifier(source, cursor) {
        output.push_str(&source[cursor..start]);
        output.push_str(if value == needle { replacement } else { value });
        cursor = end;
    }
    output.push_str(&source[cursor..]);
    output
}

pub fn strip_comments(source: &str) -> String {
    let bytes = source.as_bytes();
    let mut out = String::with_capacity(source.len());
    let (mut i, mut quoted, mut character, mut escaped) = (0, false, false, false);
    while i < bytes.len() {
        if quoted || character {
            let byte = bytes[i];
            out.push(byte as char);
            i += 1;
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if quoted && byte == b'"' {
                quoted = false;
            } else if character && byte == b'\'' {
                character = false;
            }
            continue;
        }
        if bytes[i] == b'"' {
            quoted = true;
            out.push('"');
            i += 1;
        } else if bytes[i] == b'\'' {
            character = true;
            out.push('\'');
            i += 1;
        } else if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
        } else if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
        } else {
            out.push(bytes[i] as char);
            i += 1;
        }
    }
    out
}
