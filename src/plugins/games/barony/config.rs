use num_enum::TryFromPrimitive;
use serde::{Deserialize, Deserializer};

#[derive(Debug, Deserialize)]
pub struct Connection {
    pub host: String,
    pub version: String,
}

/// Barony v5.0.2 writes sex_t as a big-endian u32 in the client's JOIN.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TryFromPrimitive)]
#[serde(rename_all = "lowercase")]
#[repr(u32)]
pub enum Sex {
    Male = 0,
    Female = 1,
}

fn deserialize_sex<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Sex, D::Error> {
    // The original observer used numeric sex IDs in connection.toml.
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Input {
        Name(Sex),
        Id(u32),
    }

    match Input::deserialize(deserializer)? {
        Input::Name(sex) => Ok(sex),
        Input::Id(id) => Sex::try_from(id).map_err(serde::de::Error::custom),
    }
}

#[derive(Debug, Deserialize)]
pub struct Character {
    pub name: String,
    pub class: u32,
    #[serde(deserialize_with = "deserialize_sex")]
    pub sex: Sex,
    pub race: u8,
    pub appearance: u8,
}

#[derive(Debug, Deserialize)]
pub struct Config {
    pub connection: Connection,
    pub character: Character,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn character_sex_accepts_names_and_legacy_ids() {
        let parse = |value: &str| {
            let config = include_str!("connection.toml")
                .replace("sex = \"male\"", &format!("sex = {value}"));
            toml::from_str::<Config>(&config).map(|config| config.character.sex)
        };
        assert_eq!(parse("\"male\"").unwrap(), Sex::Male);
        assert_eq!(parse("\"female\"").unwrap(), Sex::Female);
        assert_eq!(parse("0").unwrap(), Sex::Male);
        assert_eq!(parse("1").unwrap(), Sex::Female);
        assert!(parse("2").is_err());
        assert!(parse("\"unknown\"").is_err());
    }
}
