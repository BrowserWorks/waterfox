/* Any copyright is dedicated to the Public Domain.
 * http://creativecommons.org/publicdomain/zero/1.0/ */

const { WaterfoxBlockerService: service } = ChromeUtils.importESModule(
  "resource:///modules/WaterfoxBlockerService.sys.mjs"
);
const { NetUtil } = ChromeUtils.importESModule(
  "resource://gre/modules/NetUtil.sys.mjs"
);
const { Resources } = ChromeUtils.importESModule(
  "resource:///modules/internal/Resources.sys.mjs"
);
const ENABLED_PREF = "waterfox.blocker.enabled";
const BROWSER_ID = 42;
let browser;

function createBrowser() {
  const window = Services.appShell.createWindowlessBrowser(false);
  const principal = Services.scriptSecurityManager.getSystemPrincipal();
  window.docShell.createAboutBlankDocumentViewer(principal, principal);
  window.docShell.browsingContext.browserId = BROWSER_ID;
  return window;
}

function publish(rule, resources = "[]") {
  const engine = Cc["@waterfox.com/waterfox-blocker-engine;1"].createInstance(
    Ci.nsIWaterfoxBlockerEngine
  );
  engine.initFromLists([rule]);
  engine.useResources(resources);
  service._publishEngine(engine, resources);
  return engine;
}

function makeChannel() {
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
  channel.loadInfo.associatedBrowsingContextID =
    browser.docShell.browsingContext.id;
  return channel;
}

async function nativeChannelCheck(engine, channel) {
  const status = await new Promise(resolve =>
    engine.checkChannel(channel, resolve)
  );
  Assert.equal(status, Cr.NS_OK, "Channel classification completed");
}

add_setup(async function setup() {
  do_get_profile();
  Services.prefs.setBoolPref(ENABLED_PREF, false);
  const originalInitialize = service._initializeEngineWithRetry;
  const originalStartup = service._ensureStartupEngineSync;
  service._initializeEngineWithRetry = async () => {};
  service._ensureStartupEngineSync = () => {};
  browser = createBrowser();
  registerCleanupFunction(() => {
    Services.prefs.setBoolPref(ENABLED_PREF, false);
    service.uninit();
    service._initializeEngineWithRetry = originalInitialize;
    service._ensureStartupEngineSync = originalStartup;
    browser.close();
  });
  await service.init();
  Services.prefs.setBoolPref(ENABLED_PREF, true);
  service._rememberTopLevelHost(BROWSER_ID, "publisher.example");
});

add_task(async function test_native_pending_publication_and_unpublish() {
  const engine = publish("||unrelated.example^");
  const control = makeChannel();
  await nativeChannelCheck(engine, control);
  Assert.equal(control.status, Cr.NS_OK, "The original rule allows this load");

  const channel = makeChannel();
  const pending = nativeChannelCheck(engine, channel);
  const replacement = publish("||ads.example^$important");
  await pending;
  Assert.equal(
    channel.status,
    Cr.NS_ERROR_ABORT,
    "The replacement blocks the pending load"
  );

  const before = service.getBlockedCount(BROWSER_ID);
  const nextDocument = createBrowser();
  try {
    const moved = makeChannel();
    const checking = nativeChannelCheck(replacement, moved);
    moved.loadInfo.associatedBrowsingContextID =
      nextDocument.docShell.browsingContext.id;
    await checking;
    Assert.equal(
      service.getBlockedCount(BROWSER_ID),
      before,
      "The next document is not charged for stale work"
    );
    Assert.equal(
      moved.status,
      Cr.NS_BINDING_ABORTED,
      "The pending check lost its document"
    );
  } finally {
    nextDocument.close();
  }

  const retired = makeChannel();
  const retiring = nativeChannelCheck(replacement, retired);
  service._clearEngine();
  await retiring;
  Assert.equal(
    retired.status,
    Cr.NS_OK,
    "An unpublished rule cannot cancel a pending load"
  );
});

add_task(async function test_site_allowance_invalidates_deferred_redirect() {
  const resources = await Resources.read();
  const engine = publish("||ads.example^$script,redirect=noop.js", resources);
  const before = service.getBlockedCount(BROWSER_ID);
  const control = makeChannel();
  await nativeChannelCheck(engine, control);
  Services.obs.notifyObservers(control, "http-on-modify-request");
  Assert.ok(
    control.loadInfo.allowInsecureRedirectToDataURI,
    "The current rule redirects"
  );
  Assert.equal(service.getBlockedCount(BROWSER_ID), before + 1);

  const channel = makeChannel();
  await nativeChannelCheck(engine, channel);
  Assert.ok(
    channel
      .QueryInterface(Ci.nsIPropertyBag2)
      .getPropertyAsACString("waterfox.adblocking.pendingRedirect"),
    "A redirect is staged before the site allowance changes"
  );
  service.allowSiteForSession("publisher.example");
  try {
    Services.obs.notifyObservers(channel, "http-on-modify-request");
    Assert.equal(
      channel.status,
      Cr.NS_OK,
      "The newly allowed load is not cancelled"
    );
    Assert.ok(
      !channel.loadInfo.allowInsecureRedirectToDataURI,
      "The staged redirect is not applied"
    );
    Assert.equal(
      service.getBlockedCount(BROWSER_ID),
      before + 1,
      "The allowed load is not counted"
    );
  } finally {
    service.removeSiteException("publisher.example");
  }
});
