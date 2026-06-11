#!/usr/bin/env node
/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

/* global Buffer, require, __dirname, module, process */
/* eslint-disable no-console */

"use strict";

const path = require("node:path");
const os = require("node:os");
const fs = require("node:fs/promises");
const { spawn } = require("node:child_process");
const { parse } = require("acorn");

/**
 * A filter source, enabled by default, resolved from `list_catalog.json`.
 *
 * @typedef {{url: string, filename: string}} FilterSource
 */

/**
 * @typedef {{
 *   name: string,
 *   fnSource: string,
 *   aliases?: string[],
 *   dependencies?: string[],
 *   requiresTrust?: boolean
 * }} ScriptletDef
 */

const SCRIPT_DIR = __dirname;
const BLOCKER_DIR = path.resolve(SCRIPT_DIR, "..");
const ASSETS_DIR = path.join(BLOCKER_DIR, "assets");
const FILTERS_DIR = path.join(ASSETS_DIR, "filters");
const RESOURCES_DIR = path.join(ASSETS_DIR, "resources");

const CATALOG_PATH = path.join(ASSETS_DIR, "list_catalog.json");
const BRAVE_GIT_URL = "https://github.com/brave/adblock-resources.git";
const SUPPLEMENTARY_OUTPUT_PATH = path.join(RESOURCES_DIR, "resources.json");
const UBO_SCRIPTLET_OUTPUT_PATH = path.join(
  RESOURCES_DIR,
  "ubo-scriptlets.json"
);

const REDIRECT_RESOURCE_MIME_BY_EXTENSION = Object.freeze({
  ".css": "text/css",
  ".gif": "image/gif",
  ".html": "text/html",
  ".js": "application/javascript",
  ".json": "application/json",
  ".mp3": "audio/mp3",
  ".mp4": "video/mp4",
  ".png": "image/png",
  ".txt": "text/plain",
  ".xml": "text/xml",
});
const REDIRECT_RESOURCE_MIME_BY_NAME = Object.freeze({
  empty: "text/plain",
});

const RESOURCES_ONLY_ARG = "--resources-only";
const UBLOCK_GIT_URL = "https://github.com/gorhill/uBlock.git";
const UBLOCK_RELEASE_TAG_RE = /^refs\/tags\/(\d+\.\d+\.\d+)$/;
const DOWNLOAD_TIMEOUT_MS = 90_000;
const DOWNLOAD_ATTEMPTS = 3;
const DOWNLOAD_RETRY_BASE_MS = 2_000;
const FILTER_DOWNLOAD_CONCURRENCY = 6;

/**
 * Convert unknown errors to readable text.
 *
 * @param {unknown} error
 * @returns {string}
 */
function toErrorMessage(error) {
  if (!(error instanceof Error)) {
    return String(error);
  }
  const cause = error.cause instanceof Error ? ` (${error.cause.message})` : "";
  return `${error.message}${cause}`;
}

/**
 * Sleep for the given duration.
 *
 * @param {number} ms
 * @returns {Promise<void>}
 */
function sleep(ms) {
  return new Promise(resolve => setTimeout(resolve, ms));
}

/**
 * Check if path exists.
 *
 * @param {string} targetPath
 * @returns {Promise<boolean>}
 */
async function pathExists(targetPath) {
  try {
    await fs.access(targetPath);
    return true;
  } catch (_) {
    // fs.access indicates absence by throwing.
    return false;
  }
}

/**
 * Assert a required path exists.
 *
 * @param {string} targetPath
 * @param {string} label
 * @returns {Promise<void>}
 */
async function assertExists(targetPath, label) {
  if (!(await pathExists(targetPath))) {
    throw new Error(`missing ${label}: ${targetPath}`);
  }
}

/**
 * Infer an adblock-rs MIME string for a uBO web-accessible resource.
 *
 * @param {string} name
 * @returns {string}
 */
function redirectResourceMime(name) {
  if (Object.hasOwn(REDIRECT_RESOURCE_MIME_BY_NAME, name)) {
    return REDIRECT_RESOURCE_MIME_BY_NAME[name];
  }

  const extension = path.extname(name).toLowerCase();
  const mime = REDIRECT_RESOURCE_MIME_BY_EXTENSION[extension];
  if (!mime) {
    throw new Error(`unsupported redirect resource extension: ${name}`);
  }
  return mime;
}

