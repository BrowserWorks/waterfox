/* Any copyright is dedicated to the Public Domain.
 * http://creativecommons.org/publicdomain/zero/1.0/ */

function createEngine() {
  return Cc["@waterfox.com/waterfox-blocker-engine;1"].createInstance(
    Ci.nsIWaterfoxBlockerEngine
  );
}

add_task(function test_to_drops_public_suffix_across_cache_reload() {
  const compiled = createEngine();
  compiled.initFromLists([
    "/ad.js$script,to=co.uk|example.co.uk\n@@/ad.js$script,to=allowed.example.co.uk",
  ]);
  const reloaded = createEngine();
  reloaded.initFromCache(compiled.serialize());

  for (const [phase, engine] of [
    ["compiled", compiled],
    ["reloaded", reloaded],
  ]) {
    for (const [host, blocked, excepted] of [
      ["cdn.example.co.uk", true, false],
      ["other.co.uk", false, false],
      ["allowed.example.co.uk", false, true],
    ]) {
      const result = JSON.parse(
        engine.checkRequestDetailed(
          `https://${host}/ad.js`,
          "publisher.example",
          host,
          "script",
          "GET",
          true
        )
      );
      Assert.equal(result.matched, blocked, `${phase}: block for ${host}`);
      Assert.equal(
        result.exception,
        excepted,
        `${phase}: exception for ${host}`
      );
    }
  }
});
