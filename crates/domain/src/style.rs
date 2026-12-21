//! Presentation of one block: a few named choices, never free CSS. The site decides what
//! each choice looks like; unknown choices are refused.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Background {
    Soft,
    Accent,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Space {
    None,
    Small,
    Large,
    Huge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Width {
    Narrow,
    Wide,
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Device {
    Mobile,
    Desktop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Visibility {
    Visible,
    Hidden,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextSize {
    Small,
    Medium,
    Large,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScreenStyle {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space_top: Option<Space>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space_bottom: Option<Space>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub align: Option<Align>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<Width>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_size: Option<TextSize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visibility: Option<Visibility>,
}

/// Absent choices follow the site's own design.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BlockStyle {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<Background>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub space_top: Option<Space>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub space_bottom: Option<Space>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<Align>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<Width>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hide_on: Option<Device>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub desktop: Option<ScreenStyle>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tablet: Option<ScreenStyle>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mobile: Option<ScreenStyle>,
}

impl BlockStyle {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn responsive_values_are_closed() {
        let valid = json!({"spaceTop":"huge","mobile":{"spaceTop":"none","visibility":"hidden"},"tablet":{"textSize":"small"}});
        assert_eq!(
            json!(serde_json::from_value::<BlockStyle>(valid.clone()).unwrap()),
            valid
        );
        for invalid in [
            json!({"mobile":{"width":"100vw"}}),
            json!({"tablet":{"css":"color:red"}}),
            json!({"desktop":{"desktop":{}}}),
        ] {
            assert!(serde_json::from_value::<BlockStyle>(invalid).is_err());
        }
    }

    #[test]
    fn only_named_choices() {
        let s: BlockStyle = serde_json::from_value(
            json!({"background":"dark","spaceTop":"huge","hideOn":"mobile"}),
        )
        .unwrap();
        assert_eq!(s.background, Some(Background::Dark));
        assert_eq!(
            serde_json::to_value(s).unwrap(),
            json!({"background":"dark","spaceTop":"huge","hideOn":"mobile"})
        );
        for bad in [json!({"background":"url(x)"}), json!({"css":"a"})] {
            assert!(serde_json::from_value::<BlockStyle>(bad).is_err());
        }
        assert!(BlockStyle::default().is_empty());
    }
}
