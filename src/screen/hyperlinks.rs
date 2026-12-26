//! The screen's hyperlinks: each kept once, by the number its cells hold.

use alloc::vec::Vec;

use super::{
    Hyperlink,
    MODE_ALTERNATE_SCREEN,
    Screen,
};

/// The most hyperlinks a screen holds at once; with
/// [`HYPERLINK_MAX_BYTES`], what bounds the memory they take.
const HYPERLINKS_CAPACITY: u16 = 4096;

/// The most bytes of parameters and address a link is kept with: more than
/// vte hands over from an OSC unless it is built with `std`, which cuts none.
pub const HYPERLINK_MAX_BYTES: usize = 2048;

/// The links by number, and their numbers in the links' order, to find one by
/// what it says. It serializes as the links alone.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Links {
    /// Each link at its number less one; `None` is a free number.
    slots: Vec<Option<Hyperlink>>,
    sorted: Vec<u16>,
}

/// What links sort by, the same for the same link.
fn key(link: &Hyperlink) -> (&str, Option<&str>) {
    (&link.uri, link.id.as_deref())
}

impl Links {
    pub fn get(&self, id: u16) -> Option<&Hyperlink> {
        self.slots.get(usize::from(id).checked_sub(1)?)?.as_ref()
    }

    /// Where `link`'s number is in `sorted`, or else where it would go.
    fn search(&self, link: &Hyperlink) -> Result<usize, usize> {
        self.sorted
            .binary_search_by(|&id| self.get(id).map(key).cmp(&Some(key(link))))
    }

    /// Give `link`, which has no number, the lowest free one. There must be
    /// one.
    fn add(&mut self, link: Hyperlink) -> u16 {
        let (Ok(at) | Err(at)) = self.search(&link);
        let slot = self
            .slots
            .iter()
            .position(Option::is_none)
            .unwrap_or_else(|| {
                self.slots.push(None);
                self.slots.len() - 1
            });
        let id = u16::try_from(slot + 1).expect("a screen's links are fewer than a u16 counts");
        self.slots[slot] = Some(link);
        self.sorted.insert(at, id);
        id
    }

    fn free(&mut self, ids: &[u16]) {
        for &id in ids {
            self.slots[usize::from(id) - 1] = None;
        }
        let slots = &self.slots;
        self.sorted
            .retain(|&id| slots[usize::from(id) - 1].is_some());
    }
}

#[cfg(feature = "serde")]
impl From<Vec<Option<Hyperlink>>> for Links {
    fn from(slots: Vec<Option<Hyperlink>>) -> Self {
        let mut links = Self {
            slots,
            sorted: Vec::new(),
        };
        let mut sorted: Vec<u16> = (1..=u16::MAX)
            .zip(&links.slots)
            .filter_map(|(id, link)| link.as_ref().map(|_| id))
            .collect();
        sorted.sort_by(|&a, &b| links.get(a).map(key).cmp(&links.get(b).map(key)));
        links.sorted = sorted;
        links
    }
}

#[cfg(feature = "serde")]
impl serde::Serialize for Links {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serde::Serialize::serialize(&self.slots, serializer)
    }
}

#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for Links {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        <Vec<Option<Hyperlink>> as serde::Deserialize>::deserialize(deserializer).map(Self::from)
    }
}

impl Screen {
    /// The number of `link`, room made for a new one if need be.
    pub(super) fn link_number(&mut self, link: Hyperlink) -> u16 {
        if let Ok(at) = self.hyperlinks.search(&link) {
            return self.hyperlinks.sorted[at];
        }
        if self.hyperlinks.sorted.len() >= usize::from(HYPERLINKS_CAPACITY) {
            self.sweep_links();
        }
        self.hyperlinks.add(link)
    }

    /// Free a quarter of a full table: numbers no cell holds, then those
    /// last used furthest back, taken from their cells. A quarter, so that
    /// sweeps are as many new links apart; chosen from what is serialized
    /// alone, so that a resumed screen numbers links as an unbroken one.
    fn sweep_links(&mut self) {
        // By number, where it was last used, in the order lines were
        // written; 0 for nowhere. The alternate screen's cells are gone for
        // good once it is left, so they count only while it shows.
        let mut used = alloc::vec![0_usize; usize::from(HYPERLINKS_CAPACITY) + 1];
        let alternate = self
            .mode(MODE_ALTERNATE_SCREEN)
            .then(|| self.alternate_grid.links());
        let links = self.grid.links().chain(alternate.into_iter().flatten());
        for (at, id) in (1..).zip(links) {
            if let Some(last) = used.get_mut(usize::from(id)) {
                *last = at;
            }
        }
        let mut ids: Vec<u16> = (1..=HYPERLINKS_CAPACITY).collect();
        ids.sort_by_key(|&id| used[usize::from(id)]);
        ids.truncate(usize::from(HYPERLINKS_CAPACITY / 4));
        // By number, whether it is one of those.
        let mut freed = alloc::vec![false; usize::from(HYPERLINKS_CAPACITY) + 1];
        for &id in &ids {
            freed[usize::from(id)] = true;
        }
        self.remap_links(|id| {
            if freed.get(usize::from(id)) == Some(&true) {
                0
            } else {
                id
            }
        });
        self.hyperlinks.free(&ids);
    }

    /// Every cell's link number, of both screens and the history, replaced
    /// by `to` of it, which gives 0 for 0.
    pub(super) fn remap_links(&mut self, to: impl Fn(u16) -> u16) {
        self.grid.remap_links(&to);
        self.alternate_grid.remap_links(&to);
        self.grid.restore_view();
    }

    /// No more links than a screen holds, none twice, and no cell holding a
    /// number that has none, which a later link would take.
    #[cfg(feature = "serde")]
    pub(super) fn check_links(&self) -> Result<(), &'static str> {
        let links = &self.hyperlinks;
        if links.slots.len() > usize::from(HYPERLINKS_CAPACITY) {
            return Err("more hyperlinks than a screen holds");
        }
        if !links
            .sorted
            .is_sorted_by(|&a, &b| links.get(a).map(key) < links.get(b).map(key))
        {
            return Err("a hyperlink is held twice");
        }
        if self
            .grid
            .links()
            .chain(self.alternate_grid.links())
            .any(|id| id != 0 && links.get(id).is_none())
        {
            return Err("a cell's hyperlink is not one the screen holds");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::HYPERLINK_MAX_BYTES;
    use crate::Parser;

    /// Tried on the screen itself: whether vte cuts an OSC short depends on
    /// how the build has it.
    #[test]
    fn a_link_longer_than_the_limit_is_not_kept() {
        let mut p = Parser::default();
        let screen = p.screen_mut();
        let uri = alloc::vec![b'a'; HYPERLINK_MAX_BYTES - 4];
        screen.set_hyperlink(b"id=i", &uri);
        assert_ne!(screen.link, 0);
        screen.set_hyperlink(b"id=ii", &uri);
        assert_eq!(screen.link, 0);
    }
}
