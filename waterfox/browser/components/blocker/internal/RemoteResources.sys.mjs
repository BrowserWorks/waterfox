/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

import { clearTimeout, setTimeout } from "resource://gre/modules/Timer.sys.mjs";
import { ListStore } from "resource:///modules/internal/ListStore.sys.mjs";
import { readBoundedText } from "resource:///modules/internal/ListUpdates.sys.mjs";

const MAX_BUNDLE_BYTES = 4 * 1024 * 1024;
const MAX_AGE_SECONDS = 6 * 60 * 60;
const MAX_MANIFEST_AGE_MS = 30 * 24 * 60 * 60 * 1000;
const BASE = "resource://waterfox/blocker/assets/resources/";
const SCRIPTS = "ubo-scriptlets";
const REDIRECTS = "resources";
const MANIFEST = "manifest-v3";
const URLS = {
  [SCRIPTS]: "https://aus.waterfox.com/v2/blocker/ubo-scriptlets.json",
  [REDIRECTS]: "https://aus.waterfox.com/v2/blocker/resources.json",
  [MANIFEST]: "https://aus.waterfox.com/v3/blocker/manifest.json",
};
const TEXT_TYPES = new Set([
  "application/javascript",
  "application/json",
  "text/css",
  "text/html",
  "text/plain",
  "text/xml",
]);
const BINARY_TYPES = new Set([
  "audio/mp3",
  "image/gif",
  "image/png",
  "video/mp4",
]);

function isRemoteEnabled() {
  return Services.prefs.getBoolPref(
    "waterfox.blocker.remoteResourcesEnabled",
    true
  );
}

function decodeBase64(value) {
  if (typeof value !== "string" || /\s/.test(value)) {
    throw new Error("Invalid Base64 content");
  }
  return Uint8Array.fromBase64(value, { lastChunkHandling: "strict" });
}

function checkIdentifiers(entries) {
  const seen = new Set();
  for (const { name, aliases = [] } of entries) {
    for (const id of [name, ...aliases]) {
      if (typeof id !== "string" || !id || /\s/.test(id) || seen.has(id)) {
        throw new Error("Invalid or duplicate resource identifier");
      }
      seen.add(id);
    }
  }
  return entries;
}

function checkDependencies(entries) {
  const byName = new Map(entries.map(entry => [entry.name, entry]));
  const visiting = new Set();
  const depths = new Map();
  function visit(entry) {
    const cached = depths.get(entry);
    if (visiting.has(entry) || visiting.size + (cached ?? 1) > 64) {
      throw new Error("Cyclic or excessively deep scriptlet dependency");
    }
    if (cached) {
      return cached;
    }
    visiting.add(entry);
    let depth = 1;
    for (const name of entry.dependencies) {
      const dep = byName.get(name);
      if (!dep || dep.permission > entry.permission) {
        throw new Error(`Missing or restricted dependency of ${entry.name}`);
      }
      depth = Math.max(depth, 1 + visit(dep));
    }
    visiting.delete(entry);
    depths.set(entry, depth);
    return depth;
  }
  for (const entry of entries) {
    visit(entry);
  }
}

