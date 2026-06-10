/* Any copyright is dedicated to the Public Domain.
 * http://creativecommons.org/publicdomain/zero/1.0/ */

const { LIST_DESCRIPTOR_ORIGIN_CUSTOM, ListCatalog } =
  ChromeUtils.importESModule(
    "resource:///modules/internal/ListCatalog.sys.mjs"
  );
const { ListStore } = ChromeUtils.importESModule(
  "resource:///modules/internal/ListStore.sys.mjs"
);
const { ListUpdatesState } = ChromeUtils.importESModule(
  "resource:///modules/internal/ListUpdates.sys.mjs"
);

do_get_profile();

add_task(async function test_list_updates_are_serialized() {
  const descriptor = {
    filename: "shared.txt",
    listOrigin: LIST_DESCRIPTOR_ORIGIN_CUSTOM,
    url: "https://lists.example/shared.txt",
  };
  const originalDescriptors = ListCatalog.getListDescriptors;
  const originalWrite = ListStore.writeText;
  const written = Promise.withResolvers();
  const resume = Promise.withResolvers();
  const pending = [];
  const secondBody = "||second.example^\n";
  let secondValidator;
  try {
    ListCatalog.getListDescriptors = async () => [descriptor];
    ListStore.writeText = async (path, text) => {
      await originalWrite(path, text);
      written.resolve();
      await resume.promise;
    };
    const first = new ListUpdatesState({
      fetchImpl: () =>
        new Response("||first.example^\n", { headers: { ETag: '"first"' } }),
    });
    const second = new ListUpdatesState({
      fetchImpl: (_url, { headers }) => {
        secondValidator = headers.get("If-None-Match");
        return new Response(secondBody, { headers: { ETag: '"second"' } });
      },
    });
    pending.push(first.updateIfNeeded());
    await Promise.race([
      written.promise,
      pending[0].then(() => {
        throw new Error("First updater did not reach the list write");
      }),
    ]);
    pending.push(second.updateIfNeeded(true));
    resume.resolve();
    await Promise.all(pending);

    Assert.equal(
      secondValidator,
      '"first"',
      "The second writer saw the first writer's committed validator"
    );
    Assert.equal(
      await IOUtils.readUTF8(ListStore.listPath(descriptor.filename)),
      secondBody
    );
    const {
      lists: [entry],
    } = await IOUtils.readJSON(ListStore.listsMetadataPath());
    Assert.equal(entry.filename, descriptor.filename);
    Assert.equal(
      entry.etag,
      '"second"',
      "The saved validator belongs to the saved bytes"
    );
  } finally {
    resume.resolve();
    await Promise.allSettled(pending);
    ListCatalog.getListDescriptors = originalDescriptors;
    ListStore.writeText = originalWrite;
  }
});
