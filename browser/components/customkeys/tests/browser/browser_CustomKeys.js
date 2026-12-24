/* Any copyright is dedicated to the Public Domain.
 * http://creativecommons.org/publicdomain/zero/1.0/ */

"use strict";

const { CustomKeys } = ChromeUtils.importESModule(
  "moz-src:///browser/components/customkeys/CustomKeys.sys.mjs"
);

/**
 * Test the behavior of assigning keys, resetting keys, etc. via the CustomKeys module. The UI is tested separately.
 */

add_setup(async function () {
  // We need to be sure that the foreground tab has fully loaded before running
  // any tests. Otherwise, when keyboard events are sent to the remote process,
  // there is a race condition where they sometimes won't be handled again in
  // the parent process afterward.
  const tab = await BrowserTestUtils.openNewForegroundTab(gBrowser);
  registerCleanupFunction(function () {
    CustomKeys.resetAll();
    BrowserTestUtils.removeTab(tab);
  });
});

// Test changing a key.
add_task(async function testChangeKey() {
  is(
    document.activeElement,
    gBrowser.selectedBrowser,
    "Tab document browser is focused"
  );

  is(
    CustomKeys.getDefaultKey("key_gotoHistory"),
    null,
    "key_gotoHistory is not customized"
  );
  info(`Changing key_gotoHistory to ${consts.unusedDisplay}`);
  CustomKeys.changeKey("key_gotoHistory", {
    modifiers: consts.unusedModifiers,
    key: consts.unusedKey,
  });
  Assert.deepEqual(
    CustomKeys.getDefaultKey("key_gotoHistory"),
    { modifiers: consts.historyModifiers, key: "H" },
    "key_gotoHistory is customized"
  );
  info(`Pressing ${consts.unusedDisplay}`);
  let focused = BrowserTestUtils.waitForEvent(window, "SidebarFocused");
  EventUtils.synthesizeKey(consts.unusedKey, consts.unusedOptions, window);
  await focused;
  ok(true, "Sidebar got focus");
  is(
    SidebarController.currentID,
    "viewHistorySidebar",
    "History sidebar is open"
  );
  info(`Pressing ${consts.unusedDisplay}`);
  focused = BrowserTestUtils.waitForEvent(gBrowser.selectedBrowser, "focus");
  EventUtils.synthesizeKey(consts.unusedKey, consts.unusedOptions, window);
  await focused;
  ok(true, "Tab document browser got focus");

  is(
    CustomKeys.getDefaultKey("viewBookmarksSidebarKb"),
    null,
    "viewBookmarksSidebarKb is not customized"
  );
  info(`Changing viewBookmarksSidebarKb to ${consts.historyDisplay}`);
  CustomKeys.changeKey("viewBookmarksSidebarKb", {
    modifiers: consts.historyModifiers,
    key: "H",
  });
  Assert.deepEqual(
    CustomKeys.getDefaultKey("viewBookmarksSidebarKb"),
    { modifiers: "accel", key: "B" },
    "viewBookmarksSidebarKb is customized"
  );
  info(`Pressing ${consts.historyDisplay}`);
  focused = BrowserTestUtils.waitForEvent(window, "SidebarFocused");
  EventUtils.synthesizeKey("H", consts.historyOptions, window);
  await focused;
  ok(true, "Sidebar got focus");
  is(
    SidebarController.currentID,
    "viewBookmarksSidebar",
    "Bookmarks sidebar is open"
  );
  info(`Pressing ${consts.historyDisplay}`);
  focused = BrowserTestUtils.waitForEvent(gBrowser.selectedBrowser, "focus");
  EventUtils.synthesizeKey("H", consts.historyOptions, window);
  await focused;
  ok(true, "Tab document browser got focus");

  info("Resetting all keys");
  CustomKeys.resetAll();
});