/**
 * Validate resource names and aliases before adblock-rs silently drops duplicates.
 *
 * @param {{ name: string, aliases?: string[] }[]} resources
 */
function assertUniqueResourceIdentifiers(resources) {
  const identifiers = new Map();
  for (const { name, aliases = [] } of resources) {
    if (!Array.isArray(aliases)) {
      throw new Error(`invalid aliases for ${name}`);
    }
    for (const ident of [name, ...aliases]) {
      if (typeof ident !== "string" || !ident || /\s/.test(ident)) {
        throw new Error(`invalid resource identifier for ${name}`);
      }
      const previous = identifiers.get(ident);
      if (previous) {
        throw new Error(
          `duplicate resource identifier "${ident}" in ${previous} and ${name}`
        );
      }
      identifiers.set(ident, name);
    }
  }
  return identifiers;
}

/**
 * Run command, optionally capturing stdout instead of inheriting stdio.
 *
 * @param {string} command
 * @param {string[]} args
 * @param {{cwd?: string, capture?: boolean}} [options]
 * @returns {Promise<string>}
 */
function runCommand(command, args, { cwd, capture = false } = {}) {
  return new Promise((resolve, reject) => {
    const proc = spawn(command, args, {
      cwd,
      stdio: capture ? ["ignore", "pipe", "pipe"] : "inherit",
    });

    let stdout = "";
    let stderr = "";
    if (capture) {
      proc.stdout.setEncoding("utf8");
      proc.stderr.setEncoding("utf8");
      proc.stdout.on("data", chunk => {
        stdout += chunk;
      });
      proc.stderr.on("data", chunk => {
        stderr += chunk;
      });
    }

    proc.on("error", error => {
      reject(
        new Error(`failed to start "${command}": ${toErrorMessage(error)}`)
      );
    });
    proc.on("close", exitCode => {
      if (exitCode === 0) {
        resolve(stdout);
        return;
      }
      const detail = stderr.trim() ? `: ${stderr.trim()}` : "";
      reject(
        new Error(
          `${command} ${args.join(" ")} failed with exit code ${exitCode}${detail}`
        )
      );
    });
  });
}

/**
 * Count newline bytes (same behavior as `wc -l`).
 *
 * @param {string} filePath
 * @returns {Promise<number>}
 */
async function countNewlines(filePath) {
  const text = await fs.readFile(filePath, "utf8");
  let lines = 0;
  for (let i = 0; i < text.length; i++) {
    if (text.charCodeAt(i) === 10) {
      lines += 1;
    }
  }
  return lines;
}

/**
 * Format file stats as a single line fragment.
 *
 * @param {string} filePath
 * @returns {Promise<string>}
 */
async function fileStatsLine(filePath) {
  const { size } = await fs.stat(filePath);
  const lines = await countNewlines(filePath);
  return `${size} bytes, ${lines} lines`;
}

/**
 * Download URL to destination atomically, one attempt.
 *
 * @param {string} url
 * @param {string} destinationPath
 * @returns {Promise<void>}
 */
async function downloadOnce(url, destinationPath) {
  const tempPath = `${destinationPath}.tmp.${process.pid}.${Date.now()}`;

  try {
    const response = await fetch(url, {
      method: "GET",
      redirect: "follow",
      signal: AbortSignal.timeout(DOWNLOAD_TIMEOUT_MS),
    });
    if (response.status !== 200) {
      throw new Error(`HTTP ${response.status} ${response.statusText}`);
    }

    const body = Buffer.from(await response.arrayBuffer());
    if (body.length === 0) {
      throw new Error("downloaded file is empty");
    }
    const head = body
      .subarray(0, 512)
      .toString("utf8")
      .trimStart()
      .toLowerCase();
    if (head.startsWith("<!doctype") || head.startsWith("<html")) {
      throw new Error("response body looks like an HTML error page");
    }

    await fs.writeFile(tempPath, body);
    await fs.rename(tempPath, destinationPath);
  } catch (error) {
    await fs.rm(tempPath, { force: true }).catch(() => {
      // Cleanup after a failed download is not critical, so ignore errors.
    });
    const reason =
      error instanceof Error &&
      (error.name === "TimeoutError" || error.name === "AbortError")
        ? `timed out after ${DOWNLOAD_TIMEOUT_MS} ms`
        : toErrorMessage(error);
    throw new Error(`failed to download: ${url} (${reason})`);
  }
}

