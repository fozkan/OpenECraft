//! Data of `crate::functions` that the project file holds (see `docs/architecture.md`), the built-in definitions and
//! the kind of a placed symbol by its definition ([`kind_of`]), which `crate::parts` reads below `crate::functions`.

use super::properties::Values;
use super::{Project, SymbolInst};
use openecraft_i18n::tr_const;
use openecraft_parts::FnKind;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

/// A function definition.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct FunctionDef {
    pub key: String,
    /// English name of a built-in definition, the name of a project one.
    pub name: String,
    pub category: FnCategory,
    /// Kind in the function templates of parts.
    pub kind: FnKind,
    /// Identifying letter of new devices (IEC 81346-2).
    pub letter: String,
    /// Default symbol (library key).
    pub symbol: String,
    /// Connection point designations separated by blanks; empty: the symbol's.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub pins: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// Item number given in the project (roadmap 3.7); empty: none, a built-in definition's is
    /// derived (`crate::functions::number`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub number: String,
    /// Default property values of objects with this definition.
    #[serde(skip_serializing_if = "Values::is_empty")]
    pub defaults: Values,
    /// Placement scheme applied when the definition is assigned.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub scheme: String,
    /// Pairs of connection points the current passes through, separated by blanks, the
    /// two designations of a pair joined by `:` (a direct energy meter: `1:2 3:4 5:6 N:N'`);
    /// the trace of the electrical calculations follows those of meters and generic functions,
    /// the potential those of every function that passes it on (the poles of a circuit breaker:
    /// `pass_potential`). Empty: none; `None`: a built-in
    /// definition other than the energy meters (which carry theirs), a copy of one, or one
    /// stored before the field: it takes those of the built-in definition of the symbol it is
    /// placed on, which name the labels of that symbol.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub through: Option<String>,
    /// The potential continues through the poles of the function (1 → 2, 3 → 4 …, N → N',
    /// the pairs the current passes through of a meter): a connection without a potential
    /// of its own takes the one on the other side of the pole, with its wire colour and
    /// cross-section. `None`: as the kind has it (`functions::passes_potential_by_default`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pass_potential: Option<bool>,
    /// A circuit breaker with a residual current release (RCBO): the residual current device of
    /// its own circuit (`functions::residual_release`). `None`: as the built-in definition of
    /// its symbol has it, also in a definition stored before the field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub residual_release: Option<bool>,
    #[serde(skip)]
    pub builtin: bool,
}

impl FunctionDef {
    /// Tells a 4-pole main switch from a 3-pole one by the connection points of the definition,
    /// else of its symbol: both are stored under one name ([`FnKind::for_points`]).
    pub fn settle_kind(&mut self, symbols: &crate::symlib::Symbols) {
        self.kind = self.settled_kind(symbols);
    }

