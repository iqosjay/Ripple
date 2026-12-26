// Hidden test window. Exercise the actual controls with muted synthetic clips.
let stage = 0;
media.addEventListener("timeupdate", () => {
  if (stage !== 0 || media.currentTime < .08 || media.paused) return;
  stage = 1;
  play.click();
  if (!media.paused || position.disabled || (video && !media.videoWidth)) {
    chrome.webview.postMessage("invalid playback state");
    return;
  }
  el("mute").click();
  el("speed").click();
  if (!media.muted || media.playbackRate !== 1.25) {
    chrome.webview.postMessage("invalid controls");
    return;
  }
  position.value = media.duration * .6;
  position.dispatchEvent(new Event("input"));
  position.dispatchEvent(new Event("change"));
});
media.addEventListener("seeked", () => {
  if (stage !== 1 || media.currentTime < media.duration * .5) return;
  stage = 2;
  play.click();
});
media.addEventListener("ended", () => {
  const frames = media.getVideoPlaybackQuality().totalVideoFrames;
  chrome.webview.postMessage(stage === 2 && (!video || frames > 0) ? "tested" : "decode failed");
});
media.addEventListener("error", () => chrome.webview.postMessage("decode error " + media.error?.code));
