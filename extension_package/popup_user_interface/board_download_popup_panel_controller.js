import initializeWebAssemblyModule, {
    download_all_pinterest_board_images_as_uncompressed_zip_archive,
    inspect_pinterest_board_metadata,
} from "../webassembly_compiled_output/pinterust.js";

const ZIP_ARCHIVE_MIME_TYPE = "application/zip";
const OBJECT_ADDRESS_REVOCATION_DELAY_MILLISECONDS = 60000;
const MINIMUM_VISIBLE_PROGRESS_PERCENTAGE = 6;
const MAXIMUM_PROGRESS_PERCENTAGE = 100;
const HTTP_STATUS_ERROR_PREFIX = "error_http_status:";
const DEFAULT_LOCALE_CODE = "en";
const SAVED_LOCALE_STORAGE_KEY = "selected_interface_locale";
const RIGHT_TO_LEFT_LOCALE_CODES = ["ar"];

const SUPPORTED_LOCALE_CODES = [
    "en",
    "zh_CN",
    "hi",
    "es",
    "fr",
    "ar",
    "bn",
    "pt_BR",
    "ru",
    "tr",
];

const STAGE_FETCHING_BOARD_METADATA = "fetching_board_metadata";
const STAGE_COLLECTING_BOARD_PINS = "collecting_board_pins";
const STAGE_DOWNLOADING_IMAGES = "downloading_images";
const STAGE_BUILDING_ARCHIVE = "building_archive";
const STAGE_COMPLETED = "completed";

const interfaceLanguageSelectorElement = document.getElementById("interface_language_selector");
const boardSummaryCardElement = document.getElementById("board_summary_card");
const detectedBoardNameTextElement = document.getElementById("detected_board_name_text");
const detectedPinCountTextElement = document.getElementById("detected_pin_count_text");
const statusMessagePanelElement = document.getElementById("status_message_panel");
const progressIndicatorSectionElement = document.getElementById("progress_indicator_section");
const progressBarFillElement = document.getElementById("progress_bar_fill");
const progressDetailTextElement = document.getElementById("progress_detail_text");
const startBoardDownloadButtonElement = document.getElementById("start_board_download_button");

let activeTabAddress = "";
let suggestedArchiveFilename = "pinterust_originals.zip";
let isDownloadCurrentlyRunning = false;
let activeLocaleMessages = {};
let lastStatusMessageKey = "status_checking_board";
let lastStatusMessageSubstitutions = [];
let lastStatusVariant = "neutral";

function resolveBrowserExtensionNamespace() {
    if (typeof globalThis.browser !== "undefined") {
        return globalThis.browser;
    }
    return globalThis.chrome;
}

function resolveSupportedLocaleCode(rawLocaleCode) {
    if (!rawLocaleCode) {
        return DEFAULT_LOCALE_CODE;
    }
    const normalizedLocale = rawLocaleCode.replace("-", "_");
    if (SUPPORTED_LOCALE_CODES.includes(normalizedLocale)) {
        return normalizedLocale;
    }
    const baseLanguageCode = normalizedLocale.split("_")[0].toLowerCase();
    if (baseLanguageCode === "zh") {
        return "zh_CN";
    }
    if (baseLanguageCode === "pt") {
        return "pt_BR";
    }
    if (SUPPORTED_LOCALE_CODES.includes(baseLanguageCode)) {
        return baseLanguageCode;
    }
    return DEFAULT_LOCALE_CODE;
}

function detectInitialLocaleCode() {
    const savedLocale = globalThis.localStorage.getItem(SAVED_LOCALE_STORAGE_KEY);
    if (savedLocale && SUPPORTED_LOCALE_CODES.includes(savedLocale)) {
        return savedLocale;
    }
    const extensionNamespace = resolveBrowserExtensionNamespace();
    const browserLanguage =
        extensionNamespace && extensionNamespace.i18n && extensionNamespace.i18n.getUILanguage
            ? extensionNamespace.i18n.getUILanguage()
            : globalThis.navigator.language;
    return resolveSupportedLocaleCode(browserLanguage);
}

async function loadLocaleMessageCatalog(localeCode) {
    const extensionNamespace = resolveBrowserExtensionNamespace();
    const catalogAddress = extensionNamespace.runtime.getURL(
        `_locales/${localeCode}/messages.json`
    );
    const catalogResponse = await fetch(catalogAddress);
    if (!catalogResponse.ok) {
        return {};
    }
    return catalogResponse.json();
}

