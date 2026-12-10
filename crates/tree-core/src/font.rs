//! Reads a text into the items that the text effects show, one after the other.
//!
//! An item is a capital letter (or a digit or a sign) or a gap between two words.
//! The reader makes every letter a capital letter, also the Polish letters
//! (`ł` gives `Ł`). A character that the stroke font does not have is skipped.
//! A space gives one gap. Spaces at the start and at the end give no gap, and a
//! row of spaces gives one gap.

use core::char::ToUppercase;
use core::str::Chars;

use crate::strokes::glyph;

/// One thing that the effect shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    /// A capital letter, a digit or a sign that the stroke font has.
    Letter(char),
    /// The pause between two words.
    Gap,
}

/// The items of a text. It is a cheap iterator that does not allocate.
#[derive(Clone)]
pub struct Items<'a> {
    chars: Chars<'a>,
    upper: Option<ToUppercase>,
    /// A space came after a letter, and no letter came after the space yet.
    gap_due: bool,
    /// A letter that waits behind a gap.
    held: Option<char>,
    started: bool,
}

impl<'a> Items<'a> {
    pub fn new(text: &'a str) -> Self {
        Self {
            chars: text.chars(),
            upper: None,
            gap_due: false,
            held: None,
            started: false,
        }
    }

    /// Return the next capital character of the text.
    fn next_capital(&mut self) -> Option<char> {
        loop {
            if let Some(c) = self.upper.as_mut().and_then(Iterator::next) {
                return Some(c);
            }
            self.upper = Some(self.chars.next()?.to_uppercase());
        }
    }
}

impl Items<'_> {
    /// Return the next capital character that the font has. A space sets `gap_due`.
    fn next_letter(&mut self) -> Option<char> {
        loop {
            let c = self.next_capital()?;
            if c.is_whitespace() {
                self.gap_due = self.started;
            } else if glyph(c).is_some() {
                self.started = true;
                return Some(c);
            }
        }
    }
}

impl Iterator for Items<'_> {
    type Item = Item;

    fn next(&mut self) -> Option<Item> {
        if let Some(c) = self.held.take() {
            return Some(Item::Letter(c));
        }
        let c = self.next_letter()?;
        if core::mem::take(&mut self.gap_due) {
            self.held = Some(c);
            return Some(Item::Gap);
        }
        Some(Item::Letter(c))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    fn items(text: &str) -> Vec<Item> {
        Items::new(text).collect()
    }

    fn letters(text: &str) -> std::string::String {
        Items::new(text)
            .map(|item| match item {
                Item::Letter(c) => c,
                Item::Gap => '_',
            })
            .collect()
    }

    #[test]
    fn every_letter_is_a_capital_letter() {
        assert_eq!(letters("Wesołych Świąt"), "WESOŁYCH_ŚWIĄT");
        assert_eq!(letters("ąćęłńóśźż"), "ĄĆĘŁŃÓŚŹŻ");
        assert_eq!(letters("abcxyz"), "ABCXYZ");
    }

    #[test]
    fn a_double_s_comes_from_the_sharp_s() {
        assert_eq!(letters("straße"), "STRASSE");
    }

    #[test]
    fn digits_and_signs_are_letters_of_the_font() {
        assert_eq!(letters("2026!"), "2026!");
        assert_eq!(letters("a-b, c?"), "A-B,_C?");
    }

    #[test]
    fn a_row_of_spaces_gives_one_gap() {
        assert_eq!(letters("a   b\t\nc"), "A_B_C");
    }

    #[test]
    fn spaces_at_the_ends_give_no_gap() {
        assert_eq!(letters("  ab  "), "AB");
        assert!(items("   ").is_empty());
        assert!(items("").is_empty());
    }

    #[test]
    fn a_character_that_the_font_does_not_have_is_skipped() {
        assert_eq!(letters("a€b"), "AB");
        assert_eq!(letters("a 🎄 b"), "A_B");
        assert_eq!(letters("🎄"), "");
    }

    #[test]
    fn the_items_can_be_read_twice() {
        let reader = Items::new("Hej Ty");
        assert_eq!(reader.clone().count(), reader.count());
        assert_eq!(
            items("A B"),
            [Item::Letter('A'), Item::Gap, Item::Letter('B')]
        );
    }
}
