//! Markdown as models write it, drawn for a terminal. Whatever it does not know, it shows as written.

mod blocks;
mod code;
mod draw;
mod inline;
mod table;

pub use blocks::{MdBlock, parse};
pub use code::code_line;
pub(crate) use draw::draw;
pub use inline::inline;

/// The text of the nth block of code in a reply.
pub fn nth_code(text: &str, index: usize) -> Option<String> {
    let codes = parse(text).into_iter().filter_map(|block| match block {
        MdBlock::Code { lines, .. } => Some(lines.join("\n")),
        _ => None,
    });
    codes.into_iter().nth(index)
}
