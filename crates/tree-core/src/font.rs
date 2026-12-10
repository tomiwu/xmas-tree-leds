//! Reads a text into the items that the text effects show, one after the other.
//!
//! An item is a capital letter (or a digit or a sign), a pictogram or a gap
//! between two words. The reader makes every letter a capital letter, also the
//! Polish letters (`ł` gives `Ł`). A Unicode emoji (`🎄`) or an alias between
//! colons (`:tree:`) gives a pictogram. A character that the font does not have
//! is skipped.
//! A space gives one gap. Spaces at the start and at the end give no gap, and a
//! row of spaces gives one gap.

use core::char::ToUppercase;
use core::str::Chars;

use crate::emoji;
use crate::strokes::glyph;

/// One thing that the effect shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    /// A capital letter, a digit or a sign that the stroke font has.
    Letter(char),
    /// A pictogram of the `emoji` module, by number.
    Emoji(usize),
    /// The pause between two words.
    Gap,
}

/// What the reader finds in the text.
enum Raw {
    Item(Item),
    Space,
}

/// The items of a text. It is a cheap iterator that does not allocate.
#[derive(Clone)]
pub struct Items<'a> {
    chars: Chars<'a>,
    upper: Option<ToUppercase>,
    /// A space came after a letter, and no letter came after the space yet.
    gap_due: bool,
    /// An item that waits behind a gap.
    held: Option<Item>,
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

    /// Return the next letter of the upper case form of the last character.
    fn pending_letter(&mut self) -> Option<Item> {
        let upper = self.upper.as_mut()?;
        upper.find(|c| glyph(*c).is_some()).map(Item::Letter)
    }

    /// Return the next letter, pictogram or space of the text.
    fn raw(&mut self) -> Option<Raw> {
        loop {
            if let Some(item) = self.pending_letter() {
                return Some(Raw::Item(item));
            }
            let c = self.chars.next()?;
            if let Some(raw) = self.classify(c) {
                return Some(raw);
            }
        }
    }

    /// Return the space or the pictogram for `c`. Any other character waits
    /// as upper case letters and gives `None`.
    fn classify(&mut self, c: char) -> Option<Raw> {
        if c.is_whitespace() {
            return Some(Raw::Space);
        }
        let index = self.emoji_at(c);
        if index.is_none() {
            self.upper = Some(c.to_uppercase());
        }
        index.map(|index| Raw::Item(Item::Emoji(index)))
    }

    /// Return the pictogram that starts with the character `c`. An alias takes
    /// the characters up to the second colon.
    fn emoji_at(&mut self, c: char) -> Option<usize> {
        if c != ':' {
            return emoji::by_char(c);
        }
        let rest = self.chars.as_str();
        let end = rest.find(':')?;
        let index = emoji::by_alias(&rest[..end])?;
        self.chars = rest[end + 1..].chars();
        Some(index)
    }

    /// Return the next item that is not a gap. A space sets `gap_due`.
    fn next_item(&mut self) -> Option<Item> {
        loop {
            match self.raw()? {
                Raw::Space => self.gap_due = self.started,
                Raw::Item(item) => {
                    self.started = true;
                    return Some(item);
                }
            }
        }
    }
}

impl Iterator for Items<'_> {
    type Item = Item;

    fn next(&mut self) -> Option<Item> {
        if let Some(item) = self.held.take() {
            return Some(item);
        }
        let item = self.next_item()?;
        if core::mem::take(&mut self.gap_due) {
            self.held = Some(item);
            return Some(Item::Gap);
        }
        Some(item)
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
                Item::Emoji(_) => '#',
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
        assert_eq!(letters("a 😬 b"), "A_B");
        assert_eq!(letters("😬"), "");
    }

    #[test]
    fn a_unicode_emoji_gives_a_pictogram() {
        assert_eq!(items("🎄"), [Item::Emoji(2)]);
        assert_eq!(items("❤️"), [Item::Emoji(0)]);
        assert_eq!(
            items("A⭐B"),
            [Item::Letter('A'), Item::Emoji(1), Item::Letter('B')]
        );
    }

    #[test]
    fn an_alias_gives_a_pictogram_in_any_case() {
        assert_eq!(items(":tree:"), [Item::Emoji(2)]);
        assert_eq!(
            items(":HEART: :Star:"),
            [Item::Emoji(0), Item::Gap, Item::Emoji(1)]
        );
        assert_eq!(
            items("Hi:bell:"),
            [Item::Letter('H'), Item::Letter('I'), Item::Emoji(7)]
        );
    }

    #[test]
    fn a_colon_that_is_not_an_alias_is_skipped() {
        assert_eq!(letters("a:b"), "AB");
        assert_eq!(letters("a:nope:b"), "ANOPEB");
        assert_eq!(letters("a:tree"), "ATREE");
        assert_eq!(letters("::"), "");
        assert_eq!(items("::tree::"), [Item::Emoji(2)]);
    }

    #[test]
    fn a_picture_follows_the_rules_for_the_gaps() {
        assert_eq!(
            items(" 🎄  :gift: "),
            [Item::Emoji(2), Item::Gap, Item::Emoji(5)]
        );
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
