//! SMR-1 operating and emergency procedures (the plant's 1994 procedure set,
//! revised after the industry lessons on PORVs and safety injection).
use crate::engine::procedures::Procedure;

pub const SMR_PROCEDURES: &[Procedure] = &[
    Procedure {
        id: "SMR-NOP-1",
        title: "Reactor start-up from hot standby",
        kind: "NORMAL",
        entry: "Hot standby: RCS 291 C, 15.5 MPa, all rods in, steam dumps in auto, AFW feeding the SGs.",
        steps: &[
            "Verify RCS at 291 C and 15.5 MPa, pressuriser level about 25 %, both RCPs running (RCS / PRESSURISER).",
            "Verify both SG levels 40-60 % on auxiliary feedwater and steam dumps in AUTO (STEAM / FEED / TURBINE).",
            "Estimate the critical rod position: boron as shown on REACTOR, xenon free. Expected criticality at about 135 steps.",
            "Reset the reactor trip if required. Withdraw the shutdown banks fully (REACTOR: shutdown banks WITHDRAW).",
            "Rod control MANUAL. Withdraw the control banks in steps of 20, waiting for the startup rate to settle after each step.",
            "CAUTION: at this boron concentration the moderator temperature coefficient may be positive. Keep the startup rate below 1 decade per minute.",
            "Criticality: the startup rate stays positive with rods stopped. Record the critical rod position in the log.",
            "Raise power to 2-3 % with small rod withdrawals. The steam dumps open to hold Tavg at 291 C.",
            "Start main feedwater pump A. Feedwater control in MANUAL below 15 % power (AUTO is unstable at low flow).",
            "Latch the turbine (STEAM / FEED / TURBINE: LATCH). The generator synchronises when the steam header is above 4.5 MPa.",
            "Raise the turbine load to 10 MWe in steps. Withdraw rods to keep Tavg on Tref.",
            "Above 15 % power transfer feedwater control to AUTO, one SG at a time. Stop the motor-driven AFW pump.",
            "Place rod control in AUTO. Raise load to the dispatch target at no more than 2.4 MWe per minute.",
            "Start main feedwater pump B above 50 % power.",
        ],
    },
    Procedure {
        id: "SMR-EOP-0",
        title: "Reactor trip or safety injection",
        kind: "EMERGENCY",
        entry: "Reactor trip or SI actuation, or any condition requiring one.",
        steps: &[
            "Verify reactor trip: rod bottom lights, power range falling, startup rate negative. If not: MANUAL TRIP, then emergency borate (ATWS).",
            "Verify turbine tripped.",
            "Verify 1E bus energised (offsite or EDG). If not: go to SMR-EOP-7.",
            "Check whether SI is actuated or required: pressuriser pressure below 12.4 MPa, containment above 0.13 MPa. NOTE: the SI logic needs low pressure AND low level. Actuate SI manually if pressure is low and subcooling is lost.",
            "Verify AFW flow to both SGs. If none: start pumps, reset the TDAFW trip and throttle valve.",
            "Check RCS temperature: steam dumps or SG PORVs holding Tavg near 291 C. Stop any uncontrolled cooldown.",
            "Check the PORV: discharge line temperature below 90 C. If high: close the PORV block valve.",
            "Check SG levels and steam line radiation: if a SG level rises uncontrollably or radiation is high, go to SMR-EOP-3.",
            "Check containment pressure, sump level and radiation: if rising, go to SMR-EOP-1.",
            "Acknowledge and reset the annunciator; note the first-out window.",
        ],
    },
    Procedure {
        id: "SMR-EOP-1",
        title: "Loss of reactor coolant",
        kind: "EMERGENCY",
        entry: "Containment pressure, sump level or radiation rising; RCS pressure falling with SI.",
        steps: &[
            "Verify HPI and LPI running and injecting; accumulators discharge below 4.2 MPa.",
            "Do NOT stop HPI on pressuriser level. Check subcooling (core exit) and vessel level instead.",
            "If subcooling is lost with RCPs running: keep them running until vibration trips them.",
            "Verify containment isolated; start containment spray above 0.25 MPa.",
            "Monitor the RWST: below 25 % go to SMR-ES-1.3 (sump recirculation).",
            "If core exit temperatures exceed 650 C: go to SMR-FR-C1.",
        ],
    },
    Procedure {
        id: "SMR-ES-1.3",
        title: "Transfer to cold leg recirculation",
        kind: "EMERGENCY",
        entry: "RWST level below 25 % with ECCS running.",
        steps: &[
            "Verify containment sump level above the minimum for pump suction.",
            "Transfer ECCS suction to the containment sump (ECCS / CONTAINMENT: sump recirculation). This is a manual action on this plant.",
            "Verify HPI and LPI flow after the transfer.",
            "If the transfer is not done before the RWST empties, the ECCS pumps lose suction and are damaged.",
        ],
    },
    Procedure {
        id: "SMR-EOP-3",
        title: "Steam generator tube rupture",
        kind: "EMERGENCY",
        entry: "Main steam line or air ejector radiation high; one SG level rising with feed reduced.",
        steps: &[
            "Identify the ruptured SG: level rising with no feed, steam line radiation high (SG A on this plant's monitors).",
            "Isolate the ruptured SG: close its MSIV, stop AFW to it (AFW valve to 0 in manual), keep its PORV closed.",
            "Cool the RCS down with the intact SG (PORV open or steam dumps) to 30 C below the ruptured SG's saturation temperature.",
            "Depressurise the RCS with sprays (or the PORV) until RCS pressure is below the ruptured SG pressure: the leak stops.",
            "Stop HPI when subcooling is above 15 C and pressuriser level is restored, to keep the leak stopped.",
            "Do not let the ruptured SG fill and relieve water through its safety valves: that is a release bypassing containment.",
        ],
    },
    Procedure {
        id: "SMR-EOP-7",
        title: "Loss of all AC power (station blackout)",
        kind: "EMERGENCY",
        entry: "Both the 6.9 kV bus N and the 1E bus de-energised.",
        steps: &[
            "Verify reactor tripped and turbine tripped.",
            "Verify the turbine-driven AFW pump running. If it tripped on overspeed: reset the trip and throttle valve locally and restart it.",
            "Attempt to start the emergency diesel (ELECTRICAL / RPS: START EDG). Repeat if it fails.",
            "Shed non-essential DC loads: the battery lasts about 2 h. Without DC the TDAFW and the PORV are lost.",
            "Expect RCP seal leakage to grow after about 30 minutes without seal cooling.",
            "Control SG pressure with the SG PORVs to cool down slowly (this also reduces seal leakage).",
            "When AC power returns: restore 1E loads, seal cooling, then charging.",
        ],
    },
    Procedure {
        id: "SMR-FR-C1",
        title: "Inadequate core cooling",
        kind: "EMERGENCY",
        entry: "Core exit thermocouples above 650 C, or vessel level low with no subcooling.",
        steps: &[
            "Start every available injection pump: HPI, LPI. Verify flow.",
            "If RCS pressure is too high for injection: open the PORV (and its block valve) to depressurise; open the SG PORVs to cool down.",
            "If no injection is available, start an RCP (it will move two-phase mixture through the core).",
            "Monitor containment hydrogen: no recombiners on this plant. Avoid spraying an inerted (steam-rich) containment above 8 % hydrogen.",
            "Notify the emergency organisation: site area emergency above 1200 C, general emergency on vessel or containment failure.",
        ],
    },
];

pub fn find(id: &str) -> Option<&'static Procedure> {
    SMR_PROCEDURES.iter().find(|p| p.id == id)
}
