//! #563: as ggplot2, every group's density is evaluated over the panel's
//! x range (the scale's dimension), not over its own data ± 3 bandwidths.

use ggplot_rs::prelude::*;

#[test]
fn groups_share_the_panel_range_like_ggplot2() {
    // R: x <- c(1 + (0:29) * 0.1, 4 + ((0:39 * 7) %% 40) * 0.15)
    //    g <- rep(c("a", "b"), c(30, 40)); geom_density(aes(colour = g))
    let mut x: Vec<Value> = (0..30)
        .map(|i| Value::Float(1.0 + i as f64 * 0.1))
        .collect();
    x.extend((0..40).map(|i| Value::Float(4.0 + ((i * 7) % 40) as f64 * 0.15)));
    let g: Vec<Value> = (0..70)
        .map(|i| Value::Str(if i < 30 { "a" } else { "b" }.into()))
        .collect();
    let built = GGPlot::new(vec![("x".to_string(), x), ("g".to_string(), g)])
        .aes(Aes::new().x("x").color("g"))
        .geom_density()
        .build();
    let d = &built.layers[0].data;
    assert_eq!(d.nrows(), 2 * 512);
    let col = |c: &str| -> Vec<f64> {
        d.column(c)
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect()
    };
    let (xs, ys) = (col("x"), col("y"));
    // R's density at rows 1, 100, 256, 512 of each group.
    let r = [
        [0.1832357625, 0.3329929291, 0.0000417437, 0.0],
        [0.0000086686, 0.0090215016, 0.1626812317, 0.0899396334],
    ];
    for (k, want) in r.iter().enumerate() {
        let o = k * 512;
        assert!(
            (xs[o] - 1.0).abs() < 1e-12,
            "group {k} starts at the panel min"
        );
        assert!(
            (xs[o + 511] - 9.85).abs() < 1e-12,
            "group {k} ends at the panel max"
        );
        for (j, &i) in [0, 99, 255, 511].iter().enumerate() {
            let got = ys[o + i];
            assert!(
                (got - want[j]).abs() < 1e-5, // R's density() bins + FFTs
                "group {k} row {}: {got} vs R {}",
                i + 1,
                want[j]
            );
        }
    }
}
