use super::*;

fn key(n: u64) -> Key {
    Key::new("entry", &n)
}

#[test]
fn the_parts_of_a_map_hold_what_one_map_holds_and_a_copy_goes_its_own_way() {
    let (mut parts, mut plain) = (Parts::default(), HashMap::new());
    let mut n = 1u64;
    let same = |parts: &Parts<u64>, plain: &HashMap<Key, u64>| {
        assert_eq!(parts.len(), plain.len());
        assert_eq!(parts.iter().map(|(k, v)| (k, *v)).collect::<HashMap<_, _>>(), *plain);
    };
    assert_eq!(parts.get(key(1)), None);
    assert_eq!(parts.remove(key(1)), None);
    for step in 0..4_000u64 {
        n = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        let k = key((n >> 33) % 500);
        if step % 3 == 0 {
            assert_eq!(parts.remove(k), plain.remove(&k));
        } else {
            parts.insert(k, step);
            plain.insert(k, step);
        }
        assert_eq!(parts.get(k), plain.get(&k));
    }
    same(&parts, &plain);

    let copy = parts.clone();
    let before = plain.clone();
    assert_eq!(parts.apart(&copy), 0);
    parts.insert(key(9_999), 7);
    plain.insert(key(9_999), 7);
    assert_eq!(parts.apart(&copy), 1, "one part written");
    assert_eq!(parts.remove(key(123_456)), None);
    assert_eq!(parts.apart(&copy), 1, "an absent key copies nothing");
    same(&parts, &plain);
    same(&copy, &before);
}

#[test]
fn a_block_is_copied_when_one_of_its_places_is_written_and_a_free_place_is_taken_again() {
    let mut blocks = Blocks::default();
    let places: Vec<usize> = (0..100).map(|n| blocks.add(n)).collect();
    assert_eq!(places, (0..100).collect::<Vec<_>>());
    let copy = blocks.clone();
    assert_eq!(blocks.apart(&copy), (4, 0));
    blocks.set(40, 1_000);
    assert_eq!(blocks.apart(&copy), (4, 1));
    assert_eq!((blocks.get(40).map(|v| **v), copy.get(40).map(|v| **v)), (Some(1_000), Some(40)));
    blocks.remove(41);
    assert!(blocks.get(41).is_none() && copy.get(41).is_some());
    assert_eq!((blocks.add(5), blocks.add(6)), (41, 100));
    assert_eq!((blocks.get(100).map(|v| **v), copy.get(100).is_none()), (Some(6), true));
    assert_eq!(blocks.apart(&copy), (4, 2));
}

/// Keys as they come: names with IDs one after the other. No part gets most of them.
#[test]
fn keys_spread_over_the_parts() {
    let mut counts = [0usize; PARTS];
    for name in ["page", "page_nets", "connections_on"] {
        for id in 1..=2_000u64 {
            counts[part_of(Key::new(name, &id))] += 1;
        }
    }
    let fair = 6_000 / PARTS;
    assert!(counts.iter().all(|n| *n > 0 && *n < 4 * fair), "{counts:?}");
}
