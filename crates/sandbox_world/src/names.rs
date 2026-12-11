//! Deterministic 100k+ combination name generator (`400 x 400 = 160,000` unique names).

#![warn(clippy::unwrap_used)]

pub const GIVEN_COUNT: usize = 400;
pub const FAMILY_COUNT: usize = 400;
pub const TOTAL_NAME_COMBINATIONS: usize = GIVEN_COUNT * FAMILY_COUNT;

const _: () = assert!(TOTAL_NAME_COMBINATIONS >= 100_000);

#[rustfmt::skip]
pub const GIVEN_NAMES: [&str; GIVEN_COUNT] = [
    "Aaron", "Abby", "Abel", "Abigail", "Ada", "Adam", "Addison", "Adelaide", "Adele", "Adrian",
    "Agnes", "Aiden", "Aileen", "Alan", "Albert", "Albin", "Alden", "Alec", "Alexa", "Alfred",
    "Alice", "Alicia", "Alistair", "Allan", "Alma", "Alton", "Alva", "Alvin", "Amanda", "Ambrose",
    "Amelia", "Amos", "Amy", "Anders", "Andrea", "Andrew", "Angela", "Angus", "Anita", "Ann",
    "Anna", "Anne", "Annette", "Annie", "Ansel", "Anthony", "Anton", "April", "Archie", "Arden",
    "Ariel", "Arlene", "Arlo", "Arnold", "Arthur", "Arvid", "Ashley", "Astrid", "Aubrey", "Audrey",
    "August", "Aurelia", "Austin", "Autumn", "Ava", "Avery", "Axel", "Barbara", "Barney", "Barry",
    "Barton", "Basil", "Beatrice", "Becky", "Belinda", "Bella", "Ben", "Benedict", "Benjamin", "Bennett",
    "Benson", "Bernard", "Bernice", "Bert", "Bertha", "Bessie", "Beth", "Bethany", "Betsy", "Betty",
    "Beverly", "Bill", "Billie", "Blair", "Blake", "Blanche", "Bob", "Bonnie", "Boyd", "Brad",
    "Bradley", "Brady", "Brandon", "Brenda", "Brendan", "Brent", "Brett", "Brian", "Brianna", "Bridget",
    "Brielle", "Brooke", "Bruce", "Bruno", "Bryan", "Bryce", "Bryn", "Bud", "Burton", "Byron",
    "Caleb", "Callie", "Calvin", "Camden", "Camille", "Carl", "Carla", "Carleton", "Carlos", "Carmen",
    "Carol", "Caroline", "Carolyn", "Carrie", "Carson", "Carter", "Casey", "Cassidy", "Catherine", "Cathy",
    "Cecil", "Cecilia", "Cedric", "Celeste", "Celia", "Chad", "Charles", "Charlie", "Charlotte", "Chase",
    "Chester", "Chloe", "Chris", "Christian", "Christina", "Christine", "Christopher", "Cindy", "Claire", "Clara",
    "Clarence", "Clark", "Claude", "Claudia", "Clay", "Clayton", "Clem", "Clement", "Cleo", "Clifford",
    "Clifton", "Clint", "Clinton", "Clive", "Clyde", "Cody", "Colby", "Cole", "Colin", "Colleen",
    "Connie", "Conrad", "Constance", "Cora", "Corbin", "Cordelia", "Corey", "Cornelius", "Craig", "Curtis",
    "Cynthia", "Cyril", "Cyrus", "Daisy", "Dale", "Dallas", "Dalton", "Damon", "Dan", "Dana",
    "Daniel", "Danielle", "Danny", "Daphne", "Darlene", "Darnell", "Darrell", "Darren", "Darryl", "Dave",
    "David", "Dawn", "Dean", "Deanna", "Debbie", "Deborah", "Debra", "Declan", "Delbert", "Delia",
    "Della", "Delores", "Denise", "Dennis", "Derrick", "Desmond", "Devin", "Devon", "Dewey", "Dexter",
    "Diana", "Diane", "Dianne", "Dick", "Dillon", "Dinah", "Dirk", "Dixie", "Dolly", "Dolores",
    "Dominic", "Don", "Donald", "Donna", "Dora", "Doris", "Dorothy", "Doug", "Douglas", "Doyle",
    "Drake", "Drew", "Duane", "Dudley", "Duke", "Duncan", "Dustin", "Dwight", "Dylan", "Earl",
    "Earlene", "Earnest", "Ed", "Eddie", "Edgar", "Edith", "Edmond", "Edmund", "Edna", "Edward",
    "Edwin", "Edwina", "Effie", "Eileen", "Elaine", "Eleanor", "Elena", "Eli", "Elias", "Elijah",
    "Elisa", "Elise", "Eliza", "Elizabeth", "Ella", "Ellen", "Elliot", "Ellis", "Elmer", "Eloise",
    "Elsa", "Elsie", "Elton", "Elvin", "Elvira", "Elwood", "Emanuel", "Emerson", "Emery", "Emil",
    "Emilia", "Emily", "Emma", "Emmett", "Enid", "Enoch", "Eric", "Erica", "Erick", "Erik",
    "Erika", "Erin", "Ernest", "Ernie", "Errol", "Ervin", "Erwin", "Estelle", "Esther", "Ethan",
    "Ethel", "Etta", "Eugene", "Eunice", "Eva", "Evan", "Evangeline", "Eve", "Evelyn", "Everett",
    "Ezekiel", "Ezra", "Faith", "Fannie", "Fay", "Faye", "Felicia", "Felix", "Ferdinand", "Fern",
    "Flora", "Florence", "Floyd", "Forrest", "Foster", "Frances", "Francis", "Frank", "Franklin", "Fred",
    "Freda", "Freddie", "Frederick", "Freida", "Fremont", "Gabe", "Gabriel", "Gail", "Gale", "Galen",
    "Garland", "Garrett", "Garry", "Garth", "Gary", "Gavin", "Gene", "Geneva", "Genevieve", "Geoffrey",
    "George", "Georgia", "Georgina", "Gerald", "Geraldine", "Gerard", "Gertrude", "Gilbert", "Gilda", "Giles",
    "Gina", "Ginger", "Glen", "Glenda", "Glenn", "Gloria", "Gordon", "Grace", "Grady", "Graham",
    "Grant", "Greg", "Gregg", "Gregory", "Greta", "Gretchen", "Grover", "Gus", "Guy", "Gwen",
];

