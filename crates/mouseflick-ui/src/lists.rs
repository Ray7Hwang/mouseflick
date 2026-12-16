//! Lists shown by the window, changed in place: a row that stays the same is
//! left alone, so what is being typed into, hovered or animated goes on
//! undisturbed.

use std::rc::Rc;

use slint::{Model, ModelRc, VecModel};

/// A list of rows, each made from a `T`.
pub struct List<T, R: Clone + 'static> {
    last: Vec<T>,
    model: Rc<VecModel<R>>,
}

impl<T, R: Clone + 'static> Default for List<T, R> {
    fn default() -> Self {
        List { last: Vec::new(), model: Rc::default() }
    }
}

impl<T: PartialEq, R: Clone + 'static> List<T, R> {
    /// For the window to keep: later changes reach it through this.
    pub fn model(&self) -> ModelRc<R> {
        self.model.clone().into()
    }

    pub fn show(&mut self, new: Vec<T>, make: impl Fn(&T) -> R) {
        for (i, row) in new.iter().enumerate() {
            match self.last.get(i) {
                Some(last) if last == row => {}
                Some(_) => self.model.set_row_data(i, make(row)),
                None => self.model.push(make(row)),
            }
        }
        while self.model.row_count() > new.len() {
            self.model.remove(self.model.row_count() - 1);
        }
        self.last = new;
    }
}

/// Groups of rows under headings `H`.
pub struct Groups<H, T, R: Clone + 'static, G: Clone + 'static> {
    heads: List<(H, usize), G>,
    rows: Vec<List<T, R>>,
}

impl<H, T, R: Clone + 'static, G: Clone + 'static> Default for Groups<H, T, R, G> {
    fn default() -> Self {
        Groups { heads: List::default(), rows: Vec::new() }
    }
}

impl<H: PartialEq, T: PartialEq, R: Clone + 'static, G: Clone + 'static> Groups<H, T, R, G> {
    pub fn model(&self) -> ModelRc<G> {
        self.heads.model()
    }

    /// `make_group` gets the group's place, its heading and its rows.
    pub fn show(
        &mut self,
        new: Vec<(H, Vec<T>)>,
        make: impl Fn(&T) -> R,
        make_group: impl Fn(usize, &H, ModelRc<R>) -> G,
    ) {
        self.rows.resize_with(new.len(), List::default);
        let mut heads = Vec::with_capacity(new.len());
        for (i, (head, rows)) in new.into_iter().enumerate() {
            self.rows[i].show(rows, &make);
            heads.push((head, i));
        }
        let rows = &self.rows;
        self.heads.show(heads, |(head, i)| make_group(*i, head, rows[*i].model()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_change_in_place() {
        let mut list: List<i32, String> = List::default();
        let model = list.model();
        for new in [vec![1, 2, 3], vec![1, 5, 3, 4], vec![5], vec![]] {
            let texts: Vec<String> = new.iter().map(i32::to_string).collect();
            list.show(new, i32::to_string);
            assert_eq!(model.iter().collect::<Vec<_>>(), texts);
        }
    }

    #[test]
    fn a_group_that_comes_back_has_its_rows() {
        let mut groups: Groups<&str, i32, i32, ModelRc<i32>> = Groups::default();
        let model = groups.model();
        let all = || vec![("a", vec![1, 2]), ("b", vec![3])];
        for new in [all(), vec![("a", vec![1])], all()] {
            let expected: Vec<Vec<i32>> = new.iter().map(|(_, rows)| rows.clone()).collect();
            groups.show(new, |r| *r, |_, _, rows| rows);
            assert_eq!(
                model.iter().map(|rows| rows.iter().collect::<Vec<_>>()).collect::<Vec<_>>(),
                expected
            );
        }
    }
}
