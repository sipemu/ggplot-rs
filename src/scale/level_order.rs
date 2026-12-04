//! The order of discrete levels (#560): ggplot2 turns a character column
//! into a factor whose levels are `sort(unique(x))`, so axes, legends,
//! colours, stacking and facet panels follow sorted order, not the order
//! values first appear. Set limits / levels to choose another order.

use std::cmp::Ordering;

/// R's order for two level keys: by value when the levels are all numbers
/// (`numeric`, a factor of numbers), else text as R's `sort()` in a UTF-8
/// locale — case-insensitively first, then lower case before upper; the
/// missing-value key `NA` last.
pub(crate) fn cmp_levels(a: &str, b: &str, numeric: bool) -> Ordering {
    match (a == "NA", b == "NA") {
        (true, true) => return Ordering::Equal,
        (true, false) => return Ordering::Greater,
        (false, true) => return Ordering::Less,
        _ => {}
    }
    if numeric {
        if let (Ok(x), Ok(y)) = (a.parse::<f64>(), b.parse::<f64>()) {
            return x.total_cmp(&y);
        }
    }
    let fold = |s: &str| s.chars().flat_map(char::to_lowercase).collect::<String>();
    fold(a).cmp(&fold(b)).then_with(|| {
        // tie on letters: lower case first ("a" < "A"), as glibc's collation
        a.chars()
            .zip(b.chars())
            .find(|(x, y)| x != y)
            .map(|(x, y)| y.is_lowercase().cmp(&x.is_lowercase()))
            .unwrap_or(a.len().cmp(&b.len()))
    })
}

/// Are these level keys all numbers (ignoring `NA`)?
fn all_numeric<'a>(keys: impl IntoIterator<Item = &'a str>) -> bool {
    keys.into_iter()
        .filter(|k| *k != "NA")
        .all(|k| k.parse::<f64>().is_ok())
}

/// Sort `levels` into R's order.
pub(crate) fn sort_levels<T: AsRef<str>>(levels: &mut [T]) {
    let numeric = all_numeric(levels.iter().map(|l| l.as_ref()));
    levels.sort_by(|a, b| cmp_levels(a.as_ref(), b.as_ref(), numeric));
}

/// Train a level set on `values`: new levels are added, then — unless the
/// scale keeps data order ([`crate::plot::GGPlot::levels_in_data_order`])
/// — the set is sorted into R's order once (linear in the values).
pub(crate) fn train_levels<'a>(
    levels: &mut indexmap::IndexSet<String>,
    values: impl IntoIterator<Item = &'a crate::data::Value>,
    data_order: bool,
) {
    for v in values {
        let key = v.key_str();
        if !levels.contains(key.as_ref()) {
            levels.insert(key.into_owned());
        }
    }
    // (also levels configured out of order, e.g. a manual scale's values)
    if !data_order {
        let numeric = all_numeric(levels.iter().map(String::as_str));
        levels.sort_by(|a, b| cmp_levels(a, b, numeric));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn r_level_order() {
        let mut v = vec![
            "suv", "2seater", "compact", "NA", "Midsize", "midsize", "10", "9",
        ];
        // R's sort(c("suv", "2seater", …)) in en_US.UTF-8: all text
        sort_levels(&mut v);
        assert_eq!(
            v,
            ["10", "2seater", "9", "compact", "midsize", "Midsize", "suv", "NA"]
        );
        // a factor of numbers sorts by value
        let mut n = vec!["10", "9", "NA", "2.5"];
        sort_levels(&mut n);
        assert_eq!(n, ["2.5", "9", "10", "NA"]);
        use crate::data::Value;
        let mut s = indexmap::IndexSet::new();
        let drv: Vec<Value> = ["f", "4", "r", "4", "f"]
            .iter()
            .map(|k| Value::Str(k.to_string()))
            .collect();
        train_levels(&mut s, &drv, false);
        assert_eq!(s.iter().cloned().collect::<Vec<_>>(), ["4", "f", "r"]);
        // a factor of numbers sorts by value, across training calls
        let mut n = indexmap::IndexSet::new();
        train_levels(&mut n, &[Value::Integer(10), Value::Integer(9)], false);
        train_levels(&mut n, &[Value::Integer(100)], false);
        assert_eq!(n.into_iter().collect::<Vec<_>>(), ["9", "10", "100"]);
    }
}
