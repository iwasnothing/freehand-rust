use freehand_core::{modelmetadata, safepath};
use proptest::prelude::*;
use std::path::Path;

proptest! {
    /// TC-01-015 (Covers REQ-01-007, REQ-01-010):
    /// SafePath must never panic on arbitrary input paths, and fit_effort must
    /// always select a member of the non-empty supported set.
    #[test]
    fn tc_01_015_safepath_and_effort_invariants(
        rel in "[a-zA-Z0-9_./-]{0,64}",
        req_idx in 0usize..6,
    ) {
        let root = Path::new("/tmp/freehand-prop-root");
        let _ = safepath::check_within(root, &root.join(&rel), false);

        let levels = ["none", "low", "medium", "high", "xhigh", "max"];
        let supported = ["low", "high"];
        let chosen = modelmetadata::fit_effort(levels[req_idx], &supported);
        prop_assert!(chosen.as_deref().is_some_and(|c| supported.contains(&c)));
    }
}
