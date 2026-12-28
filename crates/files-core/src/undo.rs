//! What can be taken back, newest first, up to a limit.

#[derive(Debug)]
pub struct Stack<T> {
    items: Vec<T>,
    most: usize,
}

impl<T> Stack<T> {
    pub fn new(most: usize) -> Self {
        Self { items: Vec::new(), most }
    }
    pub fn push(&mut self, item: T) {
        self.items.push(item);
        if self.items.len() > self.most {
            self.items.remove(0);
        }
    }
    pub fn pop(&mut self) -> Option<T> {
        self.items.pop()
    }
    pub fn len(&self) -> usize {
        self.items.len()
    }
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

/// Which answer of a worker is still wanted: only the one to the latest question.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ticket(u64);

impl Ticket {
    /// Asks again; everything asked before is stale from now on.
    pub fn ask(&mut self) -> u64 {
        self.0 += 1;
        self.0
    }
    pub fn is(&self, number: u64) -> bool {
        number != 0 && self.0 == number
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_comes_first_and_the_oldest_is_forgotten() {
        let mut s = Stack::new(2);
        assert!(s.pop().is_none());
        for i in 0..3 {
            s.push(i);
        }
        assert_eq!((s.len(), s.pop(), s.pop(), s.pop()), (2, Some(2), Some(1), None));
        assert!(s.is_empty());
    }
    #[test]
    fn only_the_latest_question_is_answered() {
        let mut t = Ticket::default();
        assert!(!t.is(0));
        let a = t.ask();
        assert!(t.is(a));
        let b = t.ask();
        assert!(!t.is(a) && t.is(b));
    }
}
