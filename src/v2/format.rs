//! RailID v2 format model: lengths, time profiles, presets, and warnings.

use std::sync::OnceLock;

use crate::v2::error::Error;

/// Smallest custom format length in bits.
pub const MIN_TOTAL_BITS: u16 = 16;
/// Largest format length in bits.
pub const MAX_TOTAL_BITS: u16 = 1024;
/// Largest timestamp field width in bits.
pub const MAX_TIMESTAMP_BITS: u8 = 64;
/// Random-field width below which a warning is emitted.
pub const MIN_RECOMMENDED_RANDOM_BITS: u16 = 64;

/// The v2 epoch in microseconds since the Unix epoch (2020-01-01T00:00:00Z).
pub const EPOCH_UNIX_US: u128 = 1_577_836_800_000_000;
/// The end of the "short range" window: 2200-01-01T00:00:00Z in microseconds.
pub(crate) const SHORT_RANGE_LIMIT_US: u128 = 7_258_118_400_000_000;

/// A timestamp resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Tick {
    /// One tick per day.
    Day,
    /// One tick per hour.
    Hour,
    /// One tick per second.
    Second,
    /// One tick per 100 milliseconds.
    Millis100,
    /// One tick per 10 milliseconds.
    Millis10,
    /// One tick per millisecond.
    Millis1,
    /// One tick per 100 microseconds.
    Millis01,
}

impl Tick {
    /// Every tick in specification order.
    pub const ALL: [Self; 7] = [
        Self::Day,
        Self::Hour,
        Self::Second,
        Self::Millis100,
        Self::Millis10,
        Self::Millis1,
        Self::Millis01,
    ];

    /// Tick duration in microseconds.
    #[must_use]
    pub const fn tick_us(self) -> u64 {
        match self {
            Self::Day => 86_400_000_000,
            Self::Hour => 3_600_000_000,
            Self::Second => 1_000_000,
            Self::Millis100 => 100_000,
            Self::Millis10 => 10_000,
            Self::Millis1 => 1_000,
            Self::Millis01 => 100,
        }
    }

    /// Largest tick count whose range still ends before the short-range
    /// limit: `max_ticks * tick_us < SHORT_RANGE_LIMIT_US - EPOCH_UNIX_US`
    /// rearranged to `max_ticks <= (limit - epoch - 1) / tick_us`, so the
    /// warning check is a single `u64` comparison instead of a `u128`
    /// multiply.
    const fn short_range_max_ticks(self) -> u64 {
        ((SHORT_RANGE_LIMIT_US - EPOCH_UNIX_US - 1) as u64) / self.tick_us()
    }

    /// Conventional timestamp width for this tick.
    #[must_use]
    pub const fn conventional_bits(self) -> u8 {
        match self {
            Self::Day => 24,
            Self::Hour => 32,
            Self::Second => 40,
            Self::Millis100 => 44,
            Self::Millis10 => 48,
            Self::Millis1 => 52,
            Self::Millis01 => 64,
        }
    }

    /// Short name used by the specification and the CLI.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Day => "1d",
            Self::Hour => "1h",
            Self::Second => "1s",
            Self::Millis100 => "100ms",
            Self::Millis10 => "10ms",
            Self::Millis1 => "1ms",
            Self::Millis01 => "0.1ms",
        }
    }

    /// Parse a tick name.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "1d" => Some(Self::Day),
            "1h" => Some(Self::Hour),
            "1s" => Some(Self::Second),
            "100ms" => Some(Self::Millis100),
            "10ms" => Some(Self::Millis10),
            "1ms" => Some(Self::Millis1),
            "0.1ms" => Some(Self::Millis01),
            _ => None,
        }
    }

    /// Index in [`Tick::ALL`].
    #[must_use]
    pub const fn index(self) -> u8 {
        match self {
            Self::Day => 0,
            Self::Hour => 1,
            Self::Second => 2,
            Self::Millis100 => 3,
            Self::Millis10 => 4,
            Self::Millis1 => 5,
            Self::Millis01 => 6,
        }
    }

    /// Recover a tick from its [`Tick::ALL`] index.
    #[must_use]
    pub const fn from_index(index: u8) -> Option<Self> {
        match index {
            0 => Some(Self::Day),
            1 => Some(Self::Hour),
            2 => Some(Self::Second),
            3 => Some(Self::Millis100),
            4 => Some(Self::Millis10),
            5 => Some(Self::Millis1),
            6 => Some(Self::Millis01),
            _ => None,
        }
    }
}

