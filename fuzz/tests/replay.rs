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
/// its check here shows that reason: postcard drops the message a refusal
/// gives, so each check takes the input apart instead.
type Reason = fn(&[u8]);

#[test]
fn every_snapshot_load_regression_is_refused_for_its_reason() {
    let reasons: &[(&str, Reason)] = &[
        ("second-half-alone-with-text", second_half_alone_with_text),
        (
            "alternate-sizes-apart-reflow-off",
            alternate_sizes_apart_reflow_off,
        ),
        (
            "alternate-rowless-cursor-moved",
            alternate_rowless_cursor_moved,
        ),
    ];
    // Those `forged_reflow_lines` names, each with the line it adds.
    let forged = vt1k_fuzz::forged_reflow_lines();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("regressions/snapshot_load");
    let mut checked = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap();
        let data = std::fs::read(&path).unwrap();
        assert!(
            postcard::take_from_bytes::<Screen>(&data).is_err(),
            "{name} loads"
        );
        if let Some(&(_, line)) = forged.iter().find(|(n, _)| *n == name) {
            forged_reflow_line(&data, line);
        } else {
            let (_, reason) = reasons
                .iter()
                .find(|(n, _)| *n == name)
                .unwrap_or_else(|| panic!("{name} has no reason checked"));
            reason(&data);
        }
        checked += 1;
    }
    assert_eq!(checked, reasons.len() + forged.len());
}

/// A 4x9 screen, found by tmxr's snapshot_load target, whose alternate
/// screen was never shown (no rows) but has its cursor on row 2: postcard
/// writes that grid as its size (4, 9), cursor (2, 0), saved cursor
/// (0, 0) and no rows. With the cursor's row put back to 0 it loads, so
/// the cursor is what is refused; it loaded before vt1k refused it, and a
/// resize to two rows then left the cursor past them, so that the screen
/// was refused only from then on.
fn alternate_rowless_cursor_moved(data: &[u8]) {
    let grid = [4, 9, 2, 0, 0, 0, 0];
    let at: Vec<usize> = (0..=data.len() - grid.len())
        .filter(|&i| data[i..i + grid.len()] == grid)
        .collect();
    let [at] = at[..] else {
        panic!("not one rowless 4x9 grid with its cursor on row 2: {at:?}");
    };
    let mut moved_back = data.to_vec();
    moved_back[at + 2] = 0;
    let screen = postcard::from_bytes::<Screen>(&moved_back).unwrap();
    assert!(!screen.alternate_screen());
}

/// [`vt1k_fuzz::parted_sizes`] with reflow off and the output that makes
/// it panic: the input is that screen serialized and that output, and the
/// same screen with reflow still on, the one byte apart, loads.
fn alternate_sizes_apart_reflow_off(data: &[u8]) {
    let mut expected = postcard::to_allocvec(&vt1k_fuzz::parted_sizes(false)).unwrap();
    expected.extend_from_slice(vt1k_fuzz::PARTED_SIZES_OUTPUT);
    assert_eq!(data, expected, "not the screen it names; make it again");
    let on = postcard::to_allocvec(&vt1k_fuzz::parted_sizes(true)).unwrap();
    let apart = (0..on.len()).filter(|&i| on[i] != data[i]).count();
    assert_eq!(apart, 1, "reflow is not the one byte apart");
    assert!(postcard::from_bytes::<Screen>(&on).is_ok());
}

/// [`vt1k_fuzz::pending_reflow`] with `line` added to its pending reflow's
/// lines ([`vt1k_fuzz::forged_reflow_lines`]): the input is that screen,
/// and the same screen with its last line repeated instead, which a reflow
/// can give, loads with that reflow, so the forged line is what is refused.
fn forged_reflow_line(data: &[u8], line: usize) {
    let expected = vt1k_fuzz::pending_reflow_with_line(line);
    assert_eq!(data, expected, "not the screen it names; make it again");
    let reflow = vt1k_fuzz::pending_reflow().take_reflow().unwrap();
    let last = reflow.lines.last().copied().flatten().unwrap();
    let bytes = vt1k_fuzz::pending_reflow_with_line(last);
    let mut loaded = postcard::from_bytes::<Screen>(&bytes).unwrap();
    let mut lines = reflow.lines;
    lines.push(Some(last));
    assert_eq!(loaded.take_reflow().unwrap().lines, lines);
}

/// One cell, a byte of text with the second-half flag (0x40), after a cell
/// that is not a first half: it breaks two checks, and each refuses it.
/// The cell alone, through `Cell`'s own deserialization (which checks the
/// cell and not the row), is refused, and loads without the flag: the
/// cell's own check refuses a second half holding text. The screen with
/// the cell's text cleared, its flag kept, is still refused: the row's
/// check refuses a second half with no first. Without the flag it loads,
/// so nothing else in it is refused.
fn second_half_alone_with_text(data: &[u8]) {
    let cells: Vec<usize> = (2..data.len())
        .filter(|&i| data[i - 2] == 1 && data[i] == 0x40)
        .collect();
    let [at] = cells[..] else {
        panic!("not one candidate cell: {cells:?}");
    };
    let cell = &data[at - 2..];
    let mut plain = cell.to_vec();
    plain[2] = 0;
    assert!(postcard::take_from_bytes::<vt1k::Cell>(cell).is_err());
    assert!(postcard::take_from_bytes::<vt1k::Cell>(&plain).is_ok());

    let mut emptied = data.to_vec();
    emptied.remove(at - 1);
    emptied[at - 2] = 0;
    assert!(postcard::take_from_bytes::<vt1k::Cell>(&emptied[at - 2..]).is_ok());
    assert!(postcard::take_from_bytes::<Screen>(&emptied).is_err());

    let mut unflagged = data.to_vec();
    unflagged[at] = 0;
    assert!(postcard::take_from_bytes::<Screen>(&unflagged).is_ok());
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
