# Waterfox blocker component

Reference notes for reading or changing blocker code. The engine is Brave's `adblock-rs` v0.13.6 (MPL-2.0). The Waterfox integration around it is also MPL-2.0.

## Request and response flow

### Network requests

`ContentClassifierService` owns the published ad engine and classifies detached native request snapshots on a background queue separate from engine construction. `AdBlockingPolicy` captures request context, private mode, permissions, domain allowances and navigation state on the main thread. Before connecting, the HTTP classifier runs ETP and ad policies independently; already-cancelled channels and channels undergoing ETP cancellation skip ad work. Native modify-request handling revalidates pending redirects and query rewrites before applying them. A synchronous native content policy protects loads served from internal caches.

The JS service retains list providers, resource loading, preferences, UI statistics, cosmetic resources and content actors, but no parallel request-matching or cancellation backend. `waterfox.blocker.enabled` controls ad protection; no JS/native backend selection is needed. This migration uses the existing native ad-blocking path and does not require an ETP production-list backend. ETP settings and exceptions do not enable, disable or exempt ads.

If the request matches and there is no exception, resources that are not documents are cancelled and documents loaded at the top level are redirected to `blockedPage.xhtml`. Clicking "Load anyway" goes through the `WaterfoxBlockedPage` actor, records a permission for the session in `nsIPermissionManager`, and navigates to the original URL.

Normal windows use `waterfox-blocker`, private windows use `waterfox-blocker-pb`, and the private permission type is cleared when the last private context exits. Permanent user exceptions remain normal `waterfox-blocker` permissions: a site permanently allowed in normal browsing is still blocked in private windows, where it can be allowed again from the panel in the private window for that session.

### CSP rules

Native response observers cover network, cached and merged responses. They apply engine-provided CSP to documents and subdocuments while preserving origin policy and keeping blocker-only policy out of cached metadata. Same-channel authentication retries discard response-specific CSP state and markers before processing the authenticated response. The vendored engine rejects type-qualified CSP rules such as `$subdocument,csp=...`; unqualified CSP remains supported.

The dedicated JS `filterAdBlockingResponse` adapter retains HTML, header and body transformations, using pinned inputs supplied by native response processing rather than recapturing policy or matching rules. The current engine does not produce HTML/header directives, and the replacement FFI returns `[]`.

### Cosmetic filters and scriptlets

The child actor asks the parent for cosmetic resources for the current URL, the parent queries the service, and the child applies hide selectors, procedural cosmetic filters, and generic hide updates. Scriptlets are injected into the page's main world when present.

## Filter sources and My Filters

The engine is built from three sources.

Catalog lists are resolved from `assets/list_catalog.json`. Stored profile copies take precedence, and each missing bundled catalog list is filled from `assets/filters/` before the initial engine is created. Remote updates run after that local baseline is active and replace the engine atomically.

Custom filter list URLs come from the Custom Filter Lists dialog and live in `waterfox.blocker.filterListUrls`, which must use HTTPS. They are fetched into the profile list cache after local initialization and refresh through the same path as catalog lists.

My Filters reads from profile text at `ProfD/waterfox-blocker/custom-filters.txt`, using standard uBlock Origin static filter syntax. It supports the same engine features as list filters: network rules, exceptions, cosmetic filters, procedural cosmetics, scriptlets, and CSP rules where `adblock-rs` supports them. My Filters is part of the engine cache hash, so editing it invalidates and rebuilds the serialised engine cache. Import/export uses plain `.txt` files; the downloaded list cache and generated bundled assets are not included.

My Filters is deliberately separate from uBlock Origin's dynamic "My rules". Dynamic allow/block/noop rules are not parsed by `adblock-rs` and are out of scope here.

### Domain options

`$to=` restricts a rule or exception to destination domains, including their subdomains. Prefix a domain with `~` to exclude it. For example, `/ad.js$script,to=ads.example|~static.ads.example` blocks matching scripts on `ads.example` and its subdomains except `static.ads.example` and its descendants. `$from=` (also called `$domain=`) restricts the source and can be combined with `$to=`.

