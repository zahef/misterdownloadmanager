//! What the soft keyboard is told of a text box. The library between the app and Android's
//! keyboard (GameTextInput) takes 5,000 UTF-16 units at most and no line breaks: what is over is
//! cut off and a break is dropped on its way to the keyboard, and what the keyboard sends back
//! at the next letter then lacks them. A box may hold more (hundreds of pasted links, a line
//! each), so the keyboard gets the part of a long text round the cursor, with a space where a
//! line breaks, and what it changes there goes into the box's own text at that place: the rest
//! stays as it is.
//!
//! Offsets are characters, as egui's cursors are; sizes are UTF-16 units, as Java's are.

use unicode_segmentation::GraphemeCursor;

/// A text this long at most is told whole.
const WHOLE: usize = 3000;
/// A part told grows as the keyboard types into it, to this size; then a new one is cut. The
/// rest of the library's 5,000 is room for what one change brings (a paste from the keyboard).
const KEEP: usize = 3500;
/// The text before the cursor in a part: more than after it, as a held Delete goes there.
const BEFORE: usize = 1500;
/// The text after the cursor in a part.
const AFTER: usize = 500;
/// The longest selection told whole.
const SELECTED: usize = 1000;
/// The cursor this near a cut (characters) has a new part made round it.
const MARGIN: usize = 64;

/// The UTF-16 units of `text`.
fn units(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

/// Whether `text` is too long to be told whole.
pub fn is_long(text: &str) -> bool {
    units(text) > WHOLE
}

/// `c` as the keyboard is told it: a line break as a space, one character for one.
fn told(c: char) -> char {
    if c == '\n' { ' ' } else { c }
}

/// The byte offset of character `n` of `text` (its end when it has fewer).
fn byte_at(text: &str, n: usize) -> usize {
    text.char_indices().nth(n).map_or(text.len(), |(i, _)| i)
}

/// The part of a box's text the keyboard is told.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    /// Where it starts in the box's text.
    pub start: usize,
    /// As the keyboard is told it: a space for each line break.
    pub text: String,
}

/// The part of `text` to tell for the cursor or selection `sel`: all of it, or what is round
/// the selection (round its end, where it is too long itself), cut between whole characters as
/// a reader sees them (an emoji of several, a letter with its marks).
pub fn part(text: &str, sel: (usize, usize)) -> Part {
    if !is_long(text) {
        return Part {
            start: 0,
            text: text.chars().map(told).collect(),
        };
    }
    let to = byte_at(text, sel.1);
    let from = byte_at(text, sel.0).min(to);
    let from = if units(&text[from..to]) <= SELECTED {
        from
    } else {
        to
    };
    // As many characters as fit, back from the selection and on from it.
    let fits = |room: &mut usize, c: char| {
        let left = room.checked_sub(c.len_utf16());
        *room = left.unwrap_or_default();
        left.map(|_| c.len_utf8())
    };
    let back: usize = text[..from].chars().rev().scan(BEFORE, fits).sum();
    let on: usize = text[to..].chars().scan(AFTER, fits).sum();
    let (cut_a, cut_b) = (from - back, to + on);
    // Moved towards the cursor to a whole character's edge, never past it.
    let whole = |at: usize| {
        GraphemeCursor::new(at, text.len(), true)
            .is_boundary(text, 0)
            .unwrap_or(true)
    };
    let a = text[cut_a..from]
        .char_indices()
        .map(|(i, _)| cut_a + i)
        .find(|at| whole(*at))
        .unwrap_or(cut_a);
    let b = if whole(cut_b) {
        cut_b
    } else {
        text[to..cut_b]
            .char_indices()
            .rev()
            .map(|(i, _)| to + i)
            .find(|at| *at > to && whole(*at))
            .unwrap_or(cut_b)
    };
    Part {
        start: text[..a].chars().count(),
        text: text[a..b].chars().map(told).collect(),
    }
}

