/* Any copyright is dedicated to the Public Domain.
 * http://creativecommons.org/publicdomain/zero/1.0/ */

const FIXTURE_PATH = `${FIXTURE_DIRECTORY}file_native_scheduling.sjs`;
const PUBLISHER_URL = `https://example.org${FIXTURE_PATH}?case=publisher`;
const FIRST_PARTY_URL = `https://example.com${FIXTURE_PATH}?case=publisher`;
const LISTS_LOADED_TOPIC = "test-content-classifier-filter-lists-loaded";
const RUN_ID = Services.uuid.generateUUID().toString();
let sequence = 0;
let resources;

function fixtureUrl(kind, host = "example.com") {
  const url = new URL(`https://${host}${FIXTURE_PATH}`);
  url.searchParams.set("case", kind);
  url.searchParams.set("token", `${RUN_ID}-${sequence++}`);
  return url.href;
}

async function loadScript(browser, url) {
  return SpecialPowers.spawn(browser, [url], async source => {
    const win = content.wrappedJSObject;
    win.google_ad_status = 0;
    win.nativeSchedulingExecutions = 0;
    const script = content.document.createElement("script");
    const result = new Promise(resolve => {
      script.onload = () => resolve("load");
      script.onerror = () => resolve("error");
    });
    script.src = source;
    content.document.body.append(script);
    return [await result, win.nativeSchedulingExecutions, win.google_ad_status];
  });
}

add_setup(async function () {
  await setupBlocker([
    ["urlclassifier.enabled.mode", 1],
    ["privacy.trackingprotection.enabled", true],
    ["privacy.trackingprotection.defer_annotation.enabled", false],
    ["privacy.trackingprotection.content.testing", true],
    ["privacy.trackingprotection.content.protection.enabled", false],
    ["privacy.trackingprotection.content.annotation.enabled", false],
    ["privacy.trackingprotection.content.protection.engines", ""],
    ["privacy.trackingprotection.content.protection.engines.pbmode", ""],
    ["privacy.trackingprotection.content.annotation.engines", ""],
    ["privacy.trackingprotection.content.annotation.engines.pbmode", ""],
    ["privacy.trackingprotection.content.protection.test_list_urls", ""],
    ["privacy.trackingprotection.content.annotation.test_list_urls", ""],
  ]);
  resources = await (
    await fetch("resource://waterfox/blocker/assets/resources/resources.json")
  ).text();
});

add_task(async function test_etp_owns_overlapping_redirect() {
  const url = fixtureUrl("script");
  const rule = `|${url}|$script,method=GET,redirect=doubleclick_instream_ad_status.js`;
  const engine = publishNativeRules([rule], resources);
  await SpecialPowers.pushPrefEnv({
    set: [
      ["privacy.trackingprotection.content.protection.enabled", true],
      ["privacy.trackingprotection.content.protection.engines", "test_block"],
      [
        "privacy.trackingprotection.content.protection.test_list_urls",
        fixtureUrl("etp-list", "example.org"),
      ],
    ],
  });
  try {
    const loaded = TestUtils.topicObserved(LISTS_LOADED_TOPIC);
    engine.classifierService.onListsChanged(["test_block"], []);
    await loaded;
    await BrowserTestUtils.withNewTab(FIRST_PARTY_URL, async browser => {
      Assert.deepEqual(
        await loadScript(browser, fixtureUrl("script")),
        ["load", 1, 0],
        "The untreated original executes"
      );
      const id = browser.browsingContext.top.browserId;
      blocker.resetBlockedCount(id);
      Assert.deepEqual(
        await loadScript(browser, url),
        ["load", 0, 1],
        "The packaged Waterfox replacement executes instead of the original"
      );
      Assert.equal(
        blocker.getBlockedCount(id),
        1,
        "Waterfox counted its replacement"
      );
      Assert.equal(await serverHits(url), 0);
    });
    for (const enabled of [false, true]) {
      await SpecialPowers.pushPrefEnv({
        set: [["waterfox.blocker.enabled", enabled]],
      });
      try {
        if (enabled) {
          publishNativeRules([rule], resources);
        }
        await BrowserTestUtils.withNewTab(PUBLISHER_URL, async browser => {
          const id = browser.browsingContext.top.browserId;
          blocker.resetBlockedCount(id);
          Assert.deepEqual(
            await loadScript(browser, url),
            ["error", 0, 0],
            "ETP permits neither original nor replacement execution"
          );
          const log = JSON.parse(await browser.getContentBlockingLog());
          Assert.ok(
            log[new URL(url).origin]?.some(
              ([state, blocked]) =>
                blocked &&
                state ===
                  Ci.nsIWebProgressListener.STATE_BLOCKED_TRACKING_CONTENT
            ),
            "The ETP block appears in the site's log"
          );
          Assert.equal(
            blocker.getBlockedCount(id),
            0,
            "Waterfox did not count the ETP block"
          );
          Assert.equal(await serverHits(url), 0);
        });
      } finally {
        await SpecialPowers.popPrefEnv();
      }
    }
  } finally {
    await SpecialPowers.popPrefEnv();
  }
});

add_task(async function test_preflighted_query_rewrite_preserves_cors() {
  publishNativeRules(["||unrelated.example^"]);
  await BrowserTestUtils.withNewTab(PUBLISHER_URL, async browser => {
    const rewrite = fixtureUrl("rewrite");
    const url = `${rewrite}&remove=tracking&keep=retained`;
    const denied = `${fixtureUrl("rewrite-denied")}&remove=tracking`;
    publishNativeRules([
      `|${url}|$xmlhttprequest,removeparam=remove`,
      `|${denied}|$xmlhttprequest,removeparam=remove`,
    ]);
    const request = target =>
      SpecialPowers.spawn(browser, [target], async source => {
        try {
          const response = await content.fetch(source, {
            method: "POST",
            headers: { "X-Stage3-Header": "unsafe-header-control" },
            body: "preflight-body",
          });
          return { success: true, data: await response.json() };
        } catch (error) {
          return { success: false, name: error.name };
        }
      });
    const result = await request(url);
    Assert.equal(
      result.success,
      true,
      "A preflighted rewritten POST is delivered"
    );
    if (result.success) {
      Assert.equal(
        result.data.method,
        "POST",
        "Rewrite preserves the preflighted method"
      );
      Assert.equal(
        result.data.body,
        "preflight-body",
        "Rewrite preserves upload bytes"
      );
      Assert.equal(
        result.data.header,
        "unsafe-header-control",
        "The unsafe request header survives"
      );
      const params = new URLSearchParams(result.data.query);
      Assert.equal(
        params.has("remove"),
        false,
        "Only the targeted parameter is stripped"
      );
      Assert.equal(
        params.get("keep"),
        "retained",
        "Other query parameters are preserved"
      );
    }
    const hits = await serverHits(url);
    Assert.greater(
      hits.preflights,
      0,
      "The fixture observed an actual OPTIONS preflight"
    );
    Assert.equal(hits.posts, 1, "One cleaned POST reaches the origin");
    Assert.equal(
      (await request(denied)).success,
      false,
      "Rewrite does not bypass denied unsafe-header preflight"
    );
    const deniedHits = await serverHits(denied);
    Assert.greater(
      deniedHits.preflights,
      0,
      "The denied preflight reaches the origin"
    );
    Assert.equal(
      deniedHits.posts,
      0,
      "No actual request follows denied CORS preflight"
    );
  });
});