Waterfox uses Gecko’s public suffix list for `$to=`. When a rule lists both a public suffix and a specific destination, only the specific destination is used: `$to=co.uk|example.co.uk` does not match `other.co.uk`.

## Engine caches

`adblock-rs` v0.14.0 uses DAT v11. Cache filenames include the application build ID. If the cache is missing, corrupt or in an older format, Waterfox rebuilds the engine from local filter text and writes a new cache.

DAT v11 stores the crate version and aligns the rule data to eight bytes. The loader checks SeaHash and skips FlatBuffer verification only when the crate version matches. It still verifies the FlatBuffer for compatible caches from other versions.

Redirect and scriptlet resources load separately. When only the resources change, `cloneRules()` serializes the rules in Rust and transfers the buffer to a new engine without a round trip through JavaScript. The old engine stays active until its replacement has loaded the new resources.

Load only caches Waterfox serialized, from memory or the local profile. SeaHash detects accidental corruption but does not authenticate the file. Never load downloaded or otherwise untrusted binary engines.

## Scriptlet bundling

uBO scriptlets now ship as ESM. The older `adblock-rs` resource assembler route is deprecated and does not handle that format well, so Waterfox follows Brave's Node.js packaging flow instead. The dependency resolution and `fn.toString()` bundling algorithm come from `https://github.com/brave/brave-core-crx-packager/pull/599`.

`scripts/update-bundled-assets.js` also reads uBO's redirect resource mapping and resources that can be reached from the web, then merges those redirect resources, encoded as base64, into `assets/resources/resources.json` alongside Brave's supplementary resources. The matching AUS `resources.json` bundle must be regenerated from the same output in the server update pipeline.

`scripts/update-bundled-assets.js` loads the uBO scriptlets, expands their dependencies recursively, serialises both dependency and main functions through `fn.toString()`, wraps the placeholder argument handling (`{{1}}` .. `{{9}}`), and writes `assets/resources/ubo-scriptlets.json` with base64 data. The script runs offline and the resulting JSON is consumed at runtime as data. The matching AUS `ubo-scriptlets.json` bundle must be regenerated from the same output in the server update pipeline.

## Licensing

| Item | Source | Licence or notice | Notes |
| --- | --- | --- | --- |
| `adblock-rs` (v0.14.0) | Brave | MPL-2.0 | Core blocking engine |
| Brave entries in `resources/resources.json` | Brave (`adblock-resources`) | MPL-2.0 | Redirect and script resources |
| uBO redirect entries in `resources/resources.json` | `gorhill/uBlock` | GPL-3.0 | Generated offline from resources that can be reached from the web and bundled as data, never compiled into the Waterfox binary |
| Generated `resources/ubo-scriptlets.json` | `gorhill/uBlock` | GPL-3.0 | Generated offline from source and bundled as data, never compiled into the Waterfox binary |
| uBO fallback filter files | `uBlockOrigin/uAssets` | GPL-3.0 | Files named `ublock-*.txt` in `assets/filters/` |
| AdGuard tracking parameter fallback list | `AdguardTeam/AdGuardFilters` | GPL-3.0 | `assets/filters/adguard-tracking-protection.txt` |
| EasyList and EasyPrivacy fallback lists | EasyList authors | GPL-3.0-or-later or CC BY-SA-3.0-or-later | Waterfox uses the GPL-3.0 option in `about:license` |
| EasyList Cookie fallback list | EasyList authors | CC BY 3.0 | `assets/filters/easylist-cookie.txt` |
| Peter Lowe's Ad and Tracking Server fallback list | Peter Lowe | Credit and policy notice | The bundled file has upstream credit and policy URLs, but no standard licence header |
| Filter catalog and Waterfox integration | Waterfox | MPL-2.0 | Rust/C++/JS integration, UI, and catalog metadata |
