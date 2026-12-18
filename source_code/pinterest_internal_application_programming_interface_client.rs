use std::collections::{HashMap, HashSet};

use js_sys::{encode_uri_component, Promise};
use serde::{Deserialize, Serialize};
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;
use web_sys::{Headers, Request, RequestCredentials, RequestInit, RequestMode, Response};

use crate::pinterest_board_address_parser::ParsedPinterestBoardAddress;

const BOARD_RESOURCE_ENDPOINT_PATH: &str = "/resource/BoardResource/get/";
const BOARD_FEED_RESOURCE_ENDPOINT_PATH: &str = "/resource/BoardFeedResource/get/";
const BOARD_METADATA_FIELD_SET_KEY: &str = "detailed";
const BOARD_FEED_FIELD_SET_KEY: &str = "react_grid_pin";
const BOARD_FEED_SORT_ORDER: &str = "default";
const BOARD_FEED_LAYOUT_MODE: &str = "default";
const BOARD_FEED_CURRENT_FILTER_ALL: i32 = -1;
const BOARD_FEED_PAGE_SIZE: usize = 25;
const END_OF_FEED_BOOKMARK_SENTINEL: &str = "-end-";
const MAXIMUM_PAGINATION_REQUEST_COUNT: usize = 400;
const INTER_PAGE_POLITE_DELAY_MILLISECONDS: i32 = 350;
const ORIGINAL_IMAGE_VARIANT_KEY: &str = "orig";

const HTTP_METHOD_GET: &str = "GET";
const HEADER_NAME_ACCEPT: &str = "Accept";
const HEADER_VALUE_ACCEPT_JSON: &str = "application/json, text/javascript, */*; q=0.01";
const HEADER_NAME_REQUESTED_WITH: &str = "X-Requested-With";
const HEADER_VALUE_XML_HTTP_REQUEST: &str = "XMLHttpRequest";
const HEADER_NAME_PINTEREST_SOURCE_URL: &str = "X-Pinterest-Source-Url";
const HEADER_NAME_PINTEREST_HANDLER: &str = "X-Pinterest-PWS-Handler";
const HEADER_VALUE_BOARD_PAGE_HANDLER: &str = "www/[username]/[slug].js";

const ERROR_CODE_QUERY_ENCODING_FAILED: &str = "error_query_encoding_failed";
const ERROR_CODE_BROWSER_WINDOW_UNAVAILABLE: &str = "error_browser_window_unavailable";
const ERROR_CODE_REQUEST_CREATION_FAILED: &str = "error_request_creation_failed";
const ERROR_CODE_NETWORK_REQUEST_FAILED: &str = "error_network_request_failed";
const ERROR_CODE_HTTP_STATUS_PREFIX: &str = "error_http_status";
const ERROR_CODE_RESPONSE_PARSE_FAILED: &str = "error_response_parse_failed";
const ERROR_CODE_BOARD_ACCESS_DENIED: &str = "error_board_access_denied";

#[derive(Clone, Debug)]
pub struct PinterestBoardMetadata {
    pub board_identifier: String,
    pub board_name: String,
    pub reported_pin_count: u64,
}

#[derive(Clone, Debug)]
pub struct LosslessPinImageTarget {
    pub pin_identifier: String,
    pub slot_number: Option<usize>,
    pub original_image_address: String,
}

#[derive(Clone, Debug)]
pub struct BoardFeedCollectionProgressReport {
    pub fetched_page_count: usize,
    pub collected_image_count: usize,
}

#[derive(Serialize)]
struct EmptyRequestContext {}

#[derive(Serialize)]
struct BoardMetadataRequestOptions<'a> {
    username: &'a str,
    slug: &'a str,
    field_set_key: &'a str,
}

#[derive(Serialize)]
struct BoardMetadataRequestPayload<'a> {
    options: BoardMetadataRequestOptions<'a>,
    context: EmptyRequestContext,
}

#[derive(Serialize)]
struct BoardFeedRequestOptions<'a> {
    #[serde(rename = "board_id")]
    board_identifier: &'a str,
    #[serde(rename = "board_url")]
    board_path: &'a str,
    #[serde(rename = "currentFilter")]
    current_filter: i32,
    field_set_key: &'a str,
    filter_section_pins: bool,
    sort: &'a str,
    layout: &'a str,
    page_size: usize,
    redux_normalize_feed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    bookmarks: Option<Vec<String>>,
}

