//! The model of a single-line text box.

/// Text with a caret, a selection and undo.
#[derive(Debug, Default)]
pub struct Edit {
    text: String,
    caret: usize,
    /// The other end of the selection; equal to the caret when nothing is selected.
    anchor: usize,
    undo: Vec<(String, usize)>,
    /// Whether the last change was typing, which joins the next typed character in one undo step.
    typing: bool,
    /// The most characters it holds; 0 for no limit.
    limit: usize,
    /// Whether the text is a secret: drawn as dots, never copied.
    secret: bool,
    /// Whether the user has changed the text since it was last set.
    edited: bool,
    /// How far the text is scrolled to the left, in logical pixels.
    pub scroll: f32,
}

const UNDO_STEPS: usize = 50;

impl Edit {
    /// Creates an empty box that holds at most `limit` characters.
    pub fn with_limit(limit: usize) -> Self {
        Self { limit, ..Self::default() }
    }

    /// Creates an empty box for a secret.
    pub fn secret() -> Self {
        Self { secret: true, ..Self::default() }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn caret(&self) -> usize {
        self.caret
    }

    pub fn is_secret(&self) -> bool {
        self.secret
    }

    pub fn is_edited(&self) -> bool {
        self.edited
    }

    /// The selected byte range.
    pub fn selection(&self) -> std::ops::Range<usize> {
        self.caret.min(self.anchor)..self.caret.max(self.anchor)
    }

    /// The selected text; `None` when nothing is selected or the text is a secret.
    pub fn copy(&self) -> Option<&str> {
        (!self.secret && !self.selection().is_empty()).then(|| &self.text[self.selection()])
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Replaces everything and forgets the undo steps.
    pub fn set(&mut self, text: &str) {
        self.text = text.to_owned();
        (self.caret, self.anchor) = (text.len(), text.len());
        self.undo.clear();
        self.typing = false;
        self.edited = false;
        self.scroll = 0.0;
    }

    pub fn select_all(&mut self) {
        (self.anchor, self.caret) = (0, self.text.len());
    }

    /// Selects the word at a byte index.
    pub fn select_word(&mut self, index: usize) {
        self.anchor = self.word_before(index + self.text[index..].chars().next().map_or(0, char::len_utf8));
        self.caret = index;
        self.caret = self.text[index..].find(char::is_whitespace).map_or(self.text.len(), |i| index + i);
    }

    /// Moves the caret, extending the selection or dropping it.
    pub fn move_to(&mut self, index: usize, extend: bool) {
        self.caret = index;
        if !extend {
            self.anchor = index;
        }
        self.typing = false;
    }

    /// Moves left by a character or word.
    pub fn left(&mut self, word: bool, extend: bool) {
        let index = match self.selection() {
            range if !range.is_empty() && !extend && !word => range.start,
            _ if word => self.word_before(self.caret),
            _ => self.before(self.caret),
        };
        self.move_to(index, extend);
    }

    /// Moves right by a character or word.
    pub fn right(&mut self, word: bool, extend: bool) {
        let index = match self.selection() {
            range if !range.is_empty() && !extend && !word => range.end,
            _ if word => self.word_after(self.caret),
            _ => self.after(self.caret),
        };
        self.move_to(index, extend);
    }

    /// Replaces the selection. Line breaks become spaces, other control characters are dropped.
    pub fn insert(&mut self, text: &str, typed: bool) {
        let mut text: String = text
            .trim_end_matches(['\r', '\n'])
            .replace("\r\n", " ")
            .chars()
            .map(|c| if c == '\n' || c == '\r' || c == '\t' { ' ' } else { c })
            .filter(|c| !c.is_control())
            .collect();
        if self.limit > 0 {
            let kept = self.text.chars().count() - self.text[self.selection()].chars().count();
            text = text.chars().take(self.limit.saturating_sub(kept)).collect();
        }
        if text.is_empty() {
            return;
        }
        self.remember(typed && self.selection().is_empty());
        self.replace(&text);
        self.typing = typed;
    }

    /// Deletes the selection, or a character or word before the caret.
    pub fn backspace(&mut self, word: bool) {
        self.delete(|edit| if word { edit.word_before(edit.caret) } else { edit.before(edit.caret) });
    }

    /// Deletes the selection, or a character or word after the caret.
    pub fn delete_forward(&mut self, word: bool) {
        self.delete(|edit| if word { edit.word_after(edit.caret) } else { edit.after(edit.caret) });
    }

    pub fn undo(&mut self) {
        if let Some((text, caret)) = self.undo.pop() {
            self.text = text;
            (self.caret, self.anchor) = (caret, caret);
            self.typing = false;
            self.edited = true;
        }
    }

    fn delete(&mut self, to: impl Fn(&Self) -> usize) {
        let to = if self.selection().is_empty() { to(self) } else { self.anchor };
        if to != self.caret {
            self.remember(false);
            self.anchor = to;
            self.replace("");
        }
    }

    fn replace(&mut self, text: &str) {
        let range = self.selection();
        self.text.replace_range(range.clone(), text);
        self.caret = range.start + text.len();
        self.anchor = self.caret;
        self.edited = true;
    }

    fn remember(&mut self, join: bool) {
        if !(join && self.typing) {
            self.undo.push((self.text.clone(), self.caret));
            if self.undo.len() > UNDO_STEPS {
                self.undo.remove(0);
            }
        }
        self.typing = false;
    }

    fn before(&self, index: usize) -> usize {
        self.text[..index].char_indices().next_back().map_or(0, |(i, _)| i)
    }

    fn after(&self, index: usize) -> usize {
        self.text[index..].chars().next().map_or(index, |c| index + c.len_utf8())
    }

    fn word_before(&self, index: usize) -> usize {
        let text = self.text[..index].trim_end();
        text.rfind(char::is_whitespace).map_or(0, |i| self.after(i))
    }

    fn word_after(&self, index: usize) -> usize {
        let rest = &self.text[index..];
        let word = rest.find(char::is_whitespace).unwrap_or(rest.len());
        index + word + (rest[word..].len() - rest[word..].trim_start().len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(text: &str) -> Edit {
        let mut e = Edit::default();
        e.set(text);
        e
    }

    #[test]
    fn typing_and_deleting() {
        let mut e = edit("");
        for c in ["к", "о", "т"] {
            e.insert(c, true);
        }
        assert_eq!((e.text(), e.caret()), ("кот", 6));
        e.left(false, false);
        e.backspace(false);
        assert_eq!(e.text(), "кт");
        e.delete_forward(false);
        assert_eq!(e.text(), "к");
        e.delete_forward(false);
        e.backspace(false);
        e.backspace(false);
        assert_eq!((e.text(), e.caret()), ("", 0));
    }

    #[test]
    fn selections_are_replaced() {
        let mut e = edit("red fox");
        e.left(true, true);
        assert_eq!(e.copy(), Some("fox"));
        e.insert("panda", false);
        assert_eq!(e.text(), "red panda");
        e.select_all();
        e.left(false, false);
        assert_eq!((e.caret(), e.copy()), (0, None));
        e.select_word(5);
        assert_eq!(e.copy(), Some("panda"));
        e.right(false, false);
        assert_eq!(e.caret(), 9);
    }

    #[test]
    fn words_are_skipped_with_their_spaces() {
        let mut e = edit("one two  three");
        e.left(true, false);
        assert_eq!(e.caret(), 9);
        e.backspace(true);
        assert_eq!(e.text(), "one three");
        e.move_to(0, false);
        e.right(true, false);
        assert_eq!(e.caret(), 4);
        e.delete_forward(true);
        assert_eq!(e.text(), "one ");
    }

    #[test]
    fn typing_is_one_undo_step() {
        let mut e = edit("a");
        e.insert("b", true);
        e.insert("c", true);
        e.insert("XY", false);
        assert_eq!(e.text(), "abcXY");
        e.undo();
        assert_eq!(e.text(), "abc");
        e.undo();
        assert_eq!((e.text(), e.can_undo()), ("a", false));
        e.undo();
        assert_eq!(e.text(), "a");
    }

    #[test]
    fn pasted_text_is_cleaned_and_limited() {
        let mut e = Edit::with_limit(6);
        e.insert("a\r\nb\tc\u{7}\n", false);
        assert_eq!(e.text(), "a b c");
        e.insert("1234", false);
        assert_eq!(e.text(), "a b c1");
        e.insert("2", true);
        assert_eq!(e.text(), "a b c1");
        e.select_all();
        e.insert("123456789", false);
        assert_eq!(e.text(), "123456");
    }

    #[test]
    fn secrets_cannot_be_copied() {
        let mut e = Edit::secret();
        e.set("key");
        assert!(!e.is_edited());
        e.select_all();
        assert_eq!(e.copy(), None);
        e.insert("x", true);
        assert!(e.is_edited());
    }
}
