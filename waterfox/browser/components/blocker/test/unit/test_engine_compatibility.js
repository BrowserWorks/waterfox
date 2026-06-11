/* Any copyright is dedicated to the Public Domain.
 * http://creativecommons.org/publicdomain/zero/1.0/ */

const { EngineCache } = ChromeUtils.importESModule(
  "resource:///modules/internal/EngineCache.sys.mjs"
);
const { ListCatalog } = ChromeUtils.importESModule(
  "resource:///modules/internal/ListCatalog.sys.mjs"
);
const { ListStore } = ChromeUtils.importESModule(
  "resource:///modules/internal/ListStore.sys.mjs"
);
const { WaterfoxBlockerService: service } = ChromeUtils.importESModule(
  "resource:///modules/WaterfoxBlockerService.sys.mjs"
);

const TEST_RESOURCES = JSON.stringify([
  {
    name: "gated.js",
    aliases: ["short.js"],
    kind: { mime: "application/javascript" },
    content: btoa('gated("{{1}}");'),
    permission: 1,
  },
  {
    name: "plain.js",
    kind: { mime: "application/javascript" },
    content: btoa("plain();"),
  },
]);

add_setup(function setupProfile() {
  do_get_profile();
  registerCleanupFunction(() => {
    Services.prefs.clearUserPref("waterfox.blocker.enabledLists");
    Services.prefs.clearUserPref("waterfox.blocker.filterListUrls");
  });
});

function createEngine() {
  return Cc["@waterfox.com/waterfox-blocker-engine;1"].createInstance(
    Ci.nsIWaterfoxBlockerEngine
  );
}

function compileAndReload(lists, permissionMasks = null) {
  const compiled = createEngine();
  if (permissionMasks) {
    compiled.initFromListsWithPermissions(lists, permissionMasks);
  } else {
    compiled.initFromLists(lists);
  }
  const reloaded = createEngine();
  reloaded.initFromCache(compiled.serialize());
  return [
    ["compiled", compiled],
    ["reloaded", reloaded],
    ["cloned", reloaded.cloneRules()],
  ];
}

function hiddenSelectors(engine, classes, ids, exceptions = []) {
  return JSON.parse(
    engine.getHiddenClassIdSelectors(
      JSON.stringify(classes),
      JSON.stringify(ids),
      JSON.stringify(exceptions)
    )
  );
}

add_task(function test_popup_filters_and_hostname_boundaries() {
  const lists = [
    "[Adblock Plus 2.0]\r\n! Comment\r\n||ads.example/ad$popup,from=publisher.example,third-party",
    "@@||ads.example/ad-ok$popup",
  ];
  for (const [phase, engine] of compileAndReload(lists)) {
    function check(host, type, path = "ad", source = "news.publisher.example") {
      return JSON.parse(
        engine.checkRequestDetailed(
          `https://${host}/${path}`,
          source,
          host,
          type,
          "GET",
          true
        )
      );
    }
    const host = "badads.example.ads.example";
    Assert.ok(check(host, "popup").matched, `${phase}: later hostname anchor`);
    Assert.ok(!check("badads.example", "popup").matched, `${phase}: non-label`);
    Assert.ok(!check(host, "document").matched, `${phase}: ordinary document`);
    Assert.ok(!check(host, "script").matched, `${phase}: subresource`);
    Assert.ok(
      !check(host, "popup", "ad", "other.example").matched,
      `${phase}: different source`
    );
    const allowed = check(host, "popup", "ad-ok");
    Assert.ok(
      allowed.exception && !allowed.matched,
      `${phase}: popup exception`
    );
  }
});

add_task(function test_reject_lists_without_rules() {
  const engine = createEngine();
  Assert.throws(
    () => engine.initFromLists(["[Adblock Plus 2.0]\r\n  ! Comment\r\n"]),
    error => error.result === Cr.NS_ERROR_INVALID_ARG,
    "Headers and comments alone do not make an engine"
  );
});

add_task(function test_rules_after_list_headers() {
  for (const separator of ["\n", "\r\n"]) {
    const list = [
      "[Adblock Plus 2.0]",
      "  ! Comment",
      "example.org##+js(plain)",
    ];
    const engine = createEngine();
    engine.initFromListsWithPermissions([list.join(separator)], [0]);
    Assert.ok(injectedScript(engine).includes("plain();"));
  }
});

add_task(function test_reject_mismatched_permission_masks() {
  const engine = createEngine();
  const lists = ["||ads.example^", "example.org##+js(gated, test)"];
  for (const masks of [[], [1], [1, 0, 1]]) {
    Assert.throws(
      () => engine.initFromListsWithPermissions(lists, masks),
      error => error.result === Cr.NS_ERROR_INVALID_ARG,
      `Reject ${masks.length} masks for two lists`
    );
  }
});

function injectedScript(engine) {
  engine.useResources(TEST_RESOURCES);
  return JSON.parse(engine.getCosmeticResources("https://example.org/"))
    .injected_script;
}

