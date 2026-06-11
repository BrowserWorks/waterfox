/* Any copyright is dedicated to the Public Domain.
 * http://creativecommons.org/publicdomain/zero/1.0/ */

function handleRequest(request, response) {
  const params = new Map(
    request.queryString.split("&").map(pair => {
      const [name, value = ""] = pair.split("=");
      return [decodeURIComponent(name), decodeURIComponent(value)];
    })
  );
  const kind = params.get("case");
  const cache = params.get("cache");
  const key = `response-${params.get("token")}`;
  if (kind === "hits") {
    response.setHeader("Cache-Control", "no-store", false);
    response.setHeader("Content-Type", "application/json", false);
    const loads = Number(getState(key) || 0);
    response.write(
      JSON.stringify(
        cache === "revalidate"
          ? { loads, notModified: Number(getState(`${key}-304`) || 0) }
          : loads
      )
    );
    return;
  }
  setState(key, String(Number(getState(key) || 0) + 1));
  if (kind === "control" || kind === "csp") {
    response.setHeader(
      "Content-Security-Policy",
      "script-src 'nonce-stage3'",
      false
    );
  }
  let cacheControl = "no-store";
  if (cache === "fresh") {
    cacheControl = "max-age=3600";
  } else if (cache === "revalidate") {
    cacheControl = "max-age=0, must-revalidate";
  }
  response.setHeader("Cache-Control", cacheControl, false);
  if (cache) {
    const etag = '"stage3-response-v1"';
    response.setHeader("ETag", etag, false);
    if (
      request.hasHeader("If-None-Match") &&
      request.getHeader("If-None-Match") === etag
    ) {
      setState(`${key}-304`, String(Number(getState(`${key}-304`) || 0) + 1));
      response.setStatusLine(request.httpVersion, 304, "Not Modified");
      return;
    }
  }

  if (kind === "sw-fallback") {
    response.setHeader("Content-Type", "text/plain", false);
    response.write("network-body");
    return;
  }
  if (kind === "sw-synthetic" || kind === "sw-cache") {
    response.setHeader("Content-Type", "text/plain", false);
    response.write("unexpected-network-body");
    return;
  }

  response.setHeader("Content-Type", "text/html; charset=utf-8", false);
  response.write(
    "<!doctype html><html><body>" +
      "<div id='native-keep'>original-body-token</div>" +
      "<script nonce='blocker'>window.nativeAdRan = true;</script>" +
      "<script nonce='stage3'>window.nativeKeepRan = true;</script>" +
      "</body></html>"
  );
}
