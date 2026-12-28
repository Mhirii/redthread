//! Where JMeter's `${...}` end. The credentials are removed with the same rule that the script is
//! read with later, or one could hide between the two.

/// Where the `}` of a reference is, given what follows its `${`. In the arguments of a function,
/// other braces are text, and only the `)` after them ends it.
pub fn end_of_reference(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let function = text.starts_with("__");
    let mut inside = 0_usize;
    let mut parentheses = 0_usize;
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        match byte {
            b'\\' => at += 1,
            b'$' if bytes.get(at + 1) == Some(&b'{') => {
                inside += 1;
                at += 1;
            }
            b'}' if inside > 0 => inside -= 1,
            b'}' if parentheses == 0 => return Some(at),
            b'(' if function && inside == 0 => parentheses += 1,
            b')' if inside == 0 => parentheses = parentheses.saturating_sub(1),
            _ => {}
        }
        at += 1;
    }
    None
}
