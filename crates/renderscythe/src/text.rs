//! A tiny 3x5 pixel font for HUD text: A-Z, 0-9, '-', '.' and space.

/// One octal digit per row, top row first.
const LETTERS: [u16; 26] = [
    0o25755, 0o65656, 0o34443, 0o65556, 0o74647, 0o74644, 0o34553, 0o55755, 0o72227,
    0o11152, 0o55655, 0o44447, 0o57755, 0o65555, 0o25552, 0o65644, 0o25563, 0o65655,
    0o34216, 0o72222, 0o55557, 0o55552, 0o55775, 0o55255, 0o55222, 0o71247,
];
const DIGITS: [u16; 10] = [
    0o75557, 0o26227, 0o61247, 0o61216, 0o55711, 0o74616, 0o34652, 0o71222, 0o25252, 0o25316,
];

pub(crate) fn glyph(c: char) -> u16 {
    match c.to_ascii_uppercase() {
        c @ 'A'..='Z' => LETTERS[c as usize - 'A' as usize],
        c @ '0'..='9' => DIGITS[c as usize - '0' as usize],
        '-' => 0o00700,
        '.' => 0o00002,
        _ => 0,
    }
}
