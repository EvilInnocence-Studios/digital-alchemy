use da_schema::{AssetCatalog, AssetCatalogEntry};
use rand::Rng;
use rand_chacha::ChaCha8Rng;

/// Deterministically selects an asset from `catalog` matching all `required_tags`
/// and fitting within `max_extents` (if specified).
pub fn query_catalog<'a>(
    catalog: &'a AssetCatalog,
    required_tags: &[&str],
    max_extents: Option<[f32; 3]>,
    rng: &mut ChaCha8Rng,
) -> Option<&'a AssetCatalogEntry> {
    let candidates: Vec<&AssetCatalogEntry> = catalog
        .assets
        .iter()
        .filter(|entry| {
            let tags_ok = required_tags
                .iter()
                .all(|req| entry.tags.iter().any(|t| t.eq_ignore_ascii_case(req)));
            if !tags_ok {
                return false;
            }
            if let Some(max_ext) = max_extents {
                let ext = entry.extents();
                ext[0] <= max_ext[0] && ext[1] <= max_ext[1] && ext[2] <= max_ext[2]
            } else {
                true
            }
        })
        .collect();

    if candidates.is_empty() {
        return None;
    }
    let idx = rng.gen_range(0..candidates.len());
    Some(candidates[idx])
}
