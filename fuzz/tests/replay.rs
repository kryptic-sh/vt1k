//! Every committed seed and regression input through its target, on
//! stable, so a crash a fuzzer found stays fixed without a fuzzer.

use std::path::Path;
use std::sync::atomic::Ordering;

use vt1k::Screen;

#[test]
fn every_seed_and_regression_input_passes_its_target() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut ran = 0;
    for (name, target) in vt1k_fuzz::TARGETS {
        for dir in ["seeds", "regressions"] {
            let Ok(entries) = std::fs::read_dir(root.join(dir).join(name)) else {
                continue;
            };
            for entry in entries {
                let path = entry.unwrap().path();
                let data = std::fs::read(&path).unwrap();
                eprintln!("{}", path.display());
                target(&data);
                ran += 1;
            }
        }
    }
    // Every target has seeds, so a run that found none read the wrong place.
    assert!(ran >= vt1k_fuzz::TARGETS.len(), "ran {ran} inputs");
    // And snapshot_roundtrip's reach an idle point, and through serde.
    for (what, count) in [
        ("serialized", &vt1k_fuzz::ROUNDTRIP_SERIALIZED),
        ("resumed", &vt1k_fuzz::ROUNDTRIP_RESUMED),
    ] {
        assert!(
            count.load(Ordering::Relaxed) > 0,
            "snapshot_roundtrip never {what}"
        );
    }
}

/// The snapshot_load seeds are screens, and a target that refuses one only
/// returns: each must load, or after a change of the serialized form they
/// would all be refused unnoticed. `examples/snapshot_seeds.rs` makes them
/// again.
#[test]
fn every_snapshot_load_seed_loads() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("seeds/snapshot_load");
    let mut loaded = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let data = std::fs::read(&path).unwrap();
        if let Err(e) = postcard::take_from_bytes::<Screen>(&data) {
            panic!("{} does not load: {e}", path.display());
        }
        loaded += 1;
    }
    assert!(loaded > 0);
}

/// A snapshot_load regression input's name says why it is refused, and
/// `repairs` undoes that: each input is refused, and loads once repaired,
/// so it is refused for that reason and no other. A repair gives every
/// candidate it finds; one of them must load.
type Repair = fn(&[u8]) -> Vec<Vec<u8>>;

#[test]
fn every_snapshot_load_regression_is_refused_for_its_reason() {
    let repairs: &[(&str, Repair)] = &[(
        // A cell of one byte of text with the second-half flag, which the
        // screen only sets on an emptied cell (found by the fuzzer when the
        // check was only that a first half comes before): cleared, the
        // cell is plain.
        "second-half-with-text",
        |data| {
            (2..data.len())
                .filter(|&i| data[i - 2] == 1 && data[i] == 0x40)
                .map(|i| {
                    let mut fixed = data.to_vec();
                    fixed[i] = 0;
                    fixed
                })
                .collect()
        },
    )];
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("regressions/snapshot_load");
    let mut checked = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap();
        let data = std::fs::read(&path).unwrap();
        let (_, repair) = repairs
            .iter()
            .find(|(n, _)| *n == name)
            .unwrap_or_else(|| panic!("{name} has no repair"));
        assert!(
            postcard::take_from_bytes::<Screen>(&data).is_err(),
            "{name} loads"
        );
        assert!(
            repair(&data)
                .iter()
                .any(|fixed| postcard::take_from_bytes::<Screen>(fixed).is_ok()),
            "{name} repaired still does not load"
        );
        checked += 1;
    }
    assert_eq!(checked, repairs.len());
}

#[test]
fn every_target_has_a_binary_and_seeds() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for (name, _) in vt1k_fuzz::TARGETS {
        assert!(
            root.join("fuzz_targets")
                .join(format!("{name}.rs"))
                .is_file(),
            "{name}"
        );
        let seeds = std::fs::read_dir(root.join("seeds").join(name)).map_or(0, Iterator::count);
        assert!(seeds > 0, "{name} has no seeds");
    }
}
