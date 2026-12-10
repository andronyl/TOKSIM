//! Sado Island climate (Sea of Japan coast, Niigata).
//!
//! Winter is dominated by the north-west monsoon: cold air off the continent
//! picks up moisture over the warm Tsushima current and dumps it as snow
//! showers, with strong, salty on-shore winds and a rough sea that stops the
//! ferries. Summer is warm and humid with southerly sea breezes; typhoons
//! come late August to October. Normals are close to those for the island's
//! west coast (annual mean about 13.8 C).
use std::f64::consts::TAU;

/// Monthly mean air temperature \[C\], January..December.
pub const MEAN_TEMP: [f64; 12] = [3.0, 2.9, 5.6, 10.6, 15.2, 19.5, 23.6, 25.6, 22.0, 16.4, 10.9, 6.1];
/// Monthly mean diurnal half-range \[C\].
pub const DIURNAL: [f64; 12] = [2.2, 2.5, 3.2, 4.0, 4.2, 3.8, 3.6, 3.8, 3.6, 3.4, 2.8, 2.3];
/// Monthly chance that a given hour has precipitation.
pub const WET_HOURS: [f64; 12] = [0.45, 0.38, 0.28, 0.20, 0.16, 0.20, 0.20, 0.15, 0.22, 0.26, 0.36, 0.45];

fn interp(tab: &[f64; 12], doy: f64) -> f64 {
    // months centred on day 15 of each month
    let m = (doy / 30.44 - 0.5).rem_euclid(12.0);
    let i = m.floor() as usize % 12;
    let f = m - m.floor();
    tab[i] * (1.0 - f) + tab[(i + 1) % 12] * f
}

/// Mean air temperature on the island on day-of-year `doy` \[C\].
pub fn mean_temp(doy: f64) -> f64 {
    interp(&MEAN_TEMP, doy)
}

/// Diurnal temperature swing on day-of-year `doy` \[K\].
pub fn diurnal(doy: f64) -> f64 {
    interp(&DIURNAL, doy)
}

/// Chance of precipitation on day-of-year `doy`.
pub fn wet_chance(doy: f64) -> f64 {
    interp(&WET_HOURS, doy)
}

/// Winter monsoon strength 0..1 (peaks mid-January, gone by April).
pub fn monsoon(doy: f64) -> f64 {
    let c = (TAU * (doy - 15.0) / 365.25).cos();
    ((c - 0.25) / 0.75).clamp(0.0, 1.0)
}

/// Typhoon season (late August to October).
pub fn typhoon_season(doy: f64) -> bool {
    (230.0..305.0).contains(&doy)
}

/// Prevailing wind direction \[deg, from\] and mean speed \[m/s\].
pub fn prevailing(doy: f64, hour: f64) -> (f64, f64) {
    let w = monsoon(doy);
    if w > 0.05 {
        (300.0 + 15.0 * w, 4.0 + 6.0 * w)
    } else {
        // summer: southerly sea breeze by day, land breeze by night
        let day = (9.0..18.0).contains(&hour);
        (if day { 225.0 } else { 120.0 }, if day { 4.0 } else { 2.5 })
    }
}

/// Significant wave height \[m\] in the strait for a wind \[m/s\] from `dir`.
/// North-westerlies blow over the long fetch of the Sea of Japan.
pub fn wave_height(speed: f64, dir: f64) -> f64 {
    let fetch = if (250.0..=360.0).contains(&dir) || dir < 20.0 { 1.0 } else { 0.45 };
    (0.022 * speed * speed * fetch).min(12.0)
}

/// JMA instrumental seismic intensity from peak ground acceleration \[g\]
/// (a simplified form of the JMA formula, I = 2 log10 a + 0.94, a in gal).
pub fn jma_intensity(pga_g: f64) -> f64 {
    let gal = (pga_g * 980.665).max(0.1);
    (2.0 * gal.log10() + 0.94).clamp(0.0, 7.5)
}

/// JMA seismic intensity class (shindo) as shown on the scale: 0..4, 5-, 5+, 6-, 6+, 7.
pub fn shindo(i: f64) -> &'static str {
    match i {
        x if x < 0.5 => "0",
        x if x < 1.5 => "1",
        x if x < 2.5 => "2",
        x if x < 3.5 => "3",
        x if x < 4.5 => "4",
        x if x < 5.0 => "5-",
        x if x < 5.5 => "5+",
        x if x < 6.0 => "6-",
        x if x < 6.5 => "6+",
        _ => "7",
    }
}

/// The same class in Japanese (震度5弱 etc).
pub fn shindo_ja(i: f64) -> &'static str {
    match shindo(i) {
        "0" => "震度0",
        "1" => "震度1",
        "2" => "震度2",
        "3" => "震度3",
        "4" => "震度4",
        "5-" => "震度5弱",
        "5+" => "震度5強",
        "6-" => "震度6弱",
        "6+" => "震度6強",
        _ => "震度7",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seasons() {
        assert!(mean_temp(14.0) < 4.0);
        assert!(mean_temp(220.0) > 24.0);
        assert!(monsoon(15.0) > 0.9);
        assert_eq!(monsoon(200.0), 0.0);
        assert!(prevailing(15.0, 12.0).0 > 290.0);
        assert!(typhoon_season(260.0) && !typhoon_season(30.0));
    }

    #[test]
    fn jma_scale() {
        assert_eq!(shindo(jma_intensity(0.06)), "4");
        assert_eq!(shindo(jma_intensity(0.12)), "5+");
        assert_eq!(shindo(jma_intensity(0.25)), "6-");
        assert_eq!(shindo(jma_intensity(0.45)), "6+");
        assert_eq!(shindo(jma_intensity(0.8)), "7");
        assert_eq!(shindo_ja(jma_intensity(0.12)), "震度5強");
    }
}
