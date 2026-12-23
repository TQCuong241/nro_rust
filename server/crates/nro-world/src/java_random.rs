#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct JavaRandom {
    state: u64,
    #[cfg(test)]
    pub(crate) draws: u64,
}

impl JavaRandom {
    const MULTIPLIER: u64 = 0x5_deec_e66d;
    const MASK: u64 = (1 << 48) - 1;

    pub(crate) fn new(seed: i64) -> Self {
        Self {
            state: (seed as u64 ^ Self::MULTIPLIER) & Self::MASK,
            #[cfg(test)]
            draws: 0,
        }
    }

    fn next_bits(&mut self, bits: u32) -> u32 {
        #[cfg(test)]
        {
            self.draws += 1;
        }
        self.state = self.state.wrapping_mul(Self::MULTIPLIER).wrapping_add(11) & Self::MASK;
        (self.state >> (48 - bits)) as u32
    }

    pub(crate) fn next_int(&mut self, bound: i32) -> Option<i32> {
        if bound <= 0 {
            return None;
        }
        if bound & (bound - 1) == 0 {
            return Some(((bound as u64 * u64::from(self.next_bits(31))) >> 31) as i32);
        }
        loop {
            let bits = self.next_bits(31) as i32;
            let value = bits % bound;
            if bits.wrapping_sub(value).wrapping_add(bound - 1) >= 0 {
                return Some(value);
            }
        }
    }

    pub(crate) fn index(&mut self, count: usize) -> Option<usize> {
        self.next_int(i32::try_from(count).ok()?)
            .map(|value| value as usize)
    }

    pub(crate) fn next_i32(&mut self) -> i32 {
        self.next_bits(32) as i32
    }

    pub(crate) fn next_i64(&mut self) -> i64 {
        (i64::from(self.next_i32()) << 32).wrapping_add(i64::from(self.next_i32()))
    }

    pub(crate) fn next_long(&mut self, bound: i64) -> Option<i64> {
        if bound <= 0 {
            return None;
        }
        let mask = bound - 1;
        let mut candidate = self.next_i64();
        if bound & mask == 0 {
            return Some(candidate & mask);
        }
        loop {
            let unsigned = ((candidate as u64) >> 1) as i64;
            let value = unsigned % bound;
            if unsigned.wrapping_add(mask).wrapping_sub(value) >= 0 {
                return Some(value);
            }
            candidate = self.next_i64();
        }
    }

    pub(crate) fn get_one(&mut self, first: i32, second: i32) -> i32 {
        if self.next_i32() % 2 == 0 {
            first
        } else {
            second
        }
    }

    pub(crate) fn is_true(&mut self, ratio: i64, total: i64) -> bool {
        self.next_long(total).expect("positive probability total") < ratio
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn java_reference_random_bounded_sequence() {
        let mut previous_seed = None;
        let mut random = JavaRandom::new(0);
        let mut checked = 0;
        let mut rejected_draws_observed = false;
        for row in include_str!("../testdata/java_random_java.tsv")
            .lines()
            .skip(1)
        {
            let fields = row.split('\t').collect::<Vec<_>>();
            let seed = fields[0].parse::<i64>().unwrap();
            if previous_seed != Some(seed) {
                random = JavaRandom::new(seed);
                previous_seed = Some(seed);
            }
            let bound = fields[2].parse::<i32>().unwrap();
            assert_eq!(
                random.next_int(bound),
                Some(fields[3].parse().unwrap()),
                "{row}"
            );
            rejected_draws_observed |=
                fields[4].parse::<u64>().unwrap() > fields[1].parse::<u64>().unwrap() + 1;
            checked += 1;
        }
        assert_eq!(checked, 300);
        assert!(rejected_draws_observed);
        for row in include_str!("../testdata/boss_selection_seeds_java.tsv")
            .lines()
            .skip(1)
        {
            let fields = row.split('\t').collect::<Vec<_>>();
            let mut seeded = JavaRandom::new(fields[1].parse().unwrap());
            for slot in fields[0].split(',') {
                assert_eq!(seeded.next_int(2), Some(slot.parse().unwrap()), "{row}");
            }
        }
    }

    #[test]
    fn invalid_random_bound_does_not_consume_the_shared_stream() {
        let mut random = JavaRandom::new(0);
        let initial = random.clone();
        for bound in [0, -1, i32::MIN] {
            assert_eq!(random.next_int(bound), None);
            assert_eq!(random, initial);
        }
        for count in [0, i32::MAX as usize + 1, usize::MAX] {
            assert_eq!(random.index(count), None);
            assert_eq!(random, initial);
        }
        for bound in [0, -1, i64::MIN] {
            assert_eq!(random.next_long(bound), None);
            assert_eq!(random, initial);
        }
    }

    #[test]
    fn java_reference_mixed_signed_int_long_get_one_and_rejection_stream() {
        let mut previous_seed = None;
        let mut random = JavaRandom::new(0);
        let mut checked = 0;
        let mut rejection_observed = false;
        for row in include_str!("../testdata/boss_target_random_java.tsv")
            .lines()
            .skip(1)
        {
            let fields = row.split('\t').collect::<Vec<_>>();
            let seed = fields[0].parse::<i64>().unwrap();
            if previous_seed != Some(seed) {
                random = JavaRandom::new(seed);
                previous_seed = Some(seed);
            }
            let before = random.draws;
            let actual = match fields[2] {
                "int" => i64::from(random.next_i32()),
                "long" => random.next_i64(),
                "one" => i64::from(random.get_one(-1, 1)),
                "bound" => random.next_long(fields[3].parse().unwrap()).unwrap(),
                other => panic!("unsupported Java random operation {other}"),
            };
            assert_eq!(actual, fields[4].parse::<i64>().unwrap(), "{row}");
            assert_eq!(random.draws, fields[5].parse::<u64>().unwrap(), "{row}");
            rejection_observed |= fields[2] == "bound" && random.draws - before > 2;
            checked += 1;
        }
        assert_eq!(checked, 360);
        assert!(rejection_observed);
    }
}
