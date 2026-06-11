/* Any copyright is dedicated to the Public Domain.
 * http://creativecommons.org/publicdomain/zero/1.0/ */

const TEST_URL = `https://example.com${FIXTURE_DIRECTORY}file_early_scriptlet_injection.html`;
const RULES = `!#if env_firefox
example.com##+js(json-prune-fetch-response, adPlacements adSlots, , propsToMatch, case=player)
example.com##+js(xml-prune, Ad, , case=manifest)
example.com##+js(xml-prune, Interstitial, , case=manifest)
example.com##+js(trusted-edit-inbound-object, JSON.stringify, 0, [?.attestationRequest][?.context.client.userAgent*="channel"].context.client[?.clientName=="WEB"]+={"clientScreen":"CHANNEL"})
example.com###hide-target
example.com###procedural-target:remove()
!#else
example.com###keep
!#endif`;

add_setup(async function () {
  await setupBlocker([
    ["urlclassifier.enabled.mode", 0],
    ["waterfox.blocker.remoteResourcesEnabled", false],
    ["waterfox.blocker.earlyScriptletInjection.parserBlockTimeoutMs", 10000],
  ]);
});

async function publishPageRules() {
  const records = await blocker._preprocessListRecords([{ text: RULES }]);
  const { Resources } = ChromeUtils.importESModule(
    "resource:///modules/internal/Resources.sys.mjs"
  );
  publishNativeRules(
    records.map(record => record.text),
    await Resources.read(),
    Ci.nsIWaterfoxBlockerEngine.PERMISSION_TRUSTED_SCRIPTLETS
  );
}

async function checkPage(browser, filtered) {
  await SpecialPowers.spawn(browser, [filtered], async treated => {
    const win = content.wrappedJSObject;
    const visible = id =>
      content.getComputedStyle(content.document.getElementById(id)).display !==
      "none";
    Assert.equal(
      JSON.parse(win.__wfSerializedRequest).context.client.clientScreen,
      treated ? "CHANNEL" : undefined,
      "The first inline serialization sees the current scriptlet policy"
    );
    if (treated) {
      for (const name of ["scriptletGlobals", "safeSelf", "proxyApplyFn"]) {
        Assert.ok(!Object.hasOwn(win, name), `${name} stays private`);
      }
    }
    const manifest = await win.__wfManifest;
    Assert.ok(manifest.includes("<Content"), "The content period survives");
    for (const name of ["Ad", "Interstitial"]) {
      Assert.equal(
        manifest.includes(`<${name}`),
        !treated,
        `Overlapping XHR rules independently remove ${name}`
      );
    }
    const response = await win.__wfPlayerResponse;
    Assert.deepEqual(
      JSON.parse(JSON.stringify(response)),
      treated
        ? { video: "content" }
        : { adPlacements: [1], adSlots: [2], video: "content" },
      "The first inline fetch retains the actual content"
    );
    await ContentTaskUtils.waitForCondition(
      () =>
        visible("hide-target") === !treated &&
        !!content.document.getElementById("procedural-target") === !treated,
      "Both cosmetic and procedural targets follow the rule"
    );
    const details = content.document.getElementById("keep");
    Assert.ok(visible("keep"), "Unrelated content remains visible");
    details.querySelector("summary").click();
    Assert.ok(details.open, "Unrelated content can still be expanded");
  });
}

add_task(async function test_first_script_and_cosmetic_filtering() {
  await BrowserTestUtils.withNewTab(TEST_URL, browser =>
    checkPage(browser, false)
  );
  await publishPageRules();
  await BrowserTestUtils.withNewTab(TEST_URL, browser =>
    checkPage(browser, true)
  );
});

add_task(async function test_generic_selectors_on_non_ascii_class() {
  publishNativeRules([
    "##.реклама #hide-target",
    "##.реклама #keep",
    "example.com#@#.реклама #keep",
  ]);
  await BrowserTestUtils.withNewTab(TEST_URL, browser =>
    SpecialPowers.spawn(browser, [], async () => {
      const doc = content.document;
      const hidden = id =>
        content.getComputedStyle(doc.getElementById(id)).display === "none";
      doc.body.classList.add("реклама");
      await ContentTaskUtils.waitForCondition(
        () => hidden("hide-target"),
        "A newly added class triggers the generic selector"
      );
      Assert.ok(!hidden("keep"), "The site exception stays in effect");
    })
  );
});

add_task(async function test_late_engine_does_not_strand_parser() {
  await publishPageRules();
  await SpecialPowers.pushPrefEnv({
    set: [
      ["waterfox.blocker.earlyScriptletInjection.parserBlockTimeoutMs", 20],
    ],
  });
  const ready = blocker.whenEngineReady;
  let release;
  const pending = new Promise(resolve => {
    release = resolve;
  });
  blocker.whenEngineReady = () => pending;
  try {
    await BrowserTestUtils.withNewTab(TEST_URL, async browser => {
      await checkPage(browser, false);
      release();
      await SpecialPowers.spawn(browser, [], async () => {
        await ContentTaskUtils.waitForCondition(
          () =>
            content.getComputedStyle(
              content.document.getElementById("hide-target")
            ).display === "none",
          "The delayed engine filters the already loaded page"
        );
      });
    });
  } finally {
    release();
    blocker.whenEngineReady = ready;
    await SpecialPowers.popPrefEnv();
  }
});
