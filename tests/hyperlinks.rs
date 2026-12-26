//! A screen holds a bounded number of OSC 8 hyperlinks and gives the numbers
//! of those it forgets to new ones: no cell ever changes where it points.

use core::num::NonZeroU16;

use vt1k::{
    Cell,
    Parser,
    Screen,
};

/// The most links a screen holds: vt1k's own, which is private.
const CAPACITY: u16 = 4096;

fn n(v: u16) -> NonZeroU16 {
    NonZeroU16::new(v).unwrap()
}

/// A line reading `i`, linking to `http://i`, so a cell tells where it
/// should point.
fn link_line(i: u16) -> String {
    format!("\x1b]8;;http://{i}\x07{i}\x1b]8;;\x07\r\n")
}

/// Where `cell` points. A cell with a number always has its link.
fn uri<'a>(screen: &'a Screen, cell: &Cell) -> Option<&'a str> {
    cell.hyperlink_id()
        .map(|id| screen.hyperlink(id).unwrap().uri.as_str())
}

/// The text of each line of the history and the screen that is a link, and
/// where it points.
fn linked_lines(screen: &Screen) -> Vec<(String, String)> {
    (0..screen.scrollback_len() + usize::from(screen.size().0.get()))
        .filter_map(|line| {
            let cells = screen.line_cells(line)?;
            let to = uri(screen, cells.first()?)?;
            Some((cells.iter().map(Cell::contents).collect(), to.into()))
        })
        .collect()
}

/// Many times the capacity of links: the newest work, the oldest lines' are
/// forgotten, and none of the rest points anywhere but where it did.
#[test]
fn new_links_work_and_the_oldest_are_forgotten() {
    let mut p = Parser::new(n(3), n(20), 2 * usize::from(CAPACITY));
    let printed = 3 * CAPACITY;
    for i in 0..printed {
        p.process(link_line(i).as_bytes());
    }
    let screen = p.screen();
    let linked = linked_lines(screen);
    assert!(linked.len() <= usize::from(CAPACITY), "{}", linked.len());
    assert!(linked.len() > usize::from(CAPACITY) * 3 / 4);
    let first = printed - u16::try_from(linked.len()).unwrap();
    for (i, (text, to)) in (first..printed).zip(&linked) {
        assert_eq!(*text, i.to_string());
        assert_eq!(*to, format!("http://{i}"));
    }
    assert_eq!(screen.hyperlink(n(CAPACITY + 1)), None);
}

/// More links on the screen than it holds, the first under the alternate
/// screen: those lose theirs, from the rows used longest ago. The screen is
/// written from the bottom row up, so that the oldest used (the top row) are
/// not the lowest numbers.
#[test]
fn the_screen_under_the_alternate_one_is_swept() {
    const SIDE: u16 = 64;
    assert_eq!(SIDE * SIDE, CAPACITY);
    let mut p = Parser::new(n(SIDE), n(SIDE), 0);
    for row in (0..SIDE).rev() {
        p.process(format!("\x1b[{};1H", row + 1).as_bytes());
        for col in 0..SIDE {
            p.process(format!("\x1b]8;;http://{row}/{col}\x07x").as_bytes());
        }
    }
    p.process(b"\x1b[?1049h\x1b[H\x1b]8;;http://new\x07y");
    let screen = p.screen();
    assert_eq!(uri(screen, screen.cell(0, 0).unwrap()), Some("http://new"));
    let top = screen.normal_screen_row_cells(0).unwrap();
    assert!(top.iter().all(|c| c.hyperlink_id().is_none()));
    let bottom = screen.normal_screen_row_cells(SIDE - 1).unwrap();
    for (col, cell) in bottom.iter().enumerate() {
        let to = format!("http://{}/{col}", SIDE - 1);
        assert_eq!(uri(screen, cell), Some(to.as_str()));
    }
}

/// A link in use is not pushed out by those only the alternate screen that
/// was left still holds.
#[test]
fn links_of_an_alternate_screen_left_are_free() {
    const SIDE: u16 = 64;
    let mut p = Parser::new(n(SIDE), n(SIDE), 0);
    p.process(b"\x1b]8;;http://kept\x07k\x1b[?1049h\x1b[H");
    // With the one kept, as many as the screen holds.
    for i in 1..CAPACITY {
        p.process(format!("\x1b]8;;http://{i}\x07x").as_bytes());
    }
    p.process(b"\x1b[?1049l\x1b]8;;http://new\x07n");
    let screen = p.screen();
    assert_eq!(uri(screen, screen.cell(0, 0).unwrap()), Some("http://kept"));
    assert_eq!(uri(screen, screen.cell(0, 1).unwrap()), Some("http://new"));
}

