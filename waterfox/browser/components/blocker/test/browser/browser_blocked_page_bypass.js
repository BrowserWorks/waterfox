/* Any copyright is dedicated to the Public Domain.
 * http://creativecommons.org/publicdomain/zero/1.0/ */

const SCHEDULING_URL = `https://example.com${FIXTURE_DIRECTORY}file_native_scheduling.sjs`;
const PAGE = `https://example.org${FIXTURE_DIRECTORY}file_native_blocker.sjs?case=publisher`;

add_setup(async function () {
  await setupBlocker([
    ["urlclassifier.enabled.mode", 0],
    ["waterfox.blocker.ui.enabled", true],
  ]);
});

async function clickLoadAnyway(browser) {
  await SpecialPowers.spawn(browser, [], async () => {
    await ContentTaskUtils.waitForCondition(() => {
      const button = content.document.getElementById("load-anyway");
      return button && !button.disabled;
    });
  });
  await BrowserTestUtils.synthesizeMouseAtCenter("#load-anyway", {}, browser);
}

add_task(async function test_blocked_link_and_load_anyway() {
  const url = `${SCHEDULING_URL}?case=document&token=${Date.now()}&value=a%20b`;
  publishNativeRules([`|${url}|$document,method=GET,important`]);
  try {
    await BrowserTestUtils.withNewTab(PAGE, async browser => {
      await SpecialPowers.spawn(browser, [url], target => {
        const link = content.document.createElement("a");
        link.id = "destination";
        link.href = target;
        link.textContent = "Open destination";
        content.document.body.append(link);
      });
      const blocked = BrowserTestUtils.browserLoaded(browser, false, target =>
        target.startsWith("about:contentblocked?")
      );
      await BrowserTestUtils.synthesizeMouseAtCenter(
        "#destination",
        {},
        browser
      );
      await blocked;
      Assert.equal(
        new URL(browser.currentURI.spec).searchParams.get("url"),
        url
      );
      Assert.ok(
        browser.browsingContext.currentWindowGlobal.documentPrincipal.URI.spec.startsWith(
          "about:contentblocked"
        ),
        "The interstitial has the outer about principal"
      );
      Assert.equal(
        await serverHits(url),
        0,
        "The blocked document was not fetched"
      );
      const loaded = BrowserTestUtils.browserLoaded(browser, false, url);
      await clickLoadAnyway(browser);
      await loaded;
      Assert.equal(
        await serverHits(url),
        1,
        "Load anyway reached the intended destination"
      );
    });
  } finally {
    blocker.removeSiteException("example.com");
  }
});

add_task(async function test_popup_only_on_initial_web_navigation() {
  const url = `${SCHEDULING_URL}?case=document&token=popup-${Date.now()}`;
  const popupRule = `|${url}|$popup,from=example.org,third-party,method=GET`;
  await BrowserTestUtils.withNewTab(PAGE, async browser => {
    async function withPopup(rules, check) {
      publishNativeRules(rules);
      const opened = BrowserTestUtils.waitForNewTab(
        gBrowser,
        target => target === url || target.startsWith("about:contentblocked?"),
        true
      );
      await SpecialPowers.spawn(browser, [url], target => {
        content.document.notifyUserGestureActivation();
        content.open(target, "_blank", "noopener");
      });
      const tab = await opened;
      try {
        await check(tab.linkedBrowser);
      } finally {
        BrowserTestUtils.removeTab(tab);
      }
    }

    await withPopup([popupRule], async target => {
      Assert.equal(
        new URL(target.currentURI.spec).searchParams.get("url"),
        url,
        "The first third-party navigation is blocked on behalf of its opener"
      );
      Assert.equal(await serverHits(url), 0);
    });

    await withPopup([popupRule, `@@|${url}|$popup`], async target => {
      Assert.equal(target.currentURI.spec, url, "The popup exception applies");
      publishNativeRules([`|${url}|$popup`]);
      const loaded = BrowserTestUtils.browserLoaded(target, false, url);
      await SpecialPowers.spawn(target, [], () => content.location.reload());
      await loaded;
      Assert.equal(await serverHits(url), 2, "A reload is not another popup");
    });

    await withPopup([`|${url}|$document`, `@@|${url}|$popup`], async target => {
      Assert.ok(
        target.currentURI.spec.startsWith("about:contentblocked?"),
        "A popup exception cannot bypass a document rule"
      );
      Assert.equal(await serverHits(url), 2);
    });
  });
});

