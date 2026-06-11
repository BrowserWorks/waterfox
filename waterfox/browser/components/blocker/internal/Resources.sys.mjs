/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

const lazy = {};

ChromeUtils.defineESModuleGetters(lazy, {
  RemoteResources: "resource:///modules/internal/RemoteResources.sys.mjs",
});

function enginePayload(entries) {
  // Native dependencies are shared. uBO's XHR helper stores its modifier on
  // the function, so each rule needs a fresh function for overlapping matches.
  const helper = entries.find(entry => entry.name === "modify-xhr-response.fn");
  if (helper?.kind.mime === "fn/javascript") {
    const source = atob(helper.content);
    if (
      source.startsWith("function modifyXhrResponseFn(") &&
      source.includes("modifyXhrResponseFn.xhrInstances")
    ) {
      helper.content = btoa(
        `function modifyXhrResponseFn(...args) { return (${source})(...args); }`
      );
    }
  }
  return JSON.stringify(entries);
}

export const Resources = {
  async read() {
    return enginePayload(await lazy.RemoteResources.readMergedResources());
  },

  loadSync(engine) {
    const payload = enginePayload(
      lazy.RemoteResources.readMergedResourcesSync()
    );
    engine.useResources(payload);
    return payload;
  },

  async load(engine) {
    if (!engine) {
      return null;
    }

    const payload = await this.read();
    engine.useResources(payload);
    return payload;
  },
};
