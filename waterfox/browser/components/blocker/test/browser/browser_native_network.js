/* Any copyright is dedicated to the Public Domain.
 * http://creativecommons.org/publicdomain/zero/1.0/ */

const FIXTURE_PATH = `${FIXTURE_DIRECTORY}file_native_blocker.sjs`;
const PUBLISHER_URL = `https://example.org${FIXTURE_PATH}?case=publisher`;
const AD_URL = `https://example.com${FIXTURE_PATH}`;

add_setup(async function () {
  await setupBlocker([["urlclassifier.enabled.mode", 0]]);
});

add_task(async function test_native_memory_cache_policy() {
  publishNativeRules(["||unrelated.example^"]);
  await BrowserTestUtils.withNewTab(PUBLISHER_URL, async browser => {
    const browserId = browser.browsingContext.top.browserId;
    blocker.resetBlockedCount(browserId);
    const url = `${AD_URL}?case=script&token=${Date.now()}`;
    const loadScript = () =>
      SpecialPowers.spawn(browser, [url], async source => {
        content.wrappedJSObject.nativeAdScriptRan = false;
        const script = content.document.createElement("script");
        const status = new Promise(resolve => {
          script.onload = () => resolve("load");
          script.onerror = () => resolve("error");
        });
        script.src = source;
        content.document.body.append(script);
        return {
          status: await status,
          ran: !!content.wrappedJSObject.nativeAdScriptRan,
        };
      });
    Assert.deepEqual(await loadScript(), { status: "load", ran: true });
    Assert.deepEqual(await loadScript(), { status: "load", ran: true });
    Assert.equal(
      await serverHits(url),
      1,
      "The control can execute from cache"
    );
    publishNativeRules(["||example.com^$script,important"]);
    Assert.deepEqual(
      await loadScript(),
      { status: "error", ran: false },
      "Native synchronous policy rejects an already cached script"
    );
    Assert.equal(
      await serverHits(url),
      1,
      "The cached rejection does not depend on another origin request"
    );
    Assert.equal(blocker.getBlockedCount(browserId), 1);
  });
});
