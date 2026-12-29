//! Long work in small pieces, so that the page goes on drawing meanwhile: the work is an `async` block that rests now and then, and whoever wants its
//! result goes on with it for as long as there is time.
use std::future::{poll_fn, Future};
use std::pin::Pin;
use std::task::{Context, Poll, Waker};

pub struct Pieces<T>(Pin<Box<dyn Future<Output = T>>>);
impl<T> Pieces<T> {
    pub fn new(work: impl Future<Output = T> + 'static) -> Pieces<T> {
        Pieces(Box::pin(work))
    }
    /// Goes on until it is done, or until there is no time left at a place where it may rest: a fraction of a millisecond later at most. Not to be
    /// called again once it gave its result.
    pub fn go(&mut self, time_left: impl Fn() -> bool) -> Option<T> {
        loop {
            match self.0.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
                Poll::Ready(x) => return Some(x),
                Poll::Pending if time_left() => {}
                Poll::Pending => return None,
            }
        }
    }
    /// All at once.
    pub fn now(mut self) -> T {
        self.go(|| true).expect("it goes on until it is done")
    }
}
/// Here the work may be left for a while.
pub async fn rest() {
    let mut rested = false;
    poll_fn(|_| if std::mem::replace(&mut rested, true) { Poll::Ready(()) } else { Poll::Pending }).await;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn goes_on_where_it_rested() {
        let mut work = Pieces::new(async {
            let mut sum = 0;
            for i in 0..5 {
                sum += i;
                rest().await;
            }
            sum
        });
        let times = (0..).find(|_| work.go(|| false) == Some(10));
        assert_eq!(times, Some(5));
    }
}
