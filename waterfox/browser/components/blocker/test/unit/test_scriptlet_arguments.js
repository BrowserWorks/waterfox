/* Any copyright is dedicated to the Public Domain.
 * http://creativecommons.org/publicdomain/zero/1.0/ */

const { preprocessFilterListText } = ChromeUtils.importESModule(
  "resource:///modules/internal/ListPreprocessor.sys.mjs"
);

add_task(function test_scriptlet_argument_spelling() {
  const prefix = String.raw`example.*,~skip.example.org##+js(rpnt, 'script,div'  , /a\,b/, `;
  const rule = `${prefix}"key":true)`;
  const expected = `${prefix}'"key":true')`;
  const list = `!#if env_firefox\n${rule}\n!#else\nignored.org##+js(nostif, '0x)\n!#endif`;
  Assert.equal(preprocessFilterListText(list), expected);
  Assert.equal(preprocessFilterListText(expected), expected);
});

add_task(function test_preserve_valid_and_unsupported_rules() {
  const calls = [
    "acs, Math, '0x'",
    'aeld, , "a,b"  , once',
    "nostif, `a,b`, 100",
    String.raw`rpnt, script, /a\,b/, "a\"b"`,
    `rpnt, script, '"key":true', '"key":false'`,
    `trusted-set-local-storage-item, key, '{"a":1,"b":2}'`,
    String.raw`trusted-set-local-storage-item, key, {"a":1\,"b":2}`,
    String.raw`trusted-set-local-storage-item, key, "{\"a\":1}" `,
    'trusted-set-local-storage-item, account-storage, {"state":{"a":1,"b":2}}',
    'proxy-apply-config, {"skipToString":true}',
    'nostif, {"a":1,"b":2}',
    "unknown, '0x",
    "nostif, 'unfinished, 100",
    "nostif, 'trailing\\",
    "nostif, '{{2}}",
    `rpnt, script, "key":true, "value"unknown`,
    `rpnt, script, "key":true, "other":'ambiguous'`,
    "trusted-set-local-storage-item, key, 'unfinished",
  ];
  const rules = [
    ...calls.flatMap(call => [
      `example.org##+js(${call})`,
      `example.org#@#+js(${call})`,
    ]),
    "example.org#@#+js()",
    "example.org##+js(nostif, '0x) trailing",
    "example.org##div:has-text(##+js(nostif, '0x))",
    "||example.org/##+js(nostif, '0x)",
  ].join("\n");
  Assert.equal(preprocessFilterListText(rules), rules);
});

add_task(function test_native_scriptlet_arguments_and_exceptions() {
  const cases = [
    ["nostif, '0x", ["'0x"]],
    ["prevent-setTimeout, '0x", ["'0x"]],
    ["abort-current-script, Math, '0x", ["Math", "'0x"]],
    ["prevent-addEventListener, , '0x", ["", "'0x"]],
    ["remove-node-text, script, '0x", ["script", "'0x"]],
    [
      'trusted-replace-fetch-response, "ad":true, "ad":false',
      ['"ad":true', '"ad":false'],
    ],
    ...["rpnt", "trusted-replace-node-text"].map(name => [
      `${name}, script, "a":true, "a":false, includes, test, excludes, other, sedCount, 1, quitAfter, 100`,
      [
        "script",
        '"a":true',
        '"a":false',
        "includes",
        "test",
        "excludes",
        "other",
        "sedCount",
        "1",
        "quitAfter",
        "100",
      ],
    ]),
    ["acs, Math, '0x", ["Math", "'0x"]],
    ["aeld, , '0x", ["", "'0x"]],
    [String.raw`aeld, , '\'`, ["", "'\\'"]],
    [String.raw`acs, Math, '\x`, ["Math", "'\\x"]],
    ["rmnt, script, 'shift']());", ["script", "'shift']());"]],
    ['trusted-rpnt, script, test, "" ===', ["script", "test", '"" ===']],
    [
      'rpnt, script, "adBlockWallEnabled":true, "adBlockWallEnabled":false',
      ["script", '"adBlockWallEnabled":true', '"adBlockWallEnabled":false'],
    ],
    [
      'trusted-replace-xhr-response, "ads_disabled":false, "ads_disabled":true, payments',
      ['"ads_disabled":false', '"ads_disabled":true', "payments"],
    ],
    [
      String.raw`trusted-rpfr, /"features":\[/, "features":["a"\,"b"\,, /stream`,
      [String.raw`/"features":\[/`, '"features":["a","b",', "/stream"],
    ],
    [
      `trusted-set-local-storage-item, key, '{"a":1,"b":2}' `,
      ["key", '{"a":1,"b":2}'],
    ],
  ];
  const aliases = new Set();
  const rules = [];
  for (const [i, [call]] of cases.entries()) {
    aliases.add(call.split(",", 1)[0] + ".js");
    rules.push(`case${i}.example.org##+js(${call})`);
    rules.push(`skip.case${i}.example.org#@#+js(${call})`);
  }
  const engine = Cc["@waterfox.com/waterfox-blocker-engine;1"].createInstance(
    Ci.nsIWaterfoxBlockerEngine
  );
  engine.initFromLists([preprocessFilterListText(rules.join("\n"))]);
  engine.useResources(
    JSON.stringify([
      {
        name: "probe.js",
        aliases: [...aliases],
        kind: { mime: "application/javascript" },
        content: btoa("function probe() {}"),
      },
    ])
  );

  function injected(host) {
    return JSON.parse(engine.getCosmeticResources(`https://${host}/`))
      .injected_script;
  }
  for (const [i, [call, args]] of cases.entries()) {
    const host = `case${i}.example.org`;
    const expected = args.map(arg => JSON.stringify(arg)).join(", ");
    Assert.ok(injected(host).includes(`probe(${expected})`), call);
    Assert.equal(injected(`skip.${host}`), "", `Exception for ${call}`);
  }
});
