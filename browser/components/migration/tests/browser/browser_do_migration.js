/* Any copyright is dedicated to the Public Domain.
   http://creativecommons.org/publicdomain/zero/1.0/ */

"use strict";

/**
 * Tests that the MigrationWizard can be used to successfully migrate
 * using the InternalTestingProfileMigrator in a few scenarios.
 */
add_task(async function test_successful_migrations() {
  // Scenario 1: A single resource type is available.
  let migration = waitForTestMigration(
    [MigrationUtils.resourceTypes.BOOKMARKS],
    [MigrationUtils.resourceTypes.BOOKMARKS],
    InternalTestingProfileMigrator.testProfile
  );

  await withMigrationWizardDialog(async prefsWin => {
    let dialogBody = prefsWin.document.body;
    let wizard = dialogBody.querySelector("migration-wizard");
    let shadow = wizard.openOrClosedShadowRoot;
    let selector = shadow.querySelector("#browser-profile-selector");

    await new Promise(resolve => prefsWin.requestAnimationFrame(resolve));
    Assert.equal(shadow.activeElement, selector, "Selector should be focused.");

    let wizardDone = BrowserTestUtils.waitForEvent(
      wizard,
      "MigrationWizard:DoneMigration"
    );
    selectResourceTypesAndStartMigration(wizard, [
      MigrationWizardConstants.DISPLAYED_RESOURCE_TYPES.BOOKMARKS,
    ]);
    await migration;
    await wizardDone;

    let dialog = prefsWin.document.querySelector("#migrationWizardDialog");
    let doneButton = shadow.querySelector(
      "div[name='page-progress'] .done-button"
    );

    await new Promise(resolve => prefsWin.requestAnimationFrame(resolve));
    Assert.equal(
      shadow.activeElement,
      doneButton,
      "Done button should be focused."
    );

    let dialogClosed = BrowserTestUtils.waitForEvent(dialog, "close");
    doneButton.click();
    await dialogClosed;
    assertQuantitiesShown(wizard, [
      MigrationWizardConstants.DISPLAYED_RESOURCE_TYPES.BOOKMARKS,
    ]);
  });

  Assert.greater(
    Glean.migration.timeToProduceMigratorList.testGetValue(),
    0,
    "Recorded the time to produce the first migrator list"
  );

  // Scenario 2: Several resource types are available, but only 1
  // is checked / expected.
  migration = waitForTestMigration(
    [
      MigrationUtils.resourceTypes.BOOKMARKS,
      MigrationUtils.resourceTypes.PASSWORDS,
    ],
    [MigrationUtils.resourceTypes.PASSWORDS],
    InternalTestingProfileMigrator.testProfile
  );

  await withMigrationWizardDialog(async prefsWin => {
    let dialogBody = prefsWin.document.body;
    let wizard = dialogBody.querySelector("migration-wizard");
    let shadow = wizard.openOrClosedShadowRoot;
    let selector = shadow.querySelector("#browser-profile-selector");

    await new Promise(resolve => prefsWin.requestAnimationFrame(resolve));
    Assert.equal(shadow.activeElement, selector, "Selector should be focused.");

    let wizardDone = BrowserTestUtils.waitForEvent(
      wizard,
      "MigrationWizard:DoneMigration"
    );
    selectResourceTypesAndStartMigration(wizard, [
      MigrationWizardConstants.DISPLAYED_RESOURCE_TYPES.PASSWORDS,
    ]);
    await migration;
    await wizardDone;

    let dialog = prefsWin.document.querySelector("#migrationWizardDialog");
    let doneButton = shadow.querySelector(
      "div[name='page-progress'] .done-button"
    );

    await new Promise(resolve => prefsWin.requestAnimationFrame(resolve));
    Assert.equal(
      shadow.activeElement,
      doneButton,
      "Done button should be focused."
    );

    let dialogClosed = BrowserTestUtils.waitForEvent(dialog, "close");
    EventUtils.synthesizeMouseAtCenter(doneButton, {}, prefsWin);
    await dialogClosed;
    assertQuantitiesShown(wizard, [
      MigrationWizardConstants.DISPLAYED_RESOURCE_TYPES.PASSWORDS,
    ]);
  });

  // Scenario 3: Several resource types are available, all are checked.
  let allResourceTypeStrs = Object.values(
    MigrationWizardConstants.DISPLAYED_RESOURCE_TYPES
  ).filter(resourceStr => {
    return !MigrationWizardConstants.PROFILE_RESET_ONLY_RESOURCE_TYPES[
      resourceStr
    ];
  });

  let allResourceTypes = allResourceTypeStrs.map(resourceTypeStr => {
    return MigrationUtils.resourceTypes[resourceTypeStr];
  });

  migration = waitForTestMigration(
    allResourceTypes,
    allResourceTypes,
    InternalTestingProfileMigrator.testProfile
  );

  await withMigrationWizardDialog(async prefsWin => {
    let dialogBody = prefsWin.document.body;
    let wizard = dialogBody.querySelector("migration-wizard");
    let shadow = wizard.openOrClosedShadowRoot;
    let selector = shadow.querySelector("#browser-profile-selector");

    await new Promise(resolve => prefsWin.requestAnimationFrame(resolve));
    Assert.equal(shadow.activeElement, selector, "Selector should be focused.");

    let wizardDone = BrowserTestUtils.waitForEvent(
      wizard,
      "MigrationWizard:DoneMigration"
    );
    selectResourceTypesAndStartMigration(wizard, allResourceTypeStrs);
    await migration;
    await wizardDone;
    assertQuantitiesShown(wizard, allResourceTypeStrs);
  });
});

