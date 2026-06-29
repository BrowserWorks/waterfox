const { LightweightThemeManager } = ChromeUtils.importESModule(
  "resource://gre/modules/LightweightThemeManager.sys.mjs"
);
const { WaterfoxTheme } = ChromeUtils.importESModule(
  "resource:///modules/WaterfoxTheme.sys.mjs"
);
const {
  WaterfoxThemeColors,
  WATERFOX_THEME_COLOR_PREF,
  WATERFOX_THEME_ID,
  WATERFOX_THEME_MODE_PREF,
} = ChromeUtils.importESModule(
  "resource:///modules/WaterfoxThemeColors.sys.mjs"
);

const DEFAULT_THEME_ID = "default-theme@mozilla.org";
const MODE_PREF = "browser.theme.waterfox.chromeSheet";
const THEME_PREF = "extensions.activeThemeID";
const THEME_UPDATE_TOPIC = "lightweight-theme-styling-update";

function assertLoaded(loaded, message) {
  is(WaterfoxTheme.stylesEnabled, loaded, message);
}

function makeThemeData(id, toolbarColor) {
  return LightweightThemeManager.themeDataFrom(
    { colors: { toolbar: toolbarColor } },
    null,
    null,
    Services.io.newURI("resource://gre/"),
    id,
    "1.0",
    null
  );
}

function updateTheme(data) {
  LightweightThemeManager.fallbackThemeData = data;
  Services.obs.notifyObservers(data, THEME_UPDATE_TOPIC);
}

function waitForMainThread() {
  return new Promise(resolve => Services.tm.dispatchToMainThread(resolve));
}

async function withPaletteSelection(task) {
  const originalThemeData = LightweightThemeManager.themeData;
  await SpecialPowers.pushPrefEnv({
    set: [
      [THEME_PREF, DEFAULT_THEME_ID],
      [WATERFOX_THEME_MODE_PREF, "light"],
      [WATERFOX_THEME_COLOR_PREF, "pine"],
    ],
  });

  try {
    await task();
  } finally {
    await SpecialPowers.popPrefEnv();
    updateTheme(originalThemeData);
    await waitForMainThread();
  }
}

add_task(async function test_default_state() {
  is(Services.prefs.getIntPref(MODE_PREF), 0, "The sheet defaults on");
  assertLoaded(true, "The chrome sheet loads by default");
});

add_task(async function test_on_off() {
  await SpecialPowers.pushPrefEnv({ set: [[MODE_PREF, 2]] });
  assertLoaded(false, "Off keeps the stock look");
  await SpecialPowers.popPrefEnv();

  await SpecialPowers.pushPrefEnv({ set: [[MODE_PREF, 0]] });
  assertLoaded(true, "On applies Lepton with every theme");

  await SpecialPowers.pushPrefEnv({
    set: [[THEME_PREF, "some-third-party-theme@example.com"]],
  });
  assertLoaded(true, "On stays enabled with a third party theme");
  await SpecialPowers.popPrefEnv();
  await SpecialPowers.popPrefEnv();
});

add_task(async function test_legacy_mode_is_enabled() {
  await SpecialPowers.pushPrefEnv({ set: [[MODE_PREF, 1]] });

  await SpecialPowers.pushPrefEnv({
    set: [[THEME_PREF, "some-third-party-theme@example.com"]],
  });
  assertLoaded(true, "Legacy mode 1 stays enabled with a third party theme");
  await SpecialPowers.popPrefEnv();
  await SpecialPowers.popPrefEnv();
});

add_task(async function test_palette_reapplies_after_default_theme_update() {
  await withPaletteSelection(async () => {
    const { AddonManager } = ChromeUtils.importESModule(
      "resource://gre/modules/AddonManager.sys.mjs"
    );
    const darkTheme = await AddonManager.getAddonByID(
      "firefox-compact-dark@mozilla.org"
    );
    await darkTheme.enable();
    Services.prefs.clearUserPref(WATERFOX_THEME_MODE_PREF);
    await WaterfoxThemeColors.setColor("default");
    is(
      Services.prefs.getStringPref(THEME_PREF),
      DEFAULT_THEME_ID,
      "Selecting a palette replaces the legacy built-in theme"
    );
    is(
      WaterfoxThemeColors.getMode(),
      "dark",
      "Retain the legacy dark appearance"
    );
    WaterfoxThemeColors.setColor("pine");
    WaterfoxThemeColors.setMode("light");
    const updates = [];
    const observer = subject => {
      updates.push(subject.wrappedJSObject.theme?.id);
    };
    Services.obs.addObserver(observer, THEME_UPDATE_TOPIC);

    try {
      const reapplied = TestUtils.topicObserved(
        THEME_UPDATE_TOPIC,
        subject => subject.wrappedJSObject.theme?.id === WATERFOX_THEME_ID
      );
      updateTheme(makeThemeData(DEFAULT_THEME_ID, "#ffffff"));
      await reapplied;
      await waitForMainThread();

      is(
        LightweightThemeManager.themeData.theme.id,
        WATERFOX_THEME_ID,
        "The Waterfox palette replaces the late default theme update"
      );
      is(
        LightweightThemeManager.themeData.theme.toolbarColor,
        "#f0fcf5",
        "The persisted palette is reapplied"
      );
      Assert.deepEqual(
        [
          LightweightThemeManager.themeData.theme.popup_highlight,
          LightweightThemeManager.themeData.theme.popup_highlight_text,
        ],
        ["#178348", "#ffffff"],
        "The reapplied palette supplies popup selection colors"
      );
      is(
        updates.filter(id => id === WATERFOX_THEME_ID).length,
        1,
        "The Waterfox theme update does not loop"
      );
      is(
        updates[updates.length - 1],
        WATERFOX_THEME_ID,
        "The Waterfox theme is the final update"
      );
    } finally {
      Services.obs.removeObserver(observer, THEME_UPDATE_TOPIC);
    }
  });
});

