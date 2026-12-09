#![cfg(feature = "timezone")]
use ggplot_rs::prelude::*;
use ggplot_rs::scale::Scale;
#[test]
fn new_york_labels_cross_dst_and_invalid_zones_are_rejected() {
    let tz = ScaleDateTime::new()
        .with_timezone("America/New_York")
        .unwrap()
        .with_date_labels("%H:%M %z");
    let labels = [1615703400., 1615707000.].map(|s| tz.format_value(&Value::Float(s)).unwrap());
    assert_eq!(labels, ["01:30 -0500", "03:30 -0400"]);
    assert!(tz.with_timezone("No/Such_Zone").is_err());
}

#[test]
fn calendar_day_breaks_stay_at_local_midnight_across_dst() {
    let mut scale = ScaleDateTime::new()
        .with_timezone("America/New_York")
        .unwrap()
        .with_date_labels("%m-%d %H:%M %z")
        .with_date_breaks("1 day");
    scale.train(&[Value::Float(1615611600.), Value::Float(1615867200.)]);
    let labels: Vec<_> = scale.breaks().into_iter().map(|(_, label)| label).collect();
    assert_eq!(
        labels,
        [
            "03-13 00:00 -0500",
            "03-14 00:00 -0500",
            "03-15 00:00 -0400",
            "03-16 00:00 -0400"
        ]
    );
}