/**
 * Download URL to destination with retries.
 *
 * @param {string} url
 * @param {string} destinationPath
 * @returns {Promise<void>}
 */
async function downloadToFile(url, destinationPath) {
  await fs.mkdir(path.dirname(destinationPath), { recursive: true });

  let lastError;
  for (let attempt = 1; attempt <= DOWNLOAD_ATTEMPTS; attempt++) {
    try {
      await downloadOnce(url, destinationPath);
      console.log(
        `  - ${destinationPath}: ${await fileStatsLine(destinationPath)}\n    <- ${url}`
      );
      return;
    } catch (error) {
      lastError = error;
      if (attempt < DOWNLOAD_ATTEMPTS) {
        console.warn(
          `[update-bundled-assets] Attempt ${attempt}/${DOWNLOAD_ATTEMPTS} failed, retrying: ${toErrorMessage(error)}`
        );
        await sleep(DOWNLOAD_RETRY_BASE_MS * attempt);
      }
    }
  }
  throw lastError;
}

/**
 * Run worker over items with bounded concurrency, preserving order.
 *
 * @template T, R
 * @param {T[]} items
 * @param {number} limit
 * @param {(item: T) => Promise<R>} worker
 * @returns {Promise<R[]>}
 */
async function mapWithConcurrency(items, limit, worker) {
  const results = new Array(items.length);
  let nextIndex = 0;
  const runners = Array.from(
    { length: Math.min(limit, items.length) },
    async () => {
      while (nextIndex < items.length) {
        const index = nextIndex++;
        results[index] = await worker(items[index]);
      }
    }
  );
  await Promise.all(runners);
  return results;
}

/**
 * Read the deduplicated source URLs that are enabled by default.
 *
 * @param {string} catalogPath
 * @returns {Promise<FilterSource[]>}
 */
async function readDefaultEnabledSources(catalogPath) {
  const catalog = JSON.parse(await fs.readFile(catalogPath, "utf8"));
  if (!Array.isArray(catalog)) {
    throw new Error(`catalog is not an array: ${catalogPath}`);
  }

  /** @type {Set<string>} */
  const seen = new Set();
  /** @type {FilterSource[]} */
  const sources = [];

  for (const entry of catalog) {
    if (!entry || typeof entry !== "object" || entry.default_enabled !== true) {
      continue;
    }

    const list = Array.isArray(entry.sources) ? entry.sources : [];
    for (const source of list) {
      if (!source || typeof source !== "object") {
        continue;
      }

      const { url, filename } = source;
      if (typeof url !== "string" || typeof filename !== "string") {
        continue;
      }

      const key = `${url}\t${filename}`;
      if (seen.has(key)) {
        continue;
      }

      seen.add(key);
      sources.push({ url, filename });
    }
  }

  return sources;
}

/**
 * Compare dotted version number arrays.
 *
 * @param {number[]} a
 * @param {number[]} b
 * @returns {number}
 */
function compareVersions(a, b) {
  for (let i = 0; i < Math.max(a.length, b.length); i++) {
    const diff = (a[i] ?? 0) - (b[i] ?? 0);
    if (diff !== 0) {
      return diff;
    }
  }
  return 0;
}

/**
 * Resolve the latest stable uBlock release, peeling annotated tags.
 *
 * @param {string} output Output of git ls-remote --tags.
 * @returns {{tag: string, sha: string}}
 */
