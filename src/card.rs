//! The card: every line compiled to its suit assignments, as bit masks.
//! Same tile numbering as the app: dots 0-8, bams 9-17,
//! cracks 18-26, E S W N 27-30, red green soap 31-33, flower 34, joker 35.

pub const FACES: usize = 36;
pub const FLOWER: usize = 34;
pub const JOKER: usize = 35;
pub type Counts = [i8; FACES];

pub const fn stock() -> Counts {
    let mut c = [4i8; FACES];
    c[FLOWER] = 8;
    c[JOKER] = 8;
    c
}

/// Pai Classic, the 26 lines the practice game ships with.
pub const PAI_CLASSIC: [&str; 26] = [
    "FF 2222a 44a 6666a 88a X25",
    "22a 444a 66b 888b DDDDb X25",
    "FFFF 2222a 8888b NN X30",
    "222a 4444a 666b 8888b X25",
    "FF 5555a Da 5555b Db 55c X25",
    "1111a FF 1111b DDDDc X25",
    "FFF 3333a 333b 3333c X30",
    "FFFF 3333a + 3333b = 66c X30",
    "111a + 555a = 6666a NNNN X30",
    "FF 2222a + 4444a = 6666a X25",
    "FFFF 55555a DDDDDa X45",
    "FF 3333a 44a 5555a 66a X25",
    "FF 12345a 6666a 777a X30",
    "11a 222a 3333a 444b 55b X25",
    "FFFF 5555a 6666b 77c X25",
    "333a 55a 777a 9999a NN X25",
    "11a 333a 555a 777b 999b X25",
    "333a 555b 555c 777a 99b C35",
    "FF 1111a 33a 5555a 77a X25",
    "FF 9999a DDDDb 9999c X25",
    "FF 3333a 66a 9999a DDa X25",
    "NNN EE WW SSS DDDD X25",
    "NNNN EEE WWW SSSS X25",
    "FFF DDDDa DDDb DDDDc X25",
    "11a 33a 55a 77a 99a DD DD C50",
    "FF 22a 44a 66a 88a DD DD C50",
];

/// Bit sets of the faces with at least 1...5 copies. Distances are population counts.
/// Eight words (three unused) so one AVX-512 register holds the whole set.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
#[repr(align(64))]
pub struct Levels {
    pub at: [u64; 8],
    pub jokers: i32,
}

impl Levels {
    #[inline]
    pub fn of(c: &Counts) -> Self {
        let mut l = Levels { at: [0; 8], jokers: c[JOKER] as i32 };
        for i in 0..JOKER {
            for k in 0..(c[i].clamp(0, 5) as usize) {
                l.at[k] |= 1 << i;
            }
        }
        l
    }
    #[inline]
    pub fn set(&mut self, face: usize, n: i32) {
        if face == JOKER {
            self.jokers = n;
            return;
        }
        let bit = 1u64 << face;
        for k in 0..5 {
            if n > k as i32 { self.at[k] |= bit } else { self.at[k] &= !bit }
        }
    }
    #[inline(always)]
    pub fn missing(&self, from: &Levels) -> i32 {
        let mut n = 0u64;
        for k in 0..8 {
            n += (self.at[k] & !from.at[k]).count_ones() as u64;
        }
        n as i32
    }
    #[inline(always)]
    pub fn missing_faces(&self, from: &Levels) -> u64 {
        let mut m = 0;
        for k in 0..5 {
            m |= self.at[k] & !from.at[k];
        }
        m
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Slot {
    pub face: u8,
    pub natural: i8,
    pub total: i8,
}

/// One suit assignment of a line, minus the groups already exposed.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Assignment {
    pub natural: Levels,
    pub total: Levels,
    pub slots: Vec<Slot>,
    /// (face, size) of every group a joker may fill
    pub groups: Vec<(u8, u8)>,
}

impl Assignment {
    fn new(mut slots: Vec<Slot>, groups: Vec<(u8, u8)>) -> Self {
        slots.retain(|s| s.total > 0);
        let (mut natural, mut total) = (Levels::default(), Levels::default());
        for s in &slots {
            natural.set(s.face as usize, s.natural as i32);
            total.set(s.face as usize, s.total as i32);
        }
        Assignment { natural, total, slots, groups }
    }
    #[inline(always)]
    pub fn distance(&self, hand: &Levels) -> i32 {
        self.natural.missing(hand).max(self.total.missing(hand) - hand.jokers)
    }
    #[inline(always)]
    pub fn reachable(&self, stock: &Levels) -> bool {
        self.distance(stock) == 0
    }
    #[inline]
    pub fn improving(&self, hand: &Levels) -> u64 {
        if self.total.missing(hand) - hand.jokers > self.natural.missing(hand) {
            self.total.missing_faces(hand) | 1 << JOKER
        } else {
            self.natural.missing_faces(hand)
        }
    }
    fn expose(&self, face: u8, kind: u8) -> Option<Self> {
        let i = self.groups.iter().position(|g| *g == (face, kind))?;
        let mut groups = self.groups.clone();
        groups.remove(i);
        let mut slots = self.slots.clone();
        slots.iter_mut().find(|s| s.face == face)?.total -= kind as i8;
        Some(Assignment::new(slots, groups))
    }
}

#[derive(Clone, Debug)]
pub struct Line {
    pub concealed: bool,
    pub points: i32,
    pub has_set: bool,
    pub spec: String,
}

#[derive(Clone, Debug)]
pub struct Layout {
    pub lines: Vec<Vec<Assignment>>,
}

#[derive(Clone, Debug)]
pub struct Card {
    pub lines: Vec<Line>,
    pub closed: std::sync::Arc<Layout>,
}

impl Card {
    pub fn new(specs: &[&str]) -> Self {
        let (mut lines, mut all) = (vec![], vec![]);
        for spec in specs {
            let (line, assignments) = compile(spec);
            lines.push(line);
            all.push(assignments);
        }
        Card { lines, closed: std::sync::Arc::new(Layout { lines: all }) }
    }
    pub fn after(&self, layout: &Layout, face: u8, kind: u8) -> Layout {
        let lines = layout.lines.iter().zip(&self.lines)
            .map(|(a, l)| if l.concealed { vec![] } else { a.iter().filter_map(|p| p.expose(face, kind)).collect() })
            .collect();
        Layout { lines }
    }
}

/// Parse a user-supplied card file. Validate the text before compiling any
/// patterns so a typo cannot silently create a shorter winning hand.
impl std::str::FromStr for Card {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let mut specs = Vec::new();
        for (index, row) in text.lines().enumerate() {
            let mut words: Vec<_> = row.split_whitespace().collect();
            let Some(tail) = words.pop() else { continue };
            let line = index + 1;
            let points = tail.strip_prefix('X').or_else(|| tail.strip_prefix('C'))
                .and_then(|s| s.parse::<i32>().ok());
            if !points.is_some_and(|p| p > 0 && p <= i32::MAX / 12) {
                return Err(format!("line {line}: expected a score such as X25 or C50"));
            }
            let mut count = 0;
            for word in words {
                if matches!(word, "+" | "=") { continue }
                let group = word.strip_suffix(['a', 'b', 'c']).unwrap_or(word);
                if group.is_empty() || !group.bytes().all(|c| b"0123456789FDESWN".contains(&c)) {
                    return Err(format!("line {line}: invalid tile group {word}"));
                }
                count += group.len();
            }
            if count != 14 { return Err(format!("line {line}: expected 14 tiles, got {count}")) }
            specs.push(row.trim());
        }
        if specs.is_empty() { return Err("empty card".into()) }
        Ok(Card::new(&specs))
    }
}

