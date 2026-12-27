use crate::access::id;

id!(CampaignId);
id!(RunId);
id!(FileId);
id!(ElementId);
id!(DependencyId);
id!(ProblemId);
id!(NodeId);
id!(LinkId);
id!(ParagraphId);
id!(ProposalId);
id!(BatchId);
id!(MessageId);
id!(RequestId);

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::NodeId;

    #[test]
    fn ids_are_map_keys_in_json() {
        let map = BTreeMap::from([(NodeId(1), 7)]);
        let text = r#"{"00000000-0000-0000-0000-000000000001":7}"#;
        assert_eq!(serde_json::to_string(&map).unwrap(), text);
        assert_eq!(
            serde_json::from_str::<BTreeMap<NodeId, u8>>(text).unwrap(),
            map
        );
        assert!(serde_json::from_str::<BTreeMap<NodeId, u8>>(r#"{"one":7}"#).is_err());
    }
}
