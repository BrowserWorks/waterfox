/* Any copyright is dedicated to the Public Domain.
 * http://creativecommons.org/publicdomain/zero/1.0/ */

const { HttpServer } = ChromeUtils.importESModule(
  "resource://testing-common/httpd.sys.mjs"
);
const { ListCatalog } = ChromeUtils.importESModule(
  "resource:///modules/internal/ListCatalog.sys.mjs"
);
const { ListStore } = ChromeUtils.importESModule(
  "resource:///modules/internal/ListStore.sys.mjs"
);
const { ListUpdatesState } = ChromeUtils.importESModule(
  "resource:///modules/internal/ListUpdates.sys.mjs"
);
const { WaterfoxBlockerService: service } = ChromeUtils.importESModule(
  "resource:///modules/WaterfoxBlockerService.sys.mjs"
);

const LIST_URL = "https://lists.example/custom.txt";
const GOOD_LIST = "||updated.example^\n";
const OLD_LIST = "||old.example^\n";
let listServer;
let filename;

add_setup(async function setupLists() {
  do_get_profile();
  service.uninit();
  Services.prefs.setBoolPref("waterfox.blocker.enabled", true);
  Services.prefs.setBoolPref("waterfox.blocker.remoteResourcesEnabled", false);
  Services.prefs.setStringPref(
    "waterfox.blocker.enabledLists",
    JSON.stringify(
      Object.fromEntries(
        (await ListCatalog.loadCatalog()).map(entry => [entry.id, false])
      )
    )
  );
  Services.prefs.setStringPref(
    "waterfox.blocker.filterListUrls",
    JSON.stringify([LIST_URL])
  );
  filename = ListCatalog.customListFilename(LIST_URL);
  listServer = new HttpServer();
  listServer.start(-1);
  registerCleanupFunction(
    () => new Promise(resolve => listServer.stop(resolve))
  );
  registerCleanupFunction(() => service.uninit());
});

function localUpdater() {
  // Custom subscriptions require HTTPS. Route only this subscription to httpd.
  return new ListUpdatesState({
    fetchImpl(url, options) {
      if (url !== LIST_URL) {
        throw new Error(`Unexpected list URL: ${url}`);
      }
      return fetch(
        `http://localhost:${listServer.identity.primaryPort}/custom.txt`,
        options
      );
    },
  });
}

async function seedList(storedFilename) {
  await IOUtils.remove(ListStore.listsDirPath(), {
    ignoreAbsent: true,
    recursive: true,
  });
  await ListStore.ensureListsDir();
  await IOUtils.writeUTF8(ListStore.listPath(storedFilename), OLD_LIST);
  await IOUtils.writeJSON(ListStore.listsMetadataPath(), {
    lists: [
      {
        url: LIST_URL,
        filename: storedFilename,
        etag: '"old"',
        lastModified: "Wed, 21 Oct 2015 07:28:00 GMT",
        lastFetched: Date.now(),
      },
    ],
  });
}

function blocks(host) {
  return JSON.parse(
    service._engine.checkRequestDetailed(
      `https://${host}/script.js`,
      "publisher.example",
      host,
      "script",
      "GET",
      true
    )
  ).matched;
}

add_task(async function test_refresh_preserves_last_good_list() {
  await seedList(filename);
  const path = ListStore.listPath(filename);
  let hits = 0;
  let status = 200;
  let body = GOOD_LIST;
  listServer.registerPathHandler("/custom.txt", (req, res) => {
    hits++;
    res.setStatusLine(
      req.httpVersion,
      status,
      status === 200 ? "OK" : "Unavailable"
    );
    res.setHeader("ETag", body === GOOD_LIST ? '"good"' : '"other"');
    res.write(body);
  });
  service._listUpdatesState = localUpdater();
  try {
    await service.init();
    await service._listUpdatePromise;
    Assert.equal(hits, 0, "The profile already has a fresh list");
    Assert.ok(blocks("old.example"));
    Assert.ok(!blocks("updated.example"));

    await service.refreshListsAndEngine();
    Assert.equal(hits, 1);
    Assert.equal(await IOUtils.readUTF8(path), GOOD_LIST);
    Assert.ok(blocks("updated.example"), "The fetched rule took effect");
    Assert.ok(!blocks("old.example"), "The superseded rule was removed");

    body = OLD_LIST;
    status = 503;
    for (const failure of ["http", "write"]) {
      if (failure === "write") {
        status = 200;
        await IOUtils.makeDirectory(`${path}.tmp`);
      }
      await service.refreshListsAndEngine();
      Assert.equal(
        hits,
        failure === "http" ? 2 : 3,
        `Refresh attempted: ${failure}`
      );
      Assert.equal(await IOUtils.readUTF8(path), GOOD_LIST);
      const {
        lists: [entry],
      } = await IOUtils.readJSON(ListStore.listsMetadataPath());
      Assert.ok(entry.lastError, `Failed ${failure} recorded`);
      Assert.equal(entry.lastError.includes("HTTP 503"), failure === "http");
      Assert.equal(entry.etag, '"good"');
      Assert.ok(
        blocks("updated.example"),
        `Last good rule still works after ${failure} failure`
      );
      Assert.ok(!blocks("old.example"));
    }
  } finally {
    service.uninit();
    await IOUtils.remove(`${path}.tmp`, {
      recursive: true,
      ignoreAbsent: true,
    });
  }
});

async function migrateLegacyList(status) {
  const legacy = "custom-2.txt";
  await seedList(legacy);
  if (status === 200) {
    // An interrupted migration may already have copied unverified bytes.
    await IOUtils.writeUTF8(ListStore.listPath(filename), OLD_LIST);
  }
  const descriptors = await ListCatalog.getListDescriptors();
  const { listRecords } = await ListStore.resolveLocalListRecords(descriptors);
  Assert.ok(
    !listRecords.some(record => record.url === LIST_URL),
    "Positional bytes are quarantined before refresh"
  );
  const requests = [];
  listServer.registerPathHandler("/custom.txt", (req, res) => {
    requests.push([
      req.hasHeader("If-None-Match"),
      req.hasHeader("If-Modified-Since"),
    ]);
    res.setStatusLine(
      req.httpVersion,
      status,
      status === 304 ? "Not Modified" : "OK"
    );
    if (status === 200) {
      res.setHeader("ETag", '"new"');
      res.write(GOOD_LIST);
    }
  });
  await localUpdater().updateIfNeeded();
  Assert.deepEqual(
    requests,
    [[false, false]],
    "Migration requires an unconditional fetch"
  );
  const {
    lists: [entry],
  } = await IOUtils.readJSON(ListStore.listsMetadataPath());
  if (status === 304) {
    Assert.ok(!(await IOUtils.exists(ListStore.listPath(filename))));
    Assert.equal(await IOUtils.readUTF8(ListStore.listPath(legacy)), OLD_LIST);
    Assert.equal(entry.filename, legacy);
    Assert.equal(entry.etag, "");
    Assert.equal(entry.lastModified, "");
    Assert.ok(entry.lastError.includes("Unexpected 304"));
  } else {
    Assert.equal(
      await IOUtils.readUTF8(ListStore.listPath(filename)),
      GOOD_LIST
    );
    Assert.ok(!(await IOUtils.exists(ListStore.listPath(legacy))));
    Assert.equal(entry.filename, filename);
    Assert.equal(entry.etag, '"new"');
  }
}

add_task(async function test_custom_list_migration_forces_full_fetch() {
  await migrateLegacyList(200);
});

add_task(async function test_custom_list_migration_rejects_unconditional_304() {
  await migrateLegacyList(304);
});