/// A timestamp field description: a tick and a bit width.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TimeSpec {
    /// Tick duration.
    pub tick: Tick,
    /// Timestamp field width in bits.
    pub bits: u8,
}

impl TimeSpec {
    /// Conventional one-day profile (24 bits).
    pub const DAY: Self = Self {
        tick: Tick::Day,
        bits: 24,
    };
    /// Conventional one-hour profile (32 bits).
    pub const HOUR: Self = Self {
        tick: Tick::Hour,
        bits: 32,
    };
    /// Conventional one-second profile (40 bits).
    pub const SECOND: Self = Self {
        tick: Tick::Second,
        bits: 40,
    };
    /// Conventional 100 ms profile (44 bits).
    pub const MILLIS_100: Self = Self {
        tick: Tick::Millis100,
        bits: 44,
    };
    /// Conventional 10 ms profile (48 bits).
    pub const MILLIS_10: Self = Self {
        tick: Tick::Millis10,
        bits: 48,
    };
    /// Conventional 1 ms profile (52 bits).
    pub const MILLIS_1: Self = Self {
        tick: Tick::Millis1,
        bits: 52,
    };
    /// Conventional 0.1 ms profile (64 bits).
    pub const MILLIS_01: Self = Self {
        tick: Tick::Millis01,
        bits: 64,
    };

    /// Build a timestamp description. Validation happens in [`Format::force`].
    #[must_use]
    pub const fn new(tick: Tick, bits: u8) -> Self {
        Self { tick, bits }
    }

    /// Return `true` when this is one of the seven conventional pairs.
    #[must_use]
    pub const fn is_conventional(self) -> bool {
        self.bits == self.tick.conventional_bits()
    }

    /// Validate the bit width.
    ///
    /// A width of 0 is accepted and means "no timestamp".
    pub fn validate(self) -> Result<(), Error> {
        if self.bits > MAX_TIMESTAMP_BITS {
            return Err(Error::InvalidFormat);
        }
        if self.bits != 0 && self.bits % 4 != 0 && self.bits % 6 != 0 {
            return Err(Error::InvalidFormat);
        }
        Ok(())
    }
}

/// How a custom format selects its timestamp.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TimeSelection {
    /// Use the default for the total length.
    #[default]
    Default,
    /// Explicitly use no timestamp.
    None,
    /// Use an explicit timestamp description.
    Specified(TimeSpec),
}

/// A fixed v2 format preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Preset {
    /// 32 bits, no timestamp.
    B32,
    /// 64 bits, no timestamp.
    B64,
    /// 126 bits, no timestamp.
    B126,
    /// 192 bits with a 44-bit 100 ms timestamp (default).
    B192,
    /// 256 bits with a 48-bit 10 ms timestamp.
    B256,
    /// 512 bits with a 52-bit 1 ms timestamp.
    B512,
}

impl Preset {
    /// Every preset in specification order.
    pub const ALL: [Self; 6] = [
        Self::B32,
        Self::B64,
        Self::B126,
        Self::B192,
        Self::B256,
        Self::B512,
    ];

    /// Total length in bits.
    #[must_use]
    pub const fn total_bits(self) -> u16 {
        match self {
            Self::B32 => 32,
            Self::B64 => 64,
            Self::B126 => 126,
            Self::B192 => 192,
            Self::B256 => 256,
            Self::B512 => 512,
        }
    }

    /// Default timestamp for this preset.
    #[must_use]
    pub const fn default_time(self) -> Option<TimeSpec> {
        match self {
            Self::B32 | Self::B64 | Self::B126 => None,
            Self::B192 => Some(TimeSpec::MILLIS_100),
            Self::B256 => Some(TimeSpec::MILLIS_10),
            Self::B512 => Some(TimeSpec::MILLIS_1),
        }
    }