#[derive(Serialize)]
struct BoardFeedRequestPayload<'a> {
    options: BoardFeedRequestOptions<'a>,
    context: EmptyRequestContext,
}

#[derive(Deserialize)]
struct BoardMetadataEnvelope {
    resource_response: BoardMetadataResourceResponse,
}

#[derive(Deserialize)]
struct BoardMetadataResourceResponse {
    data: Option<BoardMetadataRecord>,
}

#[derive(Deserialize)]
struct BoardMetadataRecord {
    #[serde(rename = "id")]
    board_identifier: Option<String>,
    name: Option<String>,
    pin_count: Option<u64>,
}

#[derive(Deserialize)]
struct BoardFeedEnvelope {
    resource_response: BoardFeedResourceResponse,
}

#[derive(Deserialize)]
struct BoardFeedResourceResponse {
    data: Option<Vec<BoardFeedPinRecord>>,
    bookmark: Option<String>,
}

#[derive(Deserialize)]
struct BoardFeedPinRecord {
    #[serde(rename = "id")]
    pin_identifier: Option<String>,
    images: Option<HashMap<String, PinterestImageVariant>>,
    carousel_data: Option<PinterestCarouselData>,
}

#[derive(Deserialize)]
struct PinterestCarouselData {
    carousel_slots: Option<Vec<PinterestCarouselSlot>>,
}

#[derive(Deserialize)]
struct PinterestCarouselSlot {
    images: Option<HashMap<String, PinterestImageVariant>>,
}

#[derive(Deserialize)]
struct PinterestImageVariant {
    #[serde(rename = "url")]
    image_address: Option<String>,
    width: Option<u64>,
    height: Option<u64>,
}

fn percent_encode_query_component(raw_text: &str) -> Result<String, String> {
    encode_uri_component(raw_text)
        .as_string()
        .ok_or_else(|| ERROR_CODE_QUERY_ENCODING_FAILED.to_string())
}

async fn pause_for_milliseconds(delay_milliseconds: i32) {
    let Some(browser_window) = web_sys::window() else {
        return;
    };

    let delay_promise = Promise::new(&mut |resolve_function, _reject_function| {
        let _ = browser_window.set_timeout_with_callback_and_timeout_and_arguments_0(
            &resolve_function,
            delay_milliseconds,
        );
    });

    let _ = JsFuture::from(delay_promise).await;
}

async fn execute_authenticated_pinterest_get_request(
    request_address: &str,
    encoded_board_path: &str,
) -> Result<String, String> {
    let browser_window = web_sys::window()
        .ok_or_else(|| ERROR_CODE_BROWSER_WINDOW_UNAVAILABLE.to_string())?;

    let request_headers =
        Headers::new().map_err(|_| ERROR_CODE_REQUEST_CREATION_FAILED.to_string())?;
    let _ = request_headers.set(HEADER_NAME_ACCEPT, HEADER_VALUE_ACCEPT_JSON);
    let _ = request_headers.set(HEADER_NAME_REQUESTED_WITH, HEADER_VALUE_XML_HTTP_REQUEST);
    let _ = request_headers.set(HEADER_NAME_PINTEREST_SOURCE_URL, encoded_board_path);
    let _ = request_headers.set(HEADER_NAME_PINTEREST_HANDLER, HEADER_VALUE_BOARD_PAGE_HANDLER);

    let request_initialization = RequestInit::new();
    request_initialization.set_method(HTTP_METHOD_GET);
    request_initialization.set_mode(RequestMode::Cors);
    request_initialization.set_credentials(RequestCredentials::Include);
    request_initialization.set_headers(request_headers.as_ref());

    let http_request = Request::new_with_str_and_init(request_address, &request_initialization)
        .map_err(|_| ERROR_CODE_REQUEST_CREATION_FAILED.to_string())?;

    let response_value = JsFuture::from(browser_window.fetch_with_request(&http_request))
        .await
        .map_err(|_| ERROR_CODE_NETWORK_REQUEST_FAILED.to_string())?;

    let http_response: Response = response_value
        .dyn_into()
        .map_err(|_| ERROR_CODE_RESPONSE_PARSE_FAILED.to_string())?;

    if !http_response.ok() {
        return Err(format!(
            "{}:{}",
            ERROR_CODE_HTTP_STATUS_PREFIX,
            http_response.status()
        ));
    }

    let response_text_promise = http_response
        .text()
        .map_err(|_| ERROR_CODE_RESPONSE_PARSE_FAILED.to_string())?;

    let response_text_value = JsFuture::from(response_text_promise)
        .await
        .map_err(|_| ERROR_CODE_RESPONSE_PARSE_FAILED.to_string())?;

    response_text_value
        .as_string()
        .ok_or_else(|| ERROR_CODE_RESPONSE_PARSE_FAILED.to_string())
}

