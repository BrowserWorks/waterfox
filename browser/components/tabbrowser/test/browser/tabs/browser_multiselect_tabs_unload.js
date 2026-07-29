/* Any copyright is dedicated to the Public Domain.
   http://creativecommons.org/publicdomain/zero/1.0/ */

const { sinon } = ChromeUtils.importESModule(
  "resource://testing-common/Sinon.sys.mjs"
);

async function openTabMenuFor(tab) {
  let tabMenu = tab.ownerDocument.getElementById("tabContextMenu");

  let tabMenuShown = BrowserTestUtils.waitForPopupEvent(tabMenu, "shown");
  EventUtils.synthesizeMouseAtCenter(
    tab,
    { type: "contextmenu" },
    tab.documentGlobal
  );
  await tabMenuShown;

  return tabMenu;
}

async function addBrowserTabs(numberOfTabs) {
  let tabs = [];
  for (let i = 0; i < numberOfTabs; i++) {
    tabs.push(await addTab(`http://mochi.test:8888/#${i}`));
  }
  return tabs;
}

add_setup(async function () {
  await SpecialPowers.pushPrefEnv({
    set: [["test.wait300msAfterTabSwitch", true]],
  });

  // This is helpful to avoid some weird race conditions in the test, specifically
  // the assertion that !this.blankTab in AsyncTabSwitcher when adding a new tab.
  await BrowserTestUtils.loadURIString({
    browser: gBrowser.selectedTab.linkedBrowser,
    uriString: "http://mochi.test:8888/#originalTab",
  });
  let originalTab = gBrowser.selectedTab;
  // switch to Firefox View tab to initialize it
  FirefoxViewHandler.openTab();
  // switch back to the original tab since tests expect this
  await BrowserTestUtils.switchTab(gBrowser, originalTab);
});

add_task(async function test_unload_selected_and_one_other_tab() {
  await SpecialPowers.pushPrefEnv({
    set: [["browser.tabs.unloadTabInContextMenu", true]],
  });

  let [tab1, tab2, tab3] = await addBrowserTabs(3);

  let menuItemUnload = document.getElementById("context_unloadTab");

  await BrowserTestUtils.switchTab(gBrowser, tab1);
  await triggerClickOn(tab2, { ctrlKey: true });

  ok(tab1.multiselected, "Tab1 is multiselected");
  ok(tab2.multiselected, "Tab2 is multiselected");
  ok(!tab3.multiselected, "Tab3 is not multiselected");

  // Check the context menu with a multiselected tabs
  updateTabContextMenu(tab2);
  ok(!menuItemUnload.hidden, "Unload Tab is visible");
  is(
    JSON.parse(menuItemUnload.getAttribute("data-l10n-args")).tabCount,
    2,
    "showing 2 tabs on menu item"
  );

  // Check the context menu with a non-multiselected tab
  updateTabContextMenu(tab3);
  ok(!menuItemUnload.hidden, "Unload Tab is visible");
  is(
    JSON.parse(menuItemUnload.getAttribute("data-l10n-args")).tabCount,
    1,
    "showing 1 tabs on menu item"
  );

  {
    let menu = await openTabMenuFor(tab3);
    let menuHiddenPromise = BrowserTestUtils.waitForPopupEvent(menu, "hidden");
    menu.activateItem(menuItemUnload);
    await menuHiddenPromise;
  }
  await TestUtils.waitForCondition(
    () => !tab3.linkedPanel,
    "Wait for Tab3 to be unloaded"
  );

  updateTabContextMenu(tab3);
  ok(menuItemUnload.hidden, "Unload Tab is hidden after unloading Tab3");
  ok(!tab3.linkedPanel, "Opening the menu did not reload Tab3");

  await BrowserTestUtils.switchTab(gBrowser, tab3);
  await TestUtils.waitForCondition(
    () => tab3.linkedPanel,
    "Wait for Tab3 to be loaded again"
  );

  await BrowserTestUtils.removeTab(tab3);
  await BrowserTestUtils.removeTab(tab2);
  await BrowserTestUtils.removeTab(tab1);
});

