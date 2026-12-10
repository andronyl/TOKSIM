//! Plant procedures: normal operating procedures (NOP), emergency operating
//! procedures (EOP) and the generic alarm response procedure.

/// An operating procedure with its steps.
pub struct Procedure {
    /// Identifier.
    pub id: &'static str,
    /// Title.
    pub title: &'static str,
    /// Kind.
    pub kind: &'static str,
    /// Entry.
    pub entry: &'static str,
    /// Steps.
    pub steps: &'static [&'static str],
}

/// The tokamak's operating procedures.
pub const PROCEDURES: &[Procedure] = &[
    Procedure {
        id: "NOP-01",
        title: "Plant start-up from cold standby to magnets energised",
        kind: "NORMAL",
        entry: "Plant in MODE 3, vacuum vessel below 1e-3 Pa, cryostat vacuum established.",
        steps: &[
            "Verify off-site power available and both essential bus trains energised (ELECTRICAL).",
            "Verify both emergency diesels in STANDBY and station battery above 80 %.",
            "Verify both detritiation trains operable (CONFINEMENT).",
            "Verify first wall and divertor cooling: both pumps running, flow > 95 %, pressure at design.",
            "Verify vacuum vessel pressure below 1e-3 Pa and cryostat pressure below 1e-2 Pa (VACUUM).",
            "Verify TF temperature margin above 1.0 K and cryoplant capacity 100 % (MAGNETS & CRYO).",
            "Energise the TF coils (TF ON). Confirm the event log reports TF coils at field.",
            "Record start-up in the shift log.",
        ],
    },
    Procedure {
        id: "NOP-02",
        title: "Plasma pulse",
        kind: "NORMAL",
        entry: "Plant in MODE 2 with TF at field; pre-pulse checklist complete.",
        steps: &[
            "Review the pulse programme on PULSE / PCS with the shift supervisor.",
            "Verify all pre-pulse checks are satisfied.",
            "Verify DMS armed in AUTO and NTM control enabled.",
            "Announce the pulse and start (F5).",
            "Monitor breakdown and current ramp-up; confirm L-H transition at access density.",
            "During flat-top monitor STABILITY margins, divertor heat flux and TF margin.",
            "On any protection trip, confirm plasma terminated and record first-out.",
            "After termination, confirm CS recharge and record the pulse summary.",
        ],
    },
    Procedure {
        id: "NOP-03",
        title: "Pulse termination and dwell",
        kind: "NORMAL",
        entry: "Programmed end of flat-top, CS flux reserve, or operator soft stop.",
        steps: &[
            "Initiate soft stop (F6) if not automatic.",
            "Confirm heating ramps down and density follows the reference below the Greenwald limit.",
            "Confirm controlled termination (soft landing) in the event log.",
            "Confirm CS recharging and phase DWELL.",
        ],
    },
    Procedure {
        id: "NOP-04",
        title: "Shutdown to cold standby",
        kind: "NORMAL",
        entry: "No further pulses planned.",
        steps: &[
            "Disable automatic pulse cycling.",
            "Confirm no pulse in progress.",
            "De-energise the TF coils; confirm DE-ENERGISED.",
            "Confirm decay heat removal by the first wall loop.",
            "Record shutdown in the shift log.",
        ],
    },
    Procedure {
        id: "NOP-05",
        title: "Periodic surveillance tests",
        kind: "NORMAL",
        entry: "Monthly, or when operability of standby equipment is in doubt.",
        steps: &[
            "Perform EDG-A start test.",
            "Perform EDG-B start test.",
            "Perform TF quench detection channel test (TF energised).",
            "Perform detritiation train A start test.",
            "Perform detritiation train B start test.",
            "Perform quench line relief valve stroke test.",
            "Raise work orders for any unsatisfactory result; check TECH SPECS.",
        ],
    },
    Procedure {
        id: "NOP-06",
        title: "In-vessel maintenance outage",
        kind: "NORMAL",
        entry: "Work orders requiring a vented vessel are open.",
        steps: &[
            "Confirm plasma operation suspended and TF de-energised.",
            "Confirm detritiation train available; vault access controls in force.",
            "Vent the vacuum vessel (VACUUM display).",
            "Release the in-vessel work orders (MAINTENANCE).",
            "On completion, start vessel pump-down, leak test and bake-out.",
            "Confirm vacuum below 1e-3 Pa before returning to NOP-01.",
        ],
    },
    Procedure {
        id: "EOP-01",
        title: "Loss of vacuum / air ingress",
        kind: "EMERGENCY",
        entry: "VV-PRESS-HI or VV-VAC-DEGR with air ingress indicated.",
        steps: &[
            "Confirm the plasma is terminated (protection PPS-03 fires the DMS).",
            "Confirm TF fast discharge is not required; de-energise TF in a controlled manner.",
            "Confirm no hydrogen in the vessel (VV-H2-HI). If hydrogen present, do NOT admit further air: go to EOP-02 step 6.",
            "Confirm detritiation system running; airborne tritium in the vault below 10 DAC.",
            "Isolate the vessel from the torus pumping if the leak rate is high.",
            "Raise a work order to locate and repair the vacuum boundary.",
            "Brief the shift and record in the shift log.",
        ],
    },
    Procedure {
        id: "EOP-02",
        title: "Loss of coolant accident (in-vessel or ex-vessel)",
        kind: "EMERGENCY",
        entry: "FW-LOCA-IN, FW-LOCA-EX, PL-O-INFLUX with falling loop pressure, or VV-RUPTURE.",
        steps: &[
            "Confirm plasma terminated and DMS fired.",
            "Identify the break: vessel pressure rising = in-vessel; vault pressure rising = ex-vessel.",
            "Confirm automatic loop isolation (SIC-02 / SIC-03); isolate manually if not.",
            "In-vessel: confirm VVPSS rupture disk opened above 150 kPa and vessel pressure stabilised.",
            "Ex-vessel: evacuate the vault area; confirm vault depression recovering.",
            "Monitor vessel hydrogen. Keep the vessel isolated from air while hydrogen is above 4 %.",
            "Confirm decay heat removal: first wall temperature stable (natural circulation / other loop).",
            "Confirm detritiation running; monitor stack release.",
            "Notify the emergency organisation if stack release exceeds the daily limit.",
            "Raise repair work orders; record an event report.",
        ],
    },
    Procedure {
        id: "EOP-03",
        title: "Loss of flow / loss of heat sink",
        kind: "EMERGENCY",
        entry: "FW-FLOW-LO, DIV-FLOW-LO, PHT-PUMP, PHT-TOUT or FW-TEMP-HI.",
        steps: &[
            "Confirm plasma terminated (PPS-01 / PPS-02).",
            "Attempt to restart a tripped pump if its supply is available.",
            "If both pumps unavailable, confirm natural circulation and monitor first wall temperature.",
            "If first wall temperature exceeds 600 C, prepare for in-vessel leak (EOP-02).",
            "Restore the heat sink or reduce decay heat by remaining shut down.",
        ],
    },
    Procedure {
        id: "EOP-04",
        title: "Disruption, VDE and runaway electrons",
        kind: "EMERGENCY",
        entry: "PL-DISR-RISK, PL-LOCKED, PL-VS, MAG-VS-PS or an actual disruption.",
        steps: &[
            "If the predictor is high and plasma present: fire the DMS (F8).",
            "After the disruption: confirm current quench complete and no runaway beam remaining.",
            "Check vessel pressure: a rise indicates first wall damage (go to EOP-01 / EOP-02).",
            "Check component condition on POWER PLANT; raise work orders as required.",
            "Do not restart until the cause is identified and recorded in the event report.",
        ],
    },
    Procedure {
        id: "EOP-05",
        title: "Tritium release",
        kind: "EMERGENCY",
        entry: "TRIT-VAULT, TRIT-HALL, TRIT-TBLD, VV-BREACH or CONF-STACK.",
        steps: &[
            "Announce evacuation of the affected zone (automatic PA).",
            "Confirm both detritiation trains running; start manually if not.",
            "Confirm normal ventilation isolated.",
            "Isolate the source: tritium process line, cooling loop, or vessel.",
            "Monitor stack release and off-site dose estimate.",
            "Notify the emergency organisation; follow the site emergency plan.",
            "Raise decontamination work order once airborne tritium is decreasing.",
        ],
    },
    Procedure {
        id: "EOP-06",
        title: "Magnet quench, arc or cryostat vacuum loss",
        kind: "EMERGENCY",
        entry: "MAG-TF-QUENCH, MAG-TF-ARC, CRYO-CRYOSTAT.",
        steps: &[
            "Confirm fast discharge in progress and plasma terminated.",
            "Confirm helium routed to quench tanks; check cryostat pressure.",
            "If arc indicated: isolate the TF converters and do not re-energise.",
            "Await quench recovery; verify temperature margin before re-energising.",
            "Perform the quench detection surveillance test before return to service.",
        ],
    },
    Procedure {
        id: "EOP-07",
        title: "Cryogenic helium release / oxygen deficiency",
        kind: "EMERGENCY",
        entry: "CRYO-BURST or CONF-ODH.",
        steps: &[
            "Evacuate the tokamak building (automatic PA).",
            "Confirm building ventilation running to restore oxygen.",
            "No entry without oxygen monitors until oxygen above 19.5 %.",
            "Raise work order to replace the cryostat burst disk.",
        ],
    },
    Procedure {
        id: "EOP-08",
        title: "Loss of off-site power / station blackout",
        kind: "EMERGENCY",
        entry: "ELEC-GRID, ELEC-BUS-A/B or ELEC-SBO.",
        steps: &[
            "Confirm plasma terminated and TF discharged.",
            "Confirm EDG-A and EDG-B running and essential buses energised.",
            "If a diesel failed to start, attempt a manual start.",
            "Station blackout: shed non-essential DC loads, monitor battery charge.",
            "Monitor first wall temperature under natural circulation.",
            "When off-site power returns: confirm class IV, return diesels to standby, restart pumps.",
        ],
    },
    Procedure {
        id: "EOP-09",
        title: "Fire",
        kind: "EMERGENCY",
        entry: "FIRE alarm.",
        steps: &[
            "Identify the zone on ELECTRICAL / SAFETY displays.",
            "Confirm fixed suppression discharged; call the site fire brigade.",
            "Terminate plasma if the fire affects H&CD supplies or essential trains.",
            "Confirm safety functions on the unaffected train.",
            "Raise fire damage work order once extinguished.",
        ],
    },
];

/// Find a procedure by id.
pub fn find(id: &str) -> Option<&'static Procedure> {
    PROCEDURES.iter().find(|p| p.id == id)
}
