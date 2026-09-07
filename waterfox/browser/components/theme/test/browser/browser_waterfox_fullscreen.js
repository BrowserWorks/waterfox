/* Any copyright is dedicated to the Public Domain.
 * http://creativecommons.org/publicdomain/zero/1.0/ */

"use strict";

const { DOMFullscreenTestUtils } = ChromeUtils.importESModule(
  "resource://testing-common/DOMFullscreenTestUtils.sys.mjs"
);
DOMFullscreenTestUtils.init(this, window);

const PAGE_ACTIONS_PREF = "userChrome.urlbar.always_show_page_actions";

function buttonIsHit(button) {
  const rect = button.getBoundingClientRect();
  return button.contains(
    document.elementFromPoint(rect.x + rect.width / 2, rect.y + rect.height / 2)
  );
}

add_setup(async function () {
  await SpecialPowers.pushPrefEnv({
    set: [
      [PAGE_ACTIONS_PREF, true],
      ["browser.fullscreen.autohide", true],
      ["full-screen-api.allow-trusted-requests-only", false],
      ["full-screen-api.transition-duration.enter", "0 0"],
      ["full-screen-api.transition-duration.leave", "0 0"],
      ["full-screen-api.warning.timeout", 0],
      ["ui.prefersReducedMotion", 1],
    ],
  });
});

add_task(async function test_video_fullscreen_hides_page_actions() {
  const button = document.getElementById("pageActionButton");
  await BrowserTestUtils.withNewTab("https://example.com/", async browser => {
    await SpecialPowers.spawn(browser, [], () => {
      const doc = content.document;
      doc.body.appendChild(doc.createElement("video"));
    });
    await forEachWaterfoxStyle(async style => {
      await TestUtils.waitForCondition(
        () => buttonIsHit(button),
        `${style}: Page actions starts clickable`
      );
      const entered = DOMFullscreenTestUtils.waitForFullScreenState(
        browser,
        true
      );
      await SpecialPowers.spawn(browser, [], async () => {
        await ContentTaskUtils.waitForCondition(() =>
          content.document.hasFocus()
        );
        await content.document.querySelector("video").requestFullscreen();
      });
      await entered;
      try {
        ok(document.documentElement.hasAttribute("inDOMFullscreen"), style);
        is(button.getClientRects().length, 0, `${style}: no Page actions box`);
        ok(
          !document
            .elementsFromPoint(10, 14)
            .some(node => button.contains(node)),
          `${style}: no Page actions hit target over the video`
        );
        await SpecialPowers.pushPrefEnv({ set: [[PAGE_ACTIONS_PREF, false]] });
        is(
          button.getClientRects().length,
          0,
          `${style}: hidden with option off`
        );
        await SpecialPowers.popPrefEnv();
      } finally {
        await DOMFullscreenTestUtils.changeFullscreen(browser, false);
      }
      await TestUtils.waitForCondition(
        () => buttonIsHit(button),
        `${style}: Page actions restored on exit`
      );
    });
  });
});

add_task(async function test_browser_fullscreen_reveals_page_actions() {
  const button = document.getElementById("pageActionButton");
  const command = document.getElementById("View:FullScreen");
  await BrowserTestUtils.withNewTab("https://example.com/", async () => {
    const entered = BrowserTestUtils.waitForEvent(window, "fullscreen");
    command.doCommand();
    await entered;
    try {
      await forEachWaterfoxStyle(async style => {
        // Autohide measures the toolbox height when it collapses.
        FullScreen.showNavToolbox(false);
        FullScreen.hideNavToolbox();
        await TestUtils.waitForCondition(() => {
          const rect = button.getBoundingClientRect();
          return rect.height > 0 && rect.bottom <= 0;
        }, `${style}: autohide moves Page actions offscreen`);
        FullScreen.showNavToolbox(false);
        await TestUtils.waitForCondition(
          () => buttonIsHit(button),
          `${style}: revealing the toolbox restores Page actions`
        );
      });
    } finally {
      const exited = BrowserTestUtils.waitForEvent(window, "fullscreen");
      command.doCommand();
      await exited;
    }
  });
});
