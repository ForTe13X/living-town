#[allow(unused_imports)]
use crate::common::indoor_walk;
#[allow(unused_imports)]
use crate::common::lounge_visit;
#[allow(unused_imports)]
use crate::common::venue_walk;

#[test]
fn a_resident_uses_the_fitted_sofa_and_replays_after_loading() {
    let mut checkpoints = Vec::new();
    let report = lounge_visit::visit(170219, false, |v, name, _| {
        checkpoints.push((v, name.to_owned()));
    })
    .expect("walk the occupied lounge from the public road");
    assert_eq!(report["identical_ticks"], 24);
    assert!(checkpoints.contains(&(54, "overview".into())));
    assert!(checkpoints.contains(&(55, "seated".into())));
    assert!(checkpoints.contains(&(55, "after-rest".into())));
}