    /// Look up a preset by total length.
    #[must_use]
    pub const fn from_bits(bits: u16) -> Option<Self> {
        match bits {
            32 => Some(Self::B32),
            64 => Some(Self::B64),
            126 => Some(Self::B126),
            192 => Some(Self::B192),
            256 => Some(Self::B256),
            512 => Some(Self::B512),
            _ => None,
        }
    }

    /// Preset name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::B32 => "B32",
            Self::B64 => "B64",
            Self::B126 => "B126",
            Self::B192 => "B192",
            Self::B256 => "B256",
            Self::B512 => "B512",
        }
    }
}

/// Default timestamp for a custom length.
#[must_use]
pub const fn default_time_for(total_bits: u16) -> Option<TimeSpec> {
    match total_bits {
        0..=191 => None,
        192..=255 => Some(TimeSpec::MILLIS_100),
        256..=511 => Some(TimeSpec::MILLIS_10),
        512..=1023 => Some(TimeSpec::MILLIS_1),
        _ => Some(TimeSpec::MILLIS_01),
    }
}

/// A warning code for custom formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WarningCode {
    /// The total length is not a fixed preset.
    CustomLength,
    /// A timestamp was requested for a length with no default.
    TimeWithoutDefault,
    /// A timestamp was omitted for a length that defaults to one.
    NoTimeOnLong,
    /// The timestamp differs from the length's default.
    NonDefaultTime,
    /// The tick and bit width are not a conventional pair.
    DecoupledTime,
    /// The random field is smaller than 64 bits.
    ShortRandomField,
    /// The timestamp range ends before 2200.
    ShortRange,
    /// The custom format equals a preset default.
    UnnecessaryForce,
}

impl WarningCode {
    const fn bit(self) -> u8 {
        1 << self as u8
    }

    /// Stable code name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CustomLength => "CUSTOM_LENGTH",
            Self::TimeWithoutDefault => "TIME_WITHOUT_DEFAULT",
            Self::NoTimeOnLong => "NO_TIME_ON_LONG",
            Self::NonDefaultTime => "NON_DEFAULT_TIME",
            Self::DecoupledTime => "DECOUPLED_TIME",
            Self::ShortRandomField => "SHORT_RANDOM_FIELD",
            Self::ShortRange => "SHORT_RANGE",
            Self::UnnecessaryForce => "UNNECESSARY_FORCE",
        }
    }
}

/// A non-fatal warning attached to a custom format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warning {
    code: WarningCode,
    reason: String,
}

impl Warning {
    pub(crate) fn new(code: WarningCode, reason: String) -> Self {
        Self { code, reason }
    }

    /// Warning code.
    #[must_use]
    pub fn code(&self) -> WarningCode {
        self.code
    }

    /// Human-readable reason.
    #[must_use]
    pub fn reason(&self) -> &str {
        &self.reason
    }
}

/// A validated v2 format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Format {
    total_bits: u16,
    timestamp_bits: u8,
    tick: Option<Tick>,
    /// Warning codes as a bitmask, computed lazily by [`Format::warnings`]
    /// when `warnings_pending` is set (the `force` path). Zero otherwise.
    warning_mask: u8,
    /// Whether `warning_mask` still has to be computed. `force` sets this
    /// so building a format costs the same as `force_quiet`; the mask is
    /// derived from the scalar fields on first use.
    warnings_pending: bool,
    /// Materialized warnings, built only when a caller asks for them.
    /// Boxed slices keep `Format` at 32 bytes instead of 40.
    warning_cache: OnceLock<Box<[Warning]>>,
}

impl Format {
    /// Build a fixed preset with its default timestamp.
    #[must_use]
    pub fn preset(preset: Preset) -> Self {
        let time = preset.default_time();
        Self {
            total_bits: preset.total_bits(),
            timestamp_bits: time.map_or(0, |spec| spec.bits),
            tick: time.map(|spec| spec.tick),
            warning_mask: 0,
            warnings_pending: false,
            warning_cache: OnceLock::new(),
        }
    }