// Test clearing a key.
add_task(async function testClearKey() {
  is(
    document.activeElement,
    gBrowser.selectedBrowser,
    "Tab document browser is focused"
  );
  // Move focus into chrome so that accel+l to focus the URL bar reliably occurs
  // immediately. We need this guarantee because we want to test when pressing
  // accel+l does nothing, so we can't rely on an event for that test.
  info("Focusing selected tab");
  let focused = BrowserTestUtils.waitForEvent(gBrowser.selectedTab, "focus");
  gBrowser.selectedTab.focus();
  await focused;
  ok(true, "Selected tab got focus");

  is(
    CustomKeys.getDefaultKey("focusURLBar"),
    null,
    "focusURLBar is not customized"
  );
  info("Pressing accel+L");
  EventUtils.synthesizeKey("L", { accelKey: true }, window);
  is(document.activeElement, gURLBar.inputField, "URL bar is focused");
  info("Focusing selected tab");
  focused = BrowserTestUtils.waitForEvent(gBrowser.selectedTab, "focus");
  gBrowser.selectedTab.focus();
  await focused;
  ok(true, "Selected tab got focus");

  info("Clearing focusURLBar");
  CustomKeys.clearKey("focusURLBar");
  Assert.deepEqual(
    CustomKeys.getDefaultKey("focusURLBar"),
    { modifiers: "accel", key: "L" },
    "focusURLBar is customized"
  );
  info("Pressing accel+L");
  EventUtils.synthesizeKey("L", { accelKey: true }, window);
  is(
    document.activeElement,
    gBrowser.selectedTab,
    "Selected tab still focused"
  );

  // The tab bar has focus now. We need to move focus back to the document
  // because otherwise, the focus will remain on the tab bar for the next test.
  info("Focusing tab document browser");
  focused = BrowserTestUtils.waitForEvent(gBrowser.selectedBrowser, "focus");
  gBrowser.selectedBrowser.focus();
  await focused;
  ok(true, "Tab document browser got focus");
  info("Resetting all keys");
  CustomKeys.resetAll();
});

add_task(async function testClearedReservedShortcutReachesContent() {
  await BrowserTestUtils.withNewTab("https://example.com/", async browser => {
    await SpecialPowers.spawn(browser, [], () => {
      content.addEventListener("keydown", event => {
        if (event.getModifierState("Accel") && event.key.toLowerCase() == "t") {
          event.preventDefault();
          content.document.body.dataset.handled = event.defaultPrevented;
        }
      });
    });

    const id = "key_newNavigatorTab";
    const tabCount = gBrowser.tabs.length;
    CustomKeys.clearKey(id);
    try {
      EventUtils.synthesizeKey("t", { accelKey: true }, window);
      await SpecialPowers.spawn(browser, [], async () => {
        await ContentTaskUtils.waitForCondition(
          () => content.document.body.dataset.handled == "true",
          "The page received and canceled the cleared New Tab shortcut"
        );
      });
      is(gBrowser.tabs.length, tabCount, "The browser did not open a tab");

      CustomKeys.changeKey(id, {
        modifiers: consts.unusedModifiers,
        key: consts.unusedKey,
      });
      const opened = BrowserTestUtils.waitForEvent(
        gBrowser.tabContainer,
        "TabOpen"
      );
      EventUtils.synthesizeKey(consts.unusedKey, consts.unusedOptions, window);
      const newTab = (await opened).target;
      is(
        gBrowser.tabs.length,
        tabCount + 1,
        "The reassigned shortcut opens a tab"
      );
      BrowserTestUtils.removeTab(newTab);
    } finally {
      CustomKeys.resetKey(id);
    }
  });
});

add_task(function testClearCharcodeShortcut() {
  const keyset = document.createXULElement("keyset");
  const key = document.createXULElement("key");
  key.id = "testCharcodeShortcut";
  key.setAttribute("charcode", consts.unusedKey);
  key.setAttribute("modifiers", consts.unusedModifiers);
  keyset.append(key);
  document.body.append(keyset);
  try {
    CustomKeys.clearKey(key.id);
    ok(!key.hasAttribute("charcode"), "No fallback binding remains for Gecko");
    Assert.deepEqual(CustomKeys.getDefaultKey(key.id), {
      key: consts.unusedKey,
      modifiers: consts.unusedModifiers,
    });
  } finally {
    CustomKeys.resetKey(key.id);
    keyset.remove();
  }
  is(key.getAttribute("charcode"), consts.unusedKey, "Reset restores charcode");
  const { ShortcutUtils } = ChromeUtils.importESModule(
    "resource://gre/modules/ShortcutUtils.sys.mjs"
  );
  is(
    ShortcutUtils.prettifyShortcut(key),
    consts.unusedDisplay,
    "The restored shortcut is visible in the editor"
  );
});

