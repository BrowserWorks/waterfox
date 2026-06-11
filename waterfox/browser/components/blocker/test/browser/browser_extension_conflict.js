/* Any copyright is dedicated to the Public Domain.
 * http://creativecommons.org/publicdomain/zero/1.0/ */

const { PromptTestUtils } = ChromeUtils.importESModule(
  "resource://testing-common/PromptTestUtils.sys.mjs"
);

add_task(async function test_keep_extension_blocker() {
  const enabledPref = "waterfox.blocker.enabled";
  const id = "adnauseam@rednoise.org";
  const name = "Conflict test extension";
  const fixture = `https://example.org${FIXTURE_DIRECTORY}file_native_blocker.sjs`;
  const probe = `${fixture}?case=extension-conflict`;
  const catalog = await blocker.getFilterListCatalog();
  const disabledLists = Object.fromEntries(
    catalog.map(list => [list.id, false])
  );

  await SpecialPowers.pushPrefEnv({
    set: [
      [enabledPref, false],
      ["waterfox.blocker.enabledLists", JSON.stringify(disabledLists)],
      ["waterfox.blocker.filterListUrls", "[]"],
      ["waterfox.blocker.remoteResourcesEnabled", false],
      ["waterfox.blocker.ui.enabled", true],
      ["waterfox.blocker.coexist", false],
      // Skip the separate upgrade notification, not the re-enable prompt.
      ["waterfox.blocker.extensionDetectionDismissed", true],
    ],
  });
  const originalFilters = await blocker.getCustomFiltersText();
  registerCleanupFunction(() => blocker.setCustomFiltersText(originalFilters));
  await blocker.setCustomFiltersText(
    `${originalFilters}\n|${probe}|$xmlhttprequest`
  );
  await SpecialPowers.pushPrefEnv({ set: [[enabledPref, true]] });
  await blocker.whenEngineReady();

  await BrowserTestUtils.withNewTab(fixture, async browser => {
    const browserId = browser.browsingContext.browserId;
    const before = blocker.getBlockedCount(browserId);
    Assert.ok(
      !(await contentFetch(browser, probe)).success,
      "The probe is blocked"
    );
    Assert.equal(
      blocker.getBlockedCount(browserId),
      before + 1,
      "Waterfox blocked it"
    );

    Services.prefs.setBoolPref(enabledPref, false);
    const extension = ExtensionTestUtils.loadExtension({
      useAddonManager: "temporary",
      manifest: { name, browser_specific_settings: { gecko: { id } } },
    });
    await extension.startup();
    try {
      const prompt = PromptTestUtils.waitForPrompt(browser, {
        modalType: Services.prompt.MODAL_TYPE_TAB,
        promptType: "confirmEx",
      });
      Services.prefs.setBoolPref(enabledPref, true);
      const dialog = await prompt;
      const message = dialog.ui.infoBody.textContent;
      await PromptTestUtils.handlePrompt(dialog, { buttonNumClick: 1 });
      Assert.ok(
        message.includes(name),
        "The conflict prompt names the installed extension"
      );

      await TestUtils.waitForCondition(
        () => !blocker.isEnabled(),
        "Keep extension turns Waterfox blocking off"
      );
      Assert.ok(
        WebExtensionPolicy.getByID(id)?.active,
        "The extension stays active"
      );
      Assert.ok(
        (await contentFetch(browser, probe)).success,
        "The formerly blocked request reaches the fixture"
      );
    } finally {
      await extension.unload();
    }
  });
});
