/* Any copyright is dedicated to the Public Domain.
 * http://creativecommons.org/publicdomain/zero/1.0/ */

const { LIST_DESCRIPTOR_ORIGIN_CATALOG, LIST_DESCRIPTOR_ORIGIN_CUSTOM } =
  ChromeUtils.importESModule(
    "resource:///modules/internal/ListCatalog.sys.mjs"
  );
const {
  MAX_LIST_BYTES,
  fetchList,
  getListFetchRedirectMode,
  readListResponseText,
} = ChromeUtils.importESModule(
  "resource:///modules/internal/ListUpdates.sys.mjs"
);

add_task(async function test_declared_length_checked_before_reading() {
  let touchedBody = false;
  await Assert.rejects(
    readListResponseText({
      headers: new Headers({ "Content-Length": String(MAX_LIST_BYTES + 1) }),
      get body() {
        touchedBody = true;
        throw new Error("Oversized response body accessed");
      },
    }),
    /Fetched list exceeds/
  );
  Assert.ok(!touchedBody, "An oversized response is rejected before reading");
});

add_task(async function test_stream_over_cap_is_cancelled() {
  const chunks = [new Uint8Array(MAX_LIST_BYTES), new Uint8Array(1)];
  let cancelled = false;
  const response = new Response(
    new ReadableStream(
      {
        pull(controller) {
          if (chunks.length) {
            controller.enqueue(chunks.shift());
          } else {
            controller.close();
          }
        },
        cancel() {
          cancelled = true;
        },
      },
      { highWaterMark: 0 }
    )
  );
  await Assert.rejects(readListResponseText(response), /Fetched list exceeds/);
  Assert.ok(cancelled, "The reader cancels after streaming past the limit");
});

add_task(async function test_redirect_policy() {
  const { HttpServer } = ChromeUtils.importESModule(
    "resource://testing-common/httpd.sys.mjs"
  );
  const server = new HttpServer();
  let hits = 0;
  server.registerPathHandler("/redirect", (req, res) => {
    res.setStatusLine(req.httpVersion, 302, "Found");
    res.setHeader("Location", "/list");
  });
  server.registerPathHandler("/list", (_req, res) => {
    hits++;
    res.write("||ads.example^\n");
  });
  server.start(-1);
  try {
    for (const listOrigin of [
      LIST_DESCRIPTOR_ORIGIN_CUSTOM,
      LIST_DESCRIPTOR_ORIGIN_CATALOG,
    ]) {
      const descriptor = {
        listOrigin,
        url: `http://localhost:${server.identity.primaryPort}/redirect`,
      };
      const result = fetchList(
        descriptor,
        null,
        false,
        getListFetchRedirectMode(descriptor)
      );
      if (listOrigin === LIST_DESCRIPTOR_ORIGIN_CUSTOM) {
        await Assert.rejects(result, /custom list URL redirected/);
        Assert.equal(hits, 0, "Custom list did not follow the redirect");
      } else {
        Assert.equal((await result).text, "||ads.example^\n");
        Assert.equal(hits, 1, "Curated list followed the redirect");
      }
    }
  } finally {
    await new Promise(resolve => server.stop(resolve));
  }
});
