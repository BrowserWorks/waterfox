/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

/* global Buffer, require, __dirname */

"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { test } = require("node:test");
const { parse } = require("acorn");
const {
  assertUniqueResourceIdentifiers,
  buildNativeScriptletResources,
  extractScriptletDefs,
  extractUboRedirectEntries,
  latestUblockRelease,
  mergeRedirects,
  parseOptions,
  writeResources,
} = require("./update-bundled-assets.js");

const helper = { name: "parser.fn", fnSource: "class Parser {}" };
const main = { name: "run.js", fnSource: "function run() {}" };

test("pins the latest stable release to its commit, including annotated tags", () => {
  const sha = "a".repeat(40);
  const tag = "1.100.0";
  const refs = [
    `${"b".repeat(40)}\trefs/tags/1.99.0`,
    `${"c".repeat(40)}\trefs/tags/1.101.0rc1`,
    `${"d".repeat(40)}\trefs/tags/${tag}`,
    `${sha}\trefs/tags/${tag}^{}`,
  ];
  assert.deepEqual(latestUblockRelease(refs.join("\n")), { tag, sha });
  assert.deepEqual(latestUblockRelease(`${sha}\trefs/tags/${tag}`), {
    tag,
    sha,
  });
  assert.throws(() => latestUblockRelease(`bad\trefs/tags/${tag}`));
  assert.throws(() => latestUblockRelease(refs[1]));
});

test("extracts registrations without running modules or flattening edges", async () => {
  const files = new Map([
    [
      "js/resources/scriptlets.js",
      `import { run } from '../run.js';
       export * from './parser.js';
       throw new Error('must not run');
       builtinScriptlets.push({ name: 'use.js', aliases: ['trusted-u.js'],
         fn: use, dependencies: [run, 'r.js'] });
       function use() { run('café'); }`,
    ],
    [
      "js/run.js",
      `import { Parser } from './resources/parser.js';
       export function run(input) { return new Parser(input); }
       registerScriptlet(run, { name: 'run.js', aliases: ['r.js'],
         dependencies: [Parser], requiresTrust: true });`,
    ],
    [
      "js/resources/parser.js",
      `import './scriptlets.js';
       export class Parser {}
       registerScriptlet(Parser, { name: 'parser.fn' });`,
    ],
  ]);
  const defs = await extractScriptletDefs(async file => files.get(file));
  const resources = buildNativeScriptletResources(defs);
  assert.deepEqual(
    resources.map(({ name, aliases, dependencies, permission }) => [
      name,
      aliases,
      dependencies,
      permission,
    ]),
    [
      ["parser.fn", [], [], 0],
      ["run.js", ["r.js"], ["parser.fn"], 1],
      ["use.js", ["trusted-u.js"], ["run.js"], 1],
    ]
  );
  assert.equal(
    Buffer.from(resources[2].content, "base64").toString(),
    "function use() { run('café'); }"
  );
});

test("never publishes a partial or ambiguous registration", async () => {
  const valid = "function run() {} registerScriptlet(run, { name: 'run.js' });";
  for (const invalid of [
    "import '../../../outside.js';",
    "registerScriptlet(run, { name: 'other.js' });",
    "builtinScriptlets.push({ name: 'missing.js' });",
    "registerScriptlet(other, { name: 'bad.js', requiresTrust: dynamic });",
    "registerScriptlet(other, { name: 'bad.js', dependencies: [missing] });",
    "registerScriptlet(other, { name: 'bad.js', aliases: [null] });",
  ]) {
    await assert.rejects(
      extractScriptletDefs(
        async () => `${valid} function other() {} ${invalid}`
      )
    );
  }
});

test("rejects collisions, invalid declarations and broken dependency graphs", () => {
  for (const defs of [
    [],
    [helper],
    [main, { ...main, name: "other.js" }],
    [main, { ...helper, aliases: ["exposed.js"] }],
    [{ ...main, aliases: ["other.fn"] }],
    [{ ...main, name: "run" }],
    [{ ...main, fnSource: "class NotCallable {}" }],
    [{ ...main, fnSource: "function run() {} run();" }],
    [{ ...main, dependencies: ["missing.fn"] }],
    [
      { ...main, dependencies: [helper.name] },
      { ...helper, requiresTrust: true },
    ],
    [{ ...main, aliases: ["r.js"], dependencies: ["r.js"] }],
    [
      { ...main, dependencies: [helper.name] },
      { ...helper, dependencies: [main.name] },
    ],
  ]) {
    assert.throws(() => buildNativeScriptletResources(defs));
  }
});

