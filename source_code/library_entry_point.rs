mod lossless_image_binary_downloader;
mod pinterest_board_address_parser;
mod pinterest_internal_application_programming_interface_client;
mod uncompressed_zip_archive_builder;

use js_sys::{Function, Uint8Array};
use serde::Serialize;
use wasm_bindgen::prelude::*;

use crate::lossless_image_binary_downloader::{
    download_all_lossless_images_in_batches, ImageDownloadProgressReport,
};
use crate::pinterest_board_address_parser::parse_pinterest_board_address;
use crate::pinterest_internal_application_programming_interface_client::{
    collect_all_board_pin_image_targets, fetch_pinterest_board_metadata,
    BoardFeedCollectionProgressReport,
};
use crate::uncompressed_zip_archive_builder::build_uncompressed_zip_archive_bytes;

const PROGRESS_STAGE_FETCHING_BOARD_METADATA: &str = "fetching_board_metadata";
const PROGRESS_STAGE_COLLECTING_BOARD_PINS: &str = "collecting_board_pins";
const PROGRESS_STAGE_DOWNLOADING_IMAGES: &str = "downloading_images";
const PROGRESS_STAGE_BUILDING_ARCHIVE: &str = "building_archive";
const PROGRESS_STAGE_COMPLETED: &str = "completed";

const ERROR_CODE_SERIALIZATION_FAILED: &str = "error_serialization_failed";
const ERROR_CODE_NO_IMAGES_IN_BOARD: &str = "error_no_images_in_board";
const ERROR_CODE_ALL_IMAGE_DOWNLOADS_FAILED: &str = "error_all_image_downloads_failed";

#[derive(Serialize)]
struct BoardInspectionSummary {
    board_identifier: String,
    board_name: String,
    reported_pin_count: u64,
    username: String,
    decoded_board_slug: String,
    suggested_archive_filename: String,
}

#[derive(Serialize)]
struct UnifiedDownloadProgressEvent {
    stage_name: String,
    completed_count: usize,
    total_count: usize,
    failed_count: usize,
    current_page_number: usize,
}

fn emit_progress_event_to_javascript(
    progress_callback: &Function,
    progress_event: &UnifiedDownloadProgressEvent,
) {
    if let Ok(serialized_event) = serde_json::to_string(progress_event) {
        let javascript_argument = JsValue::from_str(&serialized_event);
        let _ = progress_callback.call1(&JsValue::NULL, &javascript_argument);
    }
}

fn sanitize_archive_filename(board_name: &str, fallback_slug: &str) -> String {
    let cleaned_characters: String = board_name
        .chars()
        .map(|character| {
            let is_allowed_character = character.is_alphanumeric()
                || character == '-'
                || character == '_'
                || character == ' ';
            if is_allowed_character {
                character
            } else {
                '_'
            }
        })
        .collect();

    let collapsed_name = cleaned_characters
        .split_whitespace()
        .collect::<Vec<&str>>()
        .join("_");

    let base_name = if collapsed_name.is_empty() {
        fallback_slug.to_string()
    } else {
        collapsed_name
    };

    format!("{}_pinterust_originals.zip", base_name)
}

#[wasm_bindgen]
pub async fn inspect_pinterest_board_metadata(
    active_tab_address: String,
) -> Result<String, JsValue> {
    let parsed_board_address = parse_pinterest_board_address(&active_tab_address)
        .map_err(|error_code| JsValue::from_str(&error_code))?;

    let board_metadata = fetch_pinterest_board_metadata(&parsed_board_address)
        .await
        .map_err(|error_code| JsValue::from_str(&error_code))?;

    let suggested_archive_filename = sanitize_archive_filename(
        &board_metadata.board_name,
        &parsed_board_address.decoded_board_slug,
    );

    let inspection_summary = BoardInspectionSummary {
        board_identifier: board_metadata.board_identifier,
        board_name: board_metadata.board_name,
        reported_pin_count: board_metadata.reported_pin_count,
        username: parsed_board_address.username,
        decoded_board_slug: parsed_board_address.decoded_board_slug,
        suggested_archive_filename,
    };

    serde_json::to_string(&inspection_summary)
        .map_err(|_| JsValue::from_str(ERROR_CODE_SERIALIZATION_FAILED))
}