function validateScriptlet(name, aliases, mime, source, native) {
  const helper = native && name.endsWith(".fn");
  if (
    mime !== "application/javascript" ||
    !source ||
    (helper ? aliases.length : !name.endsWith(".js")) ||
    aliases.some(id => typeof id !== "string" || !id.endsWith(".js")) ||
    (native && !helper && !/^function\s+[^(){}\s]+\s*\(/.test(source))
  ) {
    throw new Error(`Invalid scriptlet: ${name}`);
  }
  // Dependency-only code must not be exposed as a redirect or a +js target.
  return helper ? "fn/javascript" : mime;
}

function validate(entries, scripts, native = false) {
  if (!Array.isArray(entries) || !entries.length) {
    throw new Error("Expected a nonempty resource array");
  }
  const decoder = new TextDecoder("utf-8", { fatal: true });
  let hasCallable = false;
  for (const entry of entries) {
    const { name, aliases = [], dependencies = [], permission = 0 } = entry;
    let mime = entry.kind?.mime;
    if (mime === "text/javascript") {
      mime = "application/javascript";
    }
    if (
      typeof name !== "string" ||
      !Array.isArray(aliases) ||
      !Array.isArray(dependencies) ||
      (!native && dependencies.length) ||
      (permission !== 0 && permission !== 1) ||
      (!TEXT_TYPES.has(mime) && !BINARY_TYPES.has(mime))
    ) {
      throw new Error("Invalid resource metadata");
    }
    const bytes = decodeBase64(entry.content);
    if (!bytes.length && name !== "empty") {
      throw new Error(`Empty resource content for ${name}`);
    }
    const source = TEXT_TYPES.has(mime) ? decoder.decode(bytes) : null;
    if (scripts) {
      mime = validateScriptlet(name, aliases, mime, source, native);
      hasCallable ||= mime === "application/javascript";
      // v2 lacks permission metadata. Never let a name or alias lower the
      // minimum trust required by a privileged scriptlet.
      const restricted = [name, ...aliases].some(
        id =>
          id.startsWith("trusted-") ||
          id === "proxy-apply-config.js" ||
          id === "prevent-clipboard-write.js"
      );
      entry.permission = restricted ? 1 : permission;
      entry.dependencies = dependencies;
    }
    entry.kind = { mime };
  }
  checkIdentifiers(entries);
  if (scripts && !hasCallable) {
    throw new Error("No callable scriptlets in bundle");
  }
  if (native) {
    checkDependencies(entries);
  }
  return entries;
}

const RS384 = { name: "RSASSA-PKCS1-v1_5", hash: "SHA-384" };
let gManifestKeys;
const gVerificationKeys = new Map();

async function importVerificationKey(pin) {
  if (!gVerificationKeys.has(pin)) {
    const key = await crypto.subtle.importKey(
      "spki",
      decodeBase64(pin),
      RS384,
      false,
      ["verify"]
    );
    if (key.algorithm.modulusLength !== 4096) {
      throw new Error("Expected an RSA-4096 blocker key");
    }
    gVerificationKeys.set(pin, key);
  }
  return gVerificationKeys.get(pin);
}

async function matchesSignature(payload, signature) {
  const pins = await RemoteResources.getManifestKeys();
  const { azure, yubikey } = pins;
  if (
    Object.keys(pins).length !== 2 ||
    typeof azure !== "string" ||
    !azure ||
    typeof yubikey !== "string" ||
    azure === yubikey ||
    signature.length !== 512
  ) {
    return false;
  }
  const configured = yubikey ? [azure, yubikey] : [azure];
  const keys = await Promise.all(configured.map(importVerificationKey));
  const bytes = new TextEncoder().encode(payload);
  for (const key of keys) {
    if (await crypto.subtle.verify(RS384, key, signature, bytes)) {
      return true;
    }
  }
  return false;
}

async function verifyManifest(text) {
  const envelope = JSON.parse(text);
  const { payload, signature } = envelope;
  if (
    Object.keys(envelope).length !== 2 ||
    typeof payload !== "string" ||
    !payload.isWellFormed() ||
    !(await matchesSignature(payload, decodeBase64(signature)))
  ) {
    throw new Error("Invalid blocker manifest signature");
  }
  const snapshot = JSON.parse(payload);
  const { version, issuedAt, ublock, brave, scriptlets, resources } = snapshot;
  const now = Date.now();
  if (
    Object.keys(snapshot).length !== 6 ||
    version !== 3 ||
    !Number.isSafeInteger(issuedAt) ||
    issuedAt > now + 5 * 60 * 1000 ||
    now - issuedAt > MAX_MANIFEST_AGE_MS ||
    ![ublock, brave].every(
      rev => typeof rev === "string" && /^[0-9a-f]{40}$/.test(rev)
    )
  ) {
    throw new Error("Invalid or expired blocker manifest");
  }
  const entries = checkIdentifiers([
    ...validate(scriptlets, true, true),
    ...validate(resources, false),
  ]);
  return { entries, issuedAt, payload };
}

function parseBundle(name, text) {
  if (name === MANIFEST) {
    return verifyManifest(text);
  }
  return { entries: validate(JSON.parse(text), name === SCRIPTS) };
}

async function readCached(name) {
  try {
    const bytes = await IOUtils.read(ListStore.remoteResourceFilePath(name), {
      maxBytes: MAX_BUNDLE_BYTES + 1,
    });
    if (bytes.length > MAX_BUNDLE_BYTES) {
      throw new Error("Stored bundle is too large");
    }
    const text = new TextDecoder("utf-8", { fatal: true }).decode(bytes);
    return await parseBundle(name, text);
  } catch (err) {
    if (
      err.name !== "NotFoundError" &&
      err.result !== Cr.NS_ERROR_FILE_NOT_FOUND
    ) {
      console.warn(`[WaterfoxBlocker] Ignoring stored ${name}:`, err);
    }
    return null;
  }
}

function readPackagedSync(name) {
  const text = ListStore.readLocalTextSync(`${BASE}${name}.json`, {
    maxBytes: MAX_BUNDLE_BYTES,
    fatal: true,
  });
  return validate(JSON.parse(text), name === SCRIPTS, name === SCRIPTS);
}

async function readPackaged(name) {
  const response = await fetch(`${BASE}${name}.json`);
  if (!response.ok) {
    throw new Error(`Missing packaged ${name}: HTTP ${response.status}`);
  }
  return validate(await response.json(), name === SCRIPTS, name === SCRIPTS);
}

function freshnessMs(headers) {
  const control = headers.get("Cache-Control") || "";
  if (/\b(?:no-cache|no-store)\b/i.test(control)) {
    return 0;
  }
  const seconds = Number(/(?:^|,)\s*max-age=(\d+)/i.exec(control)?.[1] || 0);
  const age = Math.max(0, Number(headers.get("Age")) || 0);
  return Math.max(0, Math.min(seconds, MAX_AGE_SECONDS) - age) * 1000;
}

async function download(name, etag, fetchImpl) {
  const headers = new Headers();
  if (etag) {
    headers.set("If-None-Match", etag);
  }
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), 30_000);
  try {
    const response = await fetchImpl(URLS[name], {
      cache: "no-store",
      credentials: "omit",
      headers,
      redirect: "error",
      signal: controller.signal,
    });
    if (response.status !== 200 && !(response.status === 304 && etag)) {
      throw new Error(`Unexpected HTTP ${response.status}`);
    }
    return {
      text:
        response.status === 304
          ? null
          : await readBoundedText(response, MAX_BUNDLE_BYTES, name, true),
      etag:
        response.headers.get("ETag") || (response.status === 304 ? etag : ""),
      expiresMs: freshnessMs(response.headers),
    };
  } catch (err) {
    controller.abort();
    throw err;
  } finally {
    clearTimeout(timer);
  }
}

