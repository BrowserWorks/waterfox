/* Any copyright is dedicated to the Public Domain.
 * http://creativecommons.org/publicdomain/zero/1.0/ */

const { RemoteResources } = ChromeUtils.importESModule(
  "resource:///modules/internal/RemoteResources.sys.mjs"
);
const { ListStore } = ChromeUtils.importESModule(
  "resource:///modules/internal/ListStore.sys.mjs"
);
const { readBoundedText } = ChromeUtils.importESModule(
  "resource:///modules/internal/ListUpdates.sys.mjs"
);
const SIGNED = "waterfox.blocker.signedResources";
const RS384 = {
  name: "RSASSA-PKCS1-v1_5",
  hash: "SHA-384",
  modulusLength: 4096,
  publicExponent: Uint8Array.of(1, 0, 1),
};
const ENABLED = "waterfox.blocker.remoteResourcesEnabled";
const defaults = Services.prefs.getDefaultBranch("");
const scripts = [
  {
    name: "trusted-demo.js",
    aliases: ["demo.js"],
    content: btoa("function demo(value) { return value; }"),
    kind: { mime: "application/javascript" },
  },
];
const redirects = [
  { name: "empty", kind: { mime: "text/plain" }, content: "" },
];
const etag = 'W/"v1"';
const headers = { ETag: etag, "Cache-Control": "public, max-age=21600" };
const scriptsPath = () => ListStore.remoteResourceFilePath("ubo-scriptlets");

add_setup(async function setup() {
  do_get_profile();
  const original = defaults.getBoolPref(SIGNED, true);
  const getKeys = RemoteResources.getManifestKeys;
  defaults.setBoolPref(SIGNED, false);
  Services.prefs.setBoolPref(ENABLED, true);
  registerCleanupFunction(() => {
    RemoteResources.getManifestKeys = getKeys;
    defaults.setBoolPref(SIGNED, original);
    Services.prefs.clearUserPref(SIGNED);
    Services.prefs.clearUserPref(ENABLED);
  });
});

function response(entries) {
  return new Response(JSON.stringify(entries), { headers });
}

add_task(async function test_limited_stream() {
  const bytes = new TextEncoder().encode("aé");
  await Assert.rejects(
    readBoundedText(new Response(bytes), 2, "test", true),
    /exceeds/
  );
  await Assert.rejects(
    readBoundedText(new Response(Uint8Array.of(255)), 2, "test", true),
    /decode|encoding|encoded/i
  );
  await Assert.rejects(
    readBoundedText(
      new Response("a", { headers: { "Content-Length": "3" } }),
      2,
      "test",
      true
    ),
    /exceeds/
  );
  Assert.equal(
    await readBoundedText(new Response(bytes), 3, "test", true),
    "aé"
  );
});

add_task(async function test_legacy_freshness_and_recovery() {
  const calls = [];
  const fetchImpl = async (url, options) => {
    const validator = options.headers.get("If-None-Match");
    calls.push([
      url,
      validator,
      options.redirect,
      options.credentials,
      !!options.signal,
    ]);
    if (validator) {
      return new Response(null, { status: 304, headers });
    }
    return response(url.endsWith("ubo-scriptlets.json") ? scripts : redirects);
  };
  Assert.ok(await RemoteResources.refresh(false, fetchImpl));
  Assert.equal(calls.length, 2);
  Assert.deepEqual(calls[0].slice(1), [null, "error", "omit", true]);
  Assert.equal((await RemoteResources.readMergedResources())[0].permission, 1);
  Assert.equal(RemoteResources.readMergedResourcesSync()[0].permission, 1);
  Assert.ok(!(await RemoteResources.refresh(false, fetchImpl)));
  Assert.equal(calls.length, 2, "Fresh bundles need no request");
  Assert.ok(!(await RemoteResources.refresh(true, fetchImpl)));
  Assert.deepEqual(
    calls.slice(2).map(c => c[1]),
    [etag, etag]
  );
  for (const corrupt of [false, true]) {
    if (corrupt) {
      await ListStore.writeText(scriptsPath(), "[]");
    } else {
      await IOUtils.remove(scriptsPath());
    }
    calls.length = 0;
    Assert.ok(await RemoteResources.refresh(false, fetchImpl));
    Assert.deepEqual(
      calls.map(c => c[1]),
      [etag, null],
      "Retry without a validator on a cache miss"
    );
    Assert.deepEqual(await ListStore.readJSON(scriptsPath()), scripts);
  }
});

