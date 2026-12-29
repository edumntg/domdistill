//! Keep the failure visible even when a build log starts with dependency listings.
const GAP: &str = "\n\n...[truncated]\n\n";
const END: &str = "\n...[truncated]";

fn severity(s: &str) -> u8 {
    let lower = s.to_ascii_lowercase();
    if lower.contains("error:")
        || lower.contains("exception:")
        || lower.contains("panicked at")
        || lower.starts_with("failed ")
        || lower.contains("assertion failed")
    {
        3
    } else if lower.contains("traceback (most recent call last)")
        || lower.starts_with("caused by:")
        || lower.starts_with("fatal:")
        || lower.starts_with("failure:")
    {
        2
    } else if lower.starts_with("expected:")
        || lower.starts_with("actual:")
        || lower.starts_with("steps to reproduce")
    {
        1
    } else {
        0
    }
}

// A diagnostic window is deliberately bounded. Preserve source order and make
// every omission visible. Don't scan or sort a vector of all lines in huge logs.
pub(crate) fn diagnostic_excerpt(text: &str, limit: usize) -> Option<String> {
    if limit < 80 {
        return None;
    }
    let mut best = 0;
    let mut target = 0;
    let mut fenced = false;
    let mut in_code = false;
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let s = line.trim();
        if s == "```" {
            fenced = !fenced;
        }
        let score = severity(s);
        if score > 0 && score >= best {
            best = score;
            target = offset;
            in_code = fenced;
        }
        offset += line.len();
    }
    if best == 0 || target < limit / 3 {
        return None;
    }
    let fence = if in_code { "```\n" } else { "" };
    let close = if in_code { "\n```" } else { "" };
    let room = limit.checked_sub(GAP.len() + END.len() + fence.len() + close.len())?;
    let end = text[target..].find('\n').map_or(text.len(), |n| target + n);
    let mut left = target;
    let mut right = text.floor_char_boundary(end.min(target + room * 3 / 4));
    let mut context = room.saturating_sub(right - left + room / 4);
    // Include nearby frames or the next line of a multi-line exception.
    for _ in 0..6 {
        if left == 0 {
            break;
        }
        let prev = text[..left - 1].rfind('\n').map_or(0, |i| i + 1);
        if left - prev > context || text[prev..left].trim() == "```" {
            break;
        }
        context -= left - prev;
        left = prev;
    }
    let head_room = (room - (right - left)).min(left);
    let mut head = &text[..text.floor_char_boundary(head_room)];
    if let Some((full, _)) = head.rsplit_once('\n') {
        if !full.is_empty() {
            head = full;
        }
    }
    if head.lines().filter(|l| l.trim() == "```").count() % 2 == 1 {
        head = head.rsplit_once("```").unwrap().0;
    }
    // An opening fence in the lead can free most of the budget. Spend the
    // remaining space on complete lines after the exception, where issue
    // reports often put a reproducer. Close any fence that is still open.
    let mut open = in_code;
    let available =
        limit.saturating_sub(head.trim_end().len() + GAP.len() + fence.len() + 4 + END.len());
    if right == end {
        for line in text[right..].split_inclusive('\n') {
            if right - left + line.len() > available {
                break;
            }
            if line.trim() == "```" {
                open = !open;
            }
            right += line.len();
        }
    }
    let close = if open { "\n```" } else { "" };
    let tail = if right < text.len() { END } else { "" };
    Some(format!(
        "{}{GAP}{fence}{}{close}{tail}",
        head.trim_end(),
        text[left..right].trim_end()
    ))
}
