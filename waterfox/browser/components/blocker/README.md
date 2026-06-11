# Waterfox blocker component

The blocker uses Brave's `adblock-rs` v0.14.0. The `waterfox.blocker.enabled` preference controls ad blocking independently of ETP settings and exceptions.

## Request matching

`AdBlockingPolicy` captures private mode, permissions, domain allowances and navigation state on the main thread. `ContentClassifierService` owns the published engine and checks detached native request snapshots on a background queue separate from engine construction.

The HTTP classifier applies ETP and ad policies independently before connecting. It skips ad checks on channels already cancelled or undergoing ETP cancellation. Native `modify-request` handling rechecks pending redirects and query rewrites before applying them. A synchronous native content policy checks internal cache loads.

Ad matching and cancellation run only in the native blocker, without an ETP `production-list` backend. The JS service handles list providers, resource loading, preferences, UI statistics, cosmetic resources and content actors.

### Blocking and exceptions

When no exception applies, the blocker cancels matching requests for resources other than documents and redirects matching documents in the top frame to `blockedPage.xhtml`. "Load anyway" uses the `WaterfoxBlockedPage` actor to set a session permission in `nsIPermissionManager` and reopen the original URL.

The first navigation in a tab or window opened by a web page also checks `$popup` rules. For example, `||ads.example^$popup,from=publisher.example` blocks a popup from `publisher.example` even if the page used `noopener`. A `$popup` exception does not override a `$document` block. Reloads and later navigations only check document rules.

Normal windows use `waterfox-blocker` permissions, including permanent exceptions. Private windows use separate `waterfox-blocker-pb` permissions that clear when the last private context exits. Use the panel in a private window to allow a site for that session.

## Response filtering

Native response observers apply engine CSP to documents and subdocuments in network, cached and merged responses. They preserve the origin's policy and keep blocker CSP out of cached metadata. For authentication retries on the same channel, they clear the previous response's CSP state and markers before processing the authenticated response. The engine accepts unqualified CSP rules and rejects rules such as `$subdocument,csp=...` that specify a resource type.

The JS `filterAdBlockingResponse` adapter uses pinned native inputs for HTML, header and body transformations without recapturing policy or rematching rules. The engine supplies no HTML or header directives, and the replacement FFI returns `[]`.

### Cosmetic filters

The child actor asks the parent for cosmetic resources for the current URL, and the parent queries the service. The child applies hide selectors, procedural filters and generic hide updates, and injects any scriptlets into the page's main world.

## Toolbar panel and statistics

`WaterfoxBlockerPanel` manages the shield button and its doorhanger. The main view shows the tab's blocked count and categories, a site toggle and lifetime totals. The domain view lists each blocked domain with an "Allow" action. The network blocker and the content policy both use these choices from `waterfox.blocker.domainExceptions`, a JSON map keyed by the base domain of the top frame.

`WaterfoxBlockerService.getBlockedStats(browserId)` returns counts for the tab. They reset when its top frame navigates. The engine doesn't report the matching list, so the service assigns categories separately:

- Documents in the top frame count as popups.
- Ping/report types and domains in the URL classifier tracking tables (ETP tracking annotations) count as trackers.
- Other requests count as ads.

Category counts can lag behind the total because classification runs asynchronously and caches results per base domain. On a fresh profile without tracking tables, classification by domain falls back to ads.

The service stores lifetime totals as JSON in `waterfox.blocker.globalStats`, debounces writes and flushes them at shutdown. It estimates "data saved" from the total.

## Filter lists

The engine combines catalog lists, custom lists and My Filters. For entries in `assets/list_catalog.json`, profile copies take precedence. Before building the first engine, the service fills gaps with bundled lists from `assets/filters/`. Remote updates start once the local engine is active and replace it atomically.

Add HTTPS URLs in the Custom Filter Lists dialog. The service saves them in `waterfox.blocker.filterListUrls`, fetches lists into the profile list cache after local initialization and refreshes them through the catalog update path.