function stubHistoryMigration(sandbox) {
  let migrator = new InternalTestingProfileMigrator();
  let migrateHistory = sinon.spy(callback => callback(true));
  sandbox
    .stub(migrator, "getResources")
    .resolves([
      { type: MigrationUtils.resourceTypes.HISTORY, migrate: migrateHistory },
    ]);
  sandbox
    .stub(MigrationUtils, "availableMigratorKeys")
    .get(() => [InternalTestingProfileMigrator.key]);
  sandbox.stub(MigrationUtils, "getMigrator").resolves(migrator);
  return migrateHistory;
}

add_task(async function test_history_range_per_import() {
  const pref = "browser.migrate.history.maxAgeInDays";
  await SpecialPowers.pushPrefEnv({
    set: [
      [pref, 12],
      ["browser.migrate.interactions.history", true],
    ],
  });
  let sandbox = sinon.createSandbox();
  let migrateHistory = stubHistoryMigration(sandbox);
  try {
    for (let days of [30, null]) {
      await withMigrationWizardDialog(async prefsWin => {
        let wizard = prefsWin.document.querySelector("migration-wizard");
        let shadow = wizard.openOrClosedShadowRoot;
        await new Promise(resolve => prefsWin.requestAnimationFrame(resolve));
        let range = shadow.querySelector("#history-range");
        Assert.equal(range.value, "all", "Each import starts with all history");
        if (days) {
          if (!shadow.querySelector("details").open) {
            shadow.querySelector("summary").click();
          }
          range.value = days;
          range.dispatchEvent(new prefsWin.Event("change", { bubbles: true }));
        }
        let done = BrowserTestUtils.waitForEvent(
          wizard,
          "MigrationWizard:DoneMigration"
        );
        EventUtils.synthesizeMouseAtCenter(
          shadow.querySelector("#import"),
          {},
          prefsWin
        );
        await done;
        Assert.strictEqual(
          migrateHistory.lastCall.args[1],
          days,
          "Range reached the history resource"
        );
        let message = shadow.querySelector(
          '.resource-progress-group[data-resource-type="HISTORY"] .message-text'
        );
        let expected = days
          ? await prefsWin.document.l10n.formatValue(
              "migration-wizard-progress-success-history",
              { maxAgeInDays: days }
            )
          : "All available history";
        await TestUtils.waitForCondition(
          () => message.textContent == expected,
          "Progress shows the selected range"
        );
        Assert.equal(
          Services.prefs.getIntPref(pref),
          12,
          "Global history preference unchanged"
        );
      });
    }
  } finally {
    sandbox.restore();
    await SpecialPowers.popPrefEnv();
  }
});

