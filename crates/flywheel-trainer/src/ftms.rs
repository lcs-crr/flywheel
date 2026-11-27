//! Pure encoders and decoders for the Bluetooth SIG Fitness Machine Service (FTMS) v1.0.
//!
//! Nothing here touches Bluetooth. Every function translates between bytes and values, so the
//! byte layouts can be pinned by unit tests against the specification.

use crate::{Features, Reading, SimulationParams, TrainerError};

/// Decodes the Fitness Machine Feature characteristic (0x2ACC): a 32-bit machine word followed by
/// a 32-bit target setting word, both little-endian. Bit numbers follow FTMS v1.0 Tables 4.3 and 4.4.
pub fn decode_features(bytes: &[u8]) -> Result<Features, TrainerError> {
    let Some(bytes) = bytes.first_chunk::<8>() else {
        return Err(TrainerError::Malformed {
            characteristic: "Fitness Machine Feature",
            len: bytes.len(),
        });
    };
    let machine = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let target = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    Ok(Features {
        average_speed: machine & (1 << 0) != 0,
        cadence: machine & (1 << 1) != 0,
        total_distance: machine & (1 << 2) != 0,
        resistance_level: machine & (1 << 7) != 0,
        heart_rate: machine & (1 << 10) != 0,
        power_measurement: machine & (1 << 14) != 0,
        power_target_setting: target & (1 << 3) != 0,
        simulation_parameters: target & (1 << 13) != 0,
    })
}

/// A request written to the Control Point characteristic (0x2AD9).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ControlRequest {
    RequestControl,
    Reset,
    /// Target power in watts. Values above the signed 16-bit maximum saturate to it.
    SetTargetPower {
        watts: u16,
    },
    Start,
    Stop,
    Pause,
    SetSimulationParams(SimulationParams),
}

/// Encodes a Control Point request: an opcode followed by its parameters, all little-endian.
pub fn encode_control_request(request: ControlRequest) -> Vec<u8> {
    match request {
        ControlRequest::RequestControl => vec![0x00],
        ControlRequest::Reset => vec![0x01],
        ControlRequest::SetTargetPower { watts } => {
            let [low, high] = i16::try_from(watts).unwrap_or(i16::MAX).to_le_bytes();
            vec![0x05, low, high]
        }
        ControlRequest::Start => vec![0x07],
        // Control info for Stop Or Pause: 0x01 stops the trainer, 0x02 pauses it.
        ControlRequest::Stop => vec![0x08, 0x01],
        ControlRequest::Pause => vec![0x08, 0x02],
        ControlRequest::SetSimulationParams(params) => {
            let [wind_low, wind_high] = signed_units(params.wind_speed_mps, 1000.0).to_le_bytes();
            let [grade_low, grade_high] = signed_units(params.grade_percent, 100.0).to_le_bytes();
            vec![
                0x11,
                wind_low,
                wind_high,
                grade_low,
                grade_high,
                unsigned_units(params.crr, 10_000.0),
                unsigned_units(params.cw_kg_per_m, 100.0),
            ]
        }
    }
}

/// Scales a value to whole units and clamps it to the signed 16-bit range.
fn signed_units(value: f32, units_per_one: f32) -> i16 {
    (value * units_per_one)
        .round()
        .clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16
}

/// Scales a value to whole units and clamps it to the unsigned 8-bit range.
fn unsigned_units(value: f32, units_per_one: f32) -> u8 {
    (value * units_per_one)
        .round()
        .clamp(0.0, f32::from(u8::MAX)) as u8
}

/// The outcome a trainer reports for a Control Point request (FTMS v1.0, Result Code field).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultCode {
    Success,
    OpCodeNotSupported,
    InvalidParameter,
    OperationFailed,
    ControlNotPermitted,
}

impl ResultCode {
    /// The outcome of the request this code answers: success, or the matching rejection.
    pub fn into_result(self) -> Result<(), TrainerError> {
        match self {
            ResultCode::Success => Ok(()),
            ResultCode::OpCodeNotSupported => Err(TrainerError::OpCodeNotSupported),
            ResultCode::InvalidParameter => Err(TrainerError::InvalidParameter),
            ResultCode::OperationFailed => Err(TrainerError::OperationFailed),
            ResultCode::ControlNotPermitted => Err(TrainerError::ControlNotPermitted),
        }
    }
}

/// A Control Point response indication: the opcode it answers and the result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControlResponse {
    pub request_opcode: u8,
    pub result: ResultCode,
}

