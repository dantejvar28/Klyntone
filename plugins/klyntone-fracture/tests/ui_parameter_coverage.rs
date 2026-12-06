//! The editor must expose exactly the frozen 144-ID contract, with no gaps,
//! no duplicates and no invented IDs.

use std::collections::{BTreeMap, BTreeSet};

use klyntone_fracture::editor::{PAGE_IDS, ui_param_ids};
use klyntone_fracture::params::{FractureParamsNicePlug, PARAM_COUNT, PARAM_SPECS, spec_for};
use nice_plug::prelude::Params;

#[test]
fn ui_parameter_coverage_is_exactly_the_frozen_contract() {
    let ids = ui_param_ids();
    assert_eq!(ids.len(), PARAM_COUNT, "UI must bind all 144 IDs");

    let unique: BTreeSet<&str> = ids.iter().copied().collect();
    assert_eq!(unique.len(), PARAM_COUNT, "duplicate UI ID");

    let specs: BTreeSet<&str> = PARAM_SPECS.iter().map(|spec| spec.id).collect();
    assert_eq!(unique, specs, "UI union differs from PARAM_SPECS");

    for id in &ids {
        assert!(spec_for(id).is_some(), "UI shows unknown ID {id}");
    }
    for spec in PARAM_SPECS.iter() {
        assert!(unique.contains(spec.id), "ID {} is not reachable", spec.id);
    }
}

#[test]
fn page_groups_have_no_duplicates_and_sum_to_144() {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let mut total = 0usize;
    for (group, ids) in PAGE_IDS {
        assert!(!ids.is_empty(), "empty group {group}");
        for id in *ids {
            assert!(seen.insert(*id), "ID {id} appears twice (group {group})");
            total += 1;
        }
        counts.insert(group, ids.len());
    }
    assert_eq!(total, PARAM_COUNT, "page groups sum to {total}");
    assert_eq!(counts.len(), 13, "expected thirteen UI groups");
}

#[test]
fn every_param_map_entry_is_covered() {
    let params = FractureParamsNicePlug::default();
    let map: BTreeSet<String> = params
        .param_map()
        .into_iter()
        .map(|(id, _, _)| id)
        .collect();
    let ui: BTreeSet<String> = ui_param_ids().into_iter().map(str::to_owned).collect();
    assert_eq!(map, ui, "param_map and UI coverage differ");
}
