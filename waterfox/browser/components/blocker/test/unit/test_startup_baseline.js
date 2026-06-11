/* Any copyright is dedicated to the Public Domain.
 * http://creativecommons.org/publicdomain/zero/1.0/ */

const { WaterfoxBlockerService: service } = ChromeUtils.importESModule(
  "resource:///modules/WaterfoxBlockerService.sys.mjs"
);
const { ListCatalog } = ChromeUtils.importESModule(
  "resource:///modules/internal/ListCatalog.sys.mjs"
);
const { ListStore } = ChromeUtils.importESModule(
  "resource:///modules/internal/ListStore.sys.mjs"
);
const { EngineCache } = ChromeUtils.importESModule(
  "resource:///modules/internal/EngineCache.sys.mjs"
);
const { NetUtil } = ChromeUtils.importESModule(
  "resource://gre/modules/NetUtil.sys.mjs"
);

const PREF_LISTS = "waterfox.blocker.enabledLists";
const BUNDLED_HOST = "ad.doubleclick.net";
const PROFILE_HOST = "startup-firefox.example";

function makeChannel(host) {
  const principal = Services.scriptSecurityManager.createContentPrincipal(
    Services.io.newURI("https://publisher.example/"),
    {}
  );
  return NetUtil.newChannel({
    uri: `https://${host}/ad.js`,
    loadingPrincipal: principal,
    triggeringPrincipal: principal,
    securityFlags: Ci.nsILoadInfo.SEC_ALLOW_CROSS_ORIGIN_SEC_CONTEXT_IS_NULL,
    contentPolicyType: Ci.nsIContentPolicy.TYPE_SCRIPT,
  }).QueryInterface(Ci.nsIHttpChannel);
}

async function assertChannel(host, expectedStatus) {
  const channel = makeChannel(host);
  const status = await new Promise(resolve =>
    service._engine.checkChannel(channel, resolve)
  );
  Assert.equal(status, Cr.NS_OK);
  Assert.equal(channel.status, expectedStatus, `First-load policy for ${host}`);
}

async function assertBaseline() {
  await assertChannel(BUNDLED_HOST, Cr.NS_ERROR_ABORT);
  await assertChannel(PROFILE_HOST, Cr.NS_ERROR_ABORT);
  await assertChannel("startup-chromium.example", Cr.NS_OK);
  const { redirect } = JSON.parse(
    service._engine.checkRequestDetailed(
      "https://startup-resource.example/ad.js",
      "publisher.example",
      "startup-resource.example",
      "script",
      "GET",
      true
    )
  );
  Assert.ok(redirect.startsWith("data:"), "The replacement is local");
  const replacement = NetUtil.newChannel({
    uri: redirect,
    loadUsingSystemPrincipal: true,
  });
  const stream = replacement.open();
  try {
    Assert.equal(replacement.contentType, "application/javascript");
    Assert.greater(
      stream.available(),
      0,
      "The packaged script has bytes to serve"
    );
  } finally {
    stream.close();
  }
}

async function withOfflineStartup(task) {
  const moduleGlobal = Cu.getGlobalForObject(ListStore);
  const originalFetch = moduleGlobal.fetch;
  const originalInitialize = service._initializeEngineWithRetry;
  const { promise, resolve } = Promise.withResolvers();
  service._initializeEngineWithRetry = () => promise;
  const attempted = [];
  moduleGlobal.fetch = url => {
    attempted.push(String(url));
    throw new Error(`Unexpected fetch during startup: ${url}`);
  };
  const startup = service.init();
  try {
    await task();
    Assert.deepEqual(attempted, [], "Startup used only local sources");
  } finally {
    resolve();
    await startup;
    service.uninit();
    service._initializeEngineWithRetry = originalInitialize;
    moduleGlobal.fetch = originalFetch;
  }
}

function disableCatalog() {
  Services.prefs.setStringPref(
    PREF_LISTS,
    JSON.stringify(
      Object.fromEntries(ListCatalog.loadCatalogSync().map(e => [e.id, false]))
    )
  );
}

async function prepareFreshSources() {
  await EngineCache.clear();
  await IOUtils.remove(ListStore.cacheRootPath(), {
    recursive: true,
    ignoreAbsent: true,
  });
  Services.prefs.setStringPref(PREF_LISTS, "{}");
  await ListStore.ensureListsDir();
  await IOUtils.writeUTF8(
    ListStore.listPath("easyprivacy.txt"),
    `!#if env_firefox\n$script,to=${PROFILE_HOST}\n!#else\n||startup-chromium.example^\n!#endif\n`
  );
  await ListStore.setCustomFiltersText(
    "||startup-resource.example^$script,redirect=noop.js\n"
  );
}

