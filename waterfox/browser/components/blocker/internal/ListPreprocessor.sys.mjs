/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

// These tokens describe this blocker implementation, not only the browser
// engine. Keep parser/runtime capabilities false until both adblock-rs and the
// Gecko integration enforce the selected rule syntax.
export const DEFAULT_PREPROCESSOR_TOKENS = Object.freeze({
  adguard: false,
  adguard_app_android: false,
  adguard_app_cli: false,
  adguard_app_ios: false,
  adguard_app_mac: false,
  adguard_app_windows: false,
  adguard_ext_android_cb: false,
  adguard_ext_chromium: false,
  adguard_ext_chromium_mv3: false,
  adguard_ext_edge: false,
  adguard_ext_firefox: false,
  adguard_ext_opera: false,
  adguard_ext_safari: false,
  cap_html_filtering: false,
  cap_ipaddress: false,
  cap_user_stylesheet: false,
  env_chromium: false,
  env_devbuild: false,
  env_edge: false,
  env_firefox: true,
  env_legacy: false,
  env_mobile: false,
  env_mv3: false,
  env_safari: false,
  ext_abp: false,
  ext_devbuild: false,
  ext_ublock: false,
  ext_ubol: false,
  false: false,
  true: true,
});

// Only conditional directives are evaluated; other !# directives remain comments.
const DIRECTIVE_RE = /^\s*!#(if|else|endif)\b(.*)$/;
const TOKEN_RE = /\s*(&&|\|\||!|\(|\)|[A-Za-z_][A-Za-z0-9_]*)/gy;

function tokenizeExpression(expression) {
  const tokens = [];
  TOKEN_RE.lastIndex = 0;

  while (TOKEN_RE.lastIndex < expression.length) {
    const match = TOKEN_RE.exec(expression);
    if (!match) {
      return null;
    }
    tokens.push(match[1]);
  }

  return tokens;
}

function evaluateExpression(expression, tokenValues) {
  const tokens = tokenizeExpression(expression.trim());
  if (!tokens) {
    return false;
  }

  let index = 0;

  function peek() {
    return tokens[index];
  }

  function consume(expected) {
    if (tokens[index] !== expected) {
      return false;
    }
    index++;
    return true;
  }

  function parsePrimary() {
    const token = peek();
    if (token === undefined) {
      throw new Error("Unexpected end of expression");
    }

    if (consume("(")) {
      const value = parseOr();
      if (!consume(")")) {
        throw new Error("Missing closing parenthesis");
      }
      return value;
    }

    if (!/^[A-Za-z_][A-Za-z0-9_]*$/.test(token)) {
      throw new Error("Expected token name");
    }

    index++;
    return tokenValues[token] === true;
  }

  function parseUnary() {
    if (consume("!")) {
      return !parseUnary();
    }
    return parsePrimary();
  }

  function parseAnd() {
    let value = parseUnary();
    while (consume("&&")) {
      const nextValue = parseUnary();
      value = value && nextValue;
    }
    return value;
  }

  function parseOr() {
    let value = parseAnd();
    while (consume("||")) {
      const nextValue = parseAnd();
      value = value || nextValue;
    }
    return value;
  }

  try {
    const value = parseOr();
    if (index !== tokens.length) {
      return false;
    }
    return value;
  } catch (_) {
    return false;
  }
}

// One-based pattern and replacement arguments. Storage values only qualify
// for trimming whitespace after a complete quoted argument.
const SCRIPTLET_LITERAL_ARGS = new Map([
  ["abort-current-script", [2]],
  ["abort-current-inline-script", [2]],
  ["acis", [2]],
  ["acs", [2]],
  ["prevent-addEventListener", [2]],
  ["addEventListener-defuser", [2]],
  ["aeld", [2]],
  ["prevent-setTimeout", [1]],
  ["no-setTimeout-if", [1]],
  ["setTimeout-defuser", [1]],
  ["nostif", [1]],
  ["remove-node-text", [2]],
  ["rmnt", [2]],
  ["trusted-replace-node-text", [2, 3]],
  ["replace-node-text", [2, 3]],
  ["rpnt", [2, 3]],
  ["trusted-rpnt", [2, 3]],
  ["trusted-replace-xhr-response", [1, 2]],
  ["trusted-replace-fetch-response", [1, 2]],
  ["trusted-rpfr", [1, 2]],
  ["trusted-set-local-storage-item", []],
]);