fn dragon(suit: usize) -> u8 {
    [33, 32, 31][suit]
}

fn compile(spec: &str) -> (Line, Vec<Assignment>) {
    let mut parts: Vec<&str> = spec.split_whitespace().collect();
    let tail = parts.pop().unwrap();
    let groups: Vec<(&str, Option<usize>)> = parts.iter().filter(|p| **p != "+" && **p != "=").map(|p| {
        match p.as_bytes()[p.len() - 1] {
            c @ b'a'..=b'c' => (&p[..p.len() - 1], Some((c - b'a') as usize)),
            _ => (*p, None),
        }
    }).collect();
    let is_set = |t: &str| (3..=5).contains(&t.len()) && t.bytes().all(|b| b == t.as_bytes()[0]);
    let mut out: Vec<Assignment> = vec![];
    let mut seen: Vec<Vec<(u8, i8, Vec<u8>)>> = vec![];
    for a in 0..3 {
        for b in (0..3).filter(|&b| b != a) {
            let suits = [a, b, 3 - a - b];
            let mut partial: Vec<Vec<Vec<u8>>> = vec![vec![]];
            for (text, ink) in &groups {
                let choices = match ink {
                    Some(i) => vec![suits[*i]],
                    None if text.contains('D') => vec![0, 1, 2],
                    None => vec![a],
                };
                partial = partial.iter().flat_map(|done| choices.iter().map(|&s| {
                    let mut next = done.clone();
                    next.push(text.bytes().map(|ch| match ch {
                        b'F' => FLOWER as u8,
                        b'D' => dragon(s),
                        b'0' => 33,
                        b'1'..=b'9' => (s * 9) as u8 + ch - b'1',
                        b'E' => 27, b'S' => 28, b'W' => 29, b'N' => 30,
                        _ => panic!("bad tile in {spec}"),
                    }).collect());
                    next
                }).collect::<Vec<_>>()).collect();
            }
            for tiles in partial {
                // face -> natural copies, sets
                let mut need: std::collections::BTreeMap<u8, (i8, Vec<u8>)> = Default::default();
                for ((text, _), faces) in groups.iter().zip(&tiles) {
                    if is_set(text) {
                        need.entry(faces[0]).or_default().1.push(faces.len() as u8);
                    } else {
                        for f in faces { need.entry(*f).or_default().0 += 1 }
                    }
                }
                let key: Vec<_> = need.iter().map(|(f, n)| (*f, n.0, n.1.clone())).collect();
                if seen.contains(&key) { continue }
                let slots = key.iter().map(|(face, n, g)| Slot { face: *face, natural: *n, total: n + g.iter().sum::<u8>() as i8 }).collect();
                let sets = key.iter().flat_map(|(f, _, g)| g.iter().map(|k| (*f, *k))).collect();
                out.push(Assignment::new(slots, sets));
                seen.push(key);
            }
        }
    }
    let line = Line {
        concealed: tail.starts_with('C'),
        points: tail[1..].parse().unwrap(),
        has_set: groups.iter().any(|(t, _)| is_set(t)),
        spec: spec.to_string(),
    };
    (line, out)
}