/// Clearing takes the number from every cell, of the history, the view and
/// the screen, so that a later link taking it does not reach them.
#[test]
fn cleared_cells_stay_unlinked() {
    let mut p = Parser::new(n(2), n(10), 4);
    p.process(b"\x1b]8;;http://old\x07a\r\nb\r\nc");
    p.screen_mut().set_scrollback(1);
    p.screen_mut().clear_hyperlinks();
    assert_eq!(p.screen().cell(0, 0).unwrap().hyperlink_id(), None);
    p.screen_mut().set_scrollback(0);
    p.process(b"\x1b]8;;http://new\x07d");
    let screen = p.screen();
    for line in 0..3 {
        let cells = screen.line_cells(line).unwrap();
        assert_eq!(cells[0].hyperlink_id(), None, "line {line}");
    }
    assert_eq!(uri(screen, screen.cell(1, 1).unwrap()), Some("http://new"));
}

/// `CSI @` on a wide character's second half leaves a blank cell holding
/// only the link. Cleared, it is blank, and a row of history ends before it.
#[test]
fn clearing_unlinks_the_blank_cell_an_insert_left() {
    let mut p = Parser::new(n(2), n(10), 4);
    p.process("\x1b]8;;http://a\x07漢\x1b]8;;\x07\x1b[1;2H\x1b[@".as_bytes());
    let left = p.screen().cell(0, 2).unwrap();
    assert!(!left.has_contents() && left.hyperlink_id().is_some());
    p.process(b"\x1b[2;1H\n");
    assert_eq!(p.screen().line_cells(0).unwrap().len(), 3);
    p.screen_mut().clear_hyperlinks();
    assert_eq!(p.screen().line_cells(0).unwrap().len(), 2);
    #[cfg(feature = "serde")]
    assert_eq!(serde_form::reload(p.screen()), *p.screen());
}

/// Bytes that are not UTF-8 take three bytes each as U+FFFD; the link keeps
/// no room past them.
#[test]
fn link_text_keeps_no_spare_room() {
    let mut output = b"\x1b]8;id=".to_vec();
    output.extend([0xff; 100]);
    output.push(b';');
    output.extend([0xff; 100]);
    output.extend_from_slice(b"\x07x");
    let mut p = Parser::new(n(1), n(10), 0);
    p.process(&output);
    let screen = p.screen();
    let id = screen.cell(0, 0).unwrap().hyperlink_id().unwrap();
    let link = screen.hyperlink(id).unwrap();
    assert_eq!(link.uri.capacity(), link.uri.len());
    let param = link.id.as_ref().unwrap();
    assert_eq!(param.capacity(), param.len());
}

#[cfg(feature = "serde")]
mod serde_form {
    use vt1k::{
        Hyperlink,
        Parser,
        Screen,
    };

    use super::{
        CAPACITY,
        link_line,
        n,
    };

    pub fn reload(screen: &Screen) -> Screen {
        postcard::from_bytes(&postcard::to_allocvec(screen).unwrap()).unwrap()
    }

    /// A screen reloaded just before or after a sweep goes on to number
    /// links as the one never reloaded, finding those it holds.
    #[test]
    fn a_reloaded_screen_numbers_links_as_an_unbroken_one() {
        let feed = |p: &mut Parser, links: &[u16]| {
            for &i in links {
                p.process(link_line(i).as_bytes());
            }
        };
        let before: Vec<u16> = (0..CAPACITY).collect();
        // A link held already, then one that takes a sweep.
        let sweeping = [CAPACITY - 1, CAPACITY];
        let after: Vec<u16> = [CAPACITY - 1]
            .into_iter()
            .chain(CAPACITY + 1..2 * CAPACITY)
            .collect();

        let mut unbroken = Parser::new(n(3), n(20), 2 * usize::from(CAPACITY));
        feed(&mut unbroken, &before);
        let full = reload(unbroken.screen());
        assert!(full == *unbroken.screen());
        feed(&mut unbroken, &sweeping);
        let swept = reload(unbroken.screen());
        assert!(swept == *unbroken.screen());
        feed(&mut unbroken, &after);

        for (screen, rest) in [
            (full, [&sweeping[..], &after].concat()),
            (swept, after.clone()),
        ] {
            let mut resumed = Parser::from_screen(screen);
            feed(&mut resumed, &rest);
            assert!(resumed.screen() == unbroken.screen());
        }
    }

