/* Any copyright is dedicated to the Public Domain.
 * http://creativecommons.org/publicdomain/zero/1.0/ */

const { ListStore } = ChromeUtils.importESModule(
  "resource:///modules/internal/ListStore.sys.mjs"
);

add_task(async function test_chase_dip_exception_is_narrow() {
  const records = await ListStore.withWaterfoxUnbreakRecord([
    {
      filename: "test-blocking.txt",
      text: "/__imp_apg__/*\n||analytics.chase.com^",
      url: "waterfox://test-blocking",
    },
  ]);
  const engine = Cc["@waterfox.com/waterfox-blocker-engine;1"].createInstance(
    Ci.nsIWaterfoxBlockerEngine
  );
  engine.initFromLists(records.map(record => record.text));

  const dip = "https://securej.chase.com/__imp_apg__/api/dip/v1/dip";
  for (const [url, source, thirdParty, excepted] of [
    [dip, "secure.chase.com", false, true],
    [dip, "example.com", true, false],
    [dip.replace("https:", "http:"), "secure.chase.com", false, false],
    [dip.replace("securej.", "sub.securej."), "secure.chase.com", false, false],
    [
      "https://analytics.chase.com/events/authentication",
      "secure.chase.com",
      false,
      false,
    ],
  ]) {
    const result = JSON.parse(
      engine.checkRequestDetailed(
        url,
        source,
        Services.io.newURI(url).host,
        "xmlhttprequest",
        "GET",
        thirdParty
      )
    );
    Assert.equal(
      result.exception,
      excepted,
      `Exception for ${url} from ${source}`
    );
    Assert.equal(result.matched, !excepted, `Block for ${url} from ${source}`);
  }
});
