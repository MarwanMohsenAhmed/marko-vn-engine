//! Phase A P0 regression tests for UTF-8 safe slicing in `vn-ui` rich text parsing.

use vn_ui::richtext::parse_rich_text;
use vn_ui::Color;

#[test]
fn parse_rich_text_multibyte_utf8_hex_color_never_panics() {
    // 6-byte and 8-byte UTF-8 payloads that previously panicked on `&digits[0..2]` / `[2..4]`.
    let hostile_inputs = [
        "{color=#€€}hello{/color}", // 6 bytes (3 + 3)
        "{color=#\u{0627}a\u{0623}b}\u{0645}\u{0631}\u{062d}\u{0628}\u{0627}{/color}", // 6 bytes (2 + 1 + 2 + 1)
        "{color=#🔥💧}emoji{/color}", // 8 bytes (4 + 4)
        "{color=#\u{0623}\u{0628}\u{062c}\u{062f}}arabic{/color}", // 8 bytes (2 + 2 + 2 + 2)
        "{color=#€€€}nine{/color}",   // 9 bytes
    ];

    for input in hostile_inputs {
        let parsed = parse_rich_text(input);
        assert!(
            !parsed.plain.is_empty(),
            "hostile input `{input}` must parse without panic"
        );
    }

    // Valid 6-digit and 8-digit ASCII hex colors continue working.
    let ok6 = parse_rich_text("{color=#ff00aa}\u{0645}\u{0631}\u{062d}\u{0628}\u{0627}{/color}");
    assert_eq!(ok6.plain, "\u{0645}\u{0631}\u{062d}\u{0628}\u{0627}");
    assert_eq!(ok6.spans.len(), 1);
    assert_eq!(ok6.spans[0].color, Some(Color::rgb(0xff, 0x00, 0xaa)));

    let ok8 = parse_rich_text("{color=#11223380}hi{/color}");
    assert_eq!(ok8.plain, "hi");
    assert_eq!(
        ok8.spans[0].color,
        Some(Color::rgba(0x11, 0x22, 0x33, 0x80))
    );
}