add_task(function test_scriptlet_permissions_across_cache_and_clone() {
  const lists = [
    [
      "example.org##+js(gated, denied-name)",
      "example.org##+js(short, denied-alias)",
      "example.org##+js(plain)",
    ].join("\n"),
    "example.org##+js(gated, by-name)\nexample.org##+js(short, by-alias)",
    "example.org##+js(short, denied-other-bit)",
  ];
  for (const masks of [null, [0, 1, 2]]) {
    for (const [phase, engine] of compileAndReload(lists, masks)) {
      const label = `${phase}, ${masks ? "explicit masks" : "legacy"}`;
      const script = injectedScript(engine);
      Assert.ok(script.includes("plain();"), `${label}: ordinary scriptlet`);
      Assert.ok(!script.includes("denied"), `${label}: no permission leakage`);
      for (const arg of ["by-name", "by-alias"]) {
        Assert.equal(
          script.includes(`gated("${arg}")`),
          !!masks,
          `${label}: ${arg} requires bit 1`
        );
      }
    }
  }
});

add_task(function test_masked_lists_share_network_rules() {
  const lists = [
    [
      "||ads.example^$script",
      "||disabled.example^$script",
      "||redirect.example^$script,redirect=plain.js",
    ].join("\n"),
    "@@||ads.example/ok.js$script\n||disabled.example^$script,badfilter",
  ];
  for (const [phase, engine] of compileAndReload(lists, [0, 1])) {
    engine.useResources(TEST_RESOURCES);
    function check(host, path = "ad.js") {
      return JSON.parse(
        engine.checkRequestDetailed(
          `https://${host}/${path}`,
          "publisher.example",
          host,
          "script",
          "GET",
          true
        )
      );
    }
    Assert.ok(check("ads.example").matched, `${phase}: ordinary block`);
    const allowed = check("ads.example", "ok.js");
    Assert.ok(allowed.exception && !allowed.matched, `${phase}: exception`);
    Assert.ok(!check("disabled.example").matched, `${phase}: badfilter`);
    Assert.ok(check("redirect.example").redirect, `${phase}: public redirect`);
  }
});

add_task(function test_clone_rules_has_independent_resources() {
  const source = createEngine();
  source.initFromLists(["||ads.example^$script,redirect=stub.js"]);
  source.useResources(
    JSON.stringify([
      {
        name: "stub.js",
        kind: { mime: "application/javascript" },
        content: "Ow==",
      },
    ])
  );
  const clone = source.cloneRules();
  clone.useResources("[]");
  function check(engine) {
    return JSON.parse(
      engine.checkRequestDetailed(
        "https://ads.example/ad.js",
        "publisher.example",
        "ads.example",
        "script",
        "GET",
        true
      )
    );
  }
  Assert.ok(check(source).redirect, "The original redirect remains active");
  const result = check(clone);
  Assert.ok(result.matched, "The copy retains the blocking rule");
  Assert.equal(result.redirect, "", "The copy has its own resources");
});

add_task(function test_cosmetic_selectors_preserve_utf8() {
  const selector = ".реклама .ad";
  const lists = [`##${selector}\nexample.org#@#${selector}`];
  for (const [phase, engine] of compileAndReload(lists)) {
    const classes = ["реклама"];
    const { exceptions } = JSON.parse(
      engine.getCosmeticResources("https://example.org/")
    );
    Assert.deepEqual(exceptions, [selector], `${phase}: site exception`);
    Assert.deepEqual(
      hiddenSelectors(engine, classes, []),
      [selector],
      `${phase}: non-ASCII class name`
    );
    Assert.deepEqual(
      hiddenSelectors(engine, classes, [], exceptions),
      [],
      `${phase}: the exception suppresses the generic selector`
    );
  }
});

add_task(function test_complex_cosmetic_selectors_survive_index_growth() {
  // The third key triggers a resize of each generic selector index.
  const keys = ["k0", "k1", "k2"];
  const lists = [
    keys.map(key => `##.${key} .ad`).join("\n"),
    keys.map(key => `###${key} .ad`).join("\n"),
  ];
  for (const [phase, engine] of compileAndReload(lists)) {
    for (const key of keys) {
      Assert.deepEqual(
        hiddenSelectors(engine, [key], []),
        [`.${key} .ad`],
        `${phase}: class ${key}`
      );
      Assert.deepEqual(
        hiddenSelectors(engine, [], [key]),
        [`#${key} .ad`],
        `${phase}: ID ${key}`
      );
    }
  }
});

function selectLists(ids, urls = []) {
  const entries = ListCatalog.loadCatalogSync();
  Services.prefs.setStringPref(
    "waterfox.blocker.enabledLists",
    JSON.stringify(
      Object.fromEntries(entries.map(({ id }) => [id, ids.includes(id)]))
    )
  );
  Services.prefs.setStringPref(
    "waterfox.blocker.filterListUrls",
    JSON.stringify(urls)
  );
  return ListCatalog.getListDescriptorsSync();
}