/// Decodes a Control Point response: the 0x80 response opcode, the request opcode, a result code
/// and optional parameters, which are ignored. Reserved result codes are malformed.
pub fn decode_control_response(bytes: &[u8]) -> Result<ControlResponse, TrainerError> {
    let malformed = || TrainerError::Malformed {
        characteristic: "Control Point response",
        len: bytes.len(),
    };
    let &[0x80, request_opcode, code, ..] = bytes else {
        return Err(malformed());
    };
    let result = match code {
        0x01 => ResultCode::Success,
        0x02 => ResultCode::OpCodeNotSupported,
        0x03 => ResultCode::InvalidParameter,
        0x04 => ResultCode::OperationFailed,
        0x05 => ResultCode::ControlNotPermitted,
        _ => return Err(malformed()),
    };
    Ok(ControlResponse {
        request_opcode,
        result,
    })
}

/// The name of a Control Point request opcode, for diagnostics. Stop and Pause share the opcode 0x08, and the answer does not say which of the two was sent, so they share one name. An opcode that this crate does not send is named "unknown".
pub(crate) fn request_name(opcode: u8) -> &'static str {
    match opcode {
        0x00 => "request control",
        0x01 => "reset",
        0x05 => "set target power",
        0x07 => "start or resume",
        0x08 => "stop or pause",
        0x11 => "set simulation parameters",
        _ => "unknown",
    }
}

/// The name of a Control Point result code, for diagnostics. A code that the decoder rejects as reserved is named "unknown".
pub(crate) fn result_name(code: u8) -> &'static str {
    match code {
        0x01 => "success",
        0x02 => "op code not supported",
        0x03 => "invalid parameter",
        0x04 => "operation failed",
        0x05 => "control not permitted",
        _ => "unknown",
    }
}

/// Decodes an Indoor Bike Data notification (0x2AD2). The flags word says which optional fields
/// follow, in bit order. Fields this crate does not expose are skipped by their sizes.
pub fn decode_indoor_bike_data(bytes: &[u8]) -> Result<Reading, TrainerError> {
    let mut fields = Fields {
        rest: bytes,
        len: bytes.len(),
    };
    let flags = u16::from_le_bytes(fields.take()?);
    let present = |bit: u32| flags & (1 << bit) != 0;

    let mut reading = Reading::default();
    // Bit 0 is inverted: Instantaneous Speed is present when the bit is clear.
    if !present(0) {
        reading.speed_kmh = Some(f32::from(u16::from_le_bytes(fields.take()?)) / 100.0);
    }
    if present(1) {
        fields.skip(2)?; // Average Speed
    }
    // Bit 2 is set when Instantaneous Cadence is present. FTMS v1.0 Table 4.10 prints this bit
    // the other way round, but the GATT definition of Indoor Bike Data (the GSS YAML) says set
    // means present, and real trainers send it that way, so this decoder follows the GSS.
    if present(2) {
        reading.cadence_rpm = Some(f32::from(u16::from_le_bytes(fields.take()?)) / 2.0);
    }
    if present(3) {
        fields.skip(2)?; // Average Cadence
    }
    if present(4) {
        fields.skip(3)?; // Total Distance
    }
    if present(5) {
        fields.skip(1)?; // Resistance Level
    }
    if present(6) {
        reading.power_watts = Some(i16::from_le_bytes(fields.take()?));
    }
    if present(7) {
        fields.skip(2)?; // Average Power
    }
    if present(8) {
        fields.skip(5)?; // Total Energy, Energy Per Hour and Energy Per Minute
    }
    if present(9) {
        let [heart_rate] = fields.take::<1>()?;
        reading.heart_rate_bpm = Some(heart_rate);
    }
    if present(10) {
        fields.skip(1)?; // Metabolic Equivalent
    }
    if present(11) {
        fields.skip(2)?; // Elapsed Time
    }
    if present(12) {
        fields.skip(2)?; // Remaining Time
    }
    Ok(reading)
}

/// Reads the fields of one notification in order and fails when the bytes run out.
struct Fields<'a> {
    rest: &'a [u8],
    len: usize,
}