/// Whether `held` is what stands in the box's `text` from `start` on, as the keyboard was told
/// it; all of a text that isn't long.
pub fn stands(text: &str, start: usize, held: &str) -> bool {
    if start == 0 && !is_long(text) {
        return text.chars().map(told).eq(held.chars());
    }
    let mut there = text.chars().skip(start).map(told);
    held.chars().all(|c| there.next() == Some(c))
}

/// Whether the keyboard, holding `held` from `start` on, may go on with it for the box's `text`
/// and selection `sel`: it is still what stands there, with room, and the cursor isn't near a
/// cut.
pub fn holds(text: &str, sel: (usize, usize), start: usize, held: &str) -> bool {
    if !is_long(text) && start > 0 {
        return false;
    }
    if !stands(text, start, held) || units(held) > KEEP {
        return false;
    }
    let end = start + held.chars().count();
    let near = (start > 0 && sel.0 < start + MARGIN)
        || (end < text.chars().count() && sel.1 + MARGIN > end);
    // Near a cut whatever is told (a selection longer than a part): the same part again is no
    // news.
    !near || {
        let p = part(text, sel);
        p.start == start && p.text == held
    }
}

/// The box's selection `sel` within the part `held` from `start` on: what of it is there.
pub fn sel_within(sel: (usize, usize), start: usize, held: &str) -> (usize, usize) {
    let len = held.chars().count();
    let at = |n: usize| n.saturating_sub(start).min(len);
    (at(sel.0), at(sel.1))
}

/// What the keyboard changed, holding `held` from `start` on and now `now`: the characters of
/// the box's text it replaced (`lo..hi`) and what came there. With a selection longer than the
/// part, what replaced the selected text there replaces all that is selected; a change that
/// left most of it standing (the selection let go and a letter typed, both within one frame) is
/// that change alone.
pub fn edit(sel: (usize, usize), start: usize, held: &str, now: &str) -> (usize, usize, String) {
    let (a, b) = sel_within(sel, start, held);
    let (before, after) = (&held[..byte_at(held, a)], &held[byte_at(held, b)..]);
    if (sel.0 < start || sel.1 > start + held.chars().count())
        && let Some(came) = now
            .strip_prefix(before)
            .and_then(|rest| rest.strip_suffix(after))
    {
        let selected = &held[before.len()..held.len() - after.len()];
        let (lo, hi, _) = super::typed_edit(selected, came);
        let all = selected.chars().count();
        if (all - (hi - lo)) * 2 < all {
            return (sel.0, sel.1, came.to_owned());
        }
    }
    // What follows the cursor stayed: the change is before it. A space typed at the end of a
    // line goes there, not after the break the keyboard was told as a space too.
    let (held, now) = match now.strip_suffix(after) {
        Some(rest) => (&held[..held.len() - after.len()], rest),
        None => (held, now),
    };
    let (lo, hi, came) = super::typed_edit(held, now);
    (start + lo, start + hi, came)
}

/// Whether `now` is still what the keyboard held (`before`) when it was told `told`, or that
/// typed on: Android's thread hands over what it is told a moment later, and the difference
/// between two parts of a text is nothing anyone typed.
pub fn not_yet_told(before: &str, told: &str, now: &str) -> bool {
    let size = |old: &str| {
        let (lo, hi, came) = super::typed_edit(old, now);
        hi - lo + came.chars().count()
    };
    now != told && (now == before || size(before) < size(told))
}

#[cfg(test)]
mod tests {
    use super::*;
    use unicode_segmentation::UnicodeSegmentation;

    /// The most the library's input connection takes (MAX_LENGTH_FOR_SINGLE_LINE_EDIT_TEXT).
    const ROOM: usize = 5000;
    const FAMILY: &str = "👨‍👩‍👧‍👦";

    /// Long texts of many lines: links, emoji of several characters, Arabic with its marks, and
    /// all of them.
    fn texts() -> Vec<String> {
        let lines = |one: &dyn Fn(usize) -> String| (0..6000).map(one).collect::<String>();
        vec![
            lines(&|k| format!("https://example.com/files/{k}.zip\n")),
            lines(&|k| format!("{FAMILY}{k}👍🏽🇹🇳")),
            lines(&|k| format!("مُحَمَّدٌ {k} تَحْمِيل ")),
            lines(&|k| format!("a{FAMILY}شَدَّة{k}e\u{301}\n")),
        ]
    }