add_task(async function test_bad_update_preserves_previous_bundle() {
  const entry = scripts[0];
  for (const invalid of [
    [],
    [null],
    [entry, entry],
    [{ ...entry, aliases: [entry.name] }],
    [{ ...entry, content: "!invalid" }],
    [{ ...entry, content: "/w==" }],
    [{ ...entry, aliases: [null] }],
    [{ ...entry, aliases: "demo.js" }],
    [{ ...entry, permission: -1 }],
    [{ ...entry, dependencies: ["missing.fn"] }],
    [
      { ...entry, name: "empty.js", aliases: [] },
      { ...entry, aliases: ["empty.js"] },
    ],
  ]) {
    const updated = await RemoteResources.refresh(true, url =>
      url.endsWith("ubo-scriptlets.json")
        ? response(invalid)
        : new Response(null, { status: 304, headers })
    );
    Assert.ok(!updated, "Reject invalid snapshot");
    Assert.deepEqual(await ListStore.readJSON(scriptsPath()), scripts);
  }
  const collision = { ...redirects[0], aliases: ["demo.js"] };
  Assert.ok(
    !(await RemoteResources.refresh(true, url =>
      url.endsWith("resources.json")
        ? response([collision])
        : new Response(null, { status: 304, headers })
    ))
  );
  Assert.deepEqual(
    await ListStore.readJSON(ListStore.remoteResourceFilePath("resources")),
    redirects
  );
});

add_task(async function test_signed_snapshot() {
  const pins = await RemoteResources.getManifestKeys();
  const primary = await crypto.subtle.importKey(
    "spki",
    Uint8Array.fromBase64(pins.azure),
    RS384,
    false,
    ["verify"]
  );
  Assert.equal(primary.algorithm.modulusLength, 4096);
  const pair = await crypto.subtle.generateKey(RS384, true, ["sign", "verify"]);
  const publicKey = new Uint8Array(
    await crypto.subtle.exportKey("spki", pair.publicKey)
  ).toBase64();
  const now = Date.now();
  const helper = {
    name: "helper.fn",
    kind: { mime: "application/javascript" },
    content: btoa("function helper() {}"),
  };
  const callable = {
    ...scripts[0],
    dependencies: [helper.name],
    permission: 1,
  };
  async function sign(overrides = {}) {
    const payload = JSON.stringify({
      version: 3,
      issuedAt: now,
      ublock: "a".repeat(40),
      brave: "b".repeat(40),
      scriptlets: [helper, callable],
      resources: redirects,
      ...overrides,
    });
    const signature = await crypto.subtle.sign(
      RS384,
      pair.privateKey,
      new TextEncoder().encode(payload)
    );
    return { payload, signature: new Uint8Array(signature).toBase64() };
  }
  const signed = await sign();
  const urls = [];
  const update = envelope =>
    RemoteResources.refresh(true, url => {
      urls.push(url);
      return response(envelope);
    });
  defaults.setBoolPref(SIGNED, true);
  Services.prefs.setBoolPref(SIGNED, false);
  Assert.ok(RemoteResources.requiresSignature, "A user pref cannot opt out");
  Assert.ok(
    !(await update(signed)),
    "The shipped pin rejects an unrelated key"
  );
  for (const invalid of [
    { azure: publicKey },
    { azure: "", yubikey: publicKey },
    { azure: publicKey, yubikey: publicKey },
    { azure: publicKey, yubikey: "AA==" },
    { azure: publicKey, yubikey: "", extra: true },
  ]) {
    RemoteResources.getManifestKeys = async () => invalid;
    Assert.ok(!(await update(signed)), "Reject the entire malformed keyring");
  }
  RemoteResources.getManifestKeys = async () => ({
    azure: publicKey,
    yubikey: "",
  });
  const path = ListStore.remoteResourceFilePath("manifest-v3");
  Assert.ok(await update(signed));
  RemoteResources.getManifestKeys = async () => ({
    azure: pins.azure,
    yubikey: publicKey,
  });
  Assert.ok(
    await update(signed),
    "An enrolled recovery key can sign independently"
  );
  Assert.equal(
    (await RemoteResources.readMergedResources())[0].kind.mime,
    "fn/javascript"
  );
  Assert.ok(
    !RemoteResources.readMergedResourcesSync().some(
      e => e.name === callable.name
    ),
    "Synchronous startup uses only packaged code"
  );
  for (const invalid of [
    { ...signed, payload: signed.payload + " " },
    { ...signed, extra: true },
    await sign({ extra: true, issuedAt: now + 1 }),
    await sign({ brave: "c".repeat(40) }),
    await sign({ version: 2 }),
    await sign({ issuedAt: now - 1000 }),
    await sign({ issuedAt: now + 24 * 60 * 60 * 1000 }),
    await sign({ ublock: "master" }),
    await sign({ resources: [] }),
    await sign({ resources: [callable] }),
    await sign({ scriptlets: [callable] }),
    await sign({
      scriptlets: [
        { ...helper, dependencies: [callable.name], permission: 1 },
        callable,
      ],
    }),
  ]) {
    Assert.ok(
      !(await update(invalid)),
      "Reject noncurrent or invalid signed data"
    );
    Assert.deepEqual(await ListStore.readJSON(path), signed);
  }
  const chain = Array.from({ length: 64 }, (_, i) => ({
    ...helper,
    name: `${i}.fn`,
    dependencies: i ? [`${i - 1}.fn`] : [],
  }));
  chain.push({ ...callable, dependencies: ["63.fn"] });
  for (const scriptlets of [chain, chain.toReversed()]) {
    Assert.ok(
      !(await update(await sign({ scriptlets, issuedAt: now + 1 }))),
      "Reject excessive dependency depth in either order"
    );
  }
  const newer = await sign({ issuedAt: now + 2 });
  const write = ListStore.writeJSON;
  try {
    ListStore.writeJSON = async () => {
      throw new Error("Metadata unavailable");
    };
    Assert.ok(await update(newer), "Installed bytes outlive metadata failure");
    Assert.deepEqual(await ListStore.readJSON(path), newer);
  } finally {
    ListStore.writeJSON = write;
  }
  await ListStore.writeJSON(path, { ...signed, signature: "AA==" });
  const fallback = await RemoteResources.readMergedResources();
  Assert.ok(fallback.some(e => e.name === "safe-self.fn"));
  Assert.ok(
    !fallback.some(e => e.name === callable.name),
    "No unsigned cache fallback"
  );
  Assert.ok(
    urls.every(
      url => url === "https://aus.waterfox.com/v3/blocker/manifest.json"
    )
  );
  Services.prefs.setBoolPref(ENABLED, false);
  const count = urls.length;
  Assert.ok(!(await update(signed)));
  Assert.equal(urls.length, count);
});

