/* Any copyright is dedicated to the Public Domain.
 * http://creativecommons.org/publicdomain/zero/1.0/ */

"use strict";

add_task(async function test_open_keyboard_shortcuts() {
  const tab = await openPrefsTab(SRD_PREF_VALUE ? "tabsBrowsing" : "general");
  try {
    const control = await settingControlRenders(
      "keyboardShortcutsLink",
      tab.linkedBrowser.contentWindow
    );
    const link = control.querySelector("moz-box-link");
    await link.updateComplete;
    is_element_visible(link, "Keyboard shortcuts are accessible from Settings");

    const opened = BrowserTestUtils.waitForNewTab(
      gBrowser,
      "about:keyboard",
      true
    );
    synthesizeClick(link);
    const editor = await opened;
    try {
      await SpecialPowers.spawn(editor.linkedBrowser, [], async () => {
        const row = await ContentTaskUtils.waitForCondition(
          () =>
            content.document.querySelector(
              '.key[data-id="key_newNavigatorTab"]'
            ),
          "The shortcut editor loaded the New Tab command"
        );
        ok(row.querySelector(".clear"), "The shortcut can be cleared");
        ok(row.querySelector(".change"), "The shortcut can be reassigned");
      });
    } finally {
      BrowserTestUtils.removeTab(editor);
    }
  } finally {
    BrowserTestUtils.removeTab(tab);
  }
});
