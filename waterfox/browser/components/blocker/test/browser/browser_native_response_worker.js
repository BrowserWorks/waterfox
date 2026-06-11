/* Any copyright is dedicated to the Public Domain.
 * http://creativecommons.org/publicdomain/zero/1.0/ */

const RESPONSE_PATH = `${FIXTURE_DIRECTORY}file_native_response_worker.sjs`;
const RUN_ID = `stage3-${Date.now()}`;
let sequence = 0;

function fixtureUrl(kind, { host = "example.org", cache = "" } = {}) {
  const url = new URL(`https://${host}${RESPONSE_PATH}`);
  url.searchParams.set("case", kind);
  url.searchParams.set("token", `${RUN_ID}-${sequence++}`);
  if (cache) {
    url.searchParams.set("cache", cache);
  }
  return url.href;
}

async function frameState(browser, url) {
  return SpecialPowers.spawn(browser, [url], async source => {
    const frame = content.document.createElement("iframe");
    let timer;
    try {
      await new Promise((resolve, reject) => {
        timer = content.setTimeout(
          () => reject(new Error("Stage 3 iframe load timed out")),
          10000
        );
        frame.onload = resolve;
        frame.onerror = () => reject(new Error("Stage 3 iframe load failed"));
        frame.src = source;
        content.document.body.append(frame);
      });
      const win = frame.contentWindow.wrappedJSObject;
      return {
        url: frame.contentDocument.documentURI,
        adRan: !!win.nativeAdRan,
        keepRan: !!win.nativeKeepRan,
        keep: frame.contentDocument.getElementById("native-keep")?.textContent,
      };
    } finally {
      content.clearTimeout(timer);
      frame.remove();
    }
  });
}

add_setup(async function () {
  await setupBlocker([
    ["urlclassifier.enabled.mode", 0],
    ["dom.serviceWorkers.enabled", true],
    ["dom.serviceWorkers.testing.enabled", true],
  ]);
});

add_task(async function test_csp_on_cached_and_revalidated_documents() {
  const fresh = fixtureUrl("csp", { cache: "fresh" });
  const revalidate = fixtureUrl("csp", { cache: "revalidate" });
  await BrowserTestUtils.withNewTab(fixtureUrl("publisher"), async browser => {
    const check = async (url, blocked) => {
      const state = await frameState(browser, url);
      Assert.equal(state.url, url);
      Assert.equal(
        state.keep,
        "original-body-token",
        "The frame body was delivered"
      );
      Assert.ok(
        !state.adRan,
        "The origin CSP excludes the script allowed by the blocker nonce"
      );
      Assert.equal(
        state.keepRan,
        !blocked,
        "Only the blocker CSP excludes the script with the origin's nonce"
      );
    };
    await check(fixtureUrl("control"), false);
    publishNativeRules(
      [fresh, revalidate].map(url => `|${url}|$csp=script-src 'nonce-blocker'`)
    );
    for (const url of [fresh, fresh, revalidate, revalidate]) {
      await check(url, true);
    }
    Assert.equal(
      await serverHits(fresh),
      1,
      "The second fresh load used the cached body"
    );
    Assert.deepEqual(
      await serverHits(revalidate),
      { loads: 2, notModified: 1 },
      "The second stale load merged a real 304"
    );
    publishNativeRules();
    for (const url of [fresh, revalidate]) {
      await check(url, false);
    }
  });
});

add_task(
  async function test_service_worker_synthetic_cache_and_network_policy() {
    publishNativeRules();
    const host = "example.net";
    const scope = `https://${host}${RESPONSE_PATH}`;
    const cacheName = `${RUN_ID}-service-worker`;
    const script =
      `https://${host}${FIXTURE_DIRECTORY}file_native_response_service_worker.js` +
      `?cacheName=${cacheName}`;
    const urls = ["sw-synthetic", "sw-cache", "sw-fallback"].map(kind =>
      fixtureUrl(kind, { host })
    );
    await BrowserTestUtils.withNewTab(
      fixtureUrl("publisher", { host }),
      async browser => {
        try {
          await SpecialPowers.spawn(
            browser,
            [script, scope, cacheName, urls[1]],
            async (scriptUrl, workerScope, name, cachedUrl) => {
              const sw = content.navigator.serviceWorker;
              const cache = await content.caches.open(name);
              await cache.put(
                cachedUrl,
                new content.Response("cache-api-body", {
                  headers: { "Content-Type": "text/plain" },
                })
              );
              const controlled = new Promise(resolve => {
                const controllerChanged = () => {
                  if (sw.controller?.scriptURL === scriptUrl) {
                    sw.removeEventListener(
                      "controllerchange",
                      controllerChanged
                    );
                    resolve();
                  }
                };
                sw.addEventListener("controllerchange", controllerChanged);
                controllerChanged();
              });
              await sw.register(scriptUrl, { scope: workerScope });
              await sw.ready;
              await controlled;
            }
          );
          const expected = ["synthetic-body", "cache-api-body", "network-body"];
          for (const [index, url] of urls.entries()) {
            Assert.equal(
              (await contentFetch(browser, url)).text,
              expected[index]
            );
          }
          Assert.deepEqual(
            await Promise.all(urls.map(serverHits)),
            [0, 0, 1],
            "Only the service worker fallback used the network"
          );
          publishNativeRules(
            urls.map(url => `|${url}|$xmlhttprequest,important`)
          );
          const id = browser.browsingContext.top.browserId;
          blocker.resetBlockedCount(id);
          for (const [index, url] of urls.entries()) {
            Assert.ok(
              !(await contentFetch(browser, url)).success,
              `Policy prevents delivery of ${expected[index]}`
            );
          }
          Assert.equal(blocker.getBlockedCount(id), urls.length);
          Assert.deepEqual(
            await Promise.all(urls.map(serverHits)),
            [0, 0, 1],
            "Blocked requests did not contact the origin"
          );
        } finally {
          publishNativeRules();
          await SpecialPowers.spawn(
            browser,
            [scope, cacheName],
            async (url, name) => {
              const registration =
                await content.navigator.serviceWorker.getRegistration(url);
              if (registration) {
                await registration.unregister();
              }
              await content.caches.delete(name);
            }
          );
        }
      }
    );
  }
);