    fn link(to: &str) -> Option<Hyperlink> {
        Some(Hyperlink {
            uri: to.into(),
            id: Some("i".into()),
        })
    }

    /// A screen of one row of two columns with one row of history: `a` in
    /// the history and `b` on the screen, both linked.
    fn small() -> Screen {
        let mut p = Parser::new(n(1), n(2), 1);
        p.process(b"\x1b]8;id=i;u\x07a\r\nb");
        p.screen().clone()
    }

    /// [`small`] as vt1k 0.2.2 wrote it, but for the numbers of the screen's
    /// cell and of the pen, and the table of links. The history's cell holds
    /// number 1.
    fn small_bytes(cell: u16, pen: u16, links: &[Option<Hyperlink>]) -> Vec<u8> {
        let number = |v: u16| postcard::to_allocvec(&v).unwrap();
        let mut out = Vec::new();
        // The normal screen's size, cursor and saved cursor; one row of two
        // cells.
        out.extend([1, 2, 0, 1, 0, 0, 1, 2]);
        // `b`, plain, then its link.
        out.extend([1, b'b', 0, 0, 0, 0, 0]);
        out.extend(number(cell));
        // A blank cell; the row's end and wrap; scroll region and origin.
        out.extend([0, 0, 0, 0, 0, 0, 0]);
        out.extend([1, 0, 0, 0, 0, 0]);
        // A history of one packed row, 25 bytes: flags, counts of cells and
        // runs, the cell's length.
        out.extend([1, 1, 25, 0, 1, 0, 1, 0, 1]);
        // Its run (first cell, link 1, attributes) and text.
        out.extend([0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, b'a']);
        // The history's capacity, offset and unbounded length.
        out.extend([1, 0, 1]);
        // The alternate screen, never shown.
        out.extend([1, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        // The pen and the saved pen's attributes, then its link.
        out.extend([0, 0, 0, 0, 0, 0, 0, 0]);
        out.extend(number(pen));
        out.extend(postcard::to_allocvec(links).unwrap());
        // Reflow and none pending; modes, mouse, cursor style; `b` for REP.
        out.extend([0, 0, 0, 0, 0, 1, 1, b'b']);
        // Tab stops; 1049's cursor and pen; the alternate screen allowed.
        out.extend([2, 0, 0, 0, 0, 0, 0, 0, 1]);
        out
    }

    /// The serialized form is as it was.
    #[test]
    fn a_screen_with_links_serializes_as_it_did() {
        let bytes = postcard::to_allocvec(&small()).unwrap();
        assert_eq!(bytes, small_bytes(1, 1, &[link("u")]));
    }

    /// What 0.2.2 left after `clear_hyperlinks`: a cell keeps a number that
    /// names nothing, which a later link could take.
    #[test]
    fn a_cell_naming_a_free_number_is_refused() {
        let bytes = small_bytes(1, 0, &[None]);
        assert!(postcard::from_bytes::<Screen>(&bytes).is_err());
    }

    /// As many links as a screen holds load, and one more does not.
    #[test]
    fn a_table_past_the_capacity_is_refused() {
        let table = |len: u16| -> Vec<_> { (0..len).map(|i| link(&i.to_string())).collect() };
        let full = small_bytes(1, 1, &table(CAPACITY));
        assert!(postcard::from_bytes::<Screen>(&full).is_ok());
        let over = small_bytes(1, 1, &table(CAPACITY + 1));
        assert!(postcard::from_bytes::<Screen>(&over).is_err());
    }

    #[test]
    fn a_cell_naming_a_link_past_those_held_is_refused() {
        let bytes = small_bytes(2, 1, &[link("u")]);
        assert!(postcard::from_bytes::<Screen>(&bytes).is_err());
    }

    #[test]
    fn a_link_held_twice_is_refused() {
        let bytes = small_bytes(1, 1, &[link("u"), link("u")]);
        assert!(postcard::from_bytes::<Screen>(&bytes).is_err());
    }
}
