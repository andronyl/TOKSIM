"""Physical constants (SI) and unit conversion factors used throughout TOKSIM."""

E_CHARGE = 1.602176634e-19        # C
M_PROTON = 1.67262192369e-27      # kg
M_ELECTRON = 9.1093837015e-31     # kg
AMU = 1.66053906660e-27           # kg
MU0 = 1.25663706212e-6            # H/m
EPS0 = 8.8541878128e-12           # F/m
C_LIGHT = 2.99792458e8            # m/s

KEV_J = 1.602176634e-16           # J per keV
MEV_J = 1.602176634e-13           # J per MeV

# Energy density of 1e20 m^-3 * 1 keV expressed in MJ/m^3.
# Profiles are carried as n [1e20 m^-3] and T [keV]; multiply n*T by this to get MJ/m^3.
NT_TO_MJ = 1.0e20 * KEV_J / 1.0e6   # = 0.016022

# Reaction Q-values (MeV)
E_DT = 17.589
E_DT_ALPHA = 3.518
E_DT_NEUTRON = 14.071
E_DD_T = 4.033          # D(d,p)T total
E_DD_HE3 = 3.269        # D(d,n)He3 total
E_DD_HE3_NEUTRON = 2.449
E_DHE3 = 18.353

M_D = 2.01410178        # amu
M_T = 3.01604928
M_HE4 = 4.00260325

SECONDS_PER_YEAR = 3.15576e7
