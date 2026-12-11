#[allow(unused_imports)]
use crate::common::office_visit;
#[allow(unused_imports)]
use crate::common::venue_walk;
#[test]
fn visitors_use_the_fitted_reception_and_office_staff_share_a_saved_shift() {
    let r = worldgen::regional::RegionalWorld::with_version(
        170219,
        worldgen::regional::FITTED_OFFICE_REGION_GENERATOR_VERSION,
    )
    .unwrap();
    office_visit::visit(r, false, |_, _| {});
}

#[test]
fn decorated_office_lends_real_books_and_cups_across_a_cold_save() {
    let region = worldgen::regional::RegionalWorld::with_version(
        170219,
        worldgen::regional::ROOM_DRESSING_REGION_GENERATOR_VERSION,
    )
    .unwrap();
    let report = office_visit::visit(region, false, |_, _| {});
    let loans = report["dressing"]["loans"].as_array().unwrap();
    assert_eq!(loans.len(), 2, "{report}");
    for loan in loans {
        assert_eq!(loan["before"], loan["returned"]);
    }
}