    /// Build a custom format.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidFormat`] when the length or timestamp violates
    /// the specification.
    pub fn force(total_bits: u16, selection: TimeSelection) -> Result<Self, Error> {
        Self::force_impl(total_bits, selection, true)
    }

    /// Build a custom format without computing warnings.
    ///
    /// Warnings are advisory. An adapter that has already surfaced them (for
    /// example the Node binding) can skip the allocation on the generation
    /// path.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidFormat`] when the length or timestamp violates
    /// the specification.
    pub fn force_quiet(total_bits: u16, selection: TimeSelection) -> Result<Self, Error> {
        Self::force_impl(total_bits, selection, false)
    }

    fn force_impl(
        total_bits: u16,
        selection: TimeSelection,
        warnings_pending: bool,
    ) -> Result<Self, Error> {
        if !(MIN_TOTAL_BITS..=MAX_TOTAL_BITS).contains(&total_bits) {
            return Err(Error::InvalidFormat);
        }

        let time = Self::resolve(selection, total_bits)?;
        let timestamp_bits = time.map_or(0, |spec| spec.bits);
        if timestamp_bits > 0 && u16::from(timestamp_bits) >= total_bits {
            return Err(Error::InvalidFormat);
        }

        // The warning mask is derived lazily by `warnings()` when pending,
        // so `force` and `force_quiet` build at the same cost.
        Ok(Self {
            total_bits,
            timestamp_bits,
            tick: time.map(|spec| spec.tick),
            warning_mask: 0,
            warnings_pending,
            warning_cache: OnceLock::new(),
        })
    }

    /// Build a format, optionally allowing the custom path.
    ///
    /// With `allow_custom = false`, the length must be a preset and the time
    /// selection must resolve to that preset's default.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidFormat`] for any other combination.
    pub fn build(
        total_bits: u16,
        selection: TimeSelection,
        allow_custom: bool,
    ) -> Result<Self, Error> {
        if allow_custom {
            return Self::force(total_bits, selection);
        }

        let preset = Preset::from_bits(total_bits).ok_or(Error::InvalidFormat)?;
        let time = Self::resolve(selection, total_bits)?;
        if time != preset.default_time() {
            return Err(Error::InvalidFormat);
        }
        Ok(Self::preset(preset))
    }

    /// Build a format without computing warnings.
    ///
    /// With `allow_custom = false` this behaves like [`Format::build`]; with
    /// `allow_custom = true` it skips the advisory warning computation.
    ///
    /// # Errors
    ///
    /// See [`Format::build`] and [`Format::force`].
    pub fn build_quiet(
        total_bits: u16,
        selection: TimeSelection,
        allow_custom: bool,
    ) -> Result<Self, Error> {
        if allow_custom {
            return Self::force_quiet(total_bits, selection);
        }
        Self::build(total_bits, selection, false)
    }

    fn resolve(selection: TimeSelection, total_bits: u16) -> Result<Option<TimeSpec>, Error> {
        match selection {
            TimeSelection::Default => Ok(default_time_for(total_bits)),
            TimeSelection::None => Ok(None),
            TimeSelection::Specified(spec) => {
                if spec.bits == 0 {
                    return Ok(None);
                }
                spec.validate()?;
                Ok(Some(spec))
            }
        }
    }

    /// Total length in bits.
    #[must_use]
    pub const fn total_bits(&self) -> u16 {
        self.total_bits
    }

    /// Timestamp field width in bits (0 when absent).
    #[must_use]
    pub const fn timestamp_bits(&self) -> u8 {
        self.timestamp_bits
    }

    /// Random field width in bits.
    #[must_use]
    pub const fn random_bits(&self) -> u16 {
        self.total_bits - (self.timestamp_bits as u16)
    }

    /// Tick, when a timestamp is present.
    #[must_use]
    pub const fn tick(&self) -> Option<Tick> {
        self.tick
    }

    /// Whether the format has a timestamp.
    #[must_use]
    pub const fn has_timestamp(&self) -> bool {
        self.timestamp_bits > 0
    }

