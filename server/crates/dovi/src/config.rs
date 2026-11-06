//! The Dolby Vision configuration record, the same bytes in Matroska's block addition mapping and in
//! MP4's `dvcC` and `dvvC` boxes.

use crate::error::ConvertError;

/// What a configuration record says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DoviConfig {
    /// Dolby Vision profile.
    pub profile: u8,
    /// Dolby Vision level.
    pub level: u8,
    /// Frames carry an RPU.
    pub rpu_present: bool,
    /// There's an enhancement layer.
    pub el_present: bool,
    /// There's a base layer.
    pub bl_present: bool,
    /// What a player without Dolby Vision can show. 1 means HDR10.
    pub compatibility: u8,
}

impl DoviConfig {
    /// Reads the record. The fields we use are all in its first five bytes.
    pub fn parse(record: &[u8]) -> Result<DoviConfig, ConvertError> {
        let &[_, _, a, b, c, ..] = record else {
            return Err(ConvertError::BadDolbyVisionConfig);
        };
        Ok(DoviConfig {
            profile: a >> 1,
            level: ((a & 1) << 5) | (b >> 3),
            rpu_present: b & 0b100 != 0,
            el_present: b & 0b010 != 0,
            bl_present: b & 0b001 != 0,
            compatibility: c >> 4,
        })
    }

    /// The same record for the converted stream: profile 8, HDR10 compatible, no enhancement layer.
    /// The level stays, because dropping a layer can only lower the bitrate it describes. The rest
    /// of the record stays too, so the length doesn't change.
    pub fn converted_record(record: &[u8]) -> Result<Vec<u8>, ConvertError> {
        let old = DoviConfig::parse(record)?;
        let mut out = record.to_vec();
        out[2] = (8 << 1) | (old.level >> 5);
        out[3] = ((old.level & 0x1f) << 3) | 0b101;
        out[4] = (1 << 4) | (out[4] & 0x0f);
        Ok(out)
    }

    /// The record for a profile 7 stream with a base layer, an enhancement layer and an RPU.
    pub fn profile7_record(level: u8) -> Vec<u8> {
        let mut out = vec![0u8; 24];
        out[0] = 1;
        out[2] = (7 << 1) | (level >> 5);
        out[3] = ((level & 0x1f) << 3) | 0b111;
        out[4] = 6 << 4;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_7_record_becomes_8_1_and_keeps_its_level() {
        let old = DoviConfig::profile7_record(6);
        assert_eq!(
            DoviConfig::parse(&old).unwrap(),
            DoviConfig {
                profile: 7,
                level: 6,
                rpu_present: true,
                el_present: true,
                bl_present: true,
                compatibility: 6,
            }
        );
        let new = DoviConfig::converted_record(&old).unwrap();
        assert_eq!(new.len(), old.len());
        assert_eq!(
            DoviConfig::parse(&new).unwrap(),
            DoviConfig {
                profile: 8,
                level: 6,
                rpu_present: true,
                el_present: false,
                bl_present: true,
                compatibility: 1,
            }
        );
    }

    #[test]
    fn a_short_record_is_refused() {
        assert_eq!(
            DoviConfig::parse(&[1, 0, 14]),
            Err(ConvertError::BadDolbyVisionConfig)
        );
    }

    /// A level over 31 crosses a byte boundary in the record, so check the split works.
    #[test]
    fn the_level_survives_across_its_byte_boundary() {
        let new = DoviConfig::converted_record(&DoviConfig::profile7_record(33)).unwrap();
        assert_eq!(DoviConfig::parse(&new).unwrap().level, 33);
    }
}
