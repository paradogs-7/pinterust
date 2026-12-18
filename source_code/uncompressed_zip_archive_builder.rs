use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::lossless_image_binary_downloader::DownloadedLosslessImageFile;

const ERROR_CODE_ARCHIVE_CREATION_FAILED: &str = "error_archive_creation_failed";

pub fn build_uncompressed_zip_archive_bytes(
    downloaded_image_files: &[DownloadedLosslessImageFile],
) -> Result<Vec<u8>, String> {
    let memory_buffer = Cursor::new(Vec::new());
    let mut archive_writer = ZipWriter::new(memory_buffer);
    let stored_entry_options =
        SimpleFileOptions::default().compression_method(CompressionMethod::Stored);

    for image_file in downloaded_image_files {
        archive_writer
            .start_file(&image_file.archive_entry_filename, stored_entry_options)
            .map_err(|_| ERROR_CODE_ARCHIVE_CREATION_FAILED.to_string())?;

        archive_writer
            .write_all(&image_file.raw_image_bytes)
            .map_err(|_| ERROR_CODE_ARCHIVE_CREATION_FAILED.to_string())?;
    }

    let completed_cursor = archive_writer
        .finish()
        .map_err(|_| ERROR_CODE_ARCHIVE_CREATION_FAILED.to_string())?;

    Ok(completed_cursor.into_inner())
}
