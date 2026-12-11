//! Census occupied street shops and their surrounding housing in reproducible regions.
use worldgen::{
    BuildingKind,
    regional::{RegionalWorld, SiteKind},
};

fn main() {
    println!("seed,x,y,specialty,fixtures,homes_within_100m");
    for arg in std::env::args().skip(1) {
        let seed = arg.parse().expect("unsigned seed");
        let world = RegionalWorld::new(seed).expect("regional layout");
        for s in world.neighborhood_shops() {
            let doubled_center = |b: &worldgen::BuildingPlan| {
                let xs = b.tiles.iter().map(|p| p.x);
                let ys = b.tiles.iter().map(|p| p.y);
                (
                    xs.clone().min().unwrap() + xs.max().unwrap(),
                    ys.clone().min().unwrap() + ys.max().unwrap(),
                )
            };
            let (x, y) = doubled_center(s);
            let n = world
                .settlement_tracts()
                .iter()
                .flat_map(|d| &d.parcels)
                .chain(world.urban_districts().iter().flat_map(|d| &d.parcels))
                .filter_map(|p| p.plan())
                .filter(|b| {
                    !b.dwellings.is_empty()
                        || matches!(b.kind, BuildingKind::Apartment | BuildingKind::House)
                })
                .filter(|b| {
                    let (a, c) = doubled_center(b);
                    i64::from(x - a).pow(2) + i64::from(y - c).pow(2) <= 40_000
                })
                .count();
            assert!(n >= 4 && SiteKind::NeighborhoodShop.matches(seed, s));
            assert!(
                world
                    .buildings_in_chunk(s.door.chunk())
                    .iter()
                    .any(|b| b == s)
            );
            println!(
                "{seed},{},{},{:?},{},{n}",
                s.door.x,
                s.door.y,
                worldgen::regional::ShopGoods::at(seed, s.id),
                s.props.len()
            );
        }
    }
}
