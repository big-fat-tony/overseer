//! How far an update is, as the page shows it: the download by the bytes received, then the install.
use std::time::{Duration, Instant};

/// The page hears of the download at most this often, and always of its end.
const EVERY: Duration = Duration::from_millis(100);

/// Sent to the page. `src/lib/updateProgress.example.json` is its form: the tests here and those of
/// `src/lib/updateProgress.js` read the same file.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum UpdateProgress {
    /// `total` and `percent` are null as long as the size is not known.
    Downloading {
        received: u64,
        total: Option<u64>,
        percent: Option<u8>,
    },
    Installing,
}

/// One download, from its first byte: a new try starts with a new one.
#[derive(Default)]
pub struct Download {
    received: u64,
    total: Option<u64>,
    /// When the page last heard of it, and how many bytes it was told
    told: Option<(Instant, u64)>,
}

impl Download {
    /// `len` more bytes came in, of the `total` the server names. What to tell the page now, if
    /// anything.
    pub fn chunk(
        &mut self,
        len: usize,
        total: Option<u64>,
        now: Instant,
    ) -> Option<UpdateProgress> {
        self.received += len as u64;
        self.total = total;
        let due = self.told.is_none_or(|(at, _)| now >= at + EVERY);
        (due || total == Some(self.received)).then(|| self.tell(now))
    }

    /// The download is over: the last value, unless the page has it already.
    pub fn end(&mut self, now: Instant) -> Option<UpdateProgress> {
        let known = self.told.is_some_and(|(_, bytes)| bytes == self.received);
        (!known).then(|| self.tell(now))
    }

    fn tell(&mut self, now: Instant) -> UpdateProgress {
        self.told = Some((now, self.received));
        // more came in than the server named: then the size is not known
        let total = self.total.filter(|&t| t > 0 && t >= self.received);
        UpdateProgress::Downloading {
            received: self.received,
            total,
            // rounded down: 100 only when everything is there
            percent: total.map(|t| (u128::from(self.received) * 100 / u128::from(t)) as u8),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(received: u64, total: Option<u64>, percent: Option<u8>) -> Option<UpdateProgress> {
        Some(UpdateProgress::Downloading {
            received,
            total,
            percent,
        })
    }

    /// Chunks of `len` bytes, one every `ms` milliseconds: all the page is told.
    fn run(len: usize, count: u32, ms: u64, total: Option<u64>) -> Vec<UpdateProgress> {
        let (mut d, start) = (Download::default(), Instant::now());
        let time = |i: u32| start + Duration::from_millis(ms) * i;
        let mut told: Vec<_> = (0..count)
            .filter_map(|i| d.chunk(len, total, time(i)))
            .collect();
        told.extend(d.end(time(count)));
        told
    }

    #[test]
    fn chunks_add_up() {
        let (mut d, now) = (Download::default(), Instant::now());
        assert_eq!(d.chunk(10, Some(100), now), at(10, Some(100), Some(10)));
        assert_eq!(
            d.chunk(15, Some(100), now + EVERY),
            at(25, Some(100), Some(25))
        );
    }

    #[test]
    fn many_chunks_go_up_to_100_and_never_back() {
        let percents: Vec<_> = run(16_384, 2_000, 5, Some(16_384 * 2_000))
            .iter()
            .map(|p| match p {
                UpdateProgress::Downloading { percent, .. } => percent.unwrap(),
                UpdateProgress::Installing => panic!("not yet"),
            })
            .collect();
        assert!(percents.is_sorted());
        assert_eq!(percents.last(), Some(&100));
        assert_eq!(percents.iter().filter(|&&p| p == 100).count(), 1);
    }

    #[test]
    fn at_most_ten_times_a_second() {
        // two seconds: one at the start, 19 after it, one at the end
        assert_eq!(run(1, 2_000, 1, Some(2_000)).len(), 21);
    }

    #[test]
    fn one_big_chunk_is_told_once() {
        assert_eq!(
            run(500, 1, 0, Some(500)),
            [at(500, Some(500), Some(100)).unwrap()]
        );
    }

    #[test]
    fn a_chunk_too_soon_waits_for_the_next() {
        let (mut d, now) = (Download::default(), Instant::now());
        d.chunk(1, Some(100), now);
        assert_eq!(d.chunk(1, Some(100), now + EVERY / 2), None);
        assert_eq!(
            d.chunk(1, Some(100), now + EVERY),
            at(3, Some(100), Some(3))
        );
    }

    #[test]
    fn the_last_byte_does_not_wait() {
        let (mut d, now) = (Download::default(), Instant::now());
        d.chunk(99, Some(100), now);
        assert_eq!(d.chunk(1, Some(100), now), at(100, Some(100), Some(100)));
        assert_eq!(d.end(now), None);
    }

    #[test]
    fn the_end_is_told_without_a_size_too() {
        let (mut d, now) = (Download::default(), Instant::now());
        assert_eq!(d.chunk(5, None, now), at(5, None, None));
        assert_eq!(d.chunk(5, None, now), None);
        assert_eq!(d.end(now), at(10, None, None));
    }

    #[test]
    fn a_size_that_was_too_small_is_no_size() {
        let (mut d, now) = (Download::default(), Instant::now());
        d.chunk(40, Some(50), now);
        assert_eq!(d.chunk(40, Some(50), now + EVERY), at(80, None, None));
        assert_eq!(
            Download::default().chunk(1, Some(0), now),
            at(1, None, None)
        );
    }

    #[test]
    fn it_says_100_only_when_all_is_there() {
        let mut d = Download::default();
        let told = d.chunk(9_999, Some(10_000), Instant::now());
        assert_eq!(told, at(9_999, Some(10_000), Some(99)));
    }

    #[test]
    fn a_new_try_starts_at_nothing() {
        let now = Instant::now();
        Download::default().chunk(80, Some(100), now);
        assert_eq!(
            Download::default().chunk(5, Some(100), now),
            at(5, Some(100), Some(5))
        );
    }

    /// The contract with the page: exactly the file its tests read.
    #[test]
    fn the_page_gets_the_form_it_reads() {
        let now = Instant::now();
        let sent = [
            Download::default().chunk(12_345_678, Some(33_537_398), now),
            Download::default().chunk(12_345_678, None, now),
            Some(UpdateProgress::Installing),
        ];
        let form: serde_json::Value =
            serde_json::from_str(include_str!("../../../src/lib/updateProgress.example.json"))
                .unwrap();
        assert_eq!(serde_json::to_value(sent).unwrap(), form);
    }
}