add_task(async function test_list_permissions_follow_provenance() {
  const id = "core-ublock-quick-fixes";
  const [source] = ListCatalog.loadCatalogSync().find(e => e.id === id).sources;
  const descriptors = selectLists([id, "peter-lowe-adservers"], [source.url]);
  Assert.deepEqual(await ListCatalog.getListDescriptors(), descriptors);
  const subscription = ListCatalog.customListFilename(source.url);
  await ListStore.ensureListsDir();
  await ListStore.writeText(
    ListStore.listPath(subscription),
    "example.org##+js(short, subscription)\nexample.org##+js(plain)"
  );
  await ListStore.writeJSON(ListStore.listsMetadataPath(), {
    lists: [{ url: source.url, filename: subscription, permissionMask: 1 }],
  });
  await ListStore.setCustomFiltersText("example.org##+js(gated, local)");

  for (const { complete, listRecords } of [
    ListStore.resolveLocalListRecordsSync(descriptors),
    await ListStore.resolveLocalListRecords(descriptors),
  ]) {
    Assert.ok(complete);
    const records = ListStore.withWaterfoxUnbreakRecordSync(listRecords);
    Assert.deepEqual(
      records.map(record => [record.filename, record.permissionMask]),
      [
        [source.filename, 1],
        ["peter-lowe-adservers.txt", 0],
        [subscription, 0],
        [ListCatalog.customFiltersDescriptor().filename, 1],
        ["waterfox-unbreak.txt", 1],
      ],
      "Only designated bundled sources and local edits are trusted"
    );
  }

  await ListStore.writeText(
    ListStore.listPath(source.filename),
    "example.org##+js(short, curated)"
  );
  await ListStore.writeText(
    ListStore.listPath("peter-lowe-adservers.txt"),
    "! Empty after preprocessing"
  );
  for (const stored of [
    ListStore.readStoredListsSync(descriptors),
    await ListStore.readStoredLists(descriptors),
  ]) {
    const records = await service._preprocessListRecords(stored);
    const engine = service._createEngineFromListRecords(records);
    const script = injectedScript(engine);
    Assert.ok(script.includes("curated"), "Stored catalog updates keep trust");
    Assert.ok(script.includes("local"), "Local edits keep their mask");
    Assert.ok(script.includes("plain();"), "Subscription rules still apply");
    Assert.ok(!script.includes("subscription"), "A shared URL grants nothing");
  }
});

add_task(async function test_engine_cache_checks_permissions() {
  const descriptors = selectLists([]);
  const records = await service._preprocessListRecords([
    { ...descriptors[0], text: "example.org##+js(gated, local)" },
  ]);
  const engine = service._createEngineFromListRecords(records);
  await EngineCache.write(engine, descriptors, records);
  Assert.ok(EngineCache.readSync()?.length);
  Assert.ok(await EngineCache.matchesCurrentLists(descriptors, records));

  const changed = [{ ...records[0], permissionMask: 0 }, records[1]];
  Assert.ok(
    !(await EngineCache.matchesCurrentLists(descriptors, changed)),
    "Changing only a rule source's permissions invalidates the cache"
  );
  const policy = [{ ...descriptors[0], permissionMask: 0 }];
  Assert.ok(!(await EngineCache.matchesCurrentLists(policy, records)));

  const metaPath = ListStore.profilePath(
    `cache-meta.${Services.appinfo.appBuildID}.json`
  );
  const { listsHash } = await IOUtils.readJSON(metaPath);
  await IOUtils.writeJSON(metaPath, { listsHash });
  Assert.equal(EngineCache.readSync(), null, "Startup rejects old caches");
  Assert.ok(!(await EngineCache.matchesCurrentLists(descriptors, records)));

  await EngineCache.write(
    service._createEngineFromListRecords(changed),
    policy,
    changed
  );
  Assert.ok(await EngineCache.matchesCurrentLists(policy, changed));
  Assert.equal(EngineCache.readSync(), null, "Startup checks current masks");
});

add_task(function test_to_drops_public_suffix_across_cache_reload() {
  const lists = [
    "/ad.js$script,to=co.uk|example.co.uk\n@@/ad.js$script,to=allowed.example.co.uk",
  ];
  for (const [phase, engine] of compileAndReload(lists)) {
    for (const [host, blocked, excepted] of [
      ["cdn.example.co.uk", true, false],
      ["other.co.uk", false, false],
      ["allowed.example.co.uk", false, true],
    ]) {
      const result = JSON.parse(
        engine.checkRequestDetailed(
          `https://${host}/ad.js`,
          "publisher.example",
          host,
          "script",
          "GET",
          true
        )
      );
      Assert.equal(result.matched, blocked, `${phase}: block for ${host}`);
      Assert.equal(
        result.exception,
        excepted,
        `${phase}: exception for ${host}`
      );
    }
  }
});
