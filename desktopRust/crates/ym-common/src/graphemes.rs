//! Text as a reader counts it (projectcommon.text.Graphemes): extended grapheme clusters, so an
//! emoji sequence, a flag or a letter with its marks is one.

use unicode_segmentation::UnicodeSegmentation;

pub fn count(text: &str) -> usize {
    text.graphemes(true).count()
}

pub fn first(text: &str) -> Option<&str> {
    text.graphemes(true).next()
}
