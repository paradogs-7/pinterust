# Pinterust

Downloads all images from any Pinterest board (including secret boards across all global Pinterest country domains and subdomains) via Pinterest's internal `BoardResource` and `BoardFeedResource` pagination endpoints, fetching original `/originals/` bytes and bundling them into a single uncompressed (`Stored`) `.zip` archive.

## Supported Languages (Default: English)

The project uses English (`en`) as its default language and ships with built-in localization (both via WebExtensions `_locales/` and a live language selector inside the popup) for the 9 most widely spoken languages in the world plus Turkish:

- English (`en`, default)
- Simplified Chinese (`zh_CN`)
- Hindi (`hi`)
- Spanish (`es`)
- French (`fr`)
- Arabic (`ar`, with automatic RTL layout)
- Bengali (`bn`)
- Portuguese (`pt_BR`)
- Russian (`ru`)
- Turkish (`tr`)

## Prerequisites

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-pack
```

## Build

Run from the project root directory:

```bash
bash build_extension_for_all_browsers.sh
```

## Load in Browser

- **Chrome / Edge / Brave / Opera / Vivaldi**: Open `chrome://extensions`, enable **Developer mode**, click **Load unpacked**, and select `extension_package/`.
- **Firefox**: Open `about:debugging#/runtime/this-firefox`, click **Load Temporary Add-on**, and select `extension_package/manifest.json`.