add_task(async function test_reconcile_without_a_download() {
  const { WaterfoxBlockerService } = ChromeUtils.importESModule(
    "resource:///modules/WaterfoxBlockerService.sys.mjs"
  );
  Services.prefs.setBoolPref(ENABLED, false);
  const initial = Cc["@waterfox.com/waterfox-blocker-engine;1"].createInstance(
    Ci.nsIWaterfoxBlockerEngine
  );
  initial.initFromLists(["example.org##+js(set-attr, a, b)"]);
  initial.useResources("[]");
  const service = Object.assign(Object.create(WaterfoxBlockerService), {
    _initialized: true,
    _engine: initial,
    _resourcePayload: "[]",
    isEnabled: () => true,
    _listUpdates: () => ({
      updateIfNeeded: async () => ({ anyUpdated: false }),
    }),
    _publishEngine(engine, payload) {
      this._engine = engine;
      this._resourcePayload = payload;
    },
  });
  await service._runListUpdatePass();
  const current = service._engine;
  Assert.notEqual(current, initial, "Switch to packaged resources offline");
  Assert.ok(
    JSON.parse(current.getCosmeticResources("https://example.org/"))
      .injected_script
  );
  await service._runListUpdatePass();
  Assert.equal(service._engine, current, "No replacement for identical bytes");
});

add_task(async function test_packaged_resource_permissions_and_dependencies() {
  const entries = await RemoteResources.readMergedResources();
  const resources = JSON.stringify(entries);
  const engine = Cc["@waterfox.com/waterfox-blocker-engine;1"].createInstance(
    Ci.nsIWaterfoxBlockerEngine
  );
  engine.initFromListsWithPermissions(
    [
      "example.org##+js(rpnt, script, untrusted)\nexample.org##+js(prevent-clipboard-write, denied)",
      "example.org##+js(rpnt, script, trusted)\nexample.org##+js(set-attr, first)\nexample.org##+js(set-attr, second, b,c,d,e,f,g,h,i,tenth)",
    ],
    [0, 1]
  );
  engine.useResources(resources);
  const output = () =>
    JSON.parse(engine.getCosmeticResources("https://example.org/"))
      .injected_script;
  const script = output();
  Assert.equal(
    script.split("function safeSelf(").length,
    2,
    "Shared helper emitted once"
  );
  Assert.ok(script.includes('"trusted"') && script.includes('"tenth"'));
  Assert.ok(!script.includes('"untrusted"') && !script.includes('"denied"'));
  Assert.throws(
    () => engine.useResources(JSON.stringify([scripts[0], scripts[0]])),
    error => error.result === Cr.NS_ERROR_INVALID_ARG
  );
  Assert.ok(
    output().includes('"tenth"'),
    "Native validation does not install a partial set"
  );
});
