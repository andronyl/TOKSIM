//! Physical constants (SI) and unit conversion factors.
/// Elementary charge \[C\].
pub const E_CHARGE: f64 = 1.602176634e-19;
/// Atomic mass unit \[kg\].
pub const AMU: f64 = 1.66053906660e-27;
/// Vacuum permeability \[H/m\].
pub const MU0: f64 = 1.25663706212e-6;
/// One keV in joules.
pub const KEV_J: f64 = 1.602176634e-16;
/// One MeV in joules.
pub const MEV_J: f64 = 1.602176634e-13;
/// Energy density of 1e20 m^-3 * 1 keV in MJ/m^3.
pub const NT_TO_MJ: f64 = 1.0e20 * KEV_J / 1.0e6;
/// Energy released by one D-T fusion \[MeV\].
pub const E_DT: f64 = 17.589;
/// Alpha particle energy from D-T fusion \[MeV\].
pub const E_DT_ALPHA: f64 = 3.518;
/// Neutron energy from D-T fusion \[MeV\].
pub const E_DT_NEUTRON: f64 = 14.071;
/// Energy released by the D-D reaction to tritium and a proton \[MeV\].
pub const E_DD_T: f64 = 4.033;
/// Energy released by the D-D reaction to helium-3 and a neutron \[MeV\].
pub const E_DD_HE3: f64 = 3.269;
/// Neutron energy from the D-D helium-3 branch \[MeV\].
pub const E_DD_HE3_NEUTRON: f64 = 2.449;
/// Seconds in a Julian year.
pub const SECONDS_PER_YEAR: f64 = 3.15576e7;