    fn splice(text: &str, (lo, hi, came): &(usize, usize, String)) -> String {
        let (a, b) = (byte_at(text, *lo), byte_at(text, *hi));
        format!("{}{came}{}", &text[..a], &text[b..])
    }

    #[test]
    fn a_short_text_is_told_whole() {
        for text in ["", "https://example.com/a", "é😀 شَدَّة"] {
            let n = text.chars().count();
            let p = part(text, (n, n));
            assert_eq!((p.start, p.text.as_str()), (0, text));
            assert!(holds(text, (n, n), 0, text));
            assert!(!holds(&format!("{text}x"), (n, n), 0, text));
        }
    }

    /// The keyboard's part of a long text fits its room, holds the cursor, and is cut between
    /// whole characters, wherever the cursor is.
    #[test]
    fn a_long_text_is_told_round_the_cursor() {
        for text in texts() {
            assert!(units(&text) > 10 * ROOM);
            // The byte offsets between two whole characters.
            let mut edges: std::collections::HashSet<usize> =
                text.grapheme_indices(true).map(|(i, _)| i).collect();
            edges.insert(text.len());
            let n = text.chars().count();
            // Many places near the middle: the cuts fall on every kind of character.
            let places = [0, 1, n - 1, n].into_iter().chain(n / 2..n / 2 + 40);
            for c in places {
                let p = part(&text, (c, c));
                assert!(units(&p.text) <= WHOLE);
                let a = byte_at(&text, p.start);
                assert!(!p.text.contains('\n') && stands(&text, p.start, &p.text));
                assert!(edges.contains(&a) && edges.contains(&(a + p.text.len())));
                let (at, _) = sel_within((c, c), p.start, &p.text);
                assert_eq!(p.start + at, c, "the cursor is in the part");
                assert!(holds(&text, (c, c), p.start, &p.text));
                // Android counts UTF-16 units: there and back it is the same place.
                let (u, _) = crate::android::utf16_span(&p.text, (at, at));
                assert_eq!(crate::android::chars_at_utf16(&p.text, u), at);
            }
        }
    }

    /// Typing, deleting and correcting at the start, in the middle and at the end change that
    /// place of the box's text and nothing else.
    #[test]
    fn what_the_keyboard_changes_leaves_the_rest() {
        for text in texts() {
            let n = text.chars().count();
            for c in [0, n / 2, n] {
                let p = part(&text, (c, c));
                let (at, _) = sel_within((c, c), p.start, &p.text);
                let cut = byte_at(&p.text, at);
                for came in ["x", "😀", "شَدَّة", "two words"] {
                    let now = format!("{}{came}{}", &p.text[..cut], &p.text[cut..]);
                    let whole = byte_at(&text, c);
                    let want = format!("{}{came}{}", &text[..whole], &text[whole..]);
                    let change = edit((c, c), p.start, &p.text, &now);
                    assert_eq!(splice(&text, &change), want);
                    // The keyboard goes on with its part, the word it composes undisturbed.
                    let after = c + came.chars().count();
                    assert!(holds(&want, (after, after), p.start, &now));
                    assert!(units(&now) < ROOM, "the library cuts nothing off");
                }
                if c > 0 {
                    let gone = byte_at(&p.text, at - 1);
                    let now = format!("{}{}", &p.text[..gone], &p.text[cut..]);
                    let change = edit((c, c), p.start, &p.text, &now);
                    let (a, b) = (byte_at(&text, c - 1), byte_at(&text, c));
                    assert_eq!(
                        splice(&text, &change),
                        format!("{}{}", &text[..a], &text[b..])
                    );
                }
            }
        }
    }

