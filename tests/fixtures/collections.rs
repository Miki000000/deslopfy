//@ rules: partial-cmp-unwrap
//@ file: src/sorting.rs
const FALLBACK: Ordering = Ordering::Less;

use std::cmp::Ordering;
use std::cmp::Ordering::Equal;

fn sorts(mut v: Vec<f64>, mut w: Vec<Item>) {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap()); //~ partial-cmp-unwrap: panics on NaN
    v.sort_unstable_by(|a, b| a.partial_cmp(b).expect("no nan")); //~ partial-cmp-unwrap
    v.select_nth_unstable_by(2, |a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal)); //~ partial-cmp-unwrap: may panic; use
    v.binary_search_by(|p| p.partial_cmp(&1.0).unwrap_or(Equal)); //~ partial-cmp-unwrap
    let top = v.iter().max_by(|a, b| a.partial_cmp(b).unwrap()); //~ partial-cmp-unwrap
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Less)); //~ partial-cmp-unwrap: leave the order garbage
    let m = v.iter().max_by(|a, b| a.partial_cmp(b).map_or(Ordering::Less, |o| o)); //~ partial-cmp-unwrap: result is arbitrary
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or_else(|| Ordering::Greater)); //~ partial-cmp-unwrap
    let n = v.iter().min_by(|a, b| a.partial_cmp(b).map_or_else(|| Equal, |o| o)); //~ partial-cmp-unwrap
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(FALLBACK)); //~ partial-cmp-unwrap
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or_else(|| { Ordering::Less })); //~ partial-cmp-unwrap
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
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or_else(|| a.is_nan().cmp(&b.is_nan())));
    let lazy = v.iter().max_by(|a, b| a.partial_cmp(b).map_or_else(|| a.is_nan().cmp(&b.is_nan()), |o| o));
    let free = v.iter().map(|a| a.partial_cmp(&0.0).unwrap_or(Ordering::Less)).count();
    let found = v.iter().find(|a| a.partial_cmp(&&1.0).unwrap() == Ordering::Less);
}