function latestUblockRelease(output) {
  const refs = new Map(
    output
      .trim()
      .split("\n")
      .map(line => line.split("\t").reverse())
  );
  let bestTag = null;
  let bestVersion = null;
  for (const ref of refs.keys()) {
    const match = UBLOCK_RELEASE_TAG_RE.exec(ref);
    if (!match) {
      continue;
    }
    const version = match[1].split(".").map(Number);
    if (!bestVersion || compareVersions(version, bestVersion) > 0) {
      bestVersion = version;
      bestTag = match[1];
    }
  }

  if (!bestTag) {
    throw new Error("no stable uBlock release tag found via git ls-remote");
  }
  const ref = `refs/tags/${bestTag}`;
  const sha = refs.get(`${ref}^{}`) ?? refs.get(ref);
  if (!/^[a-f0-9]{40}$/.test(sha)) {
    throw new Error(`invalid uBlock revision for ${bestTag}`);
  }
  return { tag: bestTag, sha };
}

async function resolveResourceRevisions() {
  const [tags, head] = await Promise.all([
    runCommand("git", ["ls-remote", "--tags", UBLOCK_GIT_URL], {
      capture: true,
    }),
    runCommand(
      "git",
      ["ls-remote", "--exit-code", BRAVE_GIT_URL, "refs/heads/master"],
      { capture: true }
    ),
  ]);
  const brave = /^([a-f0-9]{40})\trefs\/heads\/master$/.exec(head.trim())?.[1];
  if (!brave) {
    throw new Error("invalid Brave resource revision");
  }
  return { ...latestUblockRelease(tags), brave };
}

function parseModule(source) {
  return parse(source, { ecmaVersion: "latest", sourceType: "module" });
}

function stringLiteral(node, field) {
  if (
    node?.type !== "Literal" ||
    typeof node.value !== "string" ||
    !node.value
  ) {
    throw new Error(`invalid uBO ${field}`);
  }
  return node.value;
}

function arrayElements(node, field) {
  if (node === undefined) {
    return [];
  }
  if (node?.type !== "ArrayExpression") {
    throw new Error(`expected an array for uBO ${field}`);
  }
  return node.elements;
}

function staticProperties(node) {
  if (node?.type !== "ObjectExpression") {
    throw new Error("expected a static uBO metadata object");
  }
  const fields = new Map();
  for (const prop of node.properties) {
    if (prop.type !== "Property" || prop.computed || prop.kind !== "init") {
      throw new Error("unsupported dynamic uBO metadata");
    }
    const key =
      prop.key.type === "Identifier"
        ? prop.key.name
        : stringLiteral(prop.key, "property name");
    if (fields.has(key)) {
      throw new Error(`duplicate uBO property ${key}`);
    }
    fields.set(key, prop.value);
  }
  return fields;
}

function readRegistration({ callee, arguments: args }, file) {
  const register =
    callee.type === "Identifier" && callee.name === "registerScriptlet";
  const push =
    callee.type === "MemberExpression" &&
    callee.object.type === "Identifier" &&
    callee.object.name === "builtinScriptlets" &&
    callee.property.type === "Identifier" &&
    callee.property.name === "push";
  if (!register && !push) {
    return null;
  }
  if (args.length !== (register ? 2 : 1)) {
    throw new Error(`unsupported scriptlet registration in ${file}`);
  }
  const fields = staticProperties(args[register ? 1 : 0]);
  const name = stringLiteral(fields.get("name"), `scriptlet name in ${file}`);
  const fn = register ? args[0] : fields.get("fn");
  if (fn?.type !== "Identifier" || (register && fields.has("fn"))) {
    throw new Error(`invalid fn for ${name} in ${file}`);
  }
  const trust = fields.get("requiresTrust");
  if (trust && (trust.type !== "Literal" || typeof trust.value !== "boolean")) {
    throw new Error(`invalid requiresTrust for ${name}`);
  }
  return {
    aliases: arrayElements(fields.get("aliases"), "aliases").map(node =>
      stringLiteral(node, `alias for ${name}`)
    ),
    dependencies: arrayElements(fields.get("dependencies"), "dependencies"),
    ident: fn.name,
    name,
    requiresTrust: trust?.value,
  };
}

/**
 * Read declarations and registrations in ESM order without importing code
 * from the checkout. Paths passed to readSource are relative to uBO's src/.
 *
 * @param {(file: string) => Promise<string>} readSource
 * @returns {Promise<ScriptletDef[]>}
 */