    /// The cursor moved near a cut, or a part grown too long: a new part.
    #[test]
    fn a_new_part_when_the_old_one_no_longer_does() {
        let text = &texts()[0];
        let n = text.chars().count();
        let p = part(text, (n / 2, n / 2));
        for c in [p.start + 1, p.start + p.text.chars().count() - 1, 0, n] {
            assert!(!holds(text, (c, c), p.start, &p.text));
        }
        assert!(!holds(text, (n, n), 0, text));
        // Another text at that place (Paste, Clear, a look-up).
        assert!(!holds(
            &text.replace("files", "music"),
            (n / 2, n / 2),
            p.start,
            &p.text
        ));
    }

    /// All selected, longer than a part: typing replaces it all and Backspace deletes it all,
    /// as the screen shows it selected.
    #[test]
    fn a_selection_longer_than_the_part_is_replaced_whole() {
        for text in texts() {
            let n = text.chars().count();
            for sel in [(0, n), (10, n - 10)] {
                let p = part(&text, sel);
                assert!(units(&p.text) <= WHOLE);
                assert!(holds(&text, sel, p.start, &p.text));
                let (a, b) = sel_within(sel, p.start, &p.text);
                assert!(a < b);
                let (from, to) = (byte_at(&p.text, a), byte_at(&p.text, b));
                for came in ["h", ""] {
                    let now = format!("{}{came}{}", &p.text[..from], &p.text[to..]);
                    assert_eq!(
                        edit(sel, p.start, &p.text, &now),
                        (sel.0, sel.1, came.to_owned())
                    );
                }
            }
        }
    }

    /// The long selection let go and a letter typed, or one deleted, before the app looks: only
    /// that changes, never the whole selection.
    #[test]
    fn a_selection_let_go_and_typed_after_stays() {
        for text in texts() {
            let n = text.chars().count();
            let sel = (0, n);
            let p = part(&text, sel);
            let len = p.text.chars().count();
            let typed = edit(sel, p.start, &p.text, &format!("{}x", p.text));
            assert_eq!(splice(&text, &typed), format!("{text}x"));
            let first = edit(sel, p.start, &p.text, &format!("x{}", p.text));
            let at = byte_at(&text, p.start);
            assert_eq!(
                splice(&text, &first),
                format!("{}x{}", &text[..at], &text[at..])
            );
            let fewer = &p.text[..byte_at(&p.text, len - 1)];
            let deleted = edit(sel, p.start, &p.text, fewer);
            assert_eq!(splice(&text, &deleted), text[..byte_at(&text, n - 1)]);
        }
    }

    /// Lines stay lines: the keyboard, told a space for each break, types in one of them, or
    /// deletes the break before the cursor, and the others are as they were.
    #[test]
    fn typing_leaves_the_line_breaks() {
        let text = "https://a.b/1\nhttps://a.b/2\nhttps://a.b/3";
        let p = part(text, (27, 27));
        assert_eq!(p.text, "https://a.b/1 https://a.b/2 https://a.b/3");
        assert!(holds(text, (27, 27), 0, &p.text));
        let change = |c: usize, now: &str| splice(text, &edit((c, c), 0, &p.text, now));
        assert_eq!(
            change(27, "https://a.b/1 https://a.b/2x https://a.b/3"),
            "https://a.b/1\nhttps://a.b/2x\nhttps://a.b/3"
        );
        // A space at the end of a line stays on that line.
        assert_eq!(
            change(27, "https://a.b/1 https://a.b/2  https://a.b/3"),
            "https://a.b/1\nhttps://a.b/2 \nhttps://a.b/3"
        );
        assert_eq!(
            change(14, "https://a.b/1https://a.b/2 https://a.b/3"),
            "https://a.b/1https://a.b/2\nhttps://a.b/3"
        );
    }

    /// The keyboard still holding the part before is no typing; typing on the new part is.
    #[test]
    fn the_part_before_isnt_typing() {
        let text = &texts()[0];
        let n = text.chars().count();
        let (old, new) = (part(text, (0, 0)).text, part(text, (n, n)).text);
        assert!(not_yet_told(&old, &new, &old));
        assert!(not_yet_told(&old, &new, &format!("x{old}")));
        assert!(!not_yet_told(&old, &new, &new));
        assert!(!not_yet_told(&old, &new, &format!("{new}x")));
    }
}
