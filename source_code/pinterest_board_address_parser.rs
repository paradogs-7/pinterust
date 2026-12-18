use js_sys::decode_uri_component;
use web_sys::Url;

const PINTEREST_PRIMARY_DOMAIN_LABEL: &str = "pinterest";
const SECOND_LEVEL_COMMERCIAL_LABEL: &str = "com";
const SECOND_LEVEL_COMPANY_LABEL: &str = "co";
const SINGLE_TOP_LEVEL_DOMAIN_LABEL_COUNT: usize = 1;
const COUNTRY_SECOND_LEVEL_DOMAIN_LABEL_COUNT: usize = 2;
const MINIMUM_BOARD_PATH_SEGMENTS: usize = 2;

const ERROR_CODE_INVALID_TAB_ADDRESS: &str = "error_invalid_tab_address";
const ERROR_CODE_NOT_PINTEREST_DOMAIN: &str = "error_not_pinterest_domain";
const ERROR_CODE_NOT_BOARD_PAGE: &str = "error_not_board_page";
const ERROR_CODE_SEGMENT_DECODE_FAILED: &str = "error_segment_decode_failed";

const RESERVED_NON_BOARD_FIRST_SEGMENTS: &[&str] = &[
    "pin",
    "search",
    "ideas",
    "settings",
    "business",
    "today",
    "explore",
    "notifications",
    "messages",
    "login",
    "logout",
    "password",
    "resource",
    "collage-creation-tool",
    "pin-creation-tool",
];

#[derive(Clone, Debug)]
pub struct ParsedPinterestBoardAddress {
    pub origin_address: String,
    pub encoded_board_path: String,
    pub username: String,
    pub decoded_board_slug: String,
}

fn is_ascii_alphabetic_domain_label(label: &str) -> bool {
    !label.is_empty()
        && label
            .chars()
            .all(|character| character.is_ascii_alphabetic())
}

fn is_supported_pinterest_hostname(hostname: &str) -> bool {
    let lowercase_hostname = hostname.to_ascii_lowercase();
    let domain_labels: Vec<&str> = lowercase_hostname.split('.').collect();

    let Some(pinterest_label_index) = domain_labels
        .iter()
        .position(|label| *label == PINTEREST_PRIMARY_DOMAIN_LABEL)
    else {
        return false;
    };

    let trailing_labels = &domain_labels[pinterest_label_index + 1..];

    let is_single_top_level_domain = trailing_labels.len() == SINGLE_TOP_LEVEL_DOMAIN_LABEL_COUNT
        && is_ascii_alphabetic_domain_label(trailing_labels[0]);

    let is_country_second_level_domain = trailing_labels.len()
        == COUNTRY_SECOND_LEVEL_DOMAIN_LABEL_COUNT
        && (trailing_labels[0] == SECOND_LEVEL_COMMERCIAL_LABEL
            || trailing_labels[0] == SECOND_LEVEL_COMPANY_LABEL)
        && is_ascii_alphabetic_domain_label(trailing_labels[1]);

    is_single_top_level_domain || is_country_second_level_domain
}

fn decode_path_segment(encoded_segment: &str) -> Result<String, String> {
    let decoded_javascript_string = decode_uri_component(encoded_segment)
        .map_err(|_| ERROR_CODE_SEGMENT_DECODE_FAILED.to_string())?;

    decoded_javascript_string
        .as_string()
        .ok_or_else(|| ERROR_CODE_SEGMENT_DECODE_FAILED.to_string())
}

pub fn parse_pinterest_board_address(
    raw_tab_address: &str,
) -> Result<ParsedPinterestBoardAddress, String> {
    let parsed_address =
        Url::new(raw_tab_address).map_err(|_| ERROR_CODE_INVALID_TAB_ADDRESS.to_string())?;

    let hostname = parsed_address.hostname();
    if !is_supported_pinterest_hostname(&hostname) {
        return Err(ERROR_CODE_NOT_PINTEREST_DOMAIN.to_string());
    }

    let raw_pathname = parsed_address.pathname();
    let non_empty_segments: Vec<&str> = raw_pathname
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect();

    if non_empty_segments.len() < MINIMUM_BOARD_PATH_SEGMENTS {
        return Err(ERROR_CODE_NOT_BOARD_PAGE.to_string());
    }

    let encoded_username = non_empty_segments[0];
    let encoded_board_slug = non_empty_segments[1];

    let lowercase_first_segment = encoded_username.to_ascii_lowercase();
    let is_reserved_route = RESERVED_NON_BOARD_FIRST_SEGMENTS
        .iter()
        .any(|reserved_segment| *reserved_segment == lowercase_first_segment);

    if is_reserved_route {
        return Err(ERROR_CODE_NOT_BOARD_PAGE.to_string());
    }

    let username = decode_path_segment(encoded_username)?;
    let decoded_board_slug = decode_path_segment(encoded_board_slug)?;
    let encoded_board_path = format!("/{}/{}/", encoded_username, encoded_board_slug);

    Ok(ParsedPinterestBoardAddress {
        origin_address: parsed_address.origin(),
        encoded_board_path,
        username,
        decoded_board_slug,
    })
}