add_task(async function test_forged_blocked_page_does_not_grant() {
  const url = `${SCHEDULING_URL}?case=document&token=forged-${Date.now()}`;
  const forged = `about:contentblocked?${new URLSearchParams({ url, rule: "test" })}`;
  try {
    await BrowserTestUtils.withNewTab(forged, async browser => {
      const actor = browser.browsingContext.currentWindowGlobal.getActor(
        "WaterfoxBlockedPage"
      );
      const receive = actor.receiveMessage;
      const processed = new Promise(resolve => {
        actor.receiveMessage = function (message) {
          const result = receive.call(this, message);
          if (message.name === "WaterfoxBlockedPage:AllowAndNavigate") {
            resolve(result);
          }
          return result;
        };
      });
      try {
        await clickLoadAnyway(browser);
        Assert.equal(
          await processed,
          false,
          "The real parent rejected the direct visit"
        );
        Assert.ok(
          !blocker.isSiteExcepted("example.com"),
          "No normal allowance was granted"
        );
        Assert.equal(await serverHits(url), 0);
      } finally {
        delete actor.receiveMessage;
      }
    });
  } finally {
    blocker.removeSiteException("example.com");
  }
});

async function withPrivatePage(task) {
  const win = await BrowserTestUtils.openNewBrowserWindow({ private: true });
  try {
    await BrowserTestUtils.withNewTab(
      { gBrowser: win.gBrowser, url: PAGE },
      browser => task(win, browser)
    );
  } finally {
    const exited = TestUtils.topicObserved("last-pb-context-exited");
    await BrowserTestUtils.closeWindow(win);
    await exited;
  }
}

add_task(async function test_private_panel_exception_lifetime() {
  const url = `${SCHEDULING_URL}?case=document&token=panel-${Date.now()}`;
  publishNativeRules([`|${url}|$xmlhttprequest,method=GET,important`]);
  blocker.addSiteException("example.net");
  try {
    await BrowserTestUtils.withNewTab(PAGE, async normal => {
      await withPrivatePage(async (win, browser) => {
        Assert.ok(
          !(await contentFetch(browser, url)).success,
          "Initially blocked in private browsing"
        );
        const doc = win.document;
        const panel = doc.getElementById("waterfox-blocker-panel");
        const shown = BrowserTestUtils.waitForEvent(panel, "popupshown");
        EventUtils.synthesizeMouseAtCenter(
          doc.getElementById("waterfox-blocker-toolbar-button"),
          {},
          win
        );
        await shown;
        const toggle = doc.getElementById("waterfox-blocker-panel-site-toggle");
        const loaded = BrowserTestUtils.browserLoaded(browser, false, PAGE);
        await toggle.updateComplete;
        EventUtils.synthesizeMouseAtCenter(toggle.inputEl, {}, win);
        await loaded;
        Assert.ok(
          (await contentFetch(browser, url)).success,
          "The panel grant permits the private request"
        );
        Assert.ok(
          !(await contentFetch(normal, url)).success,
          "The same request remains blocked in normal browsing"
        );
      });
      await withPrivatePage(async (_win, browser) => {
        Assert.ok(
          !(await contentFetch(browser, url)).success,
          "A fresh private session has no grant"
        );
      });
      Assert.equal(
        await serverHits(url),
        1,
        "Only the allowed private request reached the server"
      );
      const permanentPage = PAGE.replace("example.org", "example.net");
      await BrowserTestUtils.withNewTab(permanentPage, async browser => {
        Assert.ok(
          (await contentFetch(browser, url)).success,
          "The existing normal permanent allowance still works"
        );
      });
    });
  } finally {
    blocker.removeSiteException("example.net");
    blocker.removeSiteException("example.org", { isPrivate: true });
  }
});
