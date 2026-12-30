---
title: Tide tables
owner: harbor team
---

# How Harbor calculates a tide table

Harbor predicts the height of the sea for **any station** in the world. This page explains the calculation, the files that it reads, and the limits of the result. Read it before you change the crate `harbor_tide`.

A tide is a sum of waves. Each wave has a *speed* that the moon and the sun determine, and a height that a gauge measured. The [list of the waves](constituents.md) contains 37 of them, and the first eight give 95 % of the height.[^1]

## Before you start

1. Install the tools with `cargo install harbor`.
2. Download the measurements of the station.
   - The file is a CSV file with one row for each hour.
   - A gap of up to three hours is not a problem.
3. Write the name of the station in `harbor.toml`.

> The first prediction of a new station needs a year of measurements. With a month, the calculation confuses waves whose speeds are nearly equal.

## The calculation

The function `predict` adds the waves. It runs in the time that one frame of the window takes, so the program does not store the result.

```rust
/// Returns the height of the sea above the chart datum, in meters.
pub fn predict(station: &Station, time: DateTime) -> f64 {
    let hours = time.since(EPOCH).total_hours();
    station.waves.iter().fold(station.mean, |sum, wave| {
        // The phase of the station is in degrees, and the speed is in degrees for each hour.
        sum + wave.height * (wave.speed * hours - wave.phase).to_radians().cos()
    })
}
```

| Wave | Origin              | Period (h) | Height (m) |
| :--- | :------------------ | ---------: | ---------: |
| M2   | Moon, twice a day   |      12.42 |       1.82 |
| S2   | Sun, twice a day    |      12.00 |       0.61 |
| N2   | Distance of the moon |     12.66 |       0.37 |
| K1   | Moon and sun, daily |      23.93 |       0.14 |

> [!WARNING]
> The table does not include the wind. A storm can raise the water by two meters, so do not use the result for navigation.

### What the picture shows

The line repeats after 14.8 days, when the moon and the sun pull in the same direction again.

![The height of the sea at Port Ellen in the first days of March](tide.png)

#### Open tasks

- [x] Compare the result with the tables of three harbors
- [x] Show the time zone of the station
- [ ] Read the measurements from ~~an FTP server~~ `https://data.example.org/v2/measurements?station=port-ellen&from=2026-01-01`
- [ ] Explain the datum to a reader who has never used a chart

![A photograph of the gauge](https://example.org/gauge.jpg)

---

<details>
<summary>Old versions</summary>
</details>

##### Notes

###### The smallest heading

[^1]: The other 29 waves matter in shallow water, for example in the river Severn.