#[wasm_bindgen]
pub async fn download_all_pinterest_board_images_as_uncompressed_zip_archive(
    active_tab_address: String,
    progress_callback: Function,
) -> Result<Uint8Array, JsValue> {
    let parsed_board_address = parse_pinterest_board_address(&active_tab_address)
        .map_err(|error_code| JsValue::from_str(&error_code))?;

    emit_progress_event_to_javascript(
        &progress_callback,
        &UnifiedDownloadProgressEvent {
            stage_name: PROGRESS_STAGE_FETCHING_BOARD_METADATA.to_string(),
            completed_count: 0,
            total_count: 0,
            failed_count: 0,
            current_page_number: 0,
        },
    );

    let board_metadata = fetch_pinterest_board_metadata(&parsed_board_address)
        .await
        .map_err(|error_code| JsValue::from_str(&error_code))?;

    let reported_total_pin_count = board_metadata.reported_pin_count as usize;

    let image_targets = collect_all_board_pin_image_targets(
        &parsed_board_address,
        &board_metadata,
        |feed_progress: BoardFeedCollectionProgressReport| {
            emit_progress_event_to_javascript(
                &progress_callback,
                &UnifiedDownloadProgressEvent {
                    stage_name: PROGRESS_STAGE_COLLECTING_BOARD_PINS.to_string(),
                    completed_count: feed_progress.collected_image_count,
                    total_count: reported_total_pin_count,
                    failed_count: 0,
                    current_page_number: feed_progress.fetched_page_count,
                },
            );
        },
    )
    .await
    .map_err(|error_code| JsValue::from_str(&error_code))?;

    if image_targets.is_empty() {
        return Err(JsValue::from_str(ERROR_CODE_NO_IMAGES_IN_BOARD));
    }

    let downloaded_image_files = download_all_lossless_images_in_batches(
        &image_targets,
        |download_progress: ImageDownloadProgressReport| {
            emit_progress_event_to_javascript(
                &progress_callback,
                &UnifiedDownloadProgressEvent {
                    stage_name: PROGRESS_STAGE_DOWNLOADING_IMAGES.to_string(),
                    completed_count: download_progress.completed_image_count,
                    total_count: download_progress.total_image_count,
                    failed_count: download_progress.failed_image_count,
                    current_page_number: 0,
                },
            );
        },
    )
    .await;

    if downloaded_image_files.is_empty() {
        return Err(JsValue::from_str(ERROR_CODE_ALL_IMAGE_DOWNLOADS_FAILED));
    }

    emit_progress_event_to_javascript(
        &progress_callback,
        &UnifiedDownloadProgressEvent {
            stage_name: PROGRESS_STAGE_BUILDING_ARCHIVE.to_string(),
            completed_count: downloaded_image_files.len(),
            total_count: image_targets.len(),
            failed_count: image_targets.len().saturating_sub(downloaded_image_files.len()),
            current_page_number: 0,
        },
    );

    let archive_bytes = build_uncompressed_zip_archive_bytes(&downloaded_image_files)
        .map_err(|error_code| JsValue::from_str(&error_code))?;

    emit_progress_event_to_javascript(
        &progress_callback,
        &UnifiedDownloadProgressEvent {
            stage_name: PROGRESS_STAGE_COMPLETED.to_string(),
            completed_count: downloaded_image_files.len(),
            total_count: image_targets.len(),
            failed_count: image_targets.len().saturating_sub(downloaded_image_files.len()),
            current_page_number: 0,
        },
    );

    Ok(Uint8Array::from(archive_bytes.as_slice()))
}
