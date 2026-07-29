/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

import { AppConstants } from "resource://gre/modules/AppConstants.sys.mjs";

const lazy = {};

ChromeUtils.defineESModuleGetters(lazy, {
  AboutNewTab: "resource:///modules/AboutNewTab.sys.mjs",
  StyleSheetUtils: "resource:///modules/StyleSheetUtils.sys.mjs",
});

const NEWTAB_PREF = "browser.newtab.url";
const ACTIVETAB_PREF = "browser.tabs.copyurl.activetab";
const SHORTCUT_PREF = "browser.tabs.copyurl.shortcut";
const CONFIRM_PREF = "browser.restart_menu.requireconfirm";
const PURGECACHE_PREF = "browser.restart_menu.purgecache";

const CSS_URI = "chrome://browser/content/waterfox/tabfeatures/tabfeatures.css";

export const TabFeatures = {
  _initialized: false,
  _windows: new WeakSet(),
  _customNewTabURL: null,

  init() {
    if (this._initialized) {
      return;
    }
    this._initialized = true;

    lazy.StyleSheetUtils.registerStylesheet(
      CSS_URI,
      Ci.nsIStyleSheetService.AUTHOR_SHEET
    );

    this._applyNewTabURL();
    Services.prefs.addObserver(NEWTAB_PREF, () => this._applyNewTabURL());
  },

  _applyNewTabURL() {
    let url = Services.prefs.getStringPref(NEWTAB_PREF, "");
    if (url) {
      try {
        url = Services.io.newURI(url.trim()).spec;
      } catch {}
      lazy.AboutNewTab.newTabURL = url;
      this._customNewTabURL = lazy.AboutNewTab.newTabURL;
    } else {
      if (
        this._customNewTabURL !== null &&
        lazy.AboutNewTab.newTabURL === this._customNewTabURL
      ) {
        lazy.AboutNewTab.resetNewTabURL();
      }
      this._customNewTabURL = null;
    }
  },


  onWindowOpened(win) {
    if (this._windows.has(win)) {
      return;
    }
    this._windows.add(win);

    const doc = win.document;

    const tabContextMenu = doc.getElementById("tabContextMenu");
    tabContextMenu.addEventListener("popupshowing", event =>
      this.onMenuShowing(event)
    );
    tabContextMenu.addEventListener("popupshown", event =>
      this.onMenuShowing(event)
    );

    doc.getElementById("context_copyTabUrl").addEventListener("command", () => {
      const tab = win.TabContextMenu?.contextTab;
      if (tab?.linkedBrowser) {
        this.copyTabUrl(win, tab.linkedBrowser.currentURI.spec);
      }
    });

    doc
      .getElementById("context_copyAllTabUrls")
      .addEventListener("command", () => this.copyAllTabUrls(win));

    if (AppConstants.platform == "macosx") {
      const restartItem = doc.getElementById("app_restartBrowser");
      restartItem.hidden = !Services.prefs.getBoolPref(
        "browser.restart_menu.showpanelmenubtn",
        true
      );
      restartItem.addEventListener("command", () => this.restartBrowser(win));
    } else {
      // The app menu instantiates from a template, so the button only
      // exists, and needs its listener again, once the menu first opens.
      doc
        .getElementById("appMenu-popup")
        .addEventListener("popupshowing", event => this.onMenuShowing(event));
    }

    this._initNewTabFocus(win);
    this._initCopyShortcut(win);
  },

  onMenuShowing(event) {
    // event.view can be null for popups driven by the native macOS menus.
    const win = event.target.documentGlobal;
    const doc = win.document;

    for (const el of doc.getElementsByClassName("tabFeature")) {
      const pref = el.getAttribute("preference");
      if (pref) {
        el.hidden = !Services.prefs.getBoolPref(pref, false);
      }
    }

    const restartButton = doc.getElementById("appMenu-restart-button");
    if (
      restartButton &&
      !restartButton.hasAttribute("data-restart-handler-attached")
    ) {
      restartButton.addEventListener("command", () => this.restartBrowser(win));
      restartButton.setAttribute("data-restart-handler-attached", "true");
    }
  },

  copyTabUrl(win, url) {
    const clipboard = Cc["@mozilla.org/widget/clipboardhelper;1"].getService(
      Ci.nsIClipboardHelper
    );
    if (Services.prefs.getBoolPref(ACTIVETAB_PREF, false)) {
      url = win.gBrowser.currentURI.spec;
    }
    clipboard.copyString(url);
  },

  copyAllTabUrls(win) {
    const clipboard = Cc["@mozilla.org/widget/clipboardhelper;1"].getService(
      Ci.nsIClipboardHelper
    );
    const urls = win.gBrowser.browsers
      .map(browser => browser.currentURI.spec)
      .filter(spec => !/^about:/i.test(spec));
    clipboard.copyString(urls.join("\n").trim());
  },

  _initNewTabFocus(win) {
    win.gBrowser.tabContainer.addEventListener("TabOpen", event => {
      const browser = win.gBrowser.getBrowserForTab(event.target);
      const url = this._customNewTabURL;
      if (url && /^https?:\/\//.test(url) && url === win.BROWSER_NEW_TAB_URL) {
        const state = win.gURLBar.getBrowserState(browser);
        if (state.urlbarFocused) {
          state.customNewTabURL = url;
        }
      }
      browser.addEventListener(
        "load",
        () => {
          win.setTimeout(() => browser.contentWindow?.focus(), 0);
        },
        { once: true }
      );
    });
  },

  _initCopyShortcut(win) {
    win.document.addEventListener(
      "keydown",
      event => {
        if (!Services.prefs.getBoolPref(SHORTCUT_PREF, true)) {
          return;
        }
        const accel =
          AppConstants.platform == "macosx" ? event.metaKey : event.ctrlKey;
        if (
          !accel ||
          !event.shiftKey ||
          (event.key?.toLowerCase() != "u" && event.code != "KeyU")
        ) {
          return;
        }
        const url = win.gBrowser.currentURI?.spec;
        if (!url) {
          return;
        }
        event.preventDefault();
        event.stopPropagation();
        this.copyTabUrl(win, url);
        this._showCopyNotification(win, url);
      },
      true
    );
  },

  async _showCopyNotification(win, url) {
    try {
      const l10n = new Localization(["browser/waterfox/tabs.ftl"], true);
      const title = l10n.formatValueSync("waterfox-copy-url-notification");
      const text = url.length > 50 ? url.substring(0, 47) + "..." : url;
      Cc["@mozilla.org/alerts-service;1"]
        .getService(Ci.nsIAlertsService)
        .showAlertNotification(
          null,
          title,
          text,
          false,
          "",
          null,
          "tabfeatures-copyurl"
        );
    } catch (_e) {}
  },

  async restartBrowser(win) {
    if (Services.prefs.getBoolPref(CONFIRM_PREF, true)) {
      const l10n = new Localization([
        "branding/brand.ftl",
        "browser/waterfox/tabs.ftl",
      ]);
      const [title, question] = (
        await l10n.formatMessages([
          { id: "restart-prompt-title" },
          { id: "restart-prompt-question" },
        ])
      ).map(message => message.value);
      if (!Services.prompt.confirm(win, title, question)) {
        return;
      }
    }

    if (Services.prefs.getBoolPref(PURGECACHE_PREF, false)) {
      Services.appinfo.invalidateCachesOnRestart();
    }
    Services.startup.quit(
      Services.startup.eRestart | Services.startup.eAttemptQuit
    );
  },
};