add_task(async function test_pending_session_tab_with_panel() {
  await SpecialPowers.pushPrefEnv({
    set: [
      ["browser.tabs.unloadTabInContextMenu", true],
      ["browser.sessionstore.restore_on_demand", true],
      ["browser.sessionstore.restore_tabs_lazily", false],
    ],
  });
  let win = await BrowserTestUtils.openNewBrowserWindow();
  try {
    let restored = BrowserTestUtils.waitForEvent(win, "SSWindowRestored");
    SessionStore.setWindowState(
      win,
      JSON.stringify({
        windows: [
          {
            selected: 1,
            tabs: [
              { entries: [{ url: "https://example.com/loaded" }] },
              { entries: [{ url: "https://example.com/pending" }] },
            ],
          },
        ],
      }),
      true
    );
    await restored;
    let [loaded, pending] = win.gBrowser.tabs;
    ok(
      pending.linkedPanel && pending.linkedBrowser.isRemoteBrowser,
      "Remote panel exists"
    );
    ok(pending.hasAttribute("pending"), "The session tab is still pending");
    let menu = await openTabMenuFor(pending);
    let item = win.document.getElementById("context_unloadTab");
    ok(item.hidden, "Unload Tab is hidden for a pending tab with a panel");
    let hidden = BrowserTestUtils.waitForPopupEvent(menu, "hidden");
    menu.hidePopup();
    await hidden;

    win.gBrowser.selectedTabs = [loaded, pending];
    menu = await openTabMenuFor(pending);
    is(
      win.document.l10n.getAttributes(item).args.tabCount,
      1,
      "The pending panel does not count in a mixed selection"
    );
    let discarded = BrowserTestUtils.waitForEvent(
      loaded,
      "TabBrowserDiscarded"
    );
    menu.activateItem(item);
    await discarded;
    ok(
      pending.hasAttribute("pending"),
      "Unloading did not activate the pending tab"
    );
  } finally {
    await BrowserTestUtils.closeWindow(win);
    await SpecialPowers.popPrefEnv();
  }
});

add_task(async function test_unload_mixed_selection() {
  await SpecialPowers.pushPrefEnv({
    set: [["browser.tabs.unloadTabInContextMenu", true]],
  });

  let [loaded, discarded] = await addBrowserTabs(2);
  let lazyTab = BrowserTestUtils.addTab(gBrowser, "https://example.com/lazy", {
    createLazyBrowser: true,
    skipAnimation: true,
  });
  let item = document.getElementById("context_unloadTab");
  let unload = sinon.spy(gBrowser, "explicitUnloadTabs");
  try {
    await BrowserTestUtils.switchTab(gBrowser, loaded);
    await gBrowser.prepareDiscardBrowser(discarded);
    ok(gBrowser.discardBrowser(discarded), "Discarded a background tab");
    ok(lazyTab.hasAttribute("pending"), "The session tab is pending");
    updateTabContextMenu(lazyTab);
    ok(item.hidden, "Unload Tab is hidden for a lazy session tab");
    ok(!lazyTab.linkedPanel, "Opening the menu left the session tab lazy");

    gBrowser.selectedTabs = [loaded, discarded, lazyTab];
    let menu = await openTabMenuFor(lazyTab);
    is(TabContextMenu.contextTabs.length, 3, "All three tabs are selected");
    ok(!item.hidden, "Unload Tab is visible for a mixed selection");
    is(
      document.l10n.getAttributes(item).args.tabCount,
      1,
      "Only one tab counts"
    );
    let hidden = BrowserTestUtils.waitForPopupEvent(menu, "hidden");
    menu.activateItem(item);
    await hidden;
    await unload.firstCall.returnValue;
    Assert.deepEqual(
      unload.firstCall.args[0],
      [loaded],
      "Only unload the loaded tab"
    );
    ok(!loaded.linkedPanel, "The loaded tab was unloaded");
    ok(
      !discarded.linkedPanel && !lazyTab.linkedPanel,
      "Both other tabs stayed unloaded"
    );
  } finally {
    unload.restore();
    await BrowserTestUtils.removeTab(lazyTab);
    await BrowserTestUtils.removeTab(discarded);
    await BrowserTestUtils.removeTab(loaded);
  }
});