add_task(async function test_palette_init_preserves_restored_theme() {
  await withPaletteSelection(async () => {
    const id = "restored-theme@example.com";
    const data = makeThemeData(id, "#123456");
    WaterfoxThemeColors.uninit();
    try {
      updateTheme(data);
    } finally {
      WaterfoxThemeColors.init();
    }
    is(
      LightweightThemeManager.themeData.theme.id,
      id,
      "A restored theme wins even while the active theme pref is still default"
    );
    WaterfoxThemeColors.clear();
    is(
      LightweightThemeManager.themeData.theme?.id,
      id,
      "Clearing the palette does not discard the restored theme"
    );
    Services.prefs.setStringPref(THEME_PREF, id);
    WaterfoxThemeColors.setColor("pine");
    is(
      document.documentElement.getAttribute("theme-effective-id"),
      id,
      "Changing the saved palette leaves the extension theme in the window"
    );
  });
});

add_task(async function test_theme_colors_with_browser_styles() {
  await withPaletteSelection(async () => {
    const id = "translucent-theme@example.com";
    const selected = "rgba(175, 220, 255, 0.25)";
    const data = LightweightThemeManager.themeDataFrom(
      {
        colors: { toolbar: "rgba(3, 20, 37, 0.57)", tab_selected: selected },
        images: {
          additional_backgrounds: ["chrome://global/skin/icons/more.svg"],
        },
      },
      null,
      null,
      Services.io.newURI("resource://gre/"),
      id,
      "1.0",
      null
    );
    await forEachWaterfoxStyle(async style => {
      Services.prefs.setStringPref(THEME_PREF, id);
      updateTheme(data);
      const tab = gBrowser.selectedTab.querySelector(".tab-background");
      const css = getComputedStyle(tab);
      assertLoaded(true, `${style}: keep the layout sheet`);
      is(css.backgroundColor, selected, `${style}: use the theme's tab color`);
      is(
        css.backgroundImage,
        "none",
        `${style}: no toolbar gradient over the tab`
      );
      ok(
        getComputedStyle(document.body).backgroundImage.includes("more.svg"),
        `${style}: keep the theme's additional background`
      );
      if (style == "photon") {
        is(css.marginBottom, "0px", "Photon tabs still connect to the toolbar");
      }

      Services.prefs.setStringPref(THEME_PREF, DEFAULT_THEME_ID);
      updateTheme(makeThemeData(DEFAULT_THEME_ID, "#ffffff"));
      await waitForMainThread();
      is(
        LightweightThemeManager.themeData.theme.id,
        WATERFOX_THEME_ID,
        `${style}: returning to the default theme restores the saved palette`
      );
      if (style == "photon") {
        is(
          getComputedStyle(tab).backgroundColor,
          "rgb(240, 252, 245)",
          "Photon matches the toolbar again with the Pine palette"
        );
        isnot(
          css.backgroundImage,
          "none",
          "Photon restores its toolbar gradient for the Waterfox palette"
        );
      }
    });
  });
});

add_task(async function test_pending_reapply_preserves_new_theme_update() {
  await withPaletteSelection(async () => {
    const thirdPartyThemeId = "third-party-theme@example.com";
    const updates = [];
    const observer = subject => {
      updates.push(subject.wrappedJSObject.theme?.id);
    };
    Services.obs.addObserver(observer, THEME_UPDATE_TOPIC);

    try {
      updateTheme(makeThemeData(DEFAULT_THEME_ID, "#ffffff"));
      updateTheme(makeThemeData(thirdPartyThemeId, "#000000"));
      await waitForMainThread();

      is(
        LightweightThemeManager.themeData.theme.id,
        thirdPartyThemeId,
        "A newer third-party theme update is preserved"
      );
      ok(
        !updates.includes(WATERFOX_THEME_ID),
        "The pending Waterfox reapply is cancelled"
      );

      Services.prefs.clearUserPref(WATERFOX_THEME_MODE_PREF);
      Services.prefs.clearUserPref(WATERFOX_THEME_COLOR_PREF);
      updateTheme(makeThemeData(thirdPartyThemeId, "#000000"));
      Services.prefs.setStringPref(THEME_PREF, thirdPartyThemeId);
      is(
        LightweightThemeManager.themeData.theme?.id,
        thirdPartyThemeId,
        "Selecting a third-party theme without a palette preserves its data"
      );
    } finally {
      Services.obs.removeObserver(observer, THEME_UPDATE_TOPIC);
    }
  });
});