    /// The kind [`FunctionDef::settle_kind`] gives, also for a definition of a project read
    /// without [`crate::model::Project::normalize`] (the checks of a web page's worker).
    pub fn settled_kind(&self, symbols: &crate::symlib::Symbols) -> FnKind {
        if self.kind != FnKind::Disconnector3 {
            return self.kind;
        }
        let symbol = if self.pins.trim().is_empty() { symbols.get(&self.symbol) } else { None };
        match symbol {
            Some(sym) => self.kind.for_points(sym.pins.iter().map(|p| p.label)),
            None => self.kind.for_points(self.pins.split_whitespace()),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum FnCategory {
    Relays,
    Contacts,
    Switches,
    Sensors,
    Protection,
    Motors,
    Drives,
    Signal,
    Measuring,
    PowerSupply,
    Installation,
    Terminals,
    Plugs,
    Plc,
    Passive,
    Semiconductors,
    BlackBox,
    Potentials,
    Fluid,
    Process,
    #[default]
    General,
}

pub(crate) type Row = (&'static str, &'static str, FnCategory, FnKind, &'static str, &'static [&'static str], &'static str);

/// Key, name, category, kind, letter, the symbols the definition stands for (the first
/// is its default symbol) and the item number (trade, area, category, group, points and
/// definition, `item_schemes`; a new row takes a free number, never one of another row).
pub(crate) const ROWS: &[Row] = {
    use FnCategory as C;
    use FnKind as K;
    &[
        ("fn.coil", tr_const!("Relay / contactor coil"), C::Relays, K::Coil, "K", &["coil", "nfpa_coil", "sl_contactor"], "1.10.10.10.n.0"),
        ("fn.timer_on", tr_const!("Timer relay coil, on-delay"), C::Relays, K::Coil, "K", &["coil_on"], "1.10.10.10.2.0"),
        ("fn.timer_off", tr_const!("Timer relay coil, off-delay"), C::Relays, K::Coil, "K", &["coil_off"], "1.10.10.10.2.10"),
        ("fn.safety_relay", tr_const!("Safety relay"), C::Relays, K::Generic, "K", &[], "1.10.10.20.n.0"),
        ("fn.no", tr_const!("NO contact"), C::Contacts, K::No, "K", &["no", "nfpa_no"], "1.10.20.10.2.0"),
        ("fn.nc", tr_const!("NC contact"), C::Contacts, K::Nc, "K", &["nc", "nfpa_nc"], "1.10.20.20.2.0"),
        ("fn.co", tr_const!("Changeover contact"), C::Contacts, K::Changeover, "K", &["co"], "1.10.20.30.n.0"),
        ("fn.no_on", tr_const!("NO contact, on-delay"), C::Contacts, K::NoOnDelay, "K", &["no_on", "nfpa_notc"], "1.10.20.40.2.0"),
        ("fn.nc_on", tr_const!("NC contact, on-delay"), C::Contacts, K::NcOnDelay, "K", &["nc_on", "nfpa_ncto"], "1.10.20.50.2.0"),
        ("fn.no_off", tr_const!("NO contact, off-delay"), C::Contacts, K::NoOffDelay, "K", &["no_off"], "1.10.20.60.2.0"),
        ("fn.nc_off", tr_const!("NC contact, off-delay"), C::Contacts, K::NcOffDelay, "K", &["nc_off"], "1.10.20.70.2.0"),
        ("fn.main3", tr_const!("Main contacts 3-pole"), C::Contacts, K::MainContacts3, "K", &["main3"], "1.10.20.80.6.0"),
        ("fn.main4", tr_const!("Main contacts 4-pole"), C::Contacts, K::MainContacts4, "K", &["main4"], "1.10.20.90.8.0"),
        ("fn.main1", tr_const!("Main contact 1-pole"), C::Contacts, K::MainContact, "K", &["main1"], "1.10.20.100.2.0"),
        ("fn.overload_aux", tr_const!("Overload auxiliary contact"), C::Contacts, K::Nc, "F", &["ol_nc"], "1.10.20.20.2.10"),
        ("fn.overload_aux_no", tr_const!("Overload auxiliary contact (normally open)"), C::Contacts, K::No, "F", &["ol_no"], "1.10.20.10.2.10"),
        ("fn.pb_no", tr_const!("Pushbutton NO"), C::Switches, K::PushbuttonNo, "S", &["pb_no", "nfpa_pb_no"], "1.20.10.10.2.0"),
        ("fn.pb_nc", tr_const!("Pushbutton NC"), C::Switches, K::PushbuttonNc, "S", &["pb_nc", "nfpa_pb_nc"], "1.20.10.20.2.0"),
        ("fn.estop", tr_const!("Emergency stop"), C::Switches, K::PushbuttonNc, "S", &["estop"], "1.20.10.20.2.10"),
        ("fn.selector", tr_const!("Selector switch NO"), C::Switches, K::SwitchNo, "S", &["sel", "nfpa_ss"], "1.20.10.30.n.0"),
        ("fn.selector_nc", tr_const!("Selector switch NC"), C::Switches, K::SwitchNc, "S", &["sel_nc"], "1.20.10.40.2.0"),
        ("fn.key_switch", tr_const!("Key switch NO"), C::Switches, K::SwitchNo, "S", &["key_no"], "1.20.10.30.2.0"),
        ("fn.main_switch", tr_const!("Main switch 3-pole"), C::Switches, K::Disconnector3, "Q", &["disc3", "nfpa_disc3"], "1.20.10.50.6.0"),
        ("fn.main_switch4", tr_const!("Main switch 4-pole"), C::Switches, K::Disconnector4, "Q", &["isol4", "isol4_lock", "swdisc4", "swdisc4_trip", "swdisc4_turn"], "1.20.10.50.8.0"),
        ("fn.proximity", tr_const!("Proximity sensor"), C::Sensors, K::Sensor, "B", &["prox"], "1.100.10.10.n.0"),
        ("fn.position", tr_const!("Position switch NO"), C::Sensors, K::Sensor, "B", &["limit", "nfpa_ls_no"], "1.100.10.10.2.0"),
        ("fn.position_nc", tr_const!("Position switch NC"), C::Sensors, K::SensorNc, "B", &["limit_nc", "nfpa_ls_nc"], "1.100.10.20.2.0"),
        ("fn.pressure_switch", tr_const!("Pressure switch"), C::Sensors, K::Sensor, "B", &["pressure_no"], "1.100.10.10.2.10"),
        ("fn.temperature_switch", tr_const!("Temperature switch"), C::Sensors, K::SensorNc, "B", &["temp_nc"], "1.100.10.20.2.10"),
        ("fn.level_switch", tr_const!("Level switch"), C::Sensors, K::Sensor, "B", &["level_no"], "1.100.10.10.2.20"),
        ("fn.transmitter", tr_const!("Measuring transducer"), C::Sensors, K::Transmitter, "B", &["transmitter"], "1.100.10.30.2.0"),
        ("fn.thermistor", tr_const!("Thermistor (PTC)"), C::Sensors, K::Thermistor, "B", &["ptc"], "1.100.10.40.2.0"),
        ("fn.instrument", tr_const!("Instrument (PCT loop)"), C::Sensors, K::Transmitter, "B", &["pid_instrument"], "1.100.10.30.1.0"),
        ("fn.fuse", tr_const!("Fuse"), C::Protection, K::Fuse, "F", &["fuse", "nfpa_fuse", "sl_fuse"], "1.30.10.10.n.0"),
        ("fn.fuse3", tr_const!("Fuse 3-pole"), C::Protection, K::Fuse3, "F", &["fuse3"], "1.30.10.20.6.0"),
        ("fn.fuse_switch3", tr_const!("Fuse switch-disconnector 3-pole"), C::Protection, K::Fuse3, "Q", &["fuse_swdisc3", "sl_fuse_switch"], "1.30.10.20.n.0"),
        ("fn.cb1", tr_const!("Circuit breaker 1-pole"), C::Protection, K::Breaker1, "F", &["cb1"], "1.30.10.30.2.0"),
        ("fn.cb2", tr_const!("Circuit breaker 2-pole"), C::Protection, K::Breaker2, "F", &["cb2"], "1.30.10.40.4.0"),
        ("fn.cb3", tr_const!("Circuit breaker 3-pole"), C::Protection, K::Breaker3, "Q", &["cb3", "nfpa_cb3", "sl_cb"], "1.30.10.50.n.0"),
        ("fn.cb4", tr_const!("Circuit breaker 4-pole"), C::Protection, K::Breaker4, "Q", &["cb4"], "1.30.10.60.8.0"),
        ("fn.rcd", tr_const!("Residual current device"), C::Protection, K::ResidualCurrent, "F", &["rcd4"], "1.30.10.70.n.0"),
        ("fn.rcbo2", tr_const!("Residual current circuit breaker 2-pole (RCBO)"), C::Protection, K::Breaker2, "F", &["rcbo1n", "rcbo2"], "1.30.10.75.4.0"),
        ("fn.rcbo4", tr_const!("Residual current circuit breaker 4-pole (RCBO)"), C::Protection, K::Breaker4, "F", &["rcbo3n", "rcbo4"], "1.30.10.75.8.0"),
        ("fn.motor_protection", tr_const!("Motor protection switch"), C::Protection, K::MotorProtection, "Q", &["mps3"], "1.30.10.80.n.0"),
        ("fn.overload", tr_const!("Overload relay"), C::Protection, K::Overload, "F", &["ol3", "nfpa_ol"], "1.30.10.90.n.0"),
        ("fn.spd", tr_const!("Surge protective device"), C::Protection, K::SurgeProtection, "F", &["spd"], "1.30.10.100.2.0"),
        ("fn.earth_electrode", tr_const!("Earth electrode"), C::Protection, K::Generic, "E", &["earth_electrode"], "1.30.10.110.1.0"),
        ("fn.motor3", tr_const!("Motor 3-phase"), C::Motors, K::Motor3, "M", &["motor3", "nfpa_motor", "sl_motor"], "1.40.10.10.n.0"),
        ("fn.motor1", tr_const!("Motor 1-phase"), C::Motors, K::Motor1, "M", &["motor1"], "1.40.10.20.n.0"),
        ("fn.motor_dc", tr_const!("Motor DC"), C::Motors, K::MotorDc, "M", &["motor_dc"], "1.40.10.30.n.0"),
        ("fn.brake", tr_const!("Brake"), C::Motors, K::Brake, "Y", &["brake"], "1.40.10.40.2.0"),
        ("fn.actuator", tr_const!("Valve actuator"), C::Motors, K::Actuator, "M", &["actuator"], "1.40.10.50.3.0"),
        ("fn.vfd", tr_const!("Frequency converter"), C::Drives, K::FrequencyConverter, "T", &["vfd"], "1.40.20.10.7.0"),
        ("fn.soft_starter", tr_const!("Soft starter"), C::Drives, K::SoftStarter, "Q", &["softstarter"], "1.40.20.20.6.0"),
        ("fn.lamp", tr_const!("Indicator lamp"), C::Signal, K::Signal, "P", &["lamp", "nfpa_lamp"], "1.50.10.10.2.0"),
        ("fn.horn", tr_const!("Horn / buzzer"), C::Signal, K::Signal, "P", &["horn"], "1.50.10.10.2.10"),
        ("fn.meter", tr_const!("Measuring instrument"), C::Measuring, K::Meter, "P", &["ammeter", "voltmeter"], "1.60.10.10.n.0"),
        ("fn.ct", tr_const!("Current transformer"), C::Measuring, K::CurrentTransformer, "T", &["ct"], "1.60.10.20.n.0"),
        ("fn.energy_meter", tr_const!("Energy meter"), C::Measuring, K::Meter, "P", &["kwh3", "wh_meter", "sl_meter"], "1.60.10.10.n.10"),
        ("fn.energy_meter_ct", tr_const!("Energy meter, transformer-operated"), C::Measuring, K::Meter, "P", &["kwh3_ct"], "1.60.10.10.n.20"),
        ("fn.psu", tr_const!("Power supply"), C::PowerSupply, K::PowerSupply, "T", &["psu"], "1.70.10.10.n.0"),
        ("fn.transformer", tr_const!("Transformer"), C::PowerSupply, K::Transformer, "T", &["trafo", "sl_trafo"], "1.70.10.20.n.0"),
        ("fn.battery", tr_const!("Battery"), C::PowerSupply, K::Battery, "G", &["battery", "sl_battery"], "1.70.10.30.n.0"),
        ("fn.pv_generator", tr_const!("PV generator"), C::PowerSupply, K::PvGenerator, "G", &["pv", "sl_pv"], "1.70.10.40.n.0"),
        ("fn.inverter", tr_const!("Inverter"), C::PowerSupply, K::PowerSupply, "T", &["psu_dcac", "hybrid_inverter", "inverter_charger", "sl_inverter"], "1.70.10.10.n.10"),
        ("fn.solar_charger", tr_const!("Solar charge controller"), C::PowerSupply, K::PowerSupply, "T", &["mppt"], "1.70.10.10.4.0"),
        ("fn.heater", tr_const!("Heating element"), C::Installation, K::Heater, "E", &["heater"], "1.180.10.10.n.0"),
        ("fn.luminaire", tr_const!("Luminaire"), C::Installation, K::Signal, "E", &["luminaire"], "1.180.10.20.3.0"),
        ("fn.socket", tr_const!("Socket outlet"), C::Installation, K::SocketOutlet, "X", &["socket"], "1.180.10.30.n.0"),
        ("fn.installation_switch", tr_const!("Installation switch"), C::Installation, K::Generic, "S", &["inst_switch", "inst_switch2", "inst_dimmer", "inst_push"], "1.180.10.40.1.0"),
        ("fn.lighting_outlet", tr_const!("Lighting outlet"), C::Installation, K::Generic, "E", &["inst_lamp", "inst_luminaire"], "1.180.10.50.1.0"),
        ("fn.installation_socket", tr_const!("Double socket outlet with PE"), C::Installation, K::Generic, "X", &["inst_socket2"], "1.180.10.60.1.0"),
        ("fn.junction_box", tr_const!("Junction box"), C::Installation, K::Generic, "X", &["inst_junction"], "1.180.10.70.1.0"),
        ("fn.motion_detector", tr_const!("Motion detector"), C::Installation, K::Generic, "B", &["inst_motion"], "1.180.10.80.1.0"),
        ("fn.distribution_board", tr_const!("Distribution board"), C::Installation, K::Generic, "A", &["inst_board"], "1.180.10.90.1.0"),
        // The filing place of the installation symbols no definition above stands for (boxes,
        // thermostat, bell, …: `FILED` of the example `number_items`), so that their numbers lie
        // in this category; it lists no symbol, so placing one keeps the definition it had.
        ("fn.installation_device", tr_const!("Installation device"), C::Installation, K::Generic, "", &[], "1.180.10.100.n.0"),
        ("fn.terminal", tr_const!("Terminal"), C::Terminals, K::Terminal, "X", &["term", "term_4"], "1.110.10.10.n.0"),
        ("fn.terminal_pe", tr_const!("PE terminal"), C::Terminals, K::Terminal, "X", &["term_pe"], "1.110.10.10.2.0"),
        ("fn.terminal_n", tr_const!("N terminal"), C::Terminals, K::Terminal, "X", &["term_n"], "1.110.10.10.2.10"),
        ("fn.terminal_disconnect", tr_const!("Disconnect terminal"), C::Terminals, K::Terminal, "X", &["term_disc"], "1.110.10.10.2.20"),
        ("fn.terminal_fuse", tr_const!("Fuse terminal"), C::Terminals, K::Terminal, "X", &["term_fuse"], "1.110.10.10.2.30"),
        ("fn.splice", tr_const!("Splice"), C::Terminals, K::Generic, "X", &["splice", "splice_4"], "1.110.10.20.n.0"),
        ("fn.line_connector", tr_const!("Line connector"), C::Terminals, K::Generic, "X", &["line_connector"], "1.110.10.30.2.0"),
        ("fn.plug_pair", tr_const!("Plug pin and socket"), C::Plugs, K::PlugPin, "X", &["plug_pair"], "1.120.10.10.n.0"),
        ("fn.plug_male", tr_const!("Plug male pin"), C::Plugs, K::PlugPin, "X", &["plug_m"], "1.120.10.10.n.10"),
        ("fn.plug_female", tr_const!("Plug female socket"), C::Plugs, K::PlugPin, "X", &["plug_f"], "1.120.10.10.n.20"),
        ("fn.plc_di", tr_const!("PLC digital input"), C::Plc, K::PlcInput, "A", &["plc_in"], "1.130.10.10.n.0"),
        ("fn.plc_do", tr_const!("PLC digital output"), C::Plc, K::PlcOutput, "A", &["plc_out"], "1.130.10.20.n.0"),
        ("fn.plc_ai", tr_const!("PLC analog input"), C::Plc, K::PlcAnalogInput, "A", &["plc_ai"], "1.130.10.30.n.0"),
        ("fn.plc_ao", tr_const!("PLC analog output"), C::Plc, K::PlcAnalogOutput, "A", &["plc_ao"], "1.130.10.40.n.0"),
        ("fn.plc_card", tr_const!("PLC card"), C::Plc, K::Generic, "A", &["plcbox_di8", "plcbox_do8"], "1.130.10.50.n.0"),
        ("fn.resistor", tr_const!("Resistor"), C::Passive, K::Generic, "R", &["res"], "1.80.10.10.2.0"),
        ("fn.potentiometer", tr_const!("Potentiometer"), C::Passive, K::Generic, "R", &["potentiometer"], "1.80.10.20.3.0"),
        ("fn.capacitor", tr_const!("Capacitor"), C::Passive, K::Generic, "C", &["cap"], "1.80.10.30.2.0"),
        ("fn.diode", tr_const!("Diode"), C::Semiconductors, K::Generic, "V", &["diode"], "1.90.10.10.2.0"),
        ("fn.led", tr_const!("LED"), C::Semiconductors, K::Generic, "P", &["led"], "1.90.10.20.2.0"),
        ("fn.inductor", tr_const!("Inductor"), C::Passive, K::Generic, "L", &["inductor"], "1.80.10.40.2.0"),
        ("fn.varistor", tr_const!("Varistor"), C::Passive, K::Generic, "R", &["varistor"], "1.80.10.50.2.0"),
        ("fn.capacitor_polarized", tr_const!("Capacitor, polarized"), C::Passive, K::Generic, "C", &["cap_pol"], "1.80.10.60.2.0"),
        ("fn.zener_diode", tr_const!("Zener diode"), C::Semiconductors, K::Generic, "V", &["zener"], "1.90.10.30.2.0"),
        ("fn.photodiode", tr_const!("Photodiode"), C::Semiconductors, K::Generic, "B", &["photodiode"], "1.90.10.40.2.0"),
        ("fn.transistor", tr_const!("Transistor"), C::Semiconductors, K::Generic, "V", &["npn", "pnp", "nmos"], "1.90.10.50.3.0"),
        ("fn.thyristor", tr_const!("Thyristor"), C::Semiconductors, K::Generic, "V", &["thyristor", "triac"], "1.90.10.60.3.0"),
        ("fn.ntc", tr_const!("Thermistor NTC"), C::Passive, K::Generic, "R", &["ntc"], "1.80.10.70.2.0"),
        ("fn.photoresistor", tr_const!("Photoresistor (LDR)"), C::Passive, K::Generic, "R", &["ldr"], "1.80.10.80.2.0"),
        ("fn.optocoupler", tr_const!("Optocoupler"), C::Semiconductors, K::Generic, "U", &["optocoupler"], "1.90.10.70.4.0"),
        ("fn.bridge_rectifier", tr_const!("Bridge rectifier"), C::Semiconductors, K::Generic, "T", &["bridge_rect"], "1.90.10.80.4.0"),
        ("fn.black_box", tr_const!("Black box"), C::BlackBox, K::Generic, "A", &["box1", "box2", "box4"], "1.160.10.10.n.0"),
        ("fn.potential", tr_const!("Potential"), C::Potentials, K::Generic, "", &["ground"], "1.150.10.10.1.0"),
        ("fn.interruption", tr_const!("Interruption point"), C::Potentials, K::Generic, "", &["intr"], "1.150.10.20.1.0"),
        ("fn.valve_coil", tr_const!("Solenoid valve coil"), C::Fluid, K::Valve, "Y", &["valve"], "2.10.10.10.2.0"),
        ("fn.directional_valve", tr_const!("Directional valve"), C::Fluid, K::DirectionalValve, "QM", &["fl_valve42", "fl_valve52"], "2.10.10.20.n.0"),
        ("fn.cylinder", tr_const!("Cylinder"), C::Fluid, K::Cylinder, "MM", &["fl_cylinder", "fl_cylinder_sa"], "2.10.10.30.n.0"),
        ("fn.pump", tr_const!("Pump"), C::Fluid, K::Pump, "GP", &["fl_pump", "fl_compressor"], "2.10.10.40.2.0"),
        ("fn.fluid_component", tr_const!("Fluid component"), C::Fluid, K::FluidComponent, "", &["fl_filter", "fl_gauge", "fl_tank", "fl_source", "fl_silencer", "fl_throttle", "fl_shutoff", "fl_regulator", "fl_receiver", "fl_dryer", "fl_lubricator", "fl_coupling", "fl_tee", "fl_cross", "fl_union", "fl_elbow"], "2.10.10.50.n.0"),
        ("fn.process_pump", tr_const!("Process pump"), C::Process, K::Pump, "GP", &["pid_pump"], "3.10.10.10.2.0"),
        ("fn.process_component", tr_const!("Process component"), C::Process, K::FluidComponent, "", &["pid_vessel", "pid_valve", "pid_control_valve", "pid_check_valve", "pid_heat_exchanger", "pid_motor_valve", "pid_flow_meter", "pid_connection", "pid_heat_pump", "pid_buffer"], "3.10.10.20.n.0"),
        ("fn.generic", tr_const!("Generic function"), C::General, K::Generic, "", &[], "9.10.10.10.n.0"),
    ]
};

/// Pairs of connection points the current passes through ([`FunctionDef::through`]) of
/// built-in definitions: a direct energy meter carries the current of its conductors, a
/// transformer-rated one only takes the secondary currents of its transformers.
pub(crate) const THROUGH: &[(&str, &str)] = &[("fn.energy_meter", "1:2 3:4 5:6 N:N'"), ("fn.energy_meter_ct", "")];

/// The built-in function definitions.
pub fn builtin() -> &'static [FunctionDef] {
    static DEFS: OnceLock<Vec<FunctionDef>> = OnceLock::new();
    DEFS.get_or_init(|| {
        ROWS.iter()
            .map(|&(key, name, category, kind, letter, syms, _)| FunctionDef {
                key: key.into(),
                name: name.into(),
                category,
                kind,
                letter: letter.into(),
                symbol: syms.first().map(|s| s.to_string()).unwrap_or_default(),
                through: THROUGH.iter().find(|t| t.0 == key).map(|t| t.1.to_string()),
                residual_release: matches!(key, "fn.rcbo2" | "fn.rcbo4").then_some(true),
                builtin: true,
                ..Default::default()
            })
            .collect()
    })
}

pub fn builtin_def(key: &str) -> Option<&'static FunctionDef> {
    builtin().iter().find(|d| d.key == key)
}

/// A definition by key: the project's own first (they may refine built-in ones
/// under a new key), then the built-in ones.
pub fn get<'a>(prj: &'a Project, key: &str) -> Option<&'a FunctionDef> {
    prj.property_db.functions.iter().find(|d| d.key == key).or_else(|| builtin_def(key))
}

/// The kind of function of a placed symbol, which says what the device is in calculations,
/// checks and reports: that of the definition assigned to it (to its function, for a further
/// placement), else that of its symbol, also of one of the project ([`Project::symbol_kind`]); a generic definition says
/// nothing about it.
pub fn kind_of(prj: &Project, s: &SymbolInst) -> Option<FnKind> {
    let key = &prj.function_of(s).function_def;
    let assigned = if key.is_empty() { None } else { get(prj, key).map(|d| if d.kind == FnKind::Disconnector3 { d.settled_kind(&prj.symbol_table()) } else { d.kind }).filter(|k| *k != FnKind::Generic) };
    assigned.or_else(|| prj.symbol_kind(&s.sym))
}
