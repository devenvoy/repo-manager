//! Pure monogram extraction for repository icons and source avatars.

/// Extracts clean 1-2 letter initials for a repository or app (e.g. `"PC"` for `"PhotoCraft"`).
///
/// Allocates only the returned `String` and never returns an empty string.
pub fn name_initials(name: &str) -> String {
    let mut parts = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|p| !p.is_empty());

    let Some(first_part) = parts.next() else {
        return "R".to_string();
    };

    if let Some(second_part) = parts.next()
        && let (Some(a), Some(b)) = (first_part.chars().next(), second_part.chars().next())
    {
        return push_upper_pair(a, b);
    }

    // Single token: pair first char with next uppercase char (camelCase / PascalCase / ALL-CAPS),
    // falling back to the second alphanumeric char.
    let mut chars = first_part.chars();
    let Some(first) = chars.next() else {
        return "R".to_string();
    };
    let mut second = None;
    let mut fallback = None;
    for ch in chars {
        if fallback.is_none() {
            fallback = Some(ch);
        }
        if ch.is_uppercase() {
            second = Some(ch);
            break;
        }
    }

    match second.or(fallback) {
        Some(b) => push_upper_pair(first, b),
        None => first.to_uppercase().collect(),
    }
}

/// Extracts 1 letter for single-word handles or 2 letters for multi-word names.
///
/// Never returns an empty string (falls back to `"S"`).
pub fn source_initials(handle: &str) -> String {
    let mut parts = handle
        .split(|c: char| !c.is_alphanumeric())
        .filter(|p| !p.is_empty());

    let Some(first_part) = parts.next() else {
        return "S".to_string();
    };
    let Some(first) = first_part.chars().next() else {
        return "S".to_string();
    };

    if let Some(second_part) = parts.next()
        && let Some(second) = second_part.chars().next()
    {
        return push_upper_pair(first, second);
    }

    first.to_uppercase().collect()
}

fn push_upper_pair(a: char, b: char) -> String {
    let mut out = String::with_capacity(4);
    out.extend(a.to_uppercase());
    out.extend(b.to_uppercase());
    out
}
