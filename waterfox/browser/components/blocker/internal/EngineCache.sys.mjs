/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

import { ListStore } from "resource:///modules/internal/ListStore.sys.mjs";
import {
  ListCatalog,
  WATERFOX_UNBREAK_DESCRIPTOR,
} from "resource:///modules/internal/ListCatalog.sys.mjs";

const ENGINE_CACHE_NAME_RE = /^adblock-engine\..+\.cache$/;
const CACHE_META_NAME_RE = /^cache-meta\..+\.json$/;

function engineCacheFileName() {
  return `adblock-engine.${Services.appinfo.appBuildID}.cache`;
}

function cacheMetaFileName() {
  return `cache-meta.${Services.appinfo.appBuildID}.json`;
}

function bytesToHex(binaryString) {
  let out = "";
  for (let i = 0; i < binaryString.length; i++) {
    out += `0${binaryString.charCodeAt(i).toString(16)}`.slice(-2);
  }
  return out;
}

function engineCachePath() {
  return ListStore.profilePath(engineCacheFileName());
}

function cacheMetaPath() {
  return ListStore.profilePath(cacheMetaFileName());
}

function atomicWriteOptions(path) {
  return { tmpPath: `${path}.tmp` };
}

let gCacheWriteChain = Promise.resolve();

function withCacheWriteLock(task) {
  const run = gCacheWriteChain.catch(() => {}).then(task);
  gCacheWriteChain = run.catch(() => {});
  return run;
}

async function clearCacheFiles() {
  try {
    await IOUtils.remove(engineCachePath(), { ignoreAbsent: true });
  } catch (err) {
    console.warn("[WaterfoxBlocker] Failed removing engine cache file:", err);
  }

  try {
    await IOUtils.remove(cacheMetaPath(), { ignoreAbsent: true });
  } catch (err) {
    console.warn("[WaterfoxBlocker] Failed removing cache metadata file:", err);
  }
}

function computeListsHash(records) {
  const hasher = Cc["@mozilla.org/security/hash;1"].createInstance(
    Ci.nsICryptoHash
  );
  hasher.init(hasher.SHA256);

  const encoder = new TextEncoder();
  for (const record of records) {
    const content = encoder.encode(record.text ?? "");
    const header = encoder.encode(
      JSON.stringify([
        record.url,
        record.filename,
        record.listOrigin,
        record.permissionMask ?? 0,
        content.length,
      ])
    );
    hasher.update(header, header.length);
    if (content.length) {
      hasher.update(content, content.length);
    }
  }
  return bytesToHex(hasher.finish(false));
}

// Startup can check the selected sources and their permissions before reading
// any list text. Caches predating per-list permissions lack this hash.
function computeDescriptorsHash(descriptors) {
  return computeListsHash([...descriptors, WATERFOX_UNBREAK_DESCRIPTOR]);
}

async function readJSON(path, fallbackValue) {
  try {
    const bytes = await IOUtils.read(path);
    return JSON.parse(new TextDecoder().decode(bytes));
  } catch (err) {
    if (err?.result !== Cr.NS_ERROR_FILE_NOT_FOUND) {
      console.warn(`[WaterfoxBlocker] Failed reading JSON ${path}:`, err);
    }
    return fallbackValue;
  }
}

export const EngineCache = {
  async clear() {
    return withCacheWriteLock(clearCacheFiles);
  },

  async cleanupStale() {
    await gCacheWriteChain.catch(() => {});
    const root = ListStore.cacheRootPath();
    if (!(await IOUtils.exists(root))) {
      return;
    }

    const keep = new Set([engineCacheFileName(), cacheMetaFileName()]);
    for (const path of await IOUtils.getChildren(root)) {
      const name = path.split(/[\\/]/).pop();
      if (keep.has(name)) {
        continue;
      }

      if (ENGINE_CACHE_NAME_RE.test(name) || CACHE_META_NAME_RE.test(name)) {
        await IOUtils.remove(path, { ignoreAbsent: true });
      }
    }
  },

  async ensureRootDir() {
    await ListStore.ensureRootDir();
  },

  async matchesCurrentLists(descriptors, listRecords) {
    await gCacheWriteChain.catch(() => {});
    if (
      !listRecords.length ||
      !ListCatalog.hasAllBundledListRecords(descriptors, listRecords)
    ) {
      return false;
    }

    if (
      !(await IOUtils.exists(engineCachePath())) ||
      !(await IOUtils.exists(cacheMetaPath()))
    ) {
      return false;
    }

    const cacheMeta = await readJSON(cacheMetaPath(), null);
    return (
      cacheMeta?.descriptorsHash === computeDescriptorsHash(descriptors) &&
      cacheMeta.listsHash === computeListsHash(listRecords)
    );
  },

  async read() {
    await gCacheWriteChain.catch(() => {});
    return IOUtils.read(engineCachePath());
  },

  readSync() {
    const file = Cc["@mozilla.org/file/local;1"].createInstance(Ci.nsIFile);
    file.initWithPath(engineCachePath());
    if (!file.exists() || file.fileSize === 0) {
      return null;
    }
    const cacheMeta = ListStore.readJSONSync(cacheMetaPath(), null);
    if (
      !cacheMeta?.listsHash ||
      cacheMeta.descriptorsHash !==
        computeDescriptorsHash(ListCatalog.getListDescriptorsSync())
    ) {
      return null;
    }

    const stream = Cc[
      "@mozilla.org/network/file-input-stream;1"
    ].createInstance(Ci.nsIFileInputStream);
    stream.init(file, 0x01 /* PR_RDONLY */, 0, 0);
    try {
      const binaryStream = Cc[
        "@mozilla.org/binaryinputstream;1"
      ].createInstance(Ci.nsIBinaryInputStream);
      binaryStream.setInputStream(stream);
      return binaryStream.readByteArray(file.fileSize);
    } finally {
      stream.close();
    }
  },

  async write(engine, descriptors, listRecords) {
    return withCacheWriteLock(async () => {
      if (!engine) {
        return false;
      }

      if (!ListCatalog.hasAllBundledListRecords(descriptors, listRecords)) {
        await clearCacheFiles();
        return false;
      }

      await this.ensureRootDir();

      const serialized = engine.serialize();
      const bytes =
        serialized instanceof Uint8Array
          ? serialized
          : new Uint8Array(serialized);
      const path = engineCachePath();
      // An interrupted write must not pair new rules with the old permissions.
      await IOUtils.remove(cacheMetaPath(), { ignoreAbsent: true });
      await IOUtils.write(path, bytes, atomicWriteOptions(path));

      await ListStore.writeJSON(cacheMetaPath(), {
        createdAt: new Date().toISOString(),
        descriptorsHash: computeDescriptorsHash(descriptors),
        listsHash: computeListsHash(listRecords),
      });
      return true;
    });
  },
};