function getLocalizedMessage(messageKey, substitutions = []) {
    const messageEntry = activeLocaleMessages[messageKey];
    let resolvedText = messageEntry && messageEntry.message ? messageEntry.message : "";

    if (!resolvedText) {
        const extensionNamespace = resolveBrowserExtensionNamespace();
        if (extensionNamespace && extensionNamespace.i18n) {
            resolvedText = extensionNamespace.i18n.getMessage(
                messageKey,
                substitutions.map((value) => String(value))
            );
        }
    }

    if (!resolvedText) {
        return messageKey;
    }

    let formattedText = resolvedText;
    for (let index = 0; index < substitutions.length; index += 1) {
        const placeholderToken = `$${index + 1}`;
        formattedText = formattedText.replace(placeholderToken, String(substitutions[index]));
    }
    return formattedText;
}

function applyLocalizationToDocument(localeCode) {
    document.documentElement.lang = localeCode.replace("_", "-");
    document.documentElement.dir = RIGHT_TO_LEFT_LOCALE_CODES.includes(localeCode)
        ? "rtl"
        : "ltr";

    const localizedElements = document.querySelectorAll("[data-localization-key]");
    for (const element of localizedElements) {
        const messageKey = element.getAttribute("data-localization-key");
        if (messageKey) {
            element.textContent = getLocalizedMessage(messageKey);
        }
    }

    interfaceLanguageSelectorElement.setAttribute(
        "aria-label",
        getLocalizedMessage("label_language")
    );
    updateStatusMessageByKey(
        lastStatusMessageKey,
        lastStatusVariant,
        lastStatusMessageSubstitutions
    );
}

function updateStatusMessageByKey(messageKey, statusVariant, substitutions = []) {
    lastStatusMessageKey = messageKey;
    lastStatusMessageSubstitutions = substitutions;
    lastStatusVariant = statusVariant;

    statusMessagePanelElement.textContent = getLocalizedMessage(messageKey, substitutions);
    statusMessagePanelElement.classList.remove("status_error", "status_success");
    if (statusVariant === "error") {
        statusMessagePanelElement.classList.add("status_error");
    } else if (statusVariant === "success") {
        statusMessagePanelElement.classList.add("status_success");
    }
}

function updateProgressBar(percentageValue, detailText) {
    const clampedPercentage = Math.max(
        MINIMUM_VISIBLE_PROGRESS_PERCENTAGE,
        Math.min(MAXIMUM_PROGRESS_PERCENTAGE, Math.round(percentageValue))
    );
    progressIndicatorSectionElement.hidden = false;
    progressBarFillElement.style.width = `${clampedPercentage}%`;
    progressDetailTextElement.textContent = detailText;
}

async function switchInterfaceLocale(localeCode) {
    const supportedLocaleCode = resolveSupportedLocaleCode(localeCode);
    activeLocaleMessages = await loadLocaleMessageCatalog(supportedLocaleCode);
    globalThis.localStorage.setItem(SAVED_LOCALE_STORAGE_KEY, supportedLocaleCode);
    interfaceLanguageSelectorElement.value = supportedLocaleCode;
    applyLocalizationToDocument(supportedLocaleCode);
}

async function queryActiveBrowserTabAddress() {
    const extensionNamespace = resolveBrowserExtensionNamespace();
    const matchingTabs = await extensionNamespace.tabs.query({
        active: true,
        currentWindow: true,
    });

    const firstActiveTab = matchingTabs[0];
    if (!firstActiveTab || !firstActiveTab.url) {
        throw new Error("error_invalid_tab_address");
    }
    return firstActiveTab.url;
}

async function triggerBrowserArchiveDownload(archiveByteArray, archiveFilename) {
    const extensionNamespace = resolveBrowserExtensionNamespace();
    const archiveBlob = new Blob([archiveByteArray], {
        type: ZIP_ARCHIVE_MIME_TYPE,
    });
    const temporaryObjectAddress = URL.createObjectURL(archiveBlob);

    await extensionNamespace.downloads.download({
        url: temporaryObjectAddress,
        filename: archiveFilename,
        saveAs: true,
    });

    globalThis.setTimeout(() => {
        URL.revokeObjectURL(temporaryObjectAddress);
    }, OBJECT_ADDRESS_REVOCATION_DELAY_MILLISECONDS);
}

