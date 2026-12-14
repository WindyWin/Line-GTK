use std::ops::Range;

/// Map case-insensitive matches back to byte ranges in the original text.
pub(super) fn matching_ranges<'a>(
    text: &'a str,
    lower_query: &'a str,
) -> impl Iterator<Item = Range<usize>> + 'a {
    let lower = text.to_lowercase();
    let mut offset = 0;
    let mut chars = text
        .char_indices()
        .scan(0, |lower_end, (index, ch)| {
            *lower_end += ch.to_lowercase().map(char::len_utf8).sum::<usize>();
            Some((index..index + ch.len_utf8(), *lower_end))
        })
        .peekable();
    std::iter::from_fn(move || {
        if lower_query.is_empty() {
            return None;
        }
        let start = offset + lower[offset..].find(lower_query)?;
        offset = start + lower_query.len();
        // A single source character can expand when lowercased.
        while chars.peek()?.1 <= start {
            chars.next();
        }
        let source_start = chars.peek()?.0.start;
        while chars.peek()?.1 < offset {
            chars.next();
        }
        Some(source_start..chars.peek()?.0.end)
    })
}
