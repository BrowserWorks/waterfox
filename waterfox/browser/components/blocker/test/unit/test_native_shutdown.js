/* Any copyright is dedicated to the Public Domain.
 * http://creativecommons.org/publicdomain/zero/1.0/ */

const { NetUtil } = ChromeUtils.importESModule(
  "resource://gre/modules/NetUtil.sys.mjs"
);

add_task(
  async function test_shutdown_drains_pending_channel_without_blocking() {
    do_get_profile();
    Services.prefs.setBoolPref("waterfox.blocker.enabled", true);
    const engine = Cc["@waterfox.com/waterfox-blocker-engine;1"].createInstance(
      Ci.nsIWaterfoxBlockerEngine
    );
    engine.initFromLists(["||ads.example^$important"]);
    engine.useResources("[]");
    engine.publish();
    let actions = 0;
    engine.setNetworkBridge({
      QueryInterface: ChromeUtils.generateQI([
        "nsIContentClassifierAdBlockingBridge",
      ]),
      onAdBlockingAction() {
        actions++;
      },
      filterAdBlockingResponse() {},
    });
    const browser = Services.appShell.createWindowlessBrowser(false);
    const system = Services.scriptSecurityManager.getSystemPrincipal();
    browser.docShell.createAboutBlankDocumentViewer(system, system);
    browser.docShell.browsingContext.browserId = 42;
    registerCleanupFunction(() => {
      browser.close();
      engine.setNetworkBridge(null);
      Services.prefs.setBoolPref("waterfox.blocker.enabled", false);
    });

    const principal = Services.scriptSecurityManager.createContentPrincipal(
      Services.io.newURI("https://publisher.example/"),
      {}
    );
    function makeChannel() {
      const channel = NetUtil.newChannel({
        uri: "https://ads.example/ad.js",
        loadingPrincipal: principal,
        triggeringPrincipal: principal,
        securityFlags:
          Ci.nsILoadInfo.SEC_ALLOW_CROSS_ORIGIN_SEC_CONTEXT_IS_NULL,
        contentPolicyType: Ci.nsIContentPolicy.TYPE_SCRIPT,
      }).QueryInterface(Ci.nsIHttpChannel);
      channel.loadInfo.associatedBrowsingContextID =
        browser.docShell.browsingContext.id;
      return channel;
    }

    const control = makeChannel();
    await new Promise(resolve => engine.checkChannel(control, resolve));
    Assert.equal(
      control.status,
      Cr.NS_ERROR_ABORT,
      "The active rule cancels the control"
    );
    Assert.equal(actions, 1, "The control produced one ad action");

    const channel = makeChannel();
    let calls = 0;
    const pending = new Promise(resolve => {
      engine.checkChannel(channel, status => {
        calls++;
        resolve(status);
      });
    });
    Assert.equal(calls, 0, "Classification is outstanding at shutdown");
    engine.classifierService
      .QueryInterface(Ci.nsIAsyncShutdownBlocker)
      .blockShutdown(null);
    Assert.equal(
      await pending,
      Cr.NS_OK,
      "Shutdown completes the accepted check"
    );
    Assert.equal(calls, 1);
    Assert.equal(
      channel.status,
      Cr.NS_OK,
      "Shutdown does not cancel the channel"
    );
    Assert.equal(actions, 1, "Shutdown does not report another ad action");
  }
);
