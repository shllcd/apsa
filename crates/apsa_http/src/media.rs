use apsa_wire::PROTOCOL_VERSION;

pub(crate) const MEDIA_TYPE: &str = "application/apsa";
pub(crate) const VERSION: &str = "x-apsa-version";

pub(crate) fn is_media_type(value: &str) -> bool {
    value.eq_ignore_ascii_case(MEDIA_TYPE)
}

pub(crate) fn accepts(value: &str) -> bool {
    value.split(',').any(|item| is_media_type(item.trim()))
}

pub(crate) fn version_value() -> String {
    PROTOCOL_VERSION.to_string()
}

pub(crate) fn is_supported_version(value: &str) -> bool {
    let is_canonical = !value.is_empty()
        && value.len() <= 3
        && value.bytes().all(|byte| byte.is_ascii_digit())
        && (value.len() == 1 || !value.starts_with('0'));
    is_canonical && value.parse::<u8>().is_ok_and(|version| version == PROTOCOL_VERSION)
}