#[rustfmt::skip]
pub const FAMILY_NAMES: [&str; FAMILY_COUNT] = [
    "Abbott", "Ackerman", "Adams", "Adkins", "Adler", "Aiken", "Alberts", "Albright", "Alden", "Aldrich",
    "Alexander", "Alford", "Allen", "Allison", "Alston", "Alvarez", "Ambrose", "Ames", "Anderson", "Andrews",
    "Anthony", "Appleby", "Archer", "Armstrong", "Arnold", "Arthur", "Ashby", "Ashley", "Ashton", "Atkins",
    "Atkinson", "Atwood", "Austin", "Avery", "Ayers", "Babcock", "Bacher", "Backus", "Bacon", "Badger",
    "Bagley", "Bailey", "Baird", "Baker", "Baldwin", "Ball", "Ballard", "Bancroft", "Banks", "Barber",
    "Barclay", "Barker", "Barlow", "Barnard", "Barnes", "Barnett", "Barnum", "Barr", "Barrett", "Barron",
    "Barrow", "Barry", "Bartlett", "Barton", "Bass", "Bassett", "Batchelor", "Bateman", "Bates", "Bauer",
    "Baxter", "Beach", "Beal", "Beale", "Bean", "Beard", "Beardsley", "Beasley", "Beatty", "Beck",
    "Becker", "Beckett", "Beckwith", "Bedford", "Beebe", "Beecher", "Belcher", "Bell", "Bellamy", "Bender",
    "Benedict", "Benjamin", "Bennett", "Benson", "Bentley", "Benton", "Berg", "Berger", "Bergman", "Bernard",
    "Berry", "Best", "Betts", "Beverly", "Bickford", "Biddle", "Bigelow", "Biggs", "Billings", "Bingham",
    "Birch", "Bird", "Bishop", "Bissell", "Black", "Blackburn", "Blackwell", "Blair", "Blake", "Blanchard",
    "Bland", "Blanton", "Blevins", "Bliss", "Block", "Blodgett", "Bloom", "Blount", "Blythe", "Boardman",
    "Boatwright", "Bock", "Boden", "Boggs", "Bolen", "Boles", "Bolton", "Bond", "Bonner", "Booker",
    "Boone", "Booth", "Borden", "Boswell", "Bouchard", "Boucher", "Boughton", "Bourne", "Bowden", "Bowen",
    "Bower", "Bowers", "Bowie", "Bowles", "Bowman", "Boyce", "Boyd", "Boyer", "Boykin", "Boyle",
    "Boynton", "Bradford", "Bradley", "Bradshaw", "Brady", "Bragg", "Brainard", "Bramwell", "Branch", "Brand",
    "Brandon", "Brandt", "Brannon", "Brantley", "Braswell", "Bratton", "Braun", "Bray", "Breen", "Brennan",
    "Brenner", "Brewer", "Brewster", "Brice", "Brick", "Bridge", "Bridgers", "Bridges", "Briggs", "Bright",
    "Brim", "Brink", "Brinkley", "Briscoe", "Bristol", "Britt", "Britton", "Broad", "Brock", "Brockman",
    "Broderick", "Brodie", "Brody", "Brokaw", "Bronson", "Brook", "Brooke", "Brooks", "Broom", "Broome",
    "Brothers", "Broughton", "Brower", "Brown", "Browne", "Brownell", "Browning", "Bruce", "Brumley", "Bruner",
    "Brunner", "Bruno", "Bruns", "Brunson", "Brush", "Bruton", "Bryan", "Bryant", "Bryce", "Bryson",
    "Buchanan", "Buck", "Buckingham", "Buckland", "Buckley", "Buckner", "Budd", "Buel", "Buell", "Buffington",
    "Buford", "Bull", "Bullard", "Bullock", "Bump", "Bunch", "Bundy", "Bunker", "Bunn", "Bunnell",
    "Burbank", "Burch", "Burd", "Burden", "Burdette", "Burdick", "Burge", "Burger", "Burgess", "Burk",
    "Burke", "Burkett", "Burkhart", "Burks", "Burleigh", "Burleson", "Burlingame", "Burnett", "Burnham", "Burns",
    "Burnside", "Burr", "Burrell", "Burris", "Burroughs", "Burrow", "Burrows", "Burt", "Burton", "Busby",
    "Busch", "Bush", "Bushnell", "Buss", "Butcher", "Butler", "Butterfield", "Butts", "Buxton", "Byers",
    "Bynum", "Byrd", "Byrne", "Byrnes", "Cable", "Cabot", "Cade", "Cadwell", "Cady", "Cagle",
    "Cahill", "Cain", "Calder", "Caldwell", "Calhoun", "Calkins", "Call", "Callahan", "Callaway", "Calloway",
    "Calvert", "Calvin", "Cameron", "Camp", "Campbell", "Canfield", "Cannon", "Cantrell", "Capps", "Card",
    "Carden", "Cardwell", "Carey", "Carl", "Carleton", "Carlin", "Carlisle", "Carlos", "Carlson", "Carlton",
    "Carlyle", "Carmichael", "Carnes", "Carney", "Carpenter", "Carr", "Carrier", "Carrington", "Carroll", "Carson",
    "Carter", "Cartwright", "Carver", "Cary", "Case", "Casey", "Cash", "Caskey", "Casper", "Cass",
    "Cassell", "Cassidy", "Castle", "Castor", "Caswell", "Cate", "Cates", "Catlin", "Caudill", "Causey",
    "Cavanaugh", "Cave", "Cecil", "Chadwick", "Chaffee", "Chaffin", "Chalmers", "Chamberlain", "Chambers", "Chambliss",
    "Champagne", "Champion", "Chance", "Chandler", "Chaney", "Chapin", "Chaplin", "Chapman", "Chappell", "Charles",
    "Charlton", "Chase", "Chastain", "Chatman", "Cheatham", "Cheek", "Cheney", "Cherry", "Chesney", "Chester",
    "Chevalier", "Child", "Childers", "Childress", "Childs", "Chilton", "Chisholm", "Choate", "Christensen", "Christian",
];