// Test resetting a key.
add_task(async function testResetKey() {
  is(
    document.activeElement,
    gBrowser.selectedBrowser,
    "Tab document browser is focused"
  );

  is(
    CustomKeys.getDefaultKey("focusURLBar"),
    null,
    "focusURLBar is not customized"
  );
  info("Clearing focusURLBar");
  CustomKeys.clearKey("focusURLBar");
  Assert.deepEqual(
    CustomKeys.getDefaultKey("focusURLBar"),
    { modifiers: "accel", key: "L" },
    "focusURLBar is customized"
  );

  info("Resetting focusURLBar");
  CustomKeys.resetKey("focusURLBar");
  is(
    CustomKeys.getDefaultKey("focusURLBar"),
    null,
    "focusURLBar is not customized"
  );
  info("Pressing accel+L");
  let focused = BrowserTestUtils.waitForEvent(gURLBar.inputField, "focus");
  EventUtils.synthesizeKey("L", { accelKey: true }, window);
  await focused;
  ok(true, "URL bar got focus");
  info("Focusing tab document browser");
  focused = BrowserTestUtils.waitForEvent(gBrowser.selectedBrowser, "focus");
  gBrowser.selectedBrowser.focus();
  await focused;
  ok(true, "Tab document browser got focus");

  info("Resetting all keys");
  CustomKeys.resetAll();
});

// Test resetting all keys.
add_task(async function testResetAll() {
  is(
    document.activeElement,
    gBrowser.selectedBrowser,
    "Tab document browser is focused"
  );

  is(
    CustomKeys.getDefaultKey("key_gotoHistory"),
    null,
    "key_gotoHistory is not customized"
  );
  info(`Changing key_gotoHistory to ${consts.unusedDisplay}`);
  CustomKeys.changeKey("key_gotoHistory", {
    modifiers: consts.unusedModifiers,
    key: consts.unusedKey,
  });
  Assert.deepEqual(
    CustomKeys.getDefaultKey("key_gotoHistory"),
    { modifiers: consts.historyModifiers, key: "H" },
    "key_gotoHistory is customized"
  );

  is(
    CustomKeys.getDefaultKey("focusURLBar"),
    null,
    "focusURLBar is not customized"
  );
  info("Clearing focusURLBar");
  CustomKeys.clearKey("focusURLBar");
  Assert.deepEqual(
    CustomKeys.getDefaultKey("focusURLBar"),
    { modifiers: "accel", key: "L" },
    "focusURLBar is customized"
  );

  info("Resetting all keys");
  CustomKeys.resetAll();

  info(`Pressing ${consts.historyDisplay}`);
  let focused = BrowserTestUtils.waitForEvent(window, "SidebarFocused");
  EventUtils.synthesizeKey("H", consts.historyOptions, window);
  await focused;
  ok(true, "Sidebar got focus");
  is(
    SidebarController.currentID,
    "viewHistorySidebar",
    "History sidebar is open"
  );
  info(`Pressing ${consts.historyDisplay}`);
  focused = BrowserTestUtils.waitForEvent(gBrowser.selectedBrowser, "focus");
  EventUtils.synthesizeKey("H", consts.historyOptions, window);
  await focused;
  ok(true, "Tab document browser got focus");

  info("Pressing accel+L");
  focused = BrowserTestUtils.waitForEvent(gURLBar.inputField, "focus");
  EventUtils.synthesizeKey("L", { accelKey: true }, window);
  await focused;
  ok(true, "URL bar got focus");
  info("Focusing tab document browser");
  focused = BrowserTestUtils.waitForEvent(gBrowser.selectedBrowser, "focus");
  gBrowser.selectedBrowser.focus();
  await focused;
  ok(true, "Tab document browser got focus");
});

// Test that key_duplicateTab (which has no default binding) can be assigned
// and triggers tab duplication.
add_task(async function testDuplicateTab() {
  is(
    document.activeElement,
    gBrowser.selectedBrowser,
    "Tab document browser is focused"
  );

  is(
    CustomKeys.getDefaultKey("key_duplicateTab"),
    null,
    "key_duplicateTab is not customized"
  );
  info(`Assigning key_duplicateTab to ${consts.unusedDisplay}`);
  CustomKeys.changeKey("key_duplicateTab", {
    modifiers: consts.unusedModifiers,
    key: consts.unusedKey,
  });

  const originalTab = gBrowser.selectedTab;
  const originalUrl = originalTab.linkedBrowser.currentURI.spec;
  const newTabPromise = BrowserTestUtils.waitForNewTab(
    gBrowser,
    originalUrl,
    true
  );
  info(`Pressing ${consts.unusedDisplay}`);
  EventUtils.synthesizeKey(consts.unusedKey, consts.unusedOptions, window);
  const newTab = await newTabPromise;
  isnot(newTab, originalTab, "The new tab is different from the original");

  BrowserTestUtils.removeTab(newTab);
  info("Resetting all keys");
  CustomKeys.resetAll();
});