add_task(async function test_unload_one_unselected_tab() {
  await SpecialPowers.pushPrefEnv({
    set: [["browser.tabs.unloadTabInContextMenu", true]],
  });

  let [tab1, tab2, tab3] = await addBrowserTabs(3);

  let menuItemUnload = document.getElementById("context_unloadTab");

  await BrowserTestUtils.switchTab(gBrowser, tab1);
  updateTabContextMenu(tab2);
  ok(!menuItemUnload.hidden, "Unload Tab is visible");
  is(
    JSON.parse(menuItemUnload.getAttribute("data-l10n-args")).tabCount,
    1,
    "showing 1 tab on menu item"
  );
  {
    let menu = await openTabMenuFor(tab2);
    let menuHiddenPromise = BrowserTestUtils.waitForPopupEvent(menu, "hidden");
    menu.activateItem(menuItemUnload);
    await menuHiddenPromise;
  }
  await TestUtils.waitForCondition(
    () => !tab2.linkedPanel,
    "Wait for Tab2 to be unloaded"
  );
  is(gBrowser.selectedTab, tab1, "Should stay on current tab");
  ok(tab1.linkedPanel, "Tab1 still loaded");
  ok(tab3.linkedPanel, "Tab3 still loaded");

  await BrowserTestUtils.removeTab(tab3);
  await BrowserTestUtils.removeTab(tab2);
  await BrowserTestUtils.removeTab(tab1);
});

add_task(async function test_unload_selected_tab() {
  await SpecialPowers.pushPrefEnv({
    set: [["browser.tabs.unloadTabInContextMenu", true]],
  });

  let [tab1, tab2, tab3] = await addBrowserTabs(3);

  let menuItemUnload = document.getElementById("context_unloadTab");

  await BrowserTestUtils.switchTab(gBrowser, tab1);
  updateTabContextMenu(tab1);
  ok(!menuItemUnload.hidden, "Unload Tab is visible");
  is(
    JSON.parse(menuItemUnload.getAttribute("data-l10n-args")).tabCount,
    1,
    "showing 1 tabs on menu item"
  );
  {
    let menu = await openTabMenuFor(tab1);
    let menuHiddenPromise = BrowserTestUtils.waitForPopupEvent(menu, "hidden");
    menu.activateItem(menuItemUnload);
    await menuHiddenPromise;
  }
  await TestUtils.waitForCondition(
    () => !tab1.linkedPanel,
    "Wait for Tab1 to be unloaded"
  );
  is(gBrowser.selectedTab, tab2, "Should select another tab");
  ok(tab2.linkedPanel && tab3.linkedPanel, "Other tabs should be loaded");

  await BrowserTestUtils.removeTab(tab3);
  await BrowserTestUtils.removeTab(tab2);
  await BrowserTestUtils.removeTab(tab1);
});

add_task(async function test_unload_selected_tab_switches_to_loaded_tab() {
  await SpecialPowers.pushPrefEnv({
    set: [["browser.tabs.unloadTabInContextMenu", true]],
  });

  let [tab1, tab2, tab3] = await addBrowserTabs(3);

  let menuItemUnload = document.getElementById("context_unloadTab");

  await BrowserTestUtils.switchTab(gBrowser, tab1);
  updateTabContextMenu(tab2);
  ok(!menuItemUnload.hidden, "Unload Tab is visible");
  {
    let menu = await openTabMenuFor(tab2);
    let menuHiddenPromise = BrowserTestUtils.waitForPopupEvent(menu, "hidden");
    menu.activateItem(menuItemUnload);
    await menuHiddenPromise;
  }
  await TestUtils.waitForCondition(
    () => !tab2.linkedPanel,
    "Wait for Tab2 to be unloaded"
  );

  updateTabContextMenu(tab1);
  ok(!menuItemUnload.hidden, "Unload Tab is visible");
  {
    let menu = await openTabMenuFor(tab1);
    let menuHiddenPromise = BrowserTestUtils.waitForPopupEvent(menu, "hidden");
    menu.activateItem(menuItemUnload);
    await menuHiddenPromise;
  }
  await TestUtils.waitForCondition(
    () => !tab1.linkedPanel,
    "Wait for Tab1 to be unloaded"
  );

  is(gBrowser.selectedTab, tab3, "Should select another loaded tab");

  await BrowserTestUtils.removeTab(tab3);
  await BrowserTestUtils.removeTab(tab2);
  await BrowserTestUtils.removeTab(tab1);
});

