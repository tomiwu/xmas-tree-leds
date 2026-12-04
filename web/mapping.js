import init, { Scanner } from "/pkg/tree_web.js";

/** Return the number of points that have a score above 0. */
export function countFound(points) {
  let found = 0;
  for (let i = 2; i < points.length; i += 3) {
    found += points[i] > 0 ? 1 : 0;
  }
  return found;
}

/** Return a function that copies one video frame into the scanner. */
function frameReader(video, scanner, canvas) {
  const [width, height] = Scanner.fit(video.videoWidth, video.videoHeight);
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext("2d", { willReadFrequently: true });
  return (time) => {
    ctx.drawImage(video, 0, 0, width, height);
    return scanner.push_rgba(time, width, height, ctx.getImageData(0, 0, width, height).data);
  };
}

function waitFor(target, name) {
  return new Promise((resolve, reject) => {
    target.addEventListener(name, resolve, { once: true });
    target.addEventListener("error", () => reject(new Error("The video cannot be read.")), { once: true });
  });
}

/** Call `step(now, metadata)` for each presented frame until `done()` is true. */
function eachFrame(video, step, done) {
  return new Promise((resolve) => {
    const next = (now, metadata) => {
      step(now, metadata);
      if (done()) {
        resolve();
      } else {
        video.requestVideoFrameCallback(next);
      }
    };
    video.requestVideoFrameCallback(next);
  });
}

function makeVideo() {
  const video = document.createElement("video");
  video.muted = true;
  video.playsInline = true;
  return video;
}

function checkSupport() {
  if (!("requestVideoFrameCallback" in HTMLVideoElement.prototype)) {
    throw new Error("This browser cannot read video frames. Use a newer browser.");
  }
}

/**
 * Read a scan video file. `plan` is { pixels, slotMs }. `progress(part, frames)` gets a
 * number from 0 to 1. Return the points: u, v and score for each pixel.
 */
export async function readVideo(file, plan, progress, canvas) {
  checkSupport();
  await init();
  const scanner = new Scanner(plan.pixels, plan.slotMs);
  const video = makeVideo();
  video.src = URL.createObjectURL(file);
  await waitFor(video, "loadedmetadata");
  const read = frameReader(video, scanner, canvas);
  const ended = waitFor(video, "ended");
  await video.play();
  await Promise.race([
    ended,
    eachFrame(video, (_now, m) => {
      read(m.mediaTime);
      progress(m.mediaTime / video.duration, scanner.frame_count());
    }, () => video.ended),
  ]);
  URL.revokeObjectURL(video.src);
  return scanner.finish();
}

/**
 * Read the live camera. It works only on a secure page (HTTPS or localhost).
 * Return { stop } where stop() ends the capture and gives the points.
 */
export async function startLive(plan, progress, canvas) {
  checkSupport();
  if (!window.isSecureContext) {
    throw new Error("The live camera needs HTTPS. Record a video instead.");
  }
  await init();
  const scanner = new Scanner(plan.pixels, plan.slotMs);
  const video = makeVideo();
  video.srcObject = await navigator.mediaDevices.getUserMedia({ video: { facingMode: "environment" } });
  await video.play();
  const read = frameReader(video, scanner, canvas);
  let running = true;
  const loop = eachFrame(video, (now, m) => {
    // `captureTime` and `now` are in milliseconds. The scanner uses seconds.
    read((m.captureTime ?? now) / 1000);
    progress(0, scanner.frame_count());
  }, () => !running);
  return {
    stop: async () => {
      running = false;
      await loop;
      video.srcObject.getTracks().forEach((track) => track.stop());
      return scanner.finish();
    },
  };
}