#[inline]
const fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

#[inline]
pub fn name_parts(stable_id: u64) -> (&'static str, &'static str) {
    let h1 = splitmix64(stable_id ^ 0x243f_6a88_85a3_08d3);
    let h2 = splitmix64(stable_id.rotate_left(19) ^ 0x1319_8a2e_0370_7344);
    let g_idx = (h1 % GIVEN_COUNT as u64) as usize;
    let f_idx = (h2 % FAMILY_COUNT as u64) as usize;
    (GIVEN_NAMES[g_idx], FAMILY_NAMES[f_idx])
}

pub fn name_with_family_override(
    stable_id: u64,
    family_id: Option<u64>,
) -> (&'static str, &'static str) {
    let (given, default_family) = name_parts(stable_id);
    match family_id {
        Some(fid) => {
            let h2 = splitmix64(fid.rotate_left(19) ^ 0x1319_8a2e_0370_7344);
            (given, FAMILY_NAMES[(h2 % FAMILY_COUNT as u64) as usize])
        }
        None => (given, default_family),
    }
}

pub fn format_name(stable_id: u64) -> String {
    let (g, f) = name_parts(stable_id);
    let mut s = String::with_capacity(g.len() + 1 + f.len());
    s.push_str(g);
    s.push(' ');
    s.push_str(f);
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn name_pool_has_100k_unique_combinations_and_low_collision() {
        let given_set: BTreeSet<&str> = GIVEN_NAMES.iter().copied().collect();
        let family_set: BTreeSet<&str> = FAMILY_NAMES.iter().copied().collect();
        assert_eq!(given_set.len(), GIVEN_COUNT);
        assert_eq!(family_set.len(), FAMILY_COUNT);
        assert!(given_set.len() * family_set.len() >= 100_000);

        // 500-person town collision rate must be < 0.5% (<= 2 collisions).
        let mut seen = BTreeSet::new();
        let mut collisions = 0usize;
        for i in 1..=500u64 {
            let full = format_name(splitmix64(i * 7919));
            if !seen.insert(full) {
                collisions += 1;
            }
        }
        assert!(
            (collisions as f64 / 500.0) < 0.005,
            "collision rate too high: {collisions}/500"
        );
    }
}
