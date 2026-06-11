/* Any copyright is dedicated to the Public Domain.
 * http://creativecommons.org/publicdomain/zero/1.0/ */

"use strict";

const { WaterfoxBlockerService } = ChromeUtils.importESModule(
  "resource:///modules/WaterfoxBlockerService.sys.mjs"
);
const RULE = "$image,to=test1.example.com";
const EXCEPTION = "@@$image,to=test1.example.com,from=example.org";
const FIXTURE =
  getRootDirectory(gTestPath).replace("chrome://mochitests/content", "") +
  "file_my_filters.sjs";

async function saveMyFilters(settings, text) {
  await BrowserTestUtils.switchTab(gBrowser, settings);
  const doc = settings.linkedBrowser.contentDocument;
  const opened = BrowserTestUtils.waitForEvent(doc, "dialogopen");
  synthesizeClick(
    doc.querySelector(
      "#setting-control-waterfox-blocker-my-filters moz-box-button"
    )
  );
  const {
    detail: { dialog },
  } = await opened;
  const editor = dialog._frame.contentDocument;
  const input = editor.getElementById("waterfoxBlockerCustomFiltersText");
  await TestUtils.waitForCondition(
    () => !input.disabled,
    "My Filters has loaded"
  );
  input.value = text;
  input.dispatchEvent(new editor.defaultView.Event("input", { bubbles: true }));
  const closed = BrowserTestUtils.waitForEvent(doc, "dialogclose");
  editor.querySelector("dialog").getButton("accept").click();
  await closed;
}

async function assertImages(browser, blocked, phase) {
  const { decoded, hits } = await SpecialPowers.spawn(browser, [], async () => {
    const images = Array.from(content.document.images);
    const results = await Promise.allSettled(
      images.map(image => image.decode())
    );
    const response = await content.fetch(
      `?hits=${content.document.body.dataset.load}`
    );
    return {
      decoded: results.map(result => result.status === "fulfilled"),
      hits: await response.json(),
    };
  });
  Assert.deepEqual(
    decoded,
    [!blocked, true],
    `${phase}: target and control image decoding`
  );
  Assert.deepEqual(
    hits,
    [blocked ? 0 : 1, 1],
    `${phase}: requests reaching each image host`
  );
}

add_task(async function test_my_filters_in_settings() {
  const catalog = await WaterfoxBlockerService.getFilterListCatalog();
  const disabledLists = Object.fromEntries(
    catalog.map(({ id }) => [id, false])
  );
  const original = await WaterfoxBlockerService.getCustomFiltersText();
  await SpecialPowers.pushPrefEnv({
    set: [
      ["waterfox.blocker.enabledLists", JSON.stringify(disabledLists)],
      ["waterfox.blocker.filterListUrls", "[]"],
      ["waterfox.blocker.remoteResourcesEnabled", false],
      ["waterfox.blocker.ui.enabled", true],
      ["waterfox.blocker.showBadge", true],
      ["waterfox.blocker.enabled", true],
    ],
  });
  const settings = await openPrefsTab("adBlocking");
  try {
    const doc = settings.linkedBrowser.contentDocument;
    await settingGroupRenders(doc, "waterfoxBlockerLists");
    await BrowserTestUtils.withNewTab(
      `https://example.org${FIXTURE}`,
      async browser => {
        const publisher = gBrowser.getTabForBrowser(browser);
        async function reload(blocked, phase) {
          await BrowserTestUtils.switchTab(gBrowser, publisher);
          await BrowserTestUtils.reloadTab(publisher);
          await assertImages(browser, blocked, phase);
        }
        async function toggleMaster() {
          await BrowserTestUtils.switchTab(gBrowser, settings);
          const changed = TestUtils.waitForPrefChange(
            "waterfox.blocker.enabled"
          );
          synthesizeClick(
            doc.querySelector(
              "#setting-control-waterfox-blocker-enabled moz-toggle"
            )
          );
          await changed;
        }

        await assertImages(browser, false, "Before adding a filter");
        await saveMyFilters(settings, RULE);
        await reload(true, "Saved destination rule");
        const button = document.getElementById(
          "waterfox-blocker-toolbar-button"
        );
        await TestUtils.waitForCondition(
          () => button?.getAttribute("badge") === "1",
          "The toolbar counts one blocked image"
        );
        const subtitle = document.getElementById(
          "waterfox-blocker-hero-subtitle"
        );
        is(
          document.l10n.getAttributes(subtitle).args.host,
          "example.org",
          "The panel attributes the block to the publisher"
        );

        await saveMyFilters(settings, `${RULE}\n${EXCEPTION}`);
        await reload(false, "Exception on the listed publisher");
        await BrowserTestUtils.withNewTab(
          `https://example.net${FIXTURE}`,
          other =>
            assertImages(other, true, "Same images on a different publisher")
        );
        await saveMyFilters(settings, RULE);
        await reload(true, "After removing the exception");
        await toggleMaster();
        await reload(false, "Master switch off with rule still saved");
        await toggleMaster();
        await reload(true, "Master switch back on");
        await saveMyFilters(settings, original);
        await reload(false, "After removing the rule");
      }
    );
  } finally {
    BrowserTestUtils.removeTab(settings);
    if ((await WaterfoxBlockerService.getCustomFiltersText()) !== original) {
      await WaterfoxBlockerService.setCustomFiltersText(original);
    }
    await SpecialPowers.popPrefEnv();
  }
});

add_task(async function test_pane_hidden_without_blocker_ui() {
  await SpecialPowers.pushPrefEnv({
    set: [["waterfox.blocker.ui.enabled", false]],
  });

  let tab = await openPrefsTab("");
  let doc = tab.linkedBrowser.contentDocument;
  ok(
    !doc.getElementById("category-ad-blocking"),
    "The Ad Blocking nav button is removed when the blocker UI is disabled"
  );

  await SpecialPowers.popPrefEnv();
  BrowserTestUtils.removeTab(tab);
});