    /// Encoded length in characters.
    #[must_use]
    pub const fn encoded_len(&self) -> usize {
        (self.total_bits as usize).div_ceil(6)
    }

    /// Binary length in bytes.
    #[must_use]
    pub const fn byte_len(&self) -> usize {
        (self.total_bits as usize).div_ceil(8)
    }

    /// Warnings attached to this format.
    #[must_use]
    pub fn warnings(&self) -> &[Warning] {
        &self
            .warning_cache
            .get_or_init(|| self.materialize_warnings().into_boxed_slice())[..]
    }

    fn is_preset_default(&self) -> bool {
        match Preset::from_bits(self.total_bits) {
            None => false,
            Some(preset) => match preset.default_time() {
                None => self.timestamp_bits == 0,
                Some(spec) => self.timestamp_bits == spec.bits && self.tick == Some(spec.tick),
            },
        }
    }

    fn compute_warning_mask(&self) -> u8 {
        let mut mask = 0u8;
        let total = self.total_bits;
        let timestamp_bits = self.timestamp_bits;
        let random_bits = self.random_bits();

        if Preset::from_bits(total).is_none() {
            mask |= WarningCode::CustomLength.bit();
        }
        if timestamp_bits > 0 && total <= 191 {
            mask |= WarningCode::TimeWithoutDefault.bit();
        }
        if timestamp_bits == 0 && total >= 192 {
            mask |= WarningCode::NoTimeOnLong.bit();
        }
        if timestamp_bits > 0 {
            if let Some(default) = default_time_for(total) {
                let specified = TimeSpec {
                    tick: self.tick.expect("timestamp implies a tick"),
                    bits: timestamp_bits,
                };
                if specified != default {
                    mask |= WarningCode::NonDefaultTime.bit();
                }
            }

            let specified = TimeSpec {
                tick: self.tick.expect("timestamp implies a tick"),
                bits: timestamp_bits,
            };
            if !specified.is_conventional() {
                mask |= WarningCode::DecoupledTime.bit();
            }

            let max_ticks = if timestamp_bits == 64 {
                u64::MAX
            } else {
                (1u64 << timestamp_bits) - 1
            };
            if max_ticks <= specified.tick.short_range_max_ticks() {
                mask |= WarningCode::ShortRange.bit();
            }
        }
        if random_bits < MIN_RECOMMENDED_RANDOM_BITS {
            mask |= WarningCode::ShortRandomField.bit();
        }
        if mask == 0 && self.is_preset_default() {
            mask |= WarningCode::UnnecessaryForce.bit();
        }
        mask
    }