// Test that changes apply to other windows.
add_task(async function testOtherWindow() {
  // Test changing a key before a new window is opened.
  is(
    CustomKeys.getDefaultKey("key_gotoHistory"),
    null,
    "key_gotoHistory is not customized"
  );
  info(`Changing key_gotoHistory to ${consts.unusedDisplay}`);
  CustomKeys.changeKey("key_gotoHistory", {
    modifiers: consts.unusedModifiers,
    key: consts.unusedKey,
  });
  Assert.deepEqual(
    CustomKeys.getDefaultKey("key_gotoHistory"),
    { modifiers: consts.historyModifiers, key: "H" },
    "key_gotoHistory is customized"
  );

  info("Opening new window");
  const newWin = await BrowserTestUtils.openNewBrowserWindow();
  is(
    newWin.document.activeElement,
    newWin.gURLBar.inputField,
    "URL bar is focused in new window"
  );

  info(`Pressing ${consts.unusedDisplay} in new window`);
  let focused = BrowserTestUtils.waitForEvent(newWin, "SidebarFocused");
  EventUtils.synthesizeKey(consts.unusedKey, consts.unusedOptions, newWin);
  await focused;
  ok(true, "Sidebar got focus in new window");
  is(
    newWin.SidebarController.currentID,
    "viewHistorySidebar",
    "History sidebar is open in new window"
  );
  info(`Pressing ${consts.unusedDisplay} in new window`);
  focused = BrowserTestUtils.waitForEvent(
    newWin.gBrowser.selectedBrowser,
    "focus"
  );
  EventUtils.synthesizeKey(consts.unusedKey, consts.unusedOptions, newWin);
  await focused;
  ok(true, "Tab document browser got focus in new window");

  // Test changing a key after a new window is opened.
  is(
    CustomKeys.getDefaultKey("viewBookmarksSidebarKb"),
    null,
    "viewBookmarksSidebarKb is not customized"
  );
  info(`Changing viewBookmarksSidebarKb to ${consts.historyDisplay}`);
  CustomKeys.changeKey("viewBookmarksSidebarKb", {
    modifiers: consts.historyModifiers,
    key: "H",
  });
  Assert.deepEqual(
    CustomKeys.getDefaultKey("viewBookmarksSidebarKb"),
    { modifiers: "accel", key: "B" },
    "viewBookmarksSidebarKb is customized"
  );
  info(`Pressing ${consts.historyDisplay} in new window`);
  focused = BrowserTestUtils.waitForEvent(newWin, "SidebarFocused");
  EventUtils.synthesizeKey("H", consts.historyOptions, newWin);
  await focused;
  ok(true, "Sidebar got focus in new window");
  is(
    newWin.SidebarController.currentID,
    "viewBookmarksSidebar",
    "Bookmarks sidebar is open"
  );
  info(`Pressing ${consts.historyDisplay} in new window`);
  focused = BrowserTestUtils.waitForEvent(
    newWin.gBrowser.selectedBrowser,
    "focus"
  );
  EventUtils.synthesizeKey("H", consts.historyOptions, newWin);
  await focused;
  ok(true, "Tab document browser got focus in new window");

  // Test resetting keys after a new window is opened.
  info("Resetting all keys");
  CustomKeys.resetAll();

  is(
    CustomKeys.getDefaultKey("key_gotoHistory"),
    null,
    "key_gotoHistory is not customized"
  );
  info(`Pressing ${consts.historyDisplay} in new window`);
  focused = BrowserTestUtils.waitForEvent(newWin, "SidebarFocused");
  EventUtils.synthesizeKey("H", consts.historyOptions, newWin);
  await focused;
  ok(true, "Sidebar got focus in new window");
  is(
    newWin.SidebarController.currentID,
    "viewHistorySidebar",
    "History sidebar is open in new window"
  );
  info(`Pressing ${consts.historyDisplay} in new window`);
  focused = BrowserTestUtils.waitForEvent(
    newWin.gBrowser.selectedBrowser,
    "focus"
  );
  EventUtils.synthesizeKey("H", consts.historyOptions, newWin);
  await focused;
  ok(true, "Tab document browser got focus in new window");

  info("Closing new window");
  await BrowserTestUtils.closeWindow(newWin);
});