### My Filters

My Filters reads standard uBlock Origin static filters from `ProfD/waterfox-blocker/custom-filters.txt`. It supports the same features as list filters: network rules and exceptions, cosmetic filters (including procedural filters), scriptlets and CSP where `adblock-rs` supports them. The engine does not parse dynamic allow/block/noop rules from uBlock Origin's "My rules".

Editing My Filters changes the engine cache hash and triggers a rebuild. Import and export use plain `.txt` files and exclude downloaded list caches and generated bundled assets. The engine no longer supports the non-standard `$tag` option.

### Domain options

`$to=` restricts a rule or exception to destination domains, including their subdomains. Prefix a domain with `~` to exclude it. For example, `/ad.js$script,to=ads.example|~static.ads.example` blocks matching scripts on `ads.example` and its subdomains except `static.ads.example` and its descendants. `$from=` (also called `$domain=`) restricts the source and can be combined with `$to=`.

Waterfox uses Gecko’s public suffix list for `$to=`. When a rule lists both a public suffix and a specific destination, only the specific destination is used: `$to=co.uk|example.co.uk` does not match `other.co.uk`.

## Engine caches

`adblock-rs` v0.14.0 uses DAT v11. Cache filenames include the application build ID. If the cache is missing, corrupt or in an older format, Waterfox rebuilds the engine from local filter text and writes a new cache.

DAT v11 stores the crate version and aligns the rule data to eight bytes. The loader checks SeaHash and skips FlatBuffer verification only when the crate version matches. It still verifies the FlatBuffer for compatible caches from other versions.

Redirect and scriptlet resources load separately. When only the resources change, `cloneRules()` serializes the rules in Rust and transfers the buffer to a new engine without a round trip through JavaScript. The old engine stays active until its replacement has loaded the new resources.

Load only caches Waterfox serialized, from memory or the local profile. SeaHash detects accidental corruption but does not authenticate the file. Never load downloaded or otherwise untrusted binary engines.

## Scriptlet bundling

From `scripts/`, run `npm ci --ignore-scripts`, then `node update-bundled-assets.js --resources-only` to refresh both resource files without downloading filter lists. Omit the flag for a full update. The generator resolves the latest stable uBO tag and Brave resource branch to commits, checks the uBO checkout against that revision, and logs both commits. It parses the uBO modules as data using Acorn without importing or executing the downloaded JavaScript. Run `node --test update-bundled-assets.test.js` to check the packaged snapshot.

- `assets/resources/resources.json` combines Brave supplementary resources with uBO web-accessible redirects.
- `assets/resources/ubo-scriptlets.json` contains base64-encoded functions and helper declarations. The engine resolves the dependency graph once per injection and passes arguments directly, without numbered placeholders. The child keeps the declarations and scriptlet state in a private scope.

Only packaged catalog sources explicitly marked `trusted_scriptlets`, Waterfox unbreak rules and local My Filters text receive permission bit 1. Custom URL subscriptions never inherit the permissions of a catalog entry. The engine checks permissions after alias resolution. Source permissions are part of the cache identity.

Argument normalization is limited to known literal patterns and trailing spaces after quoted values. The engine does not support a sole object argument, and it cannot guarantee that `proxy-apply-config` runs before other scriptlets. Leave this form and unquoted, comma-separated JSON storage values untouched rather than guessing the intended arguments.

### AUS updates

Waterfox fetches `/v3/blocker/manifest.json` from AUS. The browser and AUS independently verify the signature over the exact UTF-8 `payload` string using RSA-4096 with PKCS#1 v1.5 and SHA-384 (RS384). Either public key in `manifest-keys.json` can authorize a snapshot. The pins are base64-encoded DER SubjectPublicKeyInfo. An empty `yubikey` field means recovery is **not** enabled. Neither key is a MAR key. The primary private key stays in Azure Key Vault.