function findScriptletSeparator(text, start, separator) {
  for (let i = start; i < text.length; i++) {
    if (text[i] === separator) {
      return i;
    }
    if (text[i] === "\\") {
      i++;
    }
  }
  return text.length;
}

function skipScriptletSpaces(text, i) {
  while (text[i] === " " || text[i] === "\t") {
    i++;
  }
  return i;
}

function normalizeScriptletArguments(rule) {
  if (!rule.endsWith(")") || !rule.includes("#+js(")) {
    return rule;
  }
  const match = /^[\w.*~,-]+#@?#\+js\(\s*([\w-]+)(?:\.js)?\s*,/.exec(rule);
  const literalArgs = match && SCRIPTLET_LITERAL_ARGS.get(match[1]);
  if (!literalArgs || /[^\t\x20-\x7e]|\{\{/.test(rule)) {
    return rule;
  }

  const text = rule.slice(0, -1);
  let output = "";
  let copyFrom = 0;
  let next = match[0].length;
  for (let arg = 1; next < text.length; arg++) {
    const start = skipScriptletSpaces(text, next);
    const quote = text[start];
    if (quote === "{" || quote === "[") {
      return rule;
    }
    if (quote !== "'" && quote !== '"' && quote !== "`") {
      next = findScriptletSeparator(text, start, ",") + 1;
      continue;
    }

    const end = findScriptletSeparator(text, start + 1, quote);
    if (end < text.length) {
      // For escaped quotes, 0.14 unescapes commas instead of the quote.
      if (text.indexOf(quote, start + 1) !== end) {
        return rule;
      }
      const after = skipScriptletSpaces(text, end + 1);
      if (text[after] === ",") {
        next = after + 1;
        continue;
      }
      if (after === text.length) {
        // adblock-rs 0.14 fails to consume whitespace at the very end.
        if (after > end + 1 && (arg > 1 || text[start + 1] !== "{")) {
          return output + text.slice(copyFrom, end + 1) + ")";
        }
        break;
      }
      if (!":]=".includes(text[after])) {
        return rule;
      }
    }

    // uBO falls back to an unquoted field, including the leading quote.
    // Only commas are escaped in that field, not quotes or backslashes.
    const comma = findScriptletSeparator(text, start, ",");
    if (!literalArgs.includes(arg) || end > comma) {
      return rule;
    }
    const literal = text.slice(start, comma).trimEnd().replaceAll("\\,", ",");
    const wrapper = quote === "'" ? '"' : "'";
    if (literal.includes(wrapper) || literal.endsWith("\\")) {
      return rule;
    }
    output += text.slice(copyFrom, start) + wrapper + literal + wrapper;
    copyFrom = comma;
    next = comma + 1;
  }
  return copyFrom ? output + rule.slice(copyFrom) : rule;
}

export function preprocessFilterListText(
  text,
  tokenValues = DEFAULT_PREPROCESSOR_TOKENS
) {
  const output = [];
  const stack = [];
  let active = true;

  for (const line of String(text || "").split(/\r?\n/)) {
    const directive = DIRECTIVE_RE.exec(line);
    if (!directive) {
      if (active) {
        const rule = line.trim();
        if (rule && !rule.startsWith("!") && !rule.startsWith("[")) {
          output.push(normalizeScriptletArguments(rule));
        }
      }
      continue;
    }

    const [, command, expression] = directive;

    if (command === "if") {
      const parentActive = active;
      const conditionResult = evaluateExpression(expression, tokenValues);
      stack.push({
        conditionResult,
        elseSeen: false,
        parentActive,
      });
      active = parentActive && conditionResult;
      continue;
    }

    const frame = stack[stack.length - 1];
    if (!frame) {
      continue;
    }

    if (command === "else") {
      if (frame.elseSeen) {
        active = false;
        continue;
      }
      frame.elseSeen = true;
      active = frame.parentActive && !frame.conditionResult;
      continue;
    }

    stack.pop();
    active = frame.parentActive;
  }

  return output.join("\n");
}

export const ListPreprocessor = Object.freeze({
  DEFAULT_PREPROCESSOR_TOKENS,
  preprocessFilterListText,
});
