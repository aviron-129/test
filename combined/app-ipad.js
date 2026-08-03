(() => {
  const root = document.querySelector('[data-zone="ipad"]');
  if (!root) return;
const DURATION = 4800;
  const track = root.querySelector("[data-track]");
  const slides = [...root.querySelectorAll("[data-slide]")];
  const dotsWrap = root.querySelector("[data-dots]");
  const playBtn = root.querySelector("[data-play]");
  if (!track || !slides.length || !dotsWrap || !playBtn) return;

  let index = 0;
  let playing = true;
  let timer = null;
  let startedAt = 0;
  let remaining = DURATION;
  let syncing = false;

  slides.forEach((_, i) => {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "dot" + (i === 0 ? " is-active" : "");
    btn.setAttribute("aria-label", `Go to highlight ${i + 1}`);
    btn.addEventListener("click", () => goTo(i, true));
    dotsWrap.appendChild(btn);
  });
  const dots = [...dotsWrap.querySelectorAll(".dot")];

  function setProgress(p) {
    const active = dots[index];
    if (active) active.style.setProperty("--p", String(Math.max(0, Math.min(1, p))));
  }

  function clearTimer() {
    if (timer) {
      clearTimeout(timer);
      timer = null;
    }
  }

  function stopVideo(slide) {
    const video = slide?.querySelector("[data-video]");
    const end = slide?.querySelector(".endframe");
    if (video) {
      video.pause();
      video.currentTime = 0;
      video.classList.remove("is-playing");
    }
    end?.classList.remove("is-show");
  }

  function playVideo(slide) {
    const video = slide?.querySelector("[data-video]");
    const end = slide?.querySelector(".endframe");
    if (!video) return;
    end?.classList.remove("is-show");
    video.classList.add("is-playing");
    const run = () => {
      video.currentTime = 0;
      const p = video.play();
      if (p && p.catch) p.catch(() => {});
    };
    if (video.readyState >= 2) run();
    else video.addEventListener("loadeddata", run, { once: true });
    video.onended = () => {
      video.classList.remove("is-playing");
      end?.classList.add("is-show");
    };
  }

  function revealCaption(slide) {
    const caption = slide?.querySelector(".caption");
    const badge = slide?.querySelector(".thin-badge");
    caption?.classList.remove("is-in");
    badge?.classList.remove("is-in");
    // reflow so exit→enter animates every time
    void slide?.offsetWidth;
    requestAnimationFrame(() => {
      requestAnimationFrame(() => {
        caption?.classList.add("is-in");
        badge?.classList.add("is-in");
      });
    });
  }

  function hideCaption(slide) {
    slide?.querySelector(".caption")?.classList.remove("is-in");
    slide?.querySelector(".thin-badge")?.classList.remove("is-in");
  }

  function activate(i) {
    slides.forEach((s, n) => {
      const on = n === i;
      s.classList.toggle("is-active", on);
      if (!on) {
        stopVideo(s);
        hideCaption(s);
      }
    });
    dots.forEach((d, n) => {
      d.classList.toggle("is-active", n === i);
      if (n !== i) d.style.setProperty("--p", "0");
    });
    revealCaption(slides[i]);
    if (slides[i]?.hasAttribute("data-has-video") && playing) {
      playVideo(slides[i]);
    }
  }

  function scrollToIndex(i) {
    const slide = slides[i];
    if (!slide) return;
    const left = slide.offsetLeft - (track.clientWidth - slide.clientWidth) / 2;
    syncing = true;
    track.scrollTo({ left, behavior: "smooth" });
    window.setTimeout(() => {
      syncing = false;
    }, 450);
  }

  function schedule(ms = remaining) {
    clearTimer();
    if (!playing) return;
    startedAt = performance.now();
    remaining = ms;
    const tick = () => {
      if (!playing) return;
      const elapsed = performance.now() - startedAt;
      const p = Math.min(1, elapsed / DURATION);
      // map remaining window onto full duration fill when resuming
      const base = 1 - remaining / DURATION;
      const fill = Math.min(1, base + (elapsed / remaining) * (remaining / DURATION));
      setProgress(Number.isFinite(fill) ? fill : p);
      if (elapsed >= remaining) {
        goTo((index + 1) % slides.length);
        return;
      }
      timer = window.setTimeout(tick, 32);
    };
    timer = window.setTimeout(tick, 32);
  }

  function goTo(i, user = false) {
    index = (i + slides.length) % slides.length;
    activate(index);
    scrollToIndex(index);
    remaining = DURATION;
    setProgress(0);
    if (user && !playing) {
      // keep paused but reset fill
      setProgress(0);
      return;
    }
    if (playing) schedule(DURATION);
  }

  function pause() {
    if (!playing) return;
    playing = false;
    playBtn.classList.add("is-paused");
    playBtn.setAttribute("aria-label", "Play highlights gallery");
    const elapsed = performance.now() - startedAt;
    remaining = Math.max(400, remaining - elapsed);
    clearTimer();
    slides[index]?.querySelector("[data-video]")?.pause();
  }

  function resume() {
    if (playing) return;
    playing = true;
    playBtn.classList.remove("is-paused");
    playBtn.setAttribute("aria-label", "Pause highlights gallery");
    if (slides[index]?.hasAttribute("data-has-video")) {
      const v = slides[index].querySelector("[data-video]");
      if (v) {
        v.classList.add("is-playing");
        const p = v.play();
        if (p && p.catch) p.catch(() => {});
      }
    }
    schedule(remaining);
  }

  playBtn.addEventListener("click", () => {
    if (playing) pause();
    else resume();
  });

  track.addEventListener(
    "scroll",
    () => {
      if (syncing) return;
      const center = track.scrollLeft + track.clientWidth / 2;
      let best = 0;
      let bestDist = Infinity;
      slides.forEach((s, i) => {
        const c = s.offsetLeft + s.clientWidth / 2;
        const d = Math.abs(c - center);
        if (d < bestDist) {
          bestDist = d;
          best = i;
        }
      });
      if (best !== index) {
        index = best;
        activate(index);
        remaining = DURATION;
        setProgress(0);
        if (playing) schedule(DURATION);
      }
    },
    { passive: true }
  );

  /* parallax on cards */
  if (!window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
    const cards = [...root.querySelectorAll("[data-parallax]")];
    const states = cards.map(() => ({
      nx: 0,
      ny: 0,
      cx: 0,
      cy: 0,
      hovering: false,
      phase: Math.random() * 6,
    }));

    cards.forEach((card, i) => {
      card.addEventListener("pointermove", (e) => {
        const r = card.getBoundingClientRect();
        states[i].nx = ((e.clientX - r.left) / r.width - 0.5) * 2;
        states[i].ny = ((e.clientY - r.top) / r.height - 0.5) * 2;
        states[i].hovering = true;
      });
      card.addEventListener("pointerleave", () => {
        states[i].hovering = false;
      });
    });

    const tick = (t) => {
      cards.forEach((card, i) => {
        const s = states[i];
        const idleX = Math.sin(t * 0.00055 + s.phase) * 0.35;
        const idleY = Math.cos(t * 0.00045 + s.phase) * 0.35;
        const tx = s.hovering ? s.nx : idleX;
        const ty = s.hovering ? s.ny : idleY;
        s.cx += (tx - s.cx) * 0.06;
        s.cy += (ty - s.cy) * 0.06;
        const amp = s.hovering ? 10 : 4;
        const sc = 1 + Math.abs(s.cx) * 0.006;
        card.style.setProperty("--tx", `${(s.cx * amp).toFixed(2)}px`);
        card.style.setProperty("--ty", `${(s.cy * amp).toFixed(2)}px`);
        card.style.setProperty("--sc", sc.toFixed(4));
      });
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  }

  activate(0);
  scrollToIndex(0);
  schedule(DURATION);
})();
