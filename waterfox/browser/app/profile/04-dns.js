#filter dumbComments emptyLines

// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

// Ultra Protection: DNS over Oblivious HTTP through the Waterfox relay,
// on by default for new profiles.
pref("network.trr.mode", 2);
pref("network.trr.use_ohttp", true);
pref("network.trr.ohttp.relay_uri", "https://dooh.waterfox.com/");
pref("network.trr.ohttp.config_uri", "https://dooh.cloudflare-dns.com/.well-known/doohconfig");
pref("network.trr.ohttp.uri", "https://dooh.cloudflare-dns.com/dns-query");
// OHTTP encapsulates the query, so it must travel as a POST body.
pref("network.trr.useGET", false);
pref("network.trr.max-fails", 5);
pref("network.trr.allow_default_http3_first", true);

// Custom uses the first direct DoH provider when no URL has been selected.
pref("doh-rollout.provider-list", '[
  {"UIName": "Cloudflare", "uri": "https://mozilla.cloudflare-dns.com/dns-query"},
  {"UIName": "Quad9", "uri": "https://dns.quad9.net/dns-query"},
  {"UIName": "Mullvad DNS", "uri": "https://dns.mullvad.net/dns-query"},
  {"UIName": "Wikimedia DNS", "uri": "https://wikimedia-dns.org/dns-query"},
  {"UIName": "Google Public DNS", "uri": "https://dns.google/dns-query"},
  {"UIName": "AdGuard DNS", "uri": "https://dns.adguard-dns.com/dns-query"},
  {"UIName": "DNS4EU Protective", "uri": "https://protective.joindns4.eu/dns-query"},
  {"UIName": "NextDNS", "uri": "https://firefox.dns.nextdns.io/"},
  {"UIName": "Control D", "uri": "https://freedns.controld.com/p0"},
  {"UIName": "DNS.SB", "uri": "https://doh.dns.sb/dns-query"},
  {"UIName": "CIRA Canadian Shield", "uri": "https://private.canadianshield.cira.ca/dns-query"}
]');

// Keep the Mozilla DoH rollout from overriding these choices.
pref("doh-rollout.enabled", false, locked);
pref("doh-rollout.disable-heuristics", true, locked);