test("limits dependency depth independently of registration order", () => {
  const chain = Array.from({ length: 64 }, (_, i) => ({
    name: `${i}.fn`,
    fnSource: `function helper${i}() {}`,
    dependencies: i ? [`${i - 1}.fn`] : [],
  }));
  const call = { ...main, dependencies: ["62.fn"] };
  buildNativeScriptletResources([...chain, call]);
  const deep = [...chain, { ...call, dependencies: ["63.fn"] }];
  for (const defs of [deep, deep.toReversed()]) {
    assert.throws(() => buildNativeScriptletResources(defs), /deep/);
  }
});

test("statically reads redirect aliases and checks merged IDs", () => {
  const entries = extractUboRedirectEntries(`
    throw new Error('must not run');
    const redirects = new Map([
      ['noop.js', { alias: ['noopjs', 'run.js'] }],
      ['empty', { alias: 'blank' }],
      ['click.html', { params: ['url'] }],
    ]);
    export default redirects;
  `);
  assert.deepEqual(entries, [
    { name: "noop.js", aliases: ["noopjs", "run.js"] },
    { name: "empty", aliases: ["blank"] },
  ]);
  assert.throws(() => assertUniqueResourceIdentifiers([...entries, main]));
  assert.throws(() =>
    extractUboRedirectEntries("export default new Map([['../bad.js', {}]]);")
  );
});

test("only known shared redirects can replace an alias-free Brave entry", () => {
  const brave = {
    name: "fundingchoices-reject.js",
    kind: { mime: "application/javascript" },
    content: "YQ==",
  };
  const ubo = { ...brave, content: "Yg==" };
  assert.deepEqual(mergeRedirects([brave], [ubo]), [ubo]);
  assert.deepEqual(mergeRedirects([brave], []), [brave]);
  assert.throws(() =>
    mergeRedirects([{ ...brave, aliases: ["original"] }], [ubo])
  );
  const other = { ...brave, name: "other.js" };
  assert.throws(() => mergeRedirects([other], [other]), /duplicate/);
  for (const invalid of [
    { content: "" },
    { content: "YQ" },
    { content: "/w==" },
    { aliases: ["invalid id"] },
    { dependencies: ["helper.fn"] },
    { kind: { mime: "invalid" } },
  ]) {
    assert.throws(() => mergeRedirects([{ ...brave, ...invalid }], [ubo]));
  }
});

test("manifest input skips lists and writes one exclusive candidate", async t => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "blocker-input-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const file = path.join(dir, "candidate.json");
  const { resourcesOnly, candidatePath } = parseOptions([
    "--manifest-input",
    file,
  ]);
  assert.equal(resourcesOnly, true);
  assert.equal(candidatePath, file);
  assert.equal(parseOptions([]).resourcesOnly, false);
  assert.equal(parseOptions(["--resources-only"]).candidatePath, null);
  for (const args of [
    ["--manifest-input"],
    ["--manifest-input", "--resources-only"],
    ["--unknown", file],
  ]) {
    assert.throws(() => parseOptions(args));
  }
  const candidate = {
    ublock: "a".repeat(40),
    brave: "b".repeat(40),
    scriptlets: buildNativeScriptletResources([main]),
    resources: [{ name: "empty", kind: { mime: "text/plain" }, content: "" }],
  };
  await assert.rejects(
    writeResources({ ...candidate, resources: [main] }, file),
    /duplicate/
  );
  await writeResources(candidate, file);
  await assert.rejects(writeResources(candidate, file), { code: "EEXIST" });
  assert.deepEqual(JSON.parse(fs.readFileSync(file)), candidate);
});

test("bundled scriptlets are canonical and parse in one injection scope", () => {
  const read = name =>
    JSON.parse(
      fs.readFileSync(path.join(__dirname, "../assets/resources", name))
    );
  const scriptlets = read("ubo-scriptlets.json");
  assertUniqueResourceIdentifiers([...read("resources.json"), ...scriptlets]);
  const defs = scriptlets.map(
    ({ name, aliases, dependencies, content, permission }) => ({
      name,
      aliases,
      dependencies,
      fnSource: Buffer.from(content, "base64").toString("utf8"),
      requiresTrust: permission === 1,
    })
  );
  assert.deepEqual(buildNativeScriptletResources(defs), scriptlets);
  parse(defs.map(def => def.fnSource).join("\n"), {
    ecmaVersion: "latest",
    sourceType: "module",
  });
  const byName = new Map(scriptlets.map(entry => [entry.name, entry]));
  assert.equal(byName.get("proxy-apply-config.js").permission, 1);
  assert.equal(byName.get("prevent-clipboard-write.js").permission, 1);
  assert.equal(byName.get("trusted-replace-node-text.js").permission, 1);
  assert.equal(byName.get("safe-self.fn").permission, 0);
  assert.deepEqual(byName.get("set-cookie-reload.js").dependencies, [
    "set-cookie.js",
  ]);
});