add_task(
  async function test_unload_selected_tab_with_no_others_loaded_switches_to_firefoxview() {
    await SpecialPowers.pushPrefEnv({
      set: [["browser.tabs.unloadTabInContextMenu", true]],
    });

    let originalTab = gBrowser.selectedTab;
    let [tab1] = await addBrowserTabs(1);

    let menuItemUnload = document.getElementById("context_unloadTab");

    await BrowserTestUtils.switchTab(gBrowser, tab1);
    updateTabContextMenu(originalTab);
    ok(!menuItemUnload.hidden, "Unload Tab is visible");
    {
      let menu = await openTabMenuFor(originalTab);
      let menuHiddenPromise = BrowserTestUtils.waitForPopupEvent(
        menu,
        "hidden"
      );
      menu.activateItem(menuItemUnload);
      await menuHiddenPromise;
    }
    await TestUtils.waitForCondition(
      () => !originalTab.linkedPanel,
      "Wait for original tab to be unloaded"
    );

    updateTabContextMenu(tab1);
    ok(!menuItemUnload.hidden, "Unload Tab is visible");
    {
      let menu = await openTabMenuFor(tab1);
      let menuHiddenPromise = BrowserTestUtils.waitForPopupEvent(
        menu,
        "hidden"
      );
      menu.activateItem(menuItemUnload);
      await menuHiddenPromise;
    }
    await TestUtils.waitForCondition(
      () => !tab1.linkedPanel,
      "Wait for Tab1 to be unloaded"
    );

    is(
      gBrowser.selectedTab,
      FirefoxViewHandler.tab,
      "Should select Firefox View"
    );

    await BrowserTestUtils.removeTab(tab1);
    // Switch back to the original tab so as not to mess up subsequent tests
    await BrowserTestUtils.switchTab(gBrowser, originalTab);
  }
);

add_task(async function test_unload_all_tabs() {
  await SpecialPowers.pushPrefEnv({
    set: [["browser.tabs.unloadTabInContextMenu", true]],
  });

  let originalTab = gBrowser.selectedTab;
  let [tab1, tab2, tab3] = await addBrowserTabs(3);

  let menuItemUnload = document.getElementById("context_unloadTab");

  await triggerClickOn(tab1, { ctrlKey: true });
  await triggerClickOn(tab2, { ctrlKey: true });
  await triggerClickOn(tab3, { ctrlKey: true });
  updateTabContextMenu(originalTab);
  ok(!menuItemUnload.hidden, "Unload Tab is visible");
  is(
    JSON.parse(menuItemUnload.getAttribute("data-l10n-args")).tabCount,
    4,
    "showing 4 tabs on menu item"
  );
  {
    let menu = await openTabMenuFor(originalTab);
    let menuHiddenPromise = BrowserTestUtils.waitForPopupEvent(menu, "hidden");
    menu.activateItem(menuItemUnload);
    await menuHiddenPromise;
  }
  await TestUtils.waitForCondition(
    () =>
      !originalTab.linkedPanel &&
      !tab1.linkedPanel &&
      !tab2.linkedPanel &&
      !tab3.linkedPanel,
    "Wait for all tabs to be unloaded"
  );
  is(
    gBrowser.selectedTab,
    FirefoxViewHandler.tab,
    "Should select Firefox View tab"
  );

  await BrowserTestUtils.removeTab(tab3);
  await BrowserTestUtils.removeTab(tab2);
  await BrowserTestUtils.removeTab(tab1);
});