async function refreshBundle(name, force, fetchImpl) {
  const file = ListStore.remoteResourceFilePath(name);
  const metaPath = ListStore.remoteResourceMetaPath(name);
  const previous = await ListStore.readJSON(metaPath, null);
  const now = Date.now();
  const elapsed = now - previous?.lastFetched;
  if (
    !force &&
    elapsed >= 0 &&
    elapsed < Math.min(previous.expiresMs, MAX_AGE_SECONDS * 1000) &&
    (await readCached(name))
  ) {
    return false;
  }

  let result = await download(name, previous?.etag, fetchImpl);
  let issuedAt = previous?.issuedAt;
  if (result.text === null && !(await readCached(name))) {
    result = await download(name, "", fetchImpl);
  }
  if (result.text !== null) {
    const snapshot = await parseBundle(name, result.text);
    if (name === MANIFEST) {
      const current = await readCached(name);
      if (
        snapshot.issuedAt < Math.max(issuedAt || 0, current?.issuedAt || 0) ||
        (snapshot.issuedAt === current?.issuedAt &&
          snapshot.payload !== current.payload)
      ) {
        throw new Error("Refusing an older or conflicting blocker manifest");
      }
      issuedAt = snapshot.issuedAt;
    } else {
      const other = name === SCRIPTS ? REDIRECTS : SCRIPTS;
      const counterpart =
        (await readCached(other))?.entries ?? (await readPackaged(other));
      checkIdentifiers(snapshot.entries.concat(counterpart));
    }
    // A crash must never leave a validator associated with different bytes.
    await IOUtils.remove(metaPath, { ignoreAbsent: true });
    await ListStore.writeText(file, result.text);
  }
  try {
    await ListStore.writeJSON(metaPath, {
      etag: result.etag,
      expiresMs: result.expiresMs,
      issuedAt,
      lastFetched: now,
    });
  } catch (err) {
    console.warn(`[WaterfoxBlocker] Failed to cache ${name} metadata:`, err);
  }
  return result.text !== null;
}