fn select_highest_resolution_image_address(
    image_variants: &HashMap<String, PinterestImageVariant>,
) -> Option<String> {
    if let Some(original_variant) = image_variants.get(ORIGINAL_IMAGE_VARIANT_KEY) {
        if let Some(original_address) = &original_variant.image_address {
            if !original_address.is_empty() {
                return Some(original_address.clone());
            }
        }
    }

    let mut best_candidate_address: Option<String> = None;
    let mut largest_pixel_area: u64 = 0;

    for variant in image_variants.values() {
        let Some(candidate_address) = &variant.image_address else {
            continue;
        };
        if candidate_address.is_empty() {
            continue;
        }
        let pixel_area = variant
            .width
            .unwrap_or(0)
            .saturating_mul(variant.height.unwrap_or(0));
        let is_first_or_larger =
            best_candidate_address.is_none() || pixel_area > largest_pixel_area;
        if is_first_or_larger {
            largest_pixel_area = pixel_area;
            best_candidate_address = Some(candidate_address.clone());
        }
    }

    best_candidate_address
}

fn extract_image_targets_from_pin_record(
    pin_record: &BoardFeedPinRecord,
    seen_image_addresses: &mut HashSet<String>,
    collected_targets: &mut Vec<LosslessPinImageTarget>,
) {
    let fallback_pin_identifier = format!("pin_{}", collected_targets.len() + 1);
    let pin_identifier = pin_record
        .pin_identifier
        .clone()
        .filter(|identifier| !identifier.is_empty())
        .unwrap_or(fallback_pin_identifier);

    let mut extracted_any_carousel_image = false;

    if let Some(carousel_data) = &pin_record.carousel_data {
        if let Some(carousel_slots) = &carousel_data.carousel_slots {
            for (slot_index, carousel_slot) in carousel_slots.iter().enumerate() {
                let Some(slot_images) = &carousel_slot.images else {
                    continue;
                };
                if let Some(original_address) =
                    select_highest_resolution_image_address(slot_images)
                {
                    if seen_image_addresses.insert(original_address.clone()) {
                        collected_targets.push(LosslessPinImageTarget {
                            pin_identifier: pin_identifier.clone(),
                            slot_number: Some(slot_index + 1),
                            original_image_address: original_address,
                        });
                        extracted_any_carousel_image = true;
                    }
                }
            }
        }
    }

    if extracted_any_carousel_image {
        return;
    }

    if let Some(pin_images) = &pin_record.images {
        if let Some(original_address) = select_highest_resolution_image_address(pin_images) {
            if seen_image_addresses.insert(original_address.clone()) {
                collected_targets.push(LosslessPinImageTarget {
                    pin_identifier,
                    slot_number: None,
                    original_image_address: original_address,
                });
            }
        }
    }
}

pub async fn fetch_pinterest_board_metadata(
    parsed_board_address: &ParsedPinterestBoardAddress,
) -> Result<PinterestBoardMetadata, String> {
    let request_payload = BoardMetadataRequestPayload {
        options: BoardMetadataRequestOptions {
            username: &parsed_board_address.username,
            slug: &parsed_board_address.decoded_board_slug,
            field_set_key: BOARD_METADATA_FIELD_SET_KEY,
        },
        context: EmptyRequestContext {},
    };

    let serialized_payload = serde_json::to_string(&request_payload)
        .map_err(|_| ERROR_CODE_REQUEST_CREATION_FAILED.to_string())?;

    let encoded_source_path =
        percent_encode_query_component(&parsed_board_address.encoded_board_path)?;
    let encoded_data_parameter = percent_encode_query_component(&serialized_payload)?;

    let request_address = format!(
        "{}{}?source_url={}&data={}",
        parsed_board_address.origin_address,
        BOARD_RESOURCE_ENDPOINT_PATH,
        encoded_source_path,
        encoded_data_parameter
    );

    let response_body = execute_authenticated_pinterest_get_request(
        &request_address,
        &parsed_board_address.encoded_board_path,
    )
    .await?;

    let parsed_envelope: BoardMetadataEnvelope = serde_json::from_str(&response_body)
        .map_err(|_| ERROR_CODE_RESPONSE_PARSE_FAILED.to_string())?;

    let board_record = parsed_envelope
        .resource_response
        .data
        .ok_or_else(|| ERROR_CODE_BOARD_ACCESS_DENIED.to_string())?;

    let board_identifier = board_record
        .board_identifier
        .filter(|identifier| !identifier.is_empty())
        .ok_or_else(|| ERROR_CODE_BOARD_ACCESS_DENIED.to_string())?;

    let board_name = board_record
        .name
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| parsed_board_address.decoded_board_slug.clone());

    let reported_pin_count = board_record.pin_count.unwrap_or(0);

    Ok(PinterestBoardMetadata {
        board_identifier,
        board_name,
        reported_pin_count,
    })
}

