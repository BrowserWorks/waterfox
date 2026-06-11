/* Any copyright is dedicated to the Public Domain.
 * http://creativecommons.org/publicdomain/zero/1.0/ */

function handleRequest(request, response) {
  const params = new Map(
    request.queryString.split("&").map(pair => pair.split("="))
  );
  const kind = params.get("case");
  const key = `cached-script-${params.get("token")}`;
  response.setHeader("Access-Control-Allow-Origin", "*", false);
  response.setHeader(
    "Cache-Control",
    kind === "script" ? "max-age=3600" : "no-store",
    false
  );
  if (kind === "hits") {
    response.setHeader("Content-Type", "application/json", false);
    response.write(getState(key) || "0");
    return;
  }
  if (kind === "manifest") {
    response.setHeader("Content-Type", "application/xml", false);
    response.write("<MPD><Ad/><Interstitial/><Content/></MPD>");
    return;
  }
  if (kind === "player") {
    response.setHeader("Content-Type", "application/json", false);
    response.write('{"adPlacements":[1],"adSlots":[2],"video":"content"}');
    return;
  }
  if (kind === "script") {
    setState(key, String(Number(getState(key) || 0) + 1));
    response.setHeader("Content-Type", "application/javascript", false);
    response.write("window.nativeAdScriptRan = true;");
    return;
  }
  response.setHeader("Content-Type", "text/html; charset=utf-8", false);
  response.write(
    "<!doctype html><title>Publisher</title><body>Page content</body>"
  );
}
