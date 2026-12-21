use freehand_engine::truncate_middle;
use proptest::prelude::*;

proptest! {
    /// TC-02-011 (Covers REQ-02-004, REQ-02-007):
    /// truncate_middle must never panic on arbitrary UTF-8 (including multibyte chars)
    /// and must include the full_path notice whenever truncation occurs.
    #[test]
    fn tc_02_011_truncate_middle_utf8_safe(
        text in "\\PC{0,200}",
        limit in 10usize..120,
    ) {
        let out = truncate_middle(&text, limit, "/tmp/out.txt");
        if text.chars().count() > limit {
            prop_assert!(out.contains("/tmp/out.txt"));
        } else {
            prop_assert_eq!(out, text);
        }
    }
}