    fn materialize_warnings(&self) -> Vec<Warning> {
        let total = self.total_bits;
        let timestamp_bits = self.timestamp_bits;
        let random_bits = self.random_bits();
        let mask = if self.warnings_pending {
            self.compute_warning_mask()
        } else {
            self.warning_mask
        };
        let mut warnings = Vec::with_capacity(mask.count_ones() as usize);

        if mask & WarningCode::CustomLength.bit() != 0 {
            warnings.push(Warning::new(
                WarningCode::CustomLength,
                format!("total_bits {total} is not a fixed preset (32, 64, 126, 192, 256, 512)"),
            ));
        }
        if mask & WarningCode::TimeWithoutDefault.bit() != 0 {
            warnings.push(Warning::new(
                WarningCode::TimeWithoutDefault,
                format!(
                    "timestamp is enabled for {total}-bit IDs, which have no default; the random field is {random_bits} bits"
                ),
            ));
        }
        if mask & WarningCode::NoTimeOnLong.bit() != 0 {
            warnings.push(Warning::new(
                WarningCode::NoTimeOnLong,
                format!("{total}-bit IDs default to a timestamp; none was specified"),
            ));
        }
        if mask & WarningCode::NonDefaultTime.bit() != 0 {
            if let Some(default) = default_time_for(total) {
                let specified = TimeSpec {
                    tick: self.tick.expect("timestamp implies a tick"),
                    bits: timestamp_bits,
                };
                warnings.push(Warning::new(
                    WarningCode::NonDefaultTime,
                    format!(
                        "{total}-bit IDs default to {}/{} bits; {}/{} was specified",
                        default.tick.name(),
                        default.bits,
                        specified.tick.name(),
                        specified.bits
                    ),
                ));
            }
        }
        if mask & WarningCode::DecoupledTime.bit() != 0 {
            let specified = TimeSpec {
                tick: self.tick.expect("timestamp implies a tick"),
                bits: timestamp_bits,
            };
            warnings.push(Warning::new(
                WarningCode::DecoupledTime,
                format!(
                    "{}/{} bits is not a conventional time profile",
                    specified.tick.name(),
                    specified.bits
                ),
            ));
        }
        if mask & WarningCode::ShortRandomField.bit() != 0 {
            warnings.push(Warning::new(
                WarningCode::ShortRandomField,
                format!("random field is {random_bits} bits, below the recommended 64"),
            ));
        }
        if mask & WarningCode::ShortRange.bit() != 0 {
            warnings.push(Warning::new(
                WarningCode::ShortRange,
                "timestamp range ends before 2200-01-01".to_owned(),
            ));
        }
        if mask & WarningCode::UnnecessaryForce.bit() != 0 {
            warnings.push(Warning::new(
                WarningCode::UnnecessaryForce,
                "the custom format is identical to a preset default".to_owned(),
            ));
        }
        warnings
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_match_the_specification() {
        assert_eq!(Preset::B192.total_bits(), 192);
        assert_eq!(Preset::B256.default_time(), Some(TimeSpec::MILLIS_10));
        assert_eq!(Format::preset(Preset::B192).timestamp_bits(), 44);
        assert_eq!(Format::preset(Preset::B192).random_bits(), 148);
        assert_eq!(Format::preset(Preset::B126).encoded_len(), 21);
        assert_eq!(Format::preset(Preset::B512).encoded_len(), 86);
    }

    #[test]
    fn force_defaults_by_length() {
        let format = Format::force(200, TimeSelection::Default).unwrap();
        assert_eq!(format.tick(), Some(Tick::Millis100));
        assert_eq!(format.timestamp_bits(), 44);
        let format = Format::force(1024, TimeSelection::Default).unwrap();
        assert_eq!(format.tick(), Some(Tick::Millis01));
        assert_eq!(format.timestamp_bits(), 64);
        assert_eq!(format.random_bits(), 960);
        let format = Format::force(128, TimeSelection::Default).unwrap();
        assert!(!format.has_timestamp());
        assert_eq!(format.random_bits(), 128);
    }

    #[test]
    fn force_rejects_invalid_parameters() {
        assert_eq!(
            Format::force(15, TimeSelection::Default),
            Err(Error::InvalidFormat)
        );
        assert_eq!(
            Format::force(1025, TimeSelection::Default),
            Err(Error::InvalidFormat)
        );
        let bad = TimeSpec::new(Tick::Second, 5);
        assert_eq!(
            Format::force(192, TimeSelection::Specified(bad)),
            Err(Error::InvalidFormat)
        );
        let too_wide = TimeSpec::new(Tick::Second, 65);
        assert_eq!(
            Format::force(192, TimeSelection::Specified(too_wide)),
            Err(Error::InvalidFormat)
        );
        let full = TimeSpec::new(Tick::Second, 64);
        assert_eq!(
            Format::force(64, TimeSelection::Specified(full)),
            Err(Error::InvalidFormat)
        );
    }

    #[test]
    fn build_requires_preset_defaults_without_custom() {
        assert!(Format::build(192, TimeSelection::Default, false).is_ok());
        assert!(Format::build(192, TimeSelection::None, false).is_err());
        assert!(Format::build(128, TimeSelection::Default, false).is_err());
        assert!(Format::build(64, TimeSelection::Default, false).is_ok());
    }

    #[test]
    fn quiet_build_skips_warnings() {
        let quiet = Format::build_quiet(192, TimeSelection::None, true).unwrap();
        assert!(quiet.warnings().is_empty());
        assert_eq!(quiet.random_bits(), 192);

        let noisy = Format::build(192, TimeSelection::None, true).unwrap();
        assert!(!noisy.warnings().is_empty());
    }

    fn codes(format: &Format) -> Vec<&'static str> {
        format
            .warnings()
            .iter()
            .map(|warning| warning.code().as_str())
            .collect()
    }