async function extractScriptletDefs(readSource) {
  const visited = new Set();
  const sources = new Map();
  const names = new Map();
  const registrations = [];
  async function visit(file) {
    if (visited.has(file)) {
      return;
    }
    visited.add(file);
    const source = await readSource(file);
    const { body } = parseModule(source);
    for (const stmt of body) {
      if (!stmt.source) {
        continue;
      }
      const specifier = stringLiteral(stmt.source, `import in ${file}`);
      if (!/^\.\.?\/[\w./-]+$/.test(specifier)) {
        throw new Error(`invalid uBO import ${specifier} in ${file}`);
      }
      const target = path.posix.join(path.posix.dirname(file), specifier);
      if (target === ".." || target.startsWith("../")) {
        throw new Error(`uBO import ${specifier} escapes src/ in ${file}`);
      }
      await visit(target);
    }
    function addSource(ident, node) {
      sources.set(
        ident,
        sources.has(ident) ? null : source.slice(node.start, node.end)
      );
    }
    for (const stmt of body) {
      const node = stmt.declaration ?? stmt;
      if (
        (node.type === "FunctionDeclaration" ||
          node.type === "ClassDeclaration") &&
        node.id
      ) {
        addSource(node.id.name, node);
      }
      if (node.type === "VariableDeclaration") {
        for (const { id, init } of node.declarations) {
          if (
            id.type === "Identifier" &&
            (init?.type === "FunctionExpression" ||
              init?.type === "ClassExpression" ||
              init?.type === "ArrowFunctionExpression")
          ) {
            addSource(id.name, init);
          }
        }
      }
      if (node.expression?.type !== "CallExpression") {
        continue;
      }
      const registration = readRegistration(node.expression, file);
      if (!registration) {
        continue;
      }
      const { ident, name } = registration;
      if (names.has(ident)) {
        throw new Error(`duplicate scriptlet function ${ident} for ${name}`);
      }
      names.set(ident, name);
      registrations.push(registration);
    }
  }
  await visit("js/resources/scriptlets.js");
  return registrations.map(({ ident, dependencies, ...details }) => {
    const fnSource = sources.get(ident);
    if (!fnSource) {
      throw new Error(`missing or ambiguous function source for ${ident}`);
    }
    return {
      ...details,
      fnSource,
      dependencies: dependencies.map(node => {
        if (node?.type !== "Identifier") {
          return stringLiteral(node, `dependency for ${details.name}`);
        }
        const dep = names.get(node.name);
        if (!dep) {
          throw new Error(
            `unresolved dependency ${node.name} in ${details.name}`
          );
        }
        return dep;
      }),
    };
  });
}

/**
 * @param {ScriptletDef[]} defs
 * @returns {object[]}
 */
