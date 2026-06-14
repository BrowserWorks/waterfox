/* Any copyright is dedicated to the Public Domain.
 * http://creativecommons.org/publicdomain/zero/1.0/ */

"use strict";

const { FirefoxImportMigrator } = ChromeUtils.importESModule(
  "resource:///modules/FirefoxImportMigrator.sys.mjs"
);

add_task(async function test_history_only_profile() {
  let path = PathUtils.join(gProfD.path, "source");
  await IOUtils.makeDirectory(path);
  let url = "https://example.org/";
  let db = await Sqlite.openConnection({
    path: PathUtils.join(path, "places.sqlite"),
  });
  try {
    await db.execute("CREATE TABLE moz_places (id, url, title, hidden)");
    await db.execute(
      "CREATE TABLE moz_bookmarks (id, type, parent, position, title, guid, dateAdded, lastModified, fk)"
    );
    await db.execute(
      "CREATE TABLE moz_historyvisits (place_id, visit_date, visit_type)"
    );
    await db.execute("INSERT INTO moz_places VALUES (1, :url, 'Test', 0)", {
      url,
    });
    for (let days of [10, 40]) {
      await db.execute("INSERT INTO moz_historyvisits VALUES (1, :date, 1)", {
        date: PlacesUtils.toPRTime(dateDaysAgo(days)),
      });
    }
  } finally {
    await db.close();
  }

  let profile = { id: path, name: "History only" };
  let migrator = new FirefoxImportMigrator();
  migrator._getFirefoxProfileRootDirs = () => [gProfD];
  migrator._readProfilesFromRoot = async () => [profile];
  Assert.ok(
    await migrator.isSourceAvailable(),
    "Discover a profile with only older visits"
  );
  let history = MigrationUtils.resourceTypes.HISTORY;
  Assert.equal(await migrator.getMigrateData(profile), history);

  for (let [options, count] of [
    [{ historyMaxAgeInDays: 30 }, 1],
    [{ historyMaxAgeInDays: null }, 2],
    [{ historyMaxAgeInDays: 7 }, 0],
    [undefined, 0],
  ]) {
    await PlacesUtils.history.clear();
    await migrator.migrate(history, false, profile, undefined, options);
    let entry = await PlacesUtils.history.fetch(url, { includeVisits: true });
    Assert.equal(
      entry?.visits.length ?? 0,
      count,
      "Filter visits on each import, not at discovery"
    );
    Assert.equal(
      MigrationUtils.HISTORY_MAX_AGE_IN_DAYS,
      3,
      "Keep the nonwizard default"
    );
  }
});
