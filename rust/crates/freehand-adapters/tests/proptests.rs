use freehand_adapters::{providers, wsclient};
use proptest::prelude::*;

proptest! {
    /// TC-03-011 (Covers REQ-03-002, REQ-03-003):
    /// WebSocket frame masking is an exact involution, and remapped Anthropic tool IDs
    /// always satisfy ^[a-zA-Z0-9_-]{1,64}$.
    #[test]
    fn tc_03_011_ws_mask_and_tool_id_invariants(
        payload in prop::collection::vec(any::<u8>(), 0..256),
        mask in any::<[u8; 4]>(),
        raw_id in "\\PC{1,128}",
    ) {
        let masked = wsclient::mask_payload(&payload, mask);
        let unmasked = wsclient::mask_payload(&masked, mask);
        prop_assert_eq!(unmasked, payload);

        let mapped = providers::remap_anthropic_tool_id(&raw_id);
        prop_assert!(!mapped.is_empty() && mapped.len() <= 64);
        prop_assert!(mapped.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'));
    }
}
