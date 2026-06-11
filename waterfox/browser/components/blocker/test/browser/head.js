/* Any copyright is dedicated to the Public Domain.
 * http://creativecommons.org/publicdomain/zero/1.0/ */

const { WaterfoxBlockerService: blocker } = ChromeUtils.importESModule(
  "resource:///modules/WaterfoxBlockerService.sys.mjs"
);
const FIXTURE_DIRECTORY =
  "/browser/waterfox/browser/components/blocker/test/browser/";

function publishNativeRules(
  rules = ["||unrelated.example^"],
  resources = "[]",
  permissionMask = 0
) {
  const engine = Cc["@waterfox.com/waterfox-blocker-engine;1"].createInstance(
    Ci.nsIWaterfoxBlockerEngine
  );
  engine.initFromListsWithPermissions([rules.join("\n")], [permissionMask]);
  engine.useResources(resources);
  blocker._publishEngine(engine, resources);
  return engine;
}

async function setupBlocker(extraPrefs = []) {
  const initialize = blocker._initializeEngineWithRetry;
  const original = blocker._engine?.serialize();
  const resources = blocker._resourcePayload;
  blocker._initializeEngineWithRetry = async () => {};
  registerCleanupFunction(async () => {
    try {
      await SpecialPowers.popPrefEnv();
      blocker._clearTopLevelNavigationState();
      blocker._clearEngine();
      if (original) {
        const engine = Cc[
          "@waterfox.com/waterfox-blocker-engine;1"
        ].createInstance(Ci.nsIWaterfoxBlockerEngine);
        engine.initFromCache(original);
        engine.useResources(resources);
        blocker._publishEngine(engine, resources);
      }
    } finally {
      blocker._initializeEngineWithRetry = initialize;
    }
  });
  await SpecialPowers.pushPrefEnv({
    set: [
      ["waterfox.blocker.enabled", true],
      ["waterfox.blocker.allowSearchPartnerAds", false],
      ["waterfox.blocker.domainExceptions", "{}"],
      ...extraPrefs,
    ],
  });
  await blocker.init();
  return publishNativeRules();
}

async function contentFetch(browser, url) {
  return SpecialPowers.spawn(browser, [url], async target => {
    try {
      const response = await content.fetch(target);
      return { success: response.ok, text: await response.text() };
    } catch (error) {
      return { success: false, name: error.name };
    }
  });
}

async function serverHits(url) {
  const query = new URL(url);
  query.searchParams.set("case", "hits");
  return (await fetch(query.href)).json();
}
