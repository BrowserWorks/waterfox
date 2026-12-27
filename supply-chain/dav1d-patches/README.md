# dav1d 1.6.0 backport

Waterfox vendors [dav1d 1.6.0](https://code.videolan.org/videolan/dav1d/-/tags/1.6.0)
for software AV1 decoding. `media/libdav1d/moz.yaml` pins the VideoLAN release
commit `fea5342874fecce9020b0580073962b1e4999b15`. The sources in
`third_party/dav1d` carry no local patches.

## Firefox integration

Waterfox follows [Firefox bug 2089522](https://bugzilla.mozilla.org/show_bug.cgi?id=2089522)
for two changes to the ESR 153 build:

- `media/libdav1d/asm/moz.build` builds `lf_mask.asm` on x86-64 and `lf_mask.S`
  on ARM64. The x86 assembly file emits no code on 32-bit builds.
- The release includes the tile-state allocation failure fix from
  [bug 2061258](https://bugzilla.mozilla.org/show_bug.cgi?id=2061258), so the
  vendoring manifest no longer applies `reset_n_ts_on_frame_init_failure.patch`.

## Test coverage

With hardware video decoding disabled, `dom/media/test/test_playback.html`
checks playback of `av1.mp4` and `dom/media/test/test_videoPlaybackQuality_totalFrames.html`
checks that the decoder returns all 24 frames.