impl Fields<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], TrainerError> {
        match self.rest.split_first_chunk::<N>() {
            Some((head, rest)) => {
                self.rest = rest;
                Ok(*head)
            }
            None => Err(self.malformed()),
        }
    }

    fn skip(&mut self, count: usize) -> Result<(), TrainerError> {
        match self.rest.get(count..) {
            Some(rest) => {
                self.rest = rest;
                Ok(())
            }
            None => Err(self.malformed()),
        }
    }

    fn malformed(&self) -> TrainerError {
        TrainerError::Malformed {
            characteristic: "Indoor Bike Data",
            len: self.len,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Features, Reading, SimulationParams};

    #[test]
    fn decodes_feature_bits_from_little_endian_words() {
        // Fitness Machine Features: Cadence (bit 1) and Power Measurement (bit 14).
        // Target Setting Features: Power Target Setting (bit 3).
        let bytes = [0x02, 0x40, 0x00, 0x00, 0x08, 0x00, 0x00, 0x00];

        let features = decode_features(&bytes).unwrap();

        assert_eq!(
            features,
            Features {
                cadence: true,
                power_measurement: true,
                power_target_setting: true,
                ..Features::default()
            }
        );
    }

    #[test]
    fn rejects_a_feature_payload_shorter_than_eight_bytes() {
        let error = decode_features(&[0x02, 0x40, 0x00, 0x00]).unwrap_err();

        assert_eq!(
            error,
            TrainerError::Malformed {
                characteristic: "Fitness Machine Feature",
                len: 4,
            }
        );
    }

    #[test]
    fn encodes_request_control_reset_start_stop_and_pause() {
        assert_eq!(
            encode_control_request(ControlRequest::RequestControl),
            vec![0x00]
        );
        assert_eq!(encode_control_request(ControlRequest::Reset), vec![0x01]);
        assert_eq!(encode_control_request(ControlRequest::Start), vec![0x07]);
        assert_eq!(
            encode_control_request(ControlRequest::Stop),
            vec![0x08, 0x01]
        );
        assert_eq!(
            encode_control_request(ControlRequest::Pause),
            vec![0x08, 0x02]
        );
    }

    #[test]
    fn encodes_target_power_as_little_endian_watts() {
        assert_eq!(
            encode_control_request(ControlRequest::SetTargetPower { watts: 250 }),
            vec![0x05, 0xFA, 0x00]
        );
    }

    #[test]
    fn saturates_target_power_at_the_signed_sixteen_bit_maximum() {
        assert_eq!(
            encode_control_request(ControlRequest::SetTargetPower { watts: 32767 }),
            vec![0x05, 0xFF, 0x7F]
        );
        assert_eq!(
            encode_control_request(ControlRequest::SetTargetPower { watts: 40000 }),
            vec![0x05, 0xFF, 0x7F]
        );
    }

    #[test]
    fn encodes_simulation_parameters_in_spec_units() {
        // Wind 3.0 m/s is 3000 units of 0.001 m/s, grade -4.5 % is -450 units of 0.01 %,
        // Crr 0.0042 is 42 units of 0.0001 and Cw 0.51 kg/m is 51 units of 0.01 kg/m.
        let params = SimulationParams {
            wind_speed_mps: 3.0,
            grade_percent: -4.5,
            crr: 0.0042,
            cw_kg_per_m: 0.51,
        };

        assert_eq!(
            encode_control_request(ControlRequest::SetSimulationParams(params)),
            vec![0x11, 0xB8, 0x0B, 0x3E, 0xFE, 0x2A, 0x33]
        );
    }

    #[test]
    fn encodes_a_grade_with_no_wind_and_the_default_resistance() {
        // Wind is 0, Crr 0.004 is 40 units (0x28) and Cw 0.51 kg/m is 51 units (0x33). The grade
        // is in units of 0.01 %: 0 %, +5 % (500, 0x01F4), -3 % (-300, 0xFED4), +20 % (2000, 0x07D0)
        // and -10 % (-1000, 0xFC18).
        let cases = [
            (0.0, [0x00, 0x00]),
            (5.0, [0xF4, 0x01]),
            (-3.0, [0xD4, 0xFE]),
            (20.0, [0xD0, 0x07]),
            (-10.0, [0x18, 0xFC]),
        ];
        for (grade, [lo, hi]) in cases {
            assert_eq!(
                encode_control_request(ControlRequest::SetSimulationParams(
                    SimulationParams::at_grade(grade)
                )),
                vec![0x11, 0x00, 0x00, lo, hi, 0x28, 0x33],
                "grade {grade} %"
            );
        }
    }

    #[test]
    fn rounds_simulation_parameters_to_the_nearest_spec_unit() {
        // Grade 6.126 % is 612.6 units, which rounds to 613 (0x0265).
        // Cw 0.517 kg/m is 51.7 units, which rounds to 52 (0x34).
        let params = SimulationParams {
            wind_speed_mps: 0.0,
            grade_percent: 6.126,
            crr: 0.0,
            cw_kg_per_m: 0.517,
        };

        assert_eq!(
            encode_control_request(ControlRequest::SetSimulationParams(params)),
            vec![0x11, 0x00, 0x00, 0x65, 0x02, 0x00, 0x34]
        );
    }

    #[test]
    fn clamps_simulation_parameters_to_their_wire_ranges() {
        // Wind 40 m/s is 40000 units, above the sint16 range. Grade -400 % is far below it.
        // Crr below zero clamps to 0 and Cw 10 kg/m clamps to the uint8 maximum of 255.
        let params = SimulationParams {
            wind_speed_mps: 40.0,
            grade_percent: -400.0,
            crr: -0.1,
            cw_kg_per_m: 10.0,
        };

        assert_eq!(
            encode_control_request(ControlRequest::SetSimulationParams(params)),
            vec![0x11, 0xFF, 0x7F, 0x00, 0x80, 0x00, 0xFF]
        );
    }

    #[test]
    fn decodes_a_success_response_to_the_request_it_answers() {
        let response = decode_control_response(&[0x80, 0x05, 0x01]).unwrap();

        assert_eq!(
            response,
            ControlResponse {
                request_opcode: 0x05,
                result: ResultCode::Success,
            }
        );
    }

    #[test]
    fn ignores_response_parameters_after_the_result_code() {
        let response = decode_control_response(&[0x80, 0x11, 0x01, 0x12, 0x34]).unwrap();

        assert_eq!(response.request_opcode, 0x11);
        assert_eq!(response.result, ResultCode::Success);
    }

    #[test]
    fn maps_each_rejection_code_to_its_trainer_error() {
        let rejected = |code: u8| {
            decode_control_response(&[0x80, 0x05, code])
                .unwrap()
                .result
                .into_result()
        };

        assert_eq!(rejected(0x02), Err(TrainerError::OpCodeNotSupported));
        assert_eq!(rejected(0x03), Err(TrainerError::InvalidParameter));
        assert_eq!(rejected(0x04), Err(TrainerError::OperationFailed));
        assert_eq!(rejected(0x05), Err(TrainerError::ControlNotPermitted));
    }

    #[test]
    fn rejects_frames_that_are_short_not_responses_or_carry_reserved_codes() {
        let malformed = |len: usize| TrainerError::Malformed {
            characteristic: "Control Point response",
            len,
        };

        assert_eq!(decode_control_response(&[0x80, 0x05]), Err(malformed(2)));
        assert_eq!(
            decode_control_response(&[0x81, 0x05, 0x01]),
            Err(malformed(3))
        );
        assert_eq!(
            decode_control_response(&[0x80, 0x05, 0x00]),
            Err(malformed(3))
        );
        assert_eq!(
            decode_control_response(&[0x80, 0x05, 0x06]),
            Err(malformed(3))
        );
    }

    #[test]
    fn decodes_speed_cadence_and_power_when_their_flags_are_set() {
        // Flags 0x0044: bit 2 (Instantaneous Cadence) and bit 6 (Instantaneous Power) are set,
        // and bit 0 is clear, so Instantaneous Speed is present. Speed 2500 is 25.00 km/h,
        // cadence 180 is 90.0 rpm and power 250 is 250 W.
        let bytes = [0x44, 0x00, 0xC4, 0x09, 0xB4, 0x00, 0xFA, 0x00];

        assert_eq!(
            decode_indoor_bike_data(&bytes),
            Ok(Reading {
                speed_kmh: Some(25.0),
                cadence_rpm: Some(90.0),
                power_watts: Some(250),
                heart_rate_bpm: None,
            })
        );
    }

    #[test]
    fn pins_the_offsets_of_resistance_power_and_heart_rate() {
        // Flags 0x0260: bits 5 (Resistance Level, one byte), 6 (Power) and 9 (Heart Rate).
        // Speed 2500 is 25.00 km/h, resistance 7, power 180 W and heart rate 140 bpm.
        let bytes = [0x60, 0x02, 0xC4, 0x09, 0x07, 0xB4, 0x00, 0x8C];

        assert_eq!(
            decode_indoor_bike_data(&bytes),
            Ok(Reading {
                speed_kmh: Some(25.0),
                cadence_rpm: None,
                power_watts: Some(180),
                heart_rate_bpm: Some(140),
            })
        );
    }

    #[test]
    fn skips_every_optional_field_it_does_not_expose() {
        // Flags 0x1DDA: bits 1, 3, 4, 6, 7, 8, 10, 11 and 12 are set, with bit 0 clear.
        // The fields before power are average speed (2), average cadence (2), total distance (3),
        // then power (250 W), average power (2), energy (2 + 2 + 1), MET (1), elapsed (2) and
        // remaining time (2). Power is read only after every earlier field is skipped.
        let bytes = [
            0xDA, 0x1D, // Flags
            0xC4, 0x09, // Instantaneous Speed: 25.00 km/h
            0xD0, 0x07, // Average Speed
            0x34, 0x12, // Average Cadence
            0x01, 0x02, 0x03, // Total Distance
            0xFA, 0x00, // Instantaneous Power: 250 W
            0x2C, 0x01, // Average Power
            0x10, 0x00, 0x20, 0x00, 0x05, // Total Energy, Energy Per Hour, Energy Per Minute
            0x3C, // Metabolic Equivalent
            0x58, 0x02, // Elapsed Time
            0x2C, 0x01, // Remaining Time
        ];

        assert_eq!(
            decode_indoor_bike_data(&bytes),
            Ok(Reading {
                speed_kmh: Some(25.0),
                cadence_rpm: None,
                power_watts: Some(250),
                heart_rate_bpm: None,
            })
        );
    }

    #[test]
    fn treats_a_set_bit_zero_as_speed_absent() {
        // Flags 0x0005: bit 0 is set, so Instantaneous Speed is absent, and bit 2 is set, so
        // cadence follows at offset 2. Raw 100 is 50.0 rpm.
        let bytes = [0x05, 0x00, 0x64, 0x00];

        assert_eq!(
            decode_indoor_bike_data(&bytes),
            Ok(Reading {
                speed_kmh: None,
                cadence_rpm: Some(50.0),
                power_watts: None,
                heart_rate_bpm: None,
            })
        );
    }

    #[test]
    fn reads_negative_instantaneous_power_as_signed() {
        // Flags 0x0041: bit 0 set (speed absent) and bit 6 set. Power -5 is 0xFFFB in two's
        // complement.
        let bytes = [0x41, 0x00, 0xFB, 0xFF];

        assert_eq!(
            decode_indoor_bike_data(&bytes),
            Ok(Reading {
                speed_kmh: None,
                cadence_rpm: None,
                power_watts: Some(-5),
                heart_rate_bpm: None,
            })
        );
    }

    #[test]
    fn rejects_packets_too_short_for_their_flags() {
        let malformed = |len: usize| TrainerError::Malformed {
            characteristic: "Indoor Bike Data",
            len,
        };

        assert_eq!(decode_indoor_bike_data(&[]), Err(malformed(0)));
        assert_eq!(decode_indoor_bike_data(&[0x41]), Err(malformed(1)));
        // Flags 0x0041 announce power, but only one of its two bytes follows.
        assert_eq!(
            decode_indoor_bike_data(&[0x41, 0x00, 0xFB]),
            Err(malformed(3))
        );
    }

    #[test]
    fn names_each_result_code_the_decoder_knows() {
        let names = [
            (0x01, "success"),
            (0x02, "op code not supported"),
            (0x03, "invalid parameter"),
            (0x04, "operation failed"),
            (0x05, "control not permitted"),
        ];

        for (code, name) in names {
            assert_eq!(result_name(code), name);
        }
    }

    #[test]
    fn names_an_unknown_result_code_unknown() {
        for code in [0x00, 0x06, 0x7F, 0x80, 0xFF] {
            assert_eq!(result_name(code), "unknown");
        }
    }

    #[test]
    fn a_result_code_has_a_name_exactly_when_the_decoder_accepts_it() {
        for code in u8::MIN..=u8::MAX {
            let accepted = decode_control_response(&[0x80, 0x05, code]).is_ok();

            assert_eq!(accepted, result_name(code) != "unknown", "code {code:#04x}");
        }
    }

    #[test]
    fn names_each_request_the_crate_sends() {
        let requests = [
            (ControlRequest::RequestControl, "request control"),
            (ControlRequest::Reset, "reset"),
            (
                ControlRequest::SetTargetPower { watts: 150 },
                "set target power",
            ),
            (ControlRequest::Start, "start or resume"),
            (ControlRequest::Stop, "stop or pause"),
            (ControlRequest::Pause, "stop or pause"),
            (
                ControlRequest::SetSimulationParams(SimulationParams {
                    wind_speed_mps: 0.0,
                    grade_percent: 0.0,
                    crr: 0.004,
                    cw_kg_per_m: 0.51,
                }),
                "set simulation parameters",
            ),
        ];

        for (request, name) in requests {
            let opcode = encode_control_request(request)[0];
            assert_eq!(request_name(opcode), name);
        }
        assert_eq!(request_name(0x02), "unknown");
    }
}