    #[test]
    fn warning_vectors_match_the_specification() {
        let cases: &[(u16, TimeSelection, &[&str])] = &[
            (
                160,
                TimeSelection::Specified(TimeSpec::new(Tick::Millis100, 44)),
                &["CUSTOM_LENGTH", "TIME_WITHOUT_DEFAULT"],
            ),
            (
                200,
                TimeSelection::Specified(TimeSpec::new(Tick::Millis10, 48)),
                &["CUSTOM_LENGTH", "NON_DEFAULT_TIME"],
            ),
            (
                1024,
                TimeSelection::Specified(TimeSpec::new(Tick::Millis1, 52)),
                &["CUSTOM_LENGTH", "NON_DEFAULT_TIME"],
            ),
            (192, TimeSelection::None, &["NO_TIME_ON_LONG"]),
            (
                192,
                TimeSelection::Specified(TimeSpec::new(Tick::Second, 40)),
                &["NON_DEFAULT_TIME"],
            ),
            (
                192,
                TimeSelection::Specified(TimeSpec::new(Tick::Millis1, 42)),
                &["NON_DEFAULT_TIME", "DECOUPLED_TIME", "SHORT_RANGE"],
            ),
            (
                16,
                TimeSelection::Specified(TimeSpec::new(Tick::Second, 12)),
                &[
                    "CUSTOM_LENGTH",
                    "TIME_WITHOUT_DEFAULT",
                    "DECOUPLED_TIME",
                    "SHORT_RANDOM_FIELD",
                    "SHORT_RANGE",
                ],
            ),
            (
                192,
                TimeSelection::Specified(TimeSpec::MILLIS_100),
                &["UNNECESSARY_FORCE"],
            ),
        ];

        for (total, selection, expected) in cases {
            let format = Format::force(*total, *selection).unwrap();
            assert_eq!(&codes(&format), expected, "format {total}");
        }
    }

    #[test]
    fn short_range_threshold_matches_the_u128_formula() {
        fn via_u128(tick: Tick, max_ticks: u64) -> bool {
            EPOCH_UNIX_US + u128::from(max_ticks) * u128::from(tick.tick_us())
                < SHORT_RANGE_LIMIT_US
        }

        for tick in Tick::ALL {
            let limit = tick.short_range_max_ticks();
            // The threshold itself is short-ranged; one tick past it is not.
            assert!(via_u128(tick, limit), "{tick:?} at limit");
            assert!(!via_u128(tick, limit + 1), "{tick:?} past limit");
            assert!(via_u128(tick, 0), "{tick:?} at zero");
            assert!(!via_u128(tick, u64::MAX), "{tick:?} at max");
            // Every representable field width agrees with the formula.
            for bits in 1..64u8 {
                let max_ticks = (1u64 << bits) - 1;
                assert_eq!(
                    max_ticks <= limit,
                    via_u128(tick, max_ticks),
                    "{tick:?} width {bits}"
                );
            }
        }
    }

    #[test]
    fn lazy_mask_preserves_force_and_quiet_semantics() {
        // `force` derives its mask lazily, so it stays equal to another
        // `force` with the same parameters and differs from the matching
        // preset (whose warnings are empty by construction).
        assert_eq!(
            Format::force(192, TimeSelection::Default),
            Format::force(192, TimeSelection::Default)
        );
        assert_ne!(
            Format::force(192, TimeSelection::Default).unwrap(),
            Format::preset(Preset::B192)
        );
        assert_eq!(
            Format::force_quiet(192, TimeSelection::Default).unwrap(),
            Format::preset(Preset::B192)
        );

        // Materializing warnings on a clone reproduces the original codes.
        let format = Format::force(
            16,
            TimeSelection::Specified(TimeSpec::new(Tick::Second, 12)),
        )
        .unwrap();
        let expected = codes(&format);
        assert_eq!(codes(&format.clone()), expected);
    }
}
