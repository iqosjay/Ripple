use ripple_wire::pb::ErrorCode;
use std::collections::HashSet;
pub(super) fn validate_ids(ids: &[i64]) -> Result<(), ErrorCode> {
    if !(1..=256).contains(&ids.len()) {
        return Err(ErrorCode::InvalidArgument);
    }
    let mut seen = HashSet::with_capacity(ids.len());
    if ids.iter().any(|&id| id <= 0 || !seen.insert(id)) {
        return Err(ErrorCode::InvalidArgument);
    }
    Ok(())
}