The application default `waterfox.blocker.signedResources` selects v3. User preferences cannot select v2 or replace the pins. The browser caches both arrays together and rejects rollbacks, conflicting snapshots with the same timestamp, manifests over 30 days old and timestamps more than five minutes in the future. Synchronous startup uses packaged resources until asynchronous verification completes. An invalid update keeps the previous valid snapshot; a missing or invalid cache falls back to packaged assets, never to unsigned network data. Setting `waterfox.blocker.remoteResourcesEnabled` to false always uses packaged resources.

#### Signing and publishing

The AUS Worker builds and publishes the bundles at 04:00 UTC daily. An authenticated, empty `POST /admin/blocker/rebuild` runs the same jobs. AUS validates the pinned inputs, exchanges its Cloudflare OIDC assertion for an Azure access token and asks Key Vault to sign the payload digest with the dedicated `waterfox-blocker-manifest` HSM key. It verifies the returned signature before publishing. The browser build only refreshes packaged assets.

Keep `vars.BLOCKER_MANIFEST_KEYS` in the AUS `wrangler.jsonc` in sync with `manifest-keys.json` as a JSON string. Before releasing the browser, verify a live snapshot against the packaged pins. A signature authenticates the release process, not the safety of upstream code.

#### YubiKey recovery

Use a trusted local terminal with exactly one PIV-capable YubiKey. Keep MAR recovery slot `9C` untouched. From the repository root, enroll once in **empty slot `82`**:

```sh
uv run --with yubikey-manager==5.9.2 scripts/ci/sign-blocker.py --enroll-yubikey
```

Confirm the slot and enter the PIV PIN at the hidden prompt. Enrollment requires a PIN-protected management key and generates a non-exportable RSA-4096 key on the device with PIN and touch required for each signature. Only the public pin is written to `manifest-keys.json`. If writing the file fails after generation, do not clear or regenerate the slot. On the same device, recover the public pin with `ykman piv keys export --format der 82 - | openssl base64 -A`, review it and set the `yubikey` field. Before relying on recovery, verify a signature locally, update the AUS keyring and ship the new pins. For rotation, sign with the other trusted key until clients have the replacement pin. Removing a compromised pin from AUS alone does not revoke it in installed browsers.

To check the enrolled key, enter the PIN and touch the device when prompted. This signs a random challenge locally without creating or publishing a manifest:

```sh
uv run --with yubikey-manager==5.9.2 scripts/ci/sign-blocker.py --check-yubikey
```

To test the PIV code with mocked devices, run `uv run --no-project --python 3.12 --with cryptography==49.0.0 --with yubikey-manager==5.9.2 python -m unittest discover -s scripts/ci/tests`. Routine CI does not need smart-card libraries.

Avoid overlapping recovery with the scheduled rebuild. Generate and review a candidate, then sign it explicitly and verify offline. Use new output filenames for each run:

```sh
npm ci --ignore-scripts --prefix waterfox/browser/components/blocker/scripts
node waterfox/browser/components/blocker/scripts/update-bundled-assets.js --manifest-input candidate.json
uv run --with yubikey-manager==5.9.2 scripts/ci/sign-blocker.py --signer yubikey --input candidate.json --output manifest.json
uv run scripts/ci/sign-blocker.py --verify manifest.json
```

To recover, send the unmodified `manifest.json` as `application/json` with an authenticated `POST https://aus.waterfox.com/admin/blocker/rebuild?recovery=yubikey` using the AUS admin bearer token. Only the recovery signature is accepted. The public v3 route is read-only. Compare the returned `etag` with the file's SHA-256 hex digest. An identical retry is safe. To roll back content, sign a reviewed older candidate with a **new** timestamp. Do not race another publisher: KV does not serialize writes across locations. Edge caches may serve the previous snapshot for up to six hours.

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