async function prepareWarmCache() {
  await prepareFreshSources();
  await withOfflineStartup(async () => {
    const descriptors = ListCatalog.getListDescriptorsSync();
    const { listRecords } = ListStore.resolveLocalListRecordsSync(descriptors);
    await EngineCache.write(
      service._engine,
      descriptors,
      await service._preprocessListRecords(listRecords)
    );
  });
}

add_setup(function setupStartupBaseline() {
  do_get_profile();
  service.uninit();
  Services.prefs.setBoolPref("waterfox.blocker.enabled", true);
  Services.prefs.setBoolPref("waterfox.blocker.allowSearchPartnerAds", false);
  Services.prefs.setBoolPref("waterfox.blocker.remoteResourcesEnabled", false);
  Services.prefs.setBoolPref("waterfox.blocker.siteExceptions.migrated", true);
  Services.prefs.setStringPref("waterfox.blocker.filterListUrls", "[]");
  registerCleanupFunction(() => service.uninit());
});

for (const corrupt of [false, true]) {
  add_task(async function test_baseline_is_published_before_init_yields() {
    await prepareFreshSources();
    if (corrupt) {
      await IOUtils.write(
        PathUtils.join(
          ListStore.cacheRootPath(),
          `adblock-engine.${Services.appinfo.appBuildID}.cache`
        ),
        new Uint8Array([0, 1, 2, 3])
      );
    }
    await withOfflineStartup(assertBaseline);
  });
}

add_task(
  async function test_warm_cache_still_attaches_resources_synchronously() {
    await prepareWarmCache();
    const original = ListStore.resolveLocalListRecordsSync;
    ListStore.resolveLocalListRecordsSync = () => {
      throw new Error("Warm startup should not rebuild text sources");
    };
    try {
      await withOfflineStartup(assertBaseline);
    } finally {
      ListStore.resolveLocalListRecordsSync = original;
    }
  }
);

add_task(async function test_repair_rejected_cache_with_matching_hash() {
  await prepareFreshSources();
  disableCatalog();
  await ListStore.setCustomFiltersText(`||${PROFILE_HOST}^\n`);
  const descriptors = await service._getListDescriptors();
  const records = await service._preprocessListRecords(
    await service._readStoredLists(descriptors)
  );
  const stale = service._createEngine();
  stale.initFromLists(["||unrelated.example^"]);
  const bytes = new Uint8Array(stale.serialize());
  // Simulate a cache from 0.13.7: the DAT version follows the four magic bytes.
  bytes[4] = 9;
  await EngineCache.write({ serialize: () => bytes }, descriptors, records);
  Assert.ok(await EngineCache.matchesCurrentLists(descriptors, records));
  // Run startup verification, but not a subsequent list update that could
  // independently rewrite the cache and mask a failed repair.
  const initialize = service._initializeEngineWithRetry;
  const verify = Promise.withResolvers();
  service._initializeEngineWithRetry = () =>
    verify.promise.then(() => service._doInitializeEngineIfNeeded());
  const startup = service.init();
  try {
    await assertChannel(PROFILE_HOST, Cr.NS_ERROR_ABORT);
    verify.resolve();
    await startup;
    service._clearEngine();
    service._tryInitFromCacheSync();
    Assert.ok(
      service._engine,
      "The repaired cache loads without text fallback"
    );
    await assertChannel(PROFILE_HOST, Cr.NS_ERROR_ABORT);
    Assert.ok(await EngineCache.matchesCurrentLists(descriptors, records));
  } finally {
    verify.resolve();
    try {
      await startup;
    } finally {
      service.uninit();
      service._initializeEngineWithRetry = initialize;
    }
  }
});

add_task(async function test_no_selected_rules_reject_stale_warm_cache() {
  await prepareWarmCache();
  disableCatalog();
  await ListStore.setCustomFiltersText(
    "[Adblock Plus 2.0]\r\n  ! Comment\r\n\n" +
      "!#if env_chromium\n||startup-disabled.example^\n!#endif\n"
  );
  await withOfflineStartup(() => {
    const native = Cc["@waterfox.com/waterfox-blocker-engine;1"].createInstance(
      Ci.nsIWaterfoxBlockerEngine
    );
    Assert.ok(
      !native.ownsNetworkChannel(makeChannel(BUNDLED_HOST)),
      "A stale cache must not take ownership when no rules are selected"
    );
  });
});
