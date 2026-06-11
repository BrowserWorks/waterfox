/* Any copyright is dedicated to the Public Domain.
 * http://creativecommons.org/publicdomain/zero/1.0/ */

const { WaterfoxBlockerService: service } = ChromeUtils.importESModule(
  "resource:///modules/WaterfoxBlockerService.sys.mjs"
);
const { Resources } = ChromeUtils.importESModule(
  "resource:///modules/internal/Resources.sys.mjs"
);
const { NetUtil } = ChromeUtils.importESModule(
  "resource://gre/modules/NetUtil.sys.mjs"
);

function makeEngine(rule) {
  const engine = Cc["@waterfox.com/waterfox-blocker-engine;1"].createInstance(
    Ci.nsIWaterfoxBlockerEngine
  );
  engine.initFromLists([rule]);
  return engine;
}

async function assertOldRuleBlocks(message) {
  const principal = Services.scriptSecurityManager.createContentPrincipal(
    Services.io.newURI("https://publisher.example/"),
    {}
  );
  const channel = NetUtil.newChannel({
    uri: "https://ads.example/ad.js",
    loadingPrincipal: principal,
    triggeringPrincipal: principal,
    securityFlags: Ci.nsILoadInfo.SEC_ALLOW_CROSS_ORIGIN_SEC_CONTEXT_IS_NULL,
    contentPolicyType: Ci.nsIContentPolicy.TYPE_SCRIPT,
  }).QueryInterface(Ci.nsIHttpChannel);
  const status = await new Promise(resolve =>
    service._engine.checkChannel(channel, resolve)
  );
  Assert.equal(status, Cr.NS_OK);
  Assert.equal(channel.status, Cr.NS_ERROR_ABORT, message);
}

add_task(async function test_resource_failure_keeps_old_rule_active() {
  do_get_profile();
  const originalLoad = Resources.load;
  Services.prefs.setBoolPref("waterfox.blocker.enabled", true);
  try {
    const previous = makeEngine("||ads.example^$important");
    previous.useResources("[]");
    previous.setNetworkBridge(service);
    service._publishEngine(previous, "[]");

    const resources = Promise.withResolvers();
    Resources.load = () => resources.promise;
    const preparing = service._prepareAndPublishEngine(
      makeEngine("||next.example^"),
      service._initGeneration
    );
    await assertOldRuleBlocks(
      "Pending resources do not interrupt active protection"
    );
    resources.reject(new Error("Resources unavailable"));
    await Assert.rejects(preparing, /Resources unavailable/);
    await assertOldRuleBlocks(
      "A failed replacement leaves the old rule in force"
    );
  } finally {
    Resources.load = originalLoad;
    service._clearEngine();
    service.uninit();
    Services.prefs.setBoolPref("waterfox.blocker.enabled", false);
  }
});