function buildNativeScriptletResources(defs) {
  const identifiers = assertUniqueResourceIdentifiers(defs);
  const bindings = new Set();
  const graph = new Map();
  const resources = defs.map(def => {
    const {
      name,
      aliases = [],
      dependencies = [],
      requiresTrust = false,
      fnSource,
    } = def;
    if (!/^\w[\w.-]*\.(js|fn)$/.test(name)) {
      throw new Error(`invalid scriptlet name ${name}`);
    }
    if (name.endsWith(".fn") && aliases.length) {
      throw new Error(`helper ${name} cannot have aliases`);
    }
    if (
      aliases.some(alias => !/^\w[\w.-]*\.js$/.test(alias)) ||
      typeof requiresTrust !== "boolean" ||
      !Array.isArray(dependencies) ||
      typeof fnSource !== "string"
    ) {
      throw new Error(`invalid scriptlet metadata for ${name}`);
    }

    // adblock-rs concatenates declarations in one scope and recognizes
    // callable resources by a leading `function name(`, not by parsing JS.
    const { body } = parseModule(fnSource);
    const declaration = body[0];
    if (
      body.length !== 1 ||
      (declaration.type !== "FunctionDeclaration" &&
        declaration.type !== "ClassDeclaration") ||
      declaration.start !== 0 ||
      declaration.end !== fnSource.length ||
      (name.endsWith(".js") &&
        (declaration.type !== "FunctionDeclaration" ||
          declaration.async ||
          declaration.generator ||
          /^function\s+([^(){}\s]+)\s*\(/.exec(fnSource)?.[1] !==
            declaration.id.name))
    ) {
      throw new Error(`invalid native scriptlet declaration for ${name}`);
    }
    const ident = declaration.id.name;
    if (bindings.has(ident)) {
      throw new Error(`duplicate scriptlet declaration ${ident} for ${name}`);
    }
    bindings.add(ident);
    const direct = new Set();
    for (const id of dependencies) {
      const dep = identifiers.get(id);
      if (!dep) {
        throw new Error(`missing dependency ${id} for ${name}`);
      }
      direct.add(dep);
    }
    graph.set(name, direct);
    const trusted =
      requiresTrust ||
      [name, ...aliases].some(
        id =>
          id.startsWith("trusted-") ||
          id === "proxy-apply-config.js" ||
          id === "prevent-clipboard-write.js"
      );
    return {
      aliases,
      content: Buffer.from(fnSource, "utf8").toString("base64"),
      dependencies: [...direct],
      kind: { mime: "application/javascript" },
      name,
      permission: trusted ? 1 : 0,
    };
  });
  if (!resources.some(resource => resource.name.endsWith(".js"))) {
    throw new Error("uBO scriptlet generation produced 0 callable entries");
  }
  const permissions = new Map(
    resources.map(entry => [entry.name, entry.permission])
  );
  const active = new Set();
  const depths = new Map();
  function visit(name) {
    const cached = depths.get(name);
    if (active.has(name) || active.size + (cached ?? 1) > 64) {
      throw new Error(`cyclic or excessively deep dependency at ${name}`);
    }
    if (cached) {
      return cached;
    }
    active.add(name);
    let depth = 1;
    for (const dep of graph.get(name)) {
      if (permissions.get(dep) > permissions.get(name)) {
        throw new Error(`restricted dependency ${dep} for ${name}`);
      }
      depth = Math.max(depth, 1 + visit(dep));
    }
    active.delete(name);
    depths.set(name, depth);
    return depth;
  }
  for (const name of graph.keys()) {
    visit(name);
  }
  return resources;
}

function extractUboRedirectEntries(source) {
  const { body } = parseModule(source);
  let map = body.find(
    stmt => stmt.type === "ExportDefaultDeclaration"
  )?.declaration;
  if (map?.type === "Identifier") {
    const binding = body
      .flatMap(stmt => (stmt.declaration ?? stmt).declarations ?? [])
      .find(decl => decl.id.name === map.name);
    map = binding?.init;
  }
  if (
    map?.type !== "NewExpression" ||
    map.callee.name !== "Map" ||
    map.arguments.length !== 1
  ) {
    throw new Error("expected a static uBO redirect Map");
  }
  const entries = [];
  for (const entry of arrayElements(map.arguments[0], "redirects")) {
    const pair = arrayElements(entry, "redirect entry");
    const name = stringLiteral(pair[0], "redirect name");
    if (pair.length !== 2 || !/^\w[\w.-]*$/.test(name)) {
      throw new Error(`invalid uBO redirect entry ${name}`);
    }
    const fields = staticProperties(pair[1]);
    if (arrayElements(fields.get("params"), "redirect params").length) {
      continue;
    }
    const alias = fields.get("alias");
    const aliases =
      alias?.type === "Literal"
        ? [stringLiteral(alias, "redirect alias")]
        : arrayElements(alias, "redirect aliases").map(node =>
            stringLiteral(node, "redirect alias")
          );
    entries.push({ name, aliases });
  }
  return entries;
}

async function readUblockFile(src, file) {
  const resolved = await fs.realpath(path.join(src, file));
  if (!resolved.startsWith(src + path.sep)) {
    throw new Error(`uBO file ${file} escapes src/`);
  }
  return fs.readFile(resolved);
}

/**
 * Build adblock-rs redirect resources from uBO web-accessible resources.
 *
 * @param {string} src
 * @returns {Promise<object[]>}
 */
async function buildUblockRedirectResources(src) {
  const source = await readUblockFile(src, "js/redirect-resources.js");
  const entries = extractUboRedirectEntries(source.toString("utf8"));
  if (!entries.length) {
    throw new Error("uBO redirect resource generation produced 0 entries");
  }
  const resources = [];
  for (const { name, aliases } of entries) {
    const bytes = await readUblockFile(src, `web_accessible_resources/${name}`);
    resources.push({
      aliases,
      content: bytes.toString("base64"),
      kind: { mime: redirectResourceMime(name) },
      name,
    });
  }
  return resources;
}

/**
 * Update the bundled filter list files that are enabled by default.
 *
 * @returns {Promise<void>}
 */
async function updateDefaultFilters() {
  console.log("→ Updating the bundled filter lists enabled by default from:");
  console.log(`    ${CATALOG_PATH}`);

  const sources = await readDefaultEnabledSources(CATALOG_PATH);
  await mapWithConcurrency(sources, FILTER_DOWNLOAD_CONCURRENCY, source =>
    downloadToFile(source.url, path.join(FILTERS_DIR, source.filename))
  );

  console.log(
    `Downloaded ${sources.length} filter list file(s) enabled by default.`
  );
}

/**
 * Prefer uBO's web-accessible definitions for the two shared redirects.
 * Don't discard aliases or accept unexpected collisions.
 *
 * @param {object[]} brave
 * @param {object[]} ubo
 * @returns {object[]}
 */
function mergeRedirects(brave, ubo) {
  assertUniqueResourceIdentifiers(brave);
  const types = new Set([
    ...Object.values(REDIRECT_RESOURCE_MIME_BY_EXTENSION),
    "text/javascript",
  ]);
  const decoder = new TextDecoder("utf-8", { fatal: true });
  for (const { name, content, kind, dependencies = [], permission = 0 } of [
    ...brave,
    ...ubo,
  ]) {
    const mime = kind?.mime;
    if (
      !types.has(mime) ||
      !Array.isArray(dependencies) ||
      dependencies.length ||
      (permission !== 0 && permission !== 1) ||
      typeof content !== "string" ||
      (!content && name !== "empty")
    ) {
      throw new Error(`invalid redirect resource ${name}`);
    }
    const bytes = Buffer.from(content, "base64");
    if (bytes.toString("base64") !== content) {
      throw new Error(`invalid base64 for ${name}`);
    }
    if (/^(application|text)\//.test(mime)) {
      decoder.decode(bytes);
    }
  }
  const shared = new Set(["fundingchoices-reject.js", "transcend-reject.js"]);
  const redirects = new Set(ubo.map(({ name }) => name));
  const resources = [
    ...brave.filter(
      ({ name, aliases }) =>
        !shared.has(name) || !redirects.has(name) || aliases?.length
    ),
    ...ubo,
  ];
  assertUniqueResourceIdentifiers(resources);
  return resources;
}

/**
 * Build supplementary redirect resources.
 *
 * @param {string} src
 * @param {string} braveRevision
 * @param {string} tempDir
 * @returns {Promise<object[]>}
 */
async function buildSupplementaryResources(src, braveRevision, tempDir) {
  console.log();
  console.log("→ Updating supplementary resources.json...");

  const braveResourcesPath = path.join(tempDir, "brave-resources.json");
  await downloadToFile(
    `https://raw.githubusercontent.com/brave/adblock-resources/${braveRevision}/dist/resources.json`,
    braveResourcesPath
  );
  const braveResources = JSON.parse(
    await fs.readFile(braveResourcesPath, "utf8")
  );
  if (!Array.isArray(braveResources) || !braveResources.length) {
    throw new Error("invalid Brave supplementary resources");
  }
  return mergeRedirects(
    braveResources,
    await buildUblockRedirectResources(src)
  );
}

/**
 * Validate both bundles together before replacing either one.
 *
 * @param {string} uBlockRoot
 * @param {string} braveRevision
 * @param {string} ublockRevision
 * @param {string|null} candidatePath
 * @returns {Promise<void>}
 */
async function updateResources(
  uBlockRoot,
  braveRevision,
  ublockRevision,
  candidatePath
) {
  const src = path.join(await fs.realpath(uBlockRoot), "src");
  const defs = await extractScriptletDefs(async file =>
    (await readUblockFile(src, file)).toString("utf8")
  );
  const scriptlets = buildNativeScriptletResources(defs);
  const supplementary = await buildSupplementaryResources(
    src,
    braveRevision,
    path.dirname(uBlockRoot)
  );
  await writeResources(
    {
      ublock: ublockRevision,
      brave: braveRevision,
      scriptlets,
      resources: supplementary,
    },
    candidatePath
  );
}

async function writeResources(candidate, candidatePath) {
  const { resources: supplementary, scriptlets } = candidate;
  assertUniqueResourceIdentifiers([...supplementary, ...scriptlets]);
  if (candidatePath) {
    await fs.writeFile(candidatePath, JSON.stringify(candidate), {
      flag: "wx",
    });
    console.log(
      `Generated ${candidatePath}: ${await fileStatsLine(candidatePath)}`
    );
    return;
  }
  for (const [file, resources] of [
    [SUPPLEMENTARY_OUTPUT_PATH, supplementary],
    [UBO_SCRIPTLET_OUTPUT_PATH, scriptlets],
  ]) {
    await fs.writeFile(file, `${JSON.stringify(resources, null, 2)}\n`);
    console.log(
      `Generated ${resources.length} resources to ${file}: ${await fileStatsLine(file)}`
    );
  }
}

function parseOptions(args) {
  if (!args.length || (args.length === 1 && args[0] === RESOURCES_ONLY_ARG)) {
    return { resourcesOnly: !!args.length, candidatePath: null };
  }
  if (
    args.length === 2 &&
    args[0] === "--manifest-input" &&
    args[1] &&
    !args[1].startsWith("-")
  ) {
    return { resourcesOnly: true, candidatePath: args[1] };
  }
  throw new Error("Expected --resources-only or --manifest-input FILE");
}

/**
 * Entry point.
 *
 * @returns {Promise<void>}
 */
async function main() {
  const { resourcesOnly, candidatePath } = parseOptions(process.argv.slice(2));

  if (!resourcesOnly) {
    await assertExists(CATALOG_PATH, "catalog");
    await fs.mkdir(FILTERS_DIR, { recursive: true });
  }
  await fs.mkdir(RESOURCES_DIR, { recursive: true });

  const { tag, sha, brave } = await resolveResourceRevisions();
  const tempDir = await fs.mkdtemp(path.join(os.tmpdir(), "waterfox-blocker-"));
  const checkout = path.join(tempDir, "ublock");
  try {
    await runCommand("git", [
      "clone",
      "--depth",
      "1",
      "--branch",
      tag,
      UBLOCK_GIT_URL,
      checkout,
    ]);
    const actual = await runCommand(
      "git",
      ["-C", checkout, "rev-parse", "HEAD"],
      { capture: true }
    );
    if (actual.trim() !== sha) {
      throw new Error(`uBlock tag ${tag} changed during checkout`);
    }
    console.log(`Using uBlock ${tag} (${sha}) and Brave resources ${brave}`);
    if (!resourcesOnly) {
      await updateDefaultFilters();
    }
    await updateResources(checkout, brave, sha, candidatePath);
    if (candidatePath) {
      return;
    }
  } finally {
    await fs.rm(tempDir, { recursive: true, force: true });
  }

  console.log();
  console.log("→ Done");
  console.log("Bundled assets are updated under:");
  if (!resourcesOnly) {
    console.log(`  ${FILTERS_DIR}`);
  }
  console.log(`  ${RESOURCES_DIR}`);
  console.log();
  console.log("Tip: review changes with:");
  console.log(`  git status -- ${FILTERS_DIR} ${RESOURCES_DIR}`);
}

module.exports = {
  assertUniqueResourceIdentifiers,
  buildNativeScriptletResources,
  extractScriptletDefs,
  extractUboRedirectEntries,
  latestUblockRelease,
  mergeRedirects,
  parseOptions,
  writeResources,
};

if (require.main === module) {
  main().catch(error => {
    console.error(`error: ${toErrorMessage(error)}`);
    process.exit(1);
  });
}