pub async fn collect_all_board_pin_image_targets<ProgressHandler>(
    parsed_board_address: &ParsedPinterestBoardAddress,
    board_metadata: &PinterestBoardMetadata,
    mut on_progress: ProgressHandler,
) -> Result<Vec<LosslessPinImageTarget>, String>
where
    ProgressHandler: FnMut(BoardFeedCollectionProgressReport),
{
    let mut collected_targets: Vec<LosslessPinImageTarget> = Vec::new();
    let mut seen_image_addresses: HashSet<String> = HashSet::new();
    let mut current_bookmark: Option<String> = None;

    let encoded_source_path =
        percent_encode_query_component(&parsed_board_address.encoded_board_path)?;

    for page_index in 0..MAXIMUM_PAGINATION_REQUEST_COUNT {
        let bookmarks_option = current_bookmark
            .as_ref()
            .map(|bookmark_cursor| vec![bookmark_cursor.clone()]);

        let request_payload = BoardFeedRequestPayload {
            options: BoardFeedRequestOptions {
                board_identifier: &board_metadata.board_identifier,
                board_path: &parsed_board_address.encoded_board_path,
                current_filter: BOARD_FEED_CURRENT_FILTER_ALL,
                field_set_key: BOARD_FEED_FIELD_SET_KEY,
                filter_section_pins: true,
                sort: BOARD_FEED_SORT_ORDER,
                layout: BOARD_FEED_LAYOUT_MODE,
                page_size: BOARD_FEED_PAGE_SIZE,
                redux_normalize_feed: true,
                bookmarks: bookmarks_option,
            },
            context: EmptyRequestContext {},
        };

        let serialized_payload = serde_json::to_string(&request_payload)
            .map_err(|_| ERROR_CODE_REQUEST_CREATION_FAILED.to_string())?;
        let encoded_data_parameter = percent_encode_query_component(&serialized_payload)?;

        let request_address = format!(
            "{}{}?source_url={}&data={}",
            parsed_board_address.origin_address,
            BOARD_FEED_RESOURCE_ENDPOINT_PATH,
            encoded_source_path,
            encoded_data_parameter
        );

        let response_body = execute_authenticated_pinterest_get_request(
            &request_address,
            &parsed_board_address.encoded_board_path,
        )
        .await?;

        let parsed_envelope: BoardFeedEnvelope = serde_json::from_str(&response_body)
            .map_err(|_| ERROR_CODE_RESPONSE_PARSE_FAILED.to_string())?;

        if let Some(pin_records) = &parsed_envelope.resource_response.data {
            for pin_record in pin_records {
                extract_image_targets_from_pin_record(
                    pin_record,
                    &mut seen_image_addresses,
                    &mut collected_targets,
                );
            }
        }

        on_progress(BoardFeedCollectionProgressReport {
            fetched_page_count: page_index + 1,
            collected_image_count: collected_targets.len(),
        });

        let next_bookmark = parsed_envelope.resource_response.bookmark;
        let has_reached_end_of_feed = match &next_bookmark {
            None => true,
            Some(bookmark_text) => {
                bookmark_text.is_empty() || bookmark_text == END_OF_FEED_BOOKMARK_SENTINEL
            }
        };

        if has_reached_end_of_feed {
            break;
        }

        current_bookmark = next_bookmark;
        pause_for_milliseconds(INTER_PAGE_POLITE_DELAY_MILLISECONDS).await;
    }

    Ok(collected_targets)
}
