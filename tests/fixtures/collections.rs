//@ rules: partial-cmp-unwrap
//@ file: src/sorting.rs
use std::cmp::Ordering;
use std::cmp::Ordering::Equal;

fn sorts(mut v: Vec<f64>, mut w: Vec<Item>) {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap()); //~ partial-cmp-unwrap
    v.sort_unstable_by(|a, b| a.partial_cmp(b).expect("no nan")); //~ partial-cmp-unwrap
    v.select_nth_unstable_by(2, |a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal)); //~ partial-cmp-unwrap
    v.binary_search_by(|p| p.partial_cmp(&1.0).unwrap_or(Equal)); //~ partial-cmp-unwrap
    let top = v.iter().max_by(|a, b| a.partial_cmp(b).unwrap()); //~ partial-cmp-unwrap
    let low = w.iter().min_by(|a, b| {
        a.score.partial_cmp(&b.score).unwrap() //~ partial-cmp-unwrap
    });
}

//@ file: src/clean.rs
use std::cmp::Ordering;

fn clean(mut v: Vec<f64>, mut n: Vec<u32>) {
    let order = 1.0_f64.partial_cmp(&2.0).unwrap();
    let kept = v.first().unwrap().partial_cmp(&0.0).expect("ordered");
    v.sort_by(|a, b| a.total_cmp(b));
    n.sort_by(|a, b| a.cmp(b));
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Less));
    let lazy = v.iter().max_by(|a, b| a.partial_cmp(b).map_or(Ordering::Less, |o| o));
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or_default());
    let found = v.iter().find(|a| a.partial_cmp(&&1.0).unwrap() == Ordering::Less);
}
