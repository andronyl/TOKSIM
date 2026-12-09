//! Physical constants (SI) and unit conversion factors.
pub const E_CHARGE: f64 = 1.602176634e-19;
pub const AMU: f64 = 1.66053906660e-27;
pub const MU0: f64 = 1.25663706212e-6;
pub const KEV_J: f64 = 1.602176634e-16;
pub const MEV_J: f64 = 1.602176634e-13;
/// Energy density of 1e20 m^-3 * 1 keV in MJ/m^3.
pub const NT_TO_MJ: f64 = 1.0e20 * KEV_J / 1.0e6;
pub const E_DT: f64 = 17.589;
pub const E_DT_ALPHA: f64 = 3.518;
pub const E_DT_NEUTRON: f64 = 14.071;
pub const E_DD_T: f64 = 4.033;
pub const E_DD_HE3: f64 = 3.269;
pub const E_DD_HE3_NEUTRON: f64 = 2.449;
pub const SECONDS_PER_YEAR: f64 = 3.15576e7;
