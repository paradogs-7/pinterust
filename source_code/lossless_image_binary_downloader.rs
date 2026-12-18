use futures::future::join_all;
use js_sys::Uint8Array;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;
use web_sys::{Request, RequestCredentials, RequestInit, RequestMode, Response, Url};

use crate::pinterest_internal_application_programming_interface_client::LosslessPinImageTarget;

const CONCURRENT_DOWNLOAD_BATCH_SIZE: usize = 5;
const MAXIMUM_DOWNLOAD_ATTEMPTS_PER_IMAGE: usize = 2;
const HTTP_METHOD_GET: &str = "GET";
const DEFAULT_IMAGE_EXTENSION: &str = "jpg";

const ERROR_CODE_BROWSER_WINDOW_UNAVAILABLE: &str = "error_browser_window_unavailable";
const ERROR_CODE_IMAGE_REQUEST_FAILED: &str = "error_image_request_failed";

#[derive(Clone, Debug)]
pub struct DownloadedLosslessImageFile {
    pub archive_entry_filename: String,
    pub raw_image_bytes: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct ImageDownloadProgressReport {
    pub completed_image_count: usize,
    pub total_image_count: usize,
    pub failed_image_count: usize,
}

fn infer_file_extension_from_address(image_address: &str) -> String {
    let pathname = Url::new(image_address)
        .map(|parsed_address| parsed_address.pathname())
        .unwrap_or_else(|_| image_address.to_string());

    let filename_segment = pathname.rsplit('/').next().unwrap_or("");
    let raw_extension = filename_segment
        .rsplit('.')
        .next()
        .filter(|extension| *extension != filename_segment)
        .unwrap_or(DEFAULT_IMAGE_EXTENSION)
        .to_ascii_lowercase();

    let is_known_image_extension = matches!(
        raw_extension.as_str(),
        "jpg" | "jpeg" | "png" | "webp" | "gif" | "avif" | "bmp"
    );

    if is_known_image_extension {
        raw_extension
    } else {
        DEFAULT_IMAGE_EXTENSION.to_string()
    }
}

fn build_archive_entry_filename(
    sequence_number: usize,
    image_target: &LosslessPinImageTarget,
) -> String {
    let extension = infer_file_extension_from_address(&image_target.original_image_address);
    match image_target.slot_number {
        Some(slot_number) => format!(
            "{:04}_{}_slot_{}.{}",
            sequence_number, image_target.pin_identifier, slot_number, extension
        ),
        None => format!(
            "{:04}_{}.{}",
            sequence_number, image_target.pin_identifier, extension
        ),
    }
}

async fn fetch_single_image_raw_bytes(image_address: &str) -> Result<Vec<u8>, String> {
    let browser_window = web_sys::window()
        .ok_or_else(|| ERROR_CODE_BROWSER_WINDOW_UNAVAILABLE.to_string())?;

    let request_initialization = RequestInit::new();
    request_initialization.set_method(HTTP_METHOD_GET);
    request_initialization.set_mode(RequestMode::Cors);
    request_initialization.set_credentials(RequestCredentials::Omit);

    let http_request = Request::new_with_str_and_init(image_address, &request_initialization)
        .map_err(|_| ERROR_CODE_IMAGE_REQUEST_FAILED.to_string())?;

    let response_value = JsFuture::from(browser_window.fetch_with_request(&http_request))
        .await
        .map_err(|_| ERROR_CODE_IMAGE_REQUEST_FAILED.to_string())?;

    let http_response: Response = response_value
        .dyn_into()
        .map_err(|_| ERROR_CODE_IMAGE_REQUEST_FAILED.to_string())?;

    if !http_response.ok() {
        return Err(ERROR_CODE_IMAGE_REQUEST_FAILED.to_string());
    }

    let array_buffer_promise = http_response
        .array_buffer()
        .map_err(|_| ERROR_CODE_IMAGE_REQUEST_FAILED.to_string())?;

    let array_buffer = JsFuture::from(array_buffer_promise)
        .await
        .map_err(|_| ERROR_CODE_IMAGE_REQUEST_FAILED.to_string())?;

    Ok(Uint8Array::new(&array_buffer).to_vec())
}

async fn fetch_single_image_with_retry(
    sequence_number: usize,
    image_target: LosslessPinImageTarget,
) -> Option<DownloadedLosslessImageFile> {
    for _attempt_index in 0..MAXIMUM_DOWNLOAD_ATTEMPTS_PER_IMAGE {
        if let Ok(raw_image_bytes) =
            fetch_single_image_raw_bytes(&image_target.original_image_address).await
        {
            if !raw_image_bytes.is_empty() {
                return Some(DownloadedLosslessImageFile {
                    archive_entry_filename: build_archive_entry_filename(
                        sequence_number,
                        &image_target,
                    ),
                    raw_image_bytes,
                });
            }
        }
    }
    None
}

pub async fn download_all_lossless_images_in_batches<ProgressHandler>(
    image_targets: &[LosslessPinImageTarget],
    mut on_progress: ProgressHandler,
) -> Vec<DownloadedLosslessImageFile>
where
    ProgressHandler: FnMut(ImageDownloadProgressReport),
{
    let total_image_count = image_targets.len();
    let mut downloaded_files: Vec<DownloadedLosslessImageFile> =
        Vec::with_capacity(total_image_count);
    let mut failed_image_count: usize = 0;

    for (batch_index, batch_slice) in image_targets
        .chunks(CONCURRENT_DOWNLOAD_BATCH_SIZE)
        .enumerate()
    {
        let batch_start_offset = batch_index * CONCURRENT_DOWNLOAD_BATCH_SIZE;
        let batch_futures = batch_slice
            .iter()
            .enumerate()
            .map(|(offset_in_batch, image_target)| {
                let sequence_number = batch_start_offset + offset_in_batch + 1;
                fetch_single_image_with_retry(sequence_number, image_target.clone())
            });

        let batch_outcomes = join_all(batch_futures).await;
        for outcome in batch_outcomes {
            match outcome {
                Some(downloaded_file) => downloaded_files.push(downloaded_file),
                None => failed_image_count += 1,
            }
        }

        on_progress(ImageDownloadProgressReport {
            completed_image_count: downloaded_files.len(),
            total_image_count,
            failed_image_count,
        });
    }

    downloaded_files
}
