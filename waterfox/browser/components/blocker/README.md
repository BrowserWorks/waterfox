# Waterfox blocker component

I use this as a working reference when reading or changing blocker code. The engine is Brave's `adblock-rs` v0.13.6 (MPL-2.0) - the Waterfox integration around it is also MPL-2.0.

## Request and response flow

### Network requests

`WaterfoxBlockerService` observes `http-on-modify-request`, normalises the request context, and calls `checkRequestDetailed(...)` on `nsIWaterfoxBlockerEngine`. XPCOM forwards through the C++ `ContentClassifierEngine` into the Rust FFI and `adblock-rs`. If the request matches and there's no exception, non-document resources are cancelled and top-level documents are redirected to `blockedPage.xhtml`. Clicking "Load anyway" goes through the `WaterfoxBlockedPage` actor, which records a session-scoped `waterfox-blocker` permission in `nsIPermissionManager` and then navigates to the original URL; subsequent loads from the same host bypass the engine until the browser is closed.

### CSP rules

The service also observes `http-on-examine-response` (plus the cached and merged variants). For `document` and `subdocument` loads it calls `getCspDirectives(...)`, and if directives come back it sets `Content-Security-Policy` on the response.

### Cosmetic filters and scriptlets

The child actor asks the parent for cosmetic resources for the current URL, the parent queries the service, and the child applies hide selectors, procedural cosmetic filters, and generic hide updates. Scriptlets are injected into the page's main world when present.

## Filter sources and My Filters

The engine is built from three sources.

Catalog lists are resolved from `assets/list_catalog.json`. Remote updates replace the local engine atomically.

Custom filter list URLs live in `waterfox.blocker.filterListUrls`, which must use HTTPS. They are fetched into the profile list cache after local initialization and refresh through the same path as catalog lists.

My Filters lives in profile text at `ProfD/waterfox-blocker/custom-filters.txt`, using standard uBlock Origin static filter syntax. It supports the same engine features as list filters: network rules, exceptions, cosmetic filters, procedural cosmetics, scriptlets, and CSP rules where `adblock-rs` supports them. My Filters is part of the engine cache hash, so editing it invalidates and rebuilds the serialised engine cache.

My Filters is deliberately separate from uBlock Origin's dynamic "My rules". Dynamic allow/block/noop rules aren't parsed by `adblock-rs` and are out of scope here.

## Scriptlet resources

Waterfox reads the bundled scriptlets from `assets/resources/ubo-scriptlets.json` as data.

## Licensing

| Item | Source | Licence | Notes |
|---|---|---|---|
| `adblock-rs` (v0.13.6) | Brave | MPL-2.0 | Core blocking engine |
| Supplementary `resources.json` | Brave (`adblock-resources`) | MPL-2.0 | Redirect and script resources |
| uBO scriptlets | `gorhill/uBlock` | GPLv3 | Generated offline from source and bundled as data, never compiled into the Waterfox binary |
| Filter lists | Various maintainers | Various open licences | Terms vary by list and must be checked per source |
| Waterfox integration | Waterfox | MPL-2.0 | Rust/C++/JS integration |