add_task(async function test_unload_all_tabs_no_firefox_view() {
  await SpecialPowers.pushPrefEnv({
    set: [["browser.tabs.unloadTabInContextMenu", true]],
  });

  // Remove Firefox View tab and button from toolbar
  gBrowser.removeTab(FirefoxViewHandler.tab);
  const firefoxViewPlacement = CustomizableUI.getPlacementOfWidget(
    "firefox-view-button"
  );
  CustomizableUI.removeWidgetFromArea("firefox-view-button");

  let originalTab = gBrowser.selectedTab;
  let [tab1, tab2, tab3] = await addBrowserTabs(3);

  let menuItemUnload = document.getElementById("context_unloadTab");

  await triggerClickOn(tab1, { ctrlKey: true });
  await triggerClickOn(tab2, { ctrlKey: true });
  await triggerClickOn(tab3, { ctrlKey: true });
  updateTabContextMenu(originalTab);
  ok(!menuItemUnload.hidden, "Unload Tab is visible");
  is(
    JSON.parse(menuItemUnload.getAttribute("data-l10n-args")).tabCount,
    4,
    "showing 4 tabs on menu item"
  );
  {
    let menu = await openTabMenuFor(originalTab);
    let menuHiddenPromise = BrowserTestUtils.waitForPopupEvent(menu, "hidden");
    menu.activateItem(menuItemUnload);
    await menuHiddenPromise;
  }
  await TestUtils.waitForCondition(
    () =>
      !originalTab.linkedPanel &&
      !tab1.linkedPanel &&
      !tab2.linkedPanel &&
      !tab3.linkedPanel,
    "Wait for all tabs to be unloaded"
  );
  ok(
    !FirefoxViewHandler.tab,
    "Should not open Firefox View (since the button is not present)"
  );

  await BrowserTestUtils.removeTab(gBrowser.selectedTab);
  // restore Firefox View since other tests expect it
  CustomizableUI.addWidgetToArea(
    "firefox-view-button",
    firefoxViewPlacement.area,
    firefoxViewPlacement.position
  );
  FirefoxViewHandler.openTab();

  await BrowserTestUtils.removeTab(tab3);
  await BrowserTestUtils.removeTab(tab2);
  await BrowserTestUtils.removeTab(tab1);
});

add_task(async function test_unload_all_tabs_hidden_private_window() {
  await SpecialPowers.pushPrefEnv({
    set: [["browser.tabs.unloadTabInContextMenu", true]],
  });

  // When unloading all tabs in a private window, the Firefox View button is
  // not present, so make sure we don't show Firefox View when unloading all tabs.
  let newWindow = await BrowserTestUtils.openNewBrowserWindow({
    private: true,
  });

  let originalTab = newWindow.gBrowser.selectedTab;
  originalTab.focus();
  let menuItemUnload = newWindow.document.getElementById("context_unloadTab");
  ok(!menuItemUnload.hidden, "Unload Tab is visible");
  is(
    JSON.parse(menuItemUnload.getAttribute("data-l10n-args")).tabCount,
    1,
    "showing 1 tab on menu item"
  );
  {
    let menu = await openTabMenuFor(originalTab);
    let menuHiddenPromise = BrowserTestUtils.waitForPopupEvent(menu, "hidden");
    menu.activateItem(menuItemUnload);
    await menuHiddenPromise;
  }
  await TestUtils.waitForCondition(
    () => !originalTab.linkedPanel,
    "Wait for tab to be unloaded"
  );
  ok(
    !newWindow.FirefoxViewHandler.tab,
    "Should not open Firefox View (since the button is hidden)"
  );

  await BrowserTestUtils.closeWindow(newWindow);
});

add_task(async function test_pref_off_does_not_show_unload_menu_item() {
  await SpecialPowers.pushPrefEnv({
    set: [["browser.tabs.unloadTabInContextMenu", false]],
  });

  let originalTab = gBrowser.selectedTab;
  let menuItemUnload = document.getElementById("context_unloadTab");
  updateTabContextMenu(originalTab);
  ok(menuItemUnload.hidden, "Unload Tab is hidden");
});

add_task(
  async function test_cannot_unload_tab_does_not_show_unload_menu_item() {
    await SpecialPowers.pushPrefEnv({
      set: [["browser.tabs.unloadTabInContextMenu", true]],
    });

    let tab1 = await addTab("about:config");
    let menuItemUnload = document.getElementById("context_unloadTab");
    updateTabContextMenu(tab1);
    ok(menuItemUnload.hidden, "Unload Tab is hidden");

    let lazyTab = BrowserTestUtils.addTab(gBrowser, "https://example.com/", {
      createLazyBrowser: true,
    });
    await BrowserTestUtils.switchTab(gBrowser, tab1);
    gBrowser.selectedTabs = [tab1, lazyTab];
    updateTabContextMenu(lazyTab);
    ok(menuItemUnload.hidden, "A non-remote and a lazy tab cannot be unloaded");
    is(
      document.l10n.getAttributes(menuItemUnload).args.tabCount,
      0,
      "No eligible tabs"
    );

    await BrowserTestUtils.removeTab(lazyTab);
    await BrowserTestUtils.removeTab(tab1);
  }
);

add_task(async function test_cleanup() {
  await BrowserTestUtils.removeTab(FirefoxViewHandler.tab);
});