add_task(async function test_onboarding_history_range() {
  await SpecialPowers.pushPrefEnv({
    set: [
      ["browser.aboutwelcome.enabled", true],
      ["browser.migrate.interactions.history", true],
    ],
  });
  let sandbox = sinon.createSandbox();
  let migrateHistory = stubHistoryMigration(sandbox);
  let tab;
  try {
    tab = await BrowserTestUtils.openNewForegroundTab(
      gBrowser,
      "about:welcome"
    );
    await SpecialPowers.spawn(tab.linkedBrowser, [], async () => {
      let doc = content.document;
      let wizard = doc.getElementById("import-wizard");
      await ContentTaskUtils.waitForCondition(
        () =>
          !doc.getElementById("onboarding").hidden &&
          wizard.shadowRoot
            ?.querySelector("#wizard-deck")
            .getAttribute("selected-view") == "page-selection",
        "Waterfox onboarding and its migration wizard are ready"
      );
      doc.getElementById("next-button").click();
      Assert.ok(
        !doc.getElementById("step-import").hidden,
        "Import step is open"
      );
      let shadow = wizard.shadowRoot;
      shadow.querySelector("summary").click();
      let range = shadow.querySelector("#history-range");
      Assert.ok(
        range.checkVisibility() && !range.disabled,
        "History range is available"
      );
      Assert.equal(range.value, "all", "Onboarding defaults to all history");
      Assert.deepEqual(
        Array.from(range.options, option => option.value),
        ["all", "7", "30", "90", "180", "365"],
        "Onboarding offers every history range"
      );
      range.value = "365";
      range.dispatchEvent(new content.Event("change", { bubbles: true }));
      let done = ContentTaskUtils.waitForEvent(
        wizard,
        "MigrationWizard:DoneMigration"
      );
      shadow.querySelector("#import").click();
      await done;
    });
    Assert.equal(
      migrateHistory.lastCall.args[1],
      365,
      "Onboarding passes the selected range to the importer"
    );
  } finally {
    if (tab) {
      BrowserTestUtils.removeTab(tab);
    }
    sandbox.restore();
    await SpecialPowers.popPrefEnv();
  }
});

/**
 * Tests that if somehow the Migration Wizard requests to import a
 * resource type that the migrator doesn't have the ability to import,
 * that it's ignored and the migration completes normally.
 */
add_task(async function test_invalid_resource_type() {
  let migration = waitForTestMigration(
    [MigrationUtils.resourceTypes.BOOKMARKS],
    [MigrationUtils.resourceTypes.BOOKMARKS],
    InternalTestingProfileMigrator.testProfile
  );

  await withMigrationWizardDialog(async prefsWin => {
    let dialogBody = prefsWin.document.body;
    let wizard = dialogBody.querySelector("migration-wizard");
    let wizardDone = BrowserTestUtils.waitForEvent(
      wizard,
      "MigrationWizard:DoneMigration"
    );

    // The Migration Wizard _shouldn't_ display anything except BOOKMARKS,
    // since that's the only resource type that the selected migrator is
    // supposed to currently support, but we'll check the other checkboxes
    // even though they're hidden just to see what happens.
    selectResourceTypesAndStartMigration(wizard, [
      MigrationWizardConstants.DISPLAYED_RESOURCE_TYPES.BOOKMARKS,
      MigrationWizardConstants.DISPLAYED_RESOURCE_TYPES.PASSWORDS,
      MigrationWizardConstants.DISPLAYED_RESOURCE_TYPES.HISTORY,
      MigrationWizardConstants.DISPLAYED_RESOURCE_TYPES.FORMDATA,
    ]);
    await migration;
    await wizardDone;

    let dialog = prefsWin.document.querySelector("#migrationWizardDialog");
    let shadow = wizard.openOrClosedShadowRoot;
    let doneButton = shadow.querySelector(
      "div[name='page-progress'] .done-button"
    );

    await new Promise(resolve => prefsWin.requestAnimationFrame(resolve));
    Assert.equal(
      shadow.activeElement,
      doneButton,
      "Done button should be focused."
    );

    assertQuantitiesShown(wizard, [
      MigrationWizardConstants.DISPLAYED_RESOURCE_TYPES.BOOKMARKS,
    ]);

    let dialogClosed = BrowserTestUtils.waitForEvent(dialog, "close");
    doneButton.click();
    await dialogClosed;
  });
});