function handleRustProgressUpdate(serializedProgressEvent) {
    const progressEvent = JSON.parse(serializedProgressEvent);

    if (progressEvent.stage_name === STAGE_FETCHING_BOARD_METADATA) {
        updateStatusMessageByKey("status_fetching_board_metadata", "neutral");
        updateProgressBar(
            MINIMUM_VISIBLE_PROGRESS_PERCENTAGE,
            getLocalizedMessage("progress_preparing_board")
        );
        return;
    }

    if (progressEvent.stage_name === STAGE_COLLECTING_BOARD_PINS) {
        const estimatedRatio =
            progressEvent.total_count > 0
                ? (progressEvent.completed_count / progressEvent.total_count) * 35
                : 20;
        updateStatusMessageByKey("status_collecting_board_pins", "neutral");
        updateProgressBar(
            estimatedRatio,
            getLocalizedMessage("progress_collecting_board_pins", [
                progressEvent.current_page_number,
                progressEvent.completed_count,
            ])
        );
        return;
    }

    if (progressEvent.stage_name === STAGE_DOWNLOADING_IMAGES) {
        const processedCount = progressEvent.completed_count + progressEvent.failed_count;
        const downloadRatio =
            progressEvent.total_count > 0
                ? 35 + (processedCount / progressEvent.total_count) * 55
                : 60;
        const detailText =
            progressEvent.failed_count > 0
                ? getLocalizedMessage("progress_downloading_images_with_failures", [
                      progressEvent.completed_count,
                      progressEvent.total_count,
                      progressEvent.failed_count,
                  ])
                : getLocalizedMessage("progress_downloading_images", [
                      progressEvent.completed_count,
                      progressEvent.total_count,
                  ]);
        updateStatusMessageByKey("status_downloading_images", "neutral");
        updateProgressBar(downloadRatio, detailText);
        return;
    }

    if (progressEvent.stage_name === STAGE_BUILDING_ARCHIVE) {
        updateStatusMessageByKey("status_building_archive", "neutral");
        updateProgressBar(
            95,
            getLocalizedMessage("progress_building_archive", [progressEvent.completed_count])
        );
        return;
    }

    if (progressEvent.stage_name === STAGE_COMPLETED) {
        updateProgressBar(
            MAXIMUM_PROGRESS_PERCENTAGE,
            getLocalizedMessage("progress_completed", [progressEvent.completed_count])
        );
    }
}

function applyLocalizedErrorStatus(caughtError) {
    const rawErrorCode =
        typeof caughtError === "string"
            ? caughtError
            : caughtError && typeof caughtError.message === "string"
              ? caughtError.message
              : "error_unexpected";

    if (rawErrorCode.startsWith(HTTP_STATUS_ERROR_PREFIX)) {
        const statusCodeText = rawErrorCode.slice(HTTP_STATUS_ERROR_PREFIX.length);
        updateStatusMessageByKey("error_http_status", "error", [statusCodeText]);
        return;
    }

    const hasKnownMessageKey = Boolean(activeLocaleMessages[rawErrorCode]);
    if (hasKnownMessageKey) {
        updateStatusMessageByKey(rawErrorCode, "error");
        return;
    }

    updateStatusMessageByKey("error_unexpected", "error");
}

async function handleDownloadButtonClick() {
    if (isDownloadCurrentlyRunning || !activeTabAddress) {
        return;
    }

    isDownloadCurrentlyRunning = true;
    startBoardDownloadButtonElement.disabled = true;

    try {
        const archiveByteArray =
            await download_all_pinterest_board_images_as_uncompressed_zip_archive(
                activeTabAddress,
                handleRustProgressUpdate
            );

        await triggerBrowserArchiveDownload(archiveByteArray, suggestedArchiveFilename);
        updateStatusMessageByKey("status_download_complete", "success");
    } catch (downloadError) {
        applyLocalizedErrorStatus(downloadError);
    } finally {
        isDownloadCurrentlyRunning = false;
        startBoardDownloadButtonElement.disabled = false;
    }
}

async function initializePopupPanel() {
    const initialLocaleCode = detectInitialLocaleCode();
    await switchInterfaceLocale(initialLocaleCode);

    try {
        await initializeWebAssemblyModule();
        activeTabAddress = await queryActiveBrowserTabAddress();

        const serializedSummary = await inspect_pinterest_board_metadata(activeTabAddress);
        const boardSummary = JSON.parse(serializedSummary);

        suggestedArchiveFilename = boardSummary.suggested_archive_filename;
        detectedBoardNameTextElement.textContent = boardSummary.board_name;
        detectedPinCountTextElement.textContent = String(boardSummary.reported_pin_count);
        boardSummaryCardElement.hidden = false;
        startBoardDownloadButtonElement.disabled = false;

        updateStatusMessageByKey("status_board_ready", "success");
    } catch (initializationError) {
        boardSummaryCardElement.hidden = true;
        startBoardDownloadButtonElement.disabled = true;
        applyLocalizedErrorStatus(initializationError);
    }
}

interfaceLanguageSelectorElement.addEventListener("change", (changeEvent) => {
    switchInterfaceLocale(changeEvent.target.value);
});
startBoardDownloadButtonElement.addEventListener("click", handleDownloadButtonClick);
initializePopupPanel();
