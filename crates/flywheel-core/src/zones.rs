//! The standard FTP-relative power zones that Preferences offers.

use crate::settings::PowerZone;

/// One of the standard power-zone choices: six, seven or eight zones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StandardZoneCount {
    Six,
    Seven,
    Eight,
}

impl StandardZoneCount {
    /// The three choices in the order Preferences offers them.
    pub const ALL: [Self; 3] = [Self::Six, Self::Seven, Self::Eight];

    /// The choice at `index` in [`Self::ALL`], or None for an index outside it.
    pub fn from_index(index: u32) -> Option<Self> {
        usize::try_from(index)
            .ok()
            .and_then(|index| Self::ALL.get(index).copied())
    }

    /// The index of this choice in [`Self::ALL`].
    pub fn index(self) -> u32 {
        let index = Self::ALL
            .iter()
            .position(|choice| *choice == self)
            .expect("every choice is in ALL");
        u32::try_from(index).expect("ALL is shorter than u32::MAX")
    }

    /// The name that Preferences gives this choice.
    pub fn label(self) -> &'static str {
        match self {
            Self::Six => "6 zones",
            Self::Seven => "7 zones",
            Self::Eight => "8 zones",
        }
    }

    /// The choice as ordinary zones, named and bounded as whole percentages of FTP.
    pub fn zones(self) -> Vec<PowerZone> {
        self.bands()
            .into_iter()
            .map(|band| {
                PowerZone::new(band.name, band.lower_percent, band.upper_percent)
                    .expect("the standard zones are valid")
            })
            .collect()
    }

    /// The names and bands of this choice. The seven-zone choice is the six-zone choice with Neuromuscular power above it; the eight-zone choice is an alternative that narrows Tempo and inserts Sweet spot.
    fn bands(self) -> Vec<ZoneBand> {
        match self {
            Self::Six => SIX_ZONES.to_vec(),
            Self::Seven => {
                let mut bands = SIX_ZONES.to_vec();
                bands.push(NEUROMUSCULAR_POWER);
                bands
            }
            Self::Eight => EIGHT_ZONES.to_vec(),
        }
    }
}

/// One named power band in a standard choice, as whole percentages of FTP.
#[derive(Clone, Copy)]
struct ZoneBand {
    name: &'static str,
    lower_percent: u32,
    upper_percent: u32,
}

impl ZoneBand {
    const fn new(name: &'static str, lower_percent: u32, upper_percent: u32) -> Self {
        Self {
            name,
            lower_percent,
            upper_percent,
        }
    }
}

const SIX_ZONES: &[ZoneBand] = &[
    ZoneBand::new("Active recovery", 1, 55),
    ZoneBand::new("Endurance", 56, 75),
    ZoneBand::new("Tempo", 76, 90),
    ZoneBand::new("Lactate threshold", 91, 105),
    ZoneBand::new("VO2 max", 106, 120),
    ZoneBand::new("Anaerobic capacity", 121, 150),
];

const EIGHT_ZONES: &[ZoneBand] = &[
    ZoneBand::new("Active recovery", 1, 55),
    ZoneBand::new("Endurance", 56, 75),
    ZoneBand::new("Tempo", 76, 87),
    ZoneBand::new("Sweet spot", 88, 94),
    ZoneBand::new("Lactate threshold", 95, 105),
    ZoneBand::new("VO2 max", 106, 120),
    ZoneBand::new("Anaerobic capacity", 121, 150),
    ZoneBand::new("Neuromuscular power", 151, 300),
];

const NEUROMUSCULAR_POWER: ZoneBand = ZoneBand::new("Neuromuscular power", 151, 300);