export const RemoteResources = {
  get requiresSignature() {
    return Services.prefs
      .getDefaultBranch("")
      .getBoolPref("waterfox.blocker.signedResources", true);
  },

  async getManifestKeys() {
    if (!gManifestKeys) {
      const response = await fetch(
        "resource://waterfox/blocker/manifest-keys.json"
      );
      if (!response.ok) {
        throw new Error("Missing packaged blocker verification keys");
      }
      gManifestKeys = Object.freeze(await response.json());
    }
    return gManifestKeys;
  },

  readMergedResourcesSync() {
    // Web Crypto is async. A pinned build starts from packaged code until
    // the cached signed manifest has been verified for this process.
    if (isRemoteEnabled() && !this.requiresSignature) {
      try {
        const entries = [SCRIPTS, REDIRECTS].flatMap(name => {
          const path = ListStore.remoteResourceFilePath(name);
          try {
            const text = ListStore.readTextSync(path, {
              maxBytes: MAX_BUNDLE_BYTES,
              fatal: true,
            });
            return parseBundle(name, text).entries;
          } catch (_) {
            return readPackagedSync(name);
          }
        });
        return checkIdentifiers(entries);
      } catch (err) {
        console.warn("[WaterfoxBlocker] Conflicting stored resources:", err);
      }
    }
    return readPackagedSync(SCRIPTS).concat(readPackagedSync(REDIRECTS));
  },

  async readMergedResources() {
    if (isRemoteEnabled()) {
      if (this.requiresSignature) {
        const manifest = await readCached(MANIFEST);
        if (manifest) {
          return manifest.entries;
        }
      } else {
        const entries = await Promise.all(
          [SCRIPTS, REDIRECTS].map(
            async name =>
              (await readCached(name))?.entries ?? readPackaged(name)
          )
        );
        try {
          return checkIdentifiers(entries.flat());
        } catch (err) {
          console.warn("[WaterfoxBlocker] Conflicting stored resources:", err);
        }
      }
    }
    return (
      await Promise.all([readPackaged(SCRIPTS), readPackaged(REDIRECTS)])
    ).flat();
  },

  async refresh(force = false, fetchImpl = fetch) {
    if (!isRemoteEnabled()) {
      return false;
    }
    const bundles = this.requiresSignature ? [MANIFEST] : [SCRIPTS, REDIRECTS];
    await ListStore.ensureRootDir();
    let changed = false;
    for (const name of bundles) {
      try {
        const updated = await refreshBundle(name, force, fetchImpl);
        changed ||= updated;
      } catch (err) {
        console.warn(`[WaterfoxBlocker] Failed to refresh ${name}:`, err);
      }
    }
    return changed;
  },
};
